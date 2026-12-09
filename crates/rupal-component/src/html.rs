//! Port of `Drupal\Component\Utility\Html`.
//!
//! PHP keeps the seen HTML IDs and the Ajax flag in static properties. Rupal
//! keeps them in an explicit [`HtmlIds`] value (one per request/render).

use std::collections::HashMap;
use std::thread::ThreadId;

use crate::crypt;
pub use crate::html_dom::{
    DomElement, DomNode, ElementMap, HtmlDocument, body_nodes, c14n, elements, load, normalize,
    serialize, serialize_nodes, serialize_rewriting, transform_root_relative_urls_to_absolute,
};
use crate::html_entities::HTML401_ENTITIES;

/// The default filter of `Html::cleanCssIdentifier()`: `(search, replace)` pairs,
/// applied in order like PHP `str_replace()` with arrays.
pub const DEFAULT_CSS_IDENTIFIER_FILTER: &[(&str, &str)] =
    &[(" ", "-"), ("_", "-"), ("/", "-"), ("[", "-"), ("]", "")];

/// `Html::escape()`: `htmlspecialchars($text, ENT_QUOTES | ENT_SUBSTITUTE, 'UTF-8')`.
///
/// Escapes `& < > " '` as `&amp; &lt; &gt; &quot; &#039;`.
pub fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + text.len() / 8);
    for c in text.chars() {
        push_escaped(&mut out, c);
    }
    out
}

/// `Html::escape()` for a PHP byte string that may not be valid UTF-8.
///
/// Invalid sequences become U+FFFD (`ENT_SUBSTITUTE`). The number of bytes
/// that one U+FFFD replaces follows PHP's `get_next_char()` (`ext/standard/html.c`),
/// which differs from [`String::from_utf8_lossy`].
pub fn escape_bytes(text: &[u8]) -> String {
    let mut out = String::with_capacity(text.len());
    let mut pos = 0;
    while pos < text.len() {
        match php_next_utf8_char(text, pos) {
            Ok((c, next)) => {
                push_escaped(&mut out, c);
                pos = next;
            }
            Err(skip) => {
                out.push('\u{FFFD}');
                pos += skip;
            }
        }
    }
    out
}

fn push_escaped(out: &mut String, c: char) {
    match c {
        '&' => out.push_str("&amp;"),
        '<' => out.push_str("&lt;"),
        '>' => out.push_str("&gt;"),
        '"' => out.push_str("&quot;"),
        '\'' => out.push_str("&#039;"),
        c => out.push(c),
    }
}

fn utf8_lead(b: u8) -> bool {
    b < 0x80 || (0xC2..=0xF4).contains(&b)
}

fn utf8_trail(b: u8) -> bool {
    (0x80..=0xBF).contains(&b)
}

/// One UTF-8 character as PHP `get_next_char()` (cs_utf_8) reads it.
/// `Ok((char, next_pos))` or `Err(bytes_to_skip)`.
fn php_next_utf8_char(s: &[u8], pos: usize) -> Result<(char, usize), usize> {
    let avail = s.len() - pos;
    let byte = |i: usize| s.get(pos + i).copied().unwrap_or(0);
    let c = byte(0);
    let to_char = |cp: u32, len: usize| char::from_u32(cp).map(|ch| (ch, pos + len)).ok_or(len);
    if c < 0x80 {
        return to_char(u32::from(c), 1);
    }
    if c < 0xC2 {
        return Err(1);
    }
    if c < 0xE0 {
        if avail < 2 {
            return Err(1);
        }
        if !utf8_trail(byte(1)) {
            return Err(if utf8_lead(byte(1)) { 1 } else { 2 });
        }
        return to_char((u32::from(c & 0x1F) << 6) | u32::from(byte(1) & 0x3F), 2);
    }
    if c < 0xF0 {
        if avail < 3 || !utf8_trail(byte(1)) || !utf8_trail(byte(2)) {
            return Err(if avail < 2 || utf8_lead(byte(1)) {
                1
            } else if avail < 3 || utf8_lead(byte(2)) {
                2
            } else {
                3
            });
        }
        let cp = (u32::from(c & 0x0F) << 12)
            | (u32::from(byte(1) & 0x3F) << 6)
            | u32::from(byte(2) & 0x3F);
        if cp < 0x800 || (0xD800..=0xDFFF).contains(&cp) {
            return Err(3);
        }
        return to_char(cp, 3);
    }
    if c < 0xF5 {
        if avail < 4 || !utf8_trail(byte(1)) || !utf8_trail(byte(2)) || !utf8_trail(byte(3)) {
            return Err(if avail < 2 || utf8_lead(byte(1)) {
                1
            } else if avail < 3 || utf8_lead(byte(2)) {
                2
            } else if avail < 4 || utf8_lead(byte(3)) {
                3
            } else {
                4
            });
        }
        let cp = (u32::from(c & 0x07) << 18)
            | (u32::from(byte(1) & 0x3F) << 12)
            | (u32::from(byte(2) & 0x3F) << 6)
            | u32::from(byte(3) & 0x3F);
        if !(0x10000..=0x10FFFF).contains(&cp) {
            return Err(4);
        }
        return to_char(cp, 4);
    }
    Err(1)
}

/// `Html::decodeEntities()`: `html_entity_decode($text, ENT_QUOTES, 'UTF-8')`.
///
/// Port of `traverse_for_entities()` in `ext/standard/html.c` for the HTML 4.01
/// document type: named entities from the HTML 4.01 table (no `&apos;`),
/// decimal and hexadecimal entities for allowed code points only.
pub fn decode_entities(text: &str) -> String {
    if !text.contains('&') {
        return text.to_owned();
    }
    let bytes = text.as_bytes();
    let len = bytes.len();
    let mut out = String::with_capacity(len);
    // Start of the not yet copied input.
    let mut copied = 0;
    let mut p = 0;
    while p < len {
        if bytes[p] != b'&' || p + 3 >= len {
            p += 1;
            continue;
        }
        let (decoded, next) = if bytes[p + 1] == b'#' {
            decode_numeric(bytes, p + 2)
        } else {
            decode_named(bytes, p + 1)
        };
        match decoded {
            Some(c) => {
                out.push_str(&text[copied..p]);
                out.push(c);
                // `next` points at the ';'.
                p = next + 1;
                copied = p;
            }
            None => p = next.max(p + 1),
        }
    }
    out.push_str(&text[copied..]);
    out
}

/// Parses `[xX]?digits;` at `start`. Returns the character (if allowed) and the
/// position where scanning stopped.
fn decode_numeric(bytes: &[u8], start: usize) -> (Option<char>, usize) {
    let mut pos = start;
    let hex = matches!(bytes.get(pos), Some(b'x' | b'X'));
    if hex {
        pos += 1;
    }
    let radix: u64 = if hex { 16 } else { 10 };
    let digit = |b: u8| -> Option<u64> {
        let d = (b as char).to_digit(radix as u32)?;
        Some(u64::from(d))
    };
    let first = pos;
    let mut value: u64 = 0;
    while let Some(d) = bytes.get(pos).and_then(|b| digit(*b)) {
        // strtol saturates; anything above 0x10FFFF fails anyway.
        value = value.saturating_mul(radix).saturating_add(d);
        pos += 1;
    }
    if pos == first || bytes.get(pos) != Some(&b';') || value > 0x10FFFF {
        return (None, pos);
    }
    let cp = value as u32;
    if !html401_cp_allowed(cp) {
        return (None, pos);
    }
    (char::from_u32(cp), pos)
}

/// Code points that PHP 8.5 decodes from a numeric entity with `ENT_HTML401`.
///
/// Measured with the fixtures: C0/C1 controls (except tab, LF, CR), DEL and
/// surrogates stay encoded; noncharacters (U+FFFE, U+FDD0, U+10FFFF) are decoded.
fn html401_cp_allowed(cp: u32) -> bool {
    (0x20..=0x7E).contains(&cp)
        || cp == 0x0A
        || cp == 0x09
        || cp == 0x0D
        || (0xA0..=0xD7FF).contains(&cp)
        || (0xE000..=0x10FFFF).contains(&cp)
}

fn decode_named(bytes: &[u8], start: usize) -> (Option<char>, usize) {
    let mut pos = start;
    while bytes.get(pos).is_some_and(u8::is_ascii_alphanumeric) {
        pos += 1;
    }
    if pos == start || bytes.get(pos) != Some(&b';') {
        return (None, pos);
    }
    let name = &bytes[start..pos];
    let found = HTML401_ENTITIES
        .binary_search_by(|(n, _)| n.as_bytes().cmp(name))
        .ok()
        .map(|i| HTML401_ENTITIES[i].1);
    (found, pos)
}

/// `Html::getClass()`: lowercases and cleans a class name.
///
/// PHP caches the result in a static array; the cache does not change the
/// result, so Rupal does not keep one.
pub fn get_class(class: &str) -> String {
    clean_css_identifier(&class.to_lowercase(), DEFAULT_CSS_IDENTIFIER_FILTER)
}

/// `Html::cleanCssIdentifier()`.
///
/// `filter` is the PHP `$filter` array as ordered `(search, replace)` pairs.
/// Use [`DEFAULT_CSS_IDENTIFIER_FILTER`] for the PHP default.
pub fn clean_css_identifier(identifier: &str, filter: &[(&str, &str)]) -> String {
    let mut id = identifier.to_owned();
    let mut had_double_underscore = false;
    if !filter.iter().any(|(search, _)| *search == "__") {
        had_double_underscore = id.contains("__");
        id = id.replace("__", "##");
    }
    for (search, replace) in filter {
        // PHP str_replace() skips an empty search string.
        if !search.is_empty() {
            id = id.replace(search, replace);
        }
    }
    if had_double_underscore {
        id = id.replace("##", "__");
    }
    id.retain(|c| {
        matches!(c, '-' | '0'..='9' | 'A'..='Z' | '_' | 'a'..='z')
            || ('\u{A1}'..='\u{FFFF}').contains(&c)
    });
    // '/^[0-9]/' => '_'.
    if id.starts_with(|c: char| c.is_ascii_digit()) {
        id.replace_range(..1, "_");
    }
    // '/^(-[0-9])|^(--)/' => '__'.
    let b = id.as_bytes();
    if b.len() >= 2 && b[0] == b'-' && (b[1].is_ascii_digit() || b[1] == b'-') {
        id.replace_range(..2, "__");
    }
    id
}

/// `Html::getId()`: makes a string a valid HTML ID (without uniqueness).
pub fn get_id(id: &str) -> String {
    let lower = id.to_lowercase();
    let mut out = String::with_capacity(lower.len());
    for c in lower.chars() {
        // str_replace([' ', '_', '[', ']'], ['-', '-', '-', '']), then
        // '/[^A-Za-z0-9\-_]/' => '' (bytes: multibyte characters go), then
        // '/\-+/' => '-'.
        let c = match c {
            ' ' | '_' | '[' => '-',
            c => c,
        };
        if c.is_ascii_alphanumeric() || (c == '-' && !out.ends_with('-')) {
            out.push(c);
        }
    }
    out
}

/// The seen HTML IDs of one response: the state behind `Html::getUniqueId()`,
/// `Html::resetSeenIds()` and `Html::setIsAjax()`.
#[derive(Debug, Clone, Default)]
pub struct HtmlIds {
    seen: HashMap<String, u64>,
    is_ajax: bool,
    /// The IDs used by threads with an attempt that runs
    /// ([`HtmlIds::begin_attempt`]), in order.
    journal: Vec<(ThreadId, String)>,
    /// The attempts that run, per thread (nested).
    attempts: HashMap<ThreadId, usize>,
}

impl HtmlIds {
    /// An empty set of seen IDs, not in Ajax mode.
    pub fn new() -> Self {
        Self::default()
    }

    /// `Html::setIsAjax()`: in Ajax mode, IDs get a random suffix.
    pub fn set_is_ajax(&mut self, is_ajax: bool) {
        self.is_ajax = is_ajax;
    }

    /// `Html::getUniqueId()`: [`get_id`] plus `--N` for the N-th use of the same ID
    /// (or `--<random>` in Ajax mode).
    pub fn get_unique_id(&mut self, id: &str) -> String {
        let id = get_id(id);
        if self.is_ajax {
            return format!("{id}--{}", crypt::random_bytes_base64(8));
        }
        if !self.attempts.is_empty() {
            let thread = std::thread::current().id();
            if self.attempts.contains_key(&thread) {
                self.journal.push((thread, id.clone()));
            }
        }
        match self.seen.get_mut(&id) {
            Some(n) => {
                *n += 1;
                format!("{id}--{n}")
            }
            None => {
                self.seen.insert(id.clone(), 1);
                id
            }
        }
    }

    /// `Html::resetSeenIds()`.
    pub fn reset_seen_ids(&mut self) {
        self.seen.clear();
        self.journal.clear();
    }

    /// Starts an attempt of this thread that may be undone
    /// ([`HtmlIds::end_attempt`]): a render that can stop half way and run
    /// again elsewhere. Returns its mark.
    pub fn begin_attempt(&mut self) -> usize {
        *self
            .attempts
            .entry(std::thread::current().id())
            .or_insert(0) += 1;
        self.journal.len()
    }

    /// Ends the attempt of this thread that `begin_attempt()` returned
    /// `mark` for; `undo` forgets the IDs that this thread used since (each
    /// use counts one less, as if it had not happened).
    pub fn end_attempt(&mut self, mark: usize, undo: bool) {
        let thread = std::thread::current().id();
        if undo && mark < self.journal.len() {
            let mut kept = Vec::with_capacity(self.journal.len());
            for (i, (t, id)) in std::mem::take(&mut self.journal).into_iter().enumerate() {
                if i < mark || t != thread {
                    kept.push((t, id));
                    continue;
                }
                if let Some(n) = self.seen.get_mut(&id) {
                    *n = n.saturating_sub(1);
                    if *n == 0 {
                        self.seen.remove(&id);
                    }
                }
            }
            self.journal = kept;
        }
        let done = match self.attempts.get_mut(&thread) {
            Some(n) => {
                *n = n.saturating_sub(1);
                *n == 0
            }
            None => false,
        };
        if done {
            self.attempts.remove(&thread);
            self.journal.retain(|(t, _)| *t != thread);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_undone_attempt_forgets_its_ids() {
        let mut ids = HtmlIds::new();
        assert_eq!(ids.get_unique_id("a"), "a");
        let outer = ids.begin_attempt();
        assert_eq!(ids.get_unique_id("a"), "a--2");
        let inner = ids.begin_attempt();
        assert_eq!(ids.get_unique_id("b"), "b");
        assert_eq!(ids.get_unique_id("a"), "a--3");
        ids.end_attempt(inner, true);
        assert_eq!(ids.get_unique_id("b"), "b");
        ids.end_attempt(outer, true);
        assert_eq!(ids.get_unique_id("a"), "a--2");
        assert_eq!(ids.get_unique_id("b"), "b");
        let kept = ids.begin_attempt();
        assert_eq!(ids.get_unique_id("c"), "c");
        ids.end_attempt(kept, false);
        assert_eq!(ids.get_unique_id("c"), "c--2");
        assert!(ids.journal.is_empty());
        // Another thread's IDs stay when this thread's attempt is undone.
        let mark = ids.begin_attempt();
        assert_eq!(ids.get_unique_id("d"), "d");
        let mut shared = std::mem::take(&mut ids);
        shared = std::thread::spawn(move || {
            let m = shared.begin_attempt();
            assert_eq!(shared.get_unique_id("d"), "d--2");
            shared.end_attempt(m, false);
            shared
        })
        .join()
        .unwrap();
        ids = shared;
        ids.end_attempt(mark, true);
        assert_eq!(ids.get_unique_id("d"), "d--2");
        assert!(ids.journal.is_empty() && ids.attempts.is_empty());
    }

    #[test]
    fn decode_entities_examples() {
        assert_eq!(
            decode_entities("&lt;b&gt; &amp;amp; &#39; &apos;"),
            "<b> &amp; ' &apos;"
        );
        assert_eq!(decode_entities("&#0; &#xD800; &#x41;"), "&#0; &#xD800; A");
    }

    #[test]
    fn unique_ids_count() {
        let mut ids = HtmlIds::new();
        assert_eq!(ids.get_unique_id("a b"), "a-b");
        assert_eq!(ids.get_unique_id("a b"), "a-b--2");
        ids.reset_seen_ids();
        assert_eq!(ids.get_unique_id("a b"), "a-b");
    }
}
