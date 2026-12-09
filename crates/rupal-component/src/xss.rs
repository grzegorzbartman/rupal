//! Port of `Drupal\Component\Utility\Xss`: the kses-based HTML filter.
//!
//! PHP runs the PCRE patterns of `Xss.php` in byte mode (no `/u`). Rupal uses
//! `regex::bytes` with Unicode off, so `\s` is `[\t\n\x0B\f\r ]` as in PCRE2.
//! Two places where PCRE matching differs from the `regex` crate are ported
//! by hand: the lookahead of the outer tag pattern and the empty-match retry
//! of `preg_replace()` in the attribute garbage removal (see
//! [`skip_garbage`]).

use std::sync::LazyLock;

use regex::bytes::{Captures, Regex};

use crate::url_helper::{self, AllowedProtocols};

/// `Xss::$htmlTags`: the default tags of [`filter`].
pub const HTML_TAGS: &[&str] = &[
    "a",
    "em",
    "strong",
    "cite",
    "blockquote",
    "code",
    "ul",
    "ol",
    "li",
    "dl",
    "dt",
    "dd",
];

/// `Xss::$adminTags`: the tags of [`filter_admin`].
pub const ADMIN_TAGS: &[&str] = &[
    "a",
    "abbr",
    "acronym",
    "address",
    "article",
    "aside",
    "b",
    "bdi",
    "bdo",
    "big",
    "blockquote",
    "br",
    "caption",
    "cite",
    "code",
    "col",
    "colgroup",
    "command",
    "dd",
    "del",
    "details",
    "dfn",
    "div",
    "dl",
    "dt",
    "em",
    "figcaption",
    "figure",
    "footer",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "header",
    "hgroup",
    "hr",
    "i",
    "img",
    "ins",
    "kbd",
    "li",
    "mark",
    "menu",
    "meter",
    "nav",
    "ol",
    "output",
    "p",
    "pre",
    "progress",
    "q",
    "rp",
    "rt",
    "ruby",
    "s",
    "samp",
    "section",
    "small",
    "span",
    "strong",
    "sub",
    "summary",
    "sup",
    "table",
    "tbody",
    "td",
    "tfoot",
    "th",
    "thead",
    "time",
    "tr",
    "tt",
    "u",
    "ul",
    "var",
    "wbr",
];

fn re(pattern: &str) -> Option<Regex> {
    Regex::new(pattern).ok()
}

static NETSCAPE_ENTITY: LazyLock<Option<Regex>> =
    LazyLock::new(|| re(r"(?-u)&\s*\{[^}]*(?:\}\s*;?|\z)"));
static DECIMAL_ENTITY: LazyLock<Option<Regex>> = LazyLock::new(|| re(r"(?-u)&amp;#([0-9]+;)"));
static HEX_ENTITY: LazyLock<Option<Regex>> =
    LazyLock::new(|| re(r"(?-u)&amp;#[Xx]0*((?:[0-9A-Fa-f]{2})+;)"));
static NAMED_ENTITY: LazyLock<Option<Regex>> =
    LazyLock::new(|| re(r"(?-u)&amp;([A-Za-z][A-Za-z0-9]*;)"));
static SPLIT: LazyLock<Option<Regex>> =
    LazyLock::new(|| re(r"(?-u)^<\s*(/\s*)?([a-zA-Z0-9\-]+)\s*([^>]*)>?|(<!--.*?-->)\z"));
static XHTML_SLASH: LazyLock<Option<Regex>> = LazyLock::new(|| re(r"(?-u)(\s?)/\s*\z"));
static ATTR_NAME: LazyLock<Option<Regex>> = LazyLock::new(|| re(r"(?-u)^[-a-zA-Z][-a-zA-Z0-9]*"));
static ATTR_EQUALS: LazyLock<Option<Regex>> = LazyLock::new(|| re(r"(?-u)^\s*=\s*"));
static ATTR_SPACE: LazyLock<Option<Regex>> = LazyLock::new(|| re(r"(?-u)^\s+"));
static VALUE_DOUBLE: LazyLock<Option<Regex>> = LazyLock::new(|| re(r#"(?-u)^"([^"]*)"(?:\s+|\z)"#));
static VALUE_SINGLE: LazyLock<Option<Regex>> = LazyLock::new(|| re(r"(?-u)^'([^']*)'(?:\s+|\z)"));
static VALUE_BARE: LazyLock<Option<Regex>> = LazyLock::new(|| re(r#"(?-u)^([^\s"']+)(?:\s+|\z)"#));

/// `preg_replace($pattern, $replacement, $subject)` with `$1` references.
fn replace_all(pattern: &LazyLock<Option<Regex>>, subject: &[u8], replacement: &[u8]) -> Vec<u8> {
    match pattern.as_ref() {
        Some(re) => re.replace_all(subject, replacement).into_owned(),
        None => subject.to_vec(),
    }
}

fn captures<'a>(pattern: &LazyLock<Option<Regex>>, subject: &'a [u8]) -> Option<Captures<'a>> {
    pattern.as_ref()?.captures(subject)
}

fn is_space(b: u8) -> bool {
    matches!(b, b' ' | b'\t' | b'\n' | 0x0B | 0x0C | b'\r')
}

/// `Xss::filter()` with the default tags ([`HTML_TAGS`]) or `allowed_tags`.
///
/// `protocols` is the `UrlHelper::setAllowedProtocols()` state of PHP: Drupal
/// sets it from `system.filter:protocols` at boot.
pub fn filter(string: &str, allowed_tags: Option<&[&str]>, protocols: &AllowedProtocols) -> String {
    filter_bytes(string.as_bytes(), allowed_tags, protocols)
}

/// `Xss::filterAdmin()`: [`filter`] with [`ADMIN_TAGS`].
pub fn filter_admin(string: &str, protocols: &AllowedProtocols) -> String {
    filter(string, Some(ADMIN_TAGS), protocols)
}

/// `Xss::filter()` for a PHP byte string: returns `""` for invalid UTF-8.
pub fn filter_bytes(
    string: &[u8],
    allowed_tags: Option<&[&str]>,
    protocols: &AllowedProtocols,
) -> String {
    filter_mode(string, allowed_tags.unwrap_or(HTML_TAGS), false, protocols)
}

/// `Xss::filter($string, $removed_tags)` of a subclass whose
/// `needsRemoval()` is negated (`EditorXssFilter\Standard`): every tag is
/// kept except `removed_tags`.
pub fn filter_removing(
    string: &str,
    removed_tags: &[&str],
    protocols: &AllowedProtocols,
) -> String {
    filter_mode(string.as_bytes(), removed_tags, true, protocols)
}

fn filter_mode(string: &[u8], tags: &[&str], deny: bool, protocols: &AllowedProtocols) -> String {
    if std::str::from_utf8(string).is_err() {
        return String::new();
    }
    // Remove NULL characters (ignored by some browsers).
    let s: Vec<u8> = string.iter().copied().filter(|b| *b != 0).collect();
    // Remove Netscape 4 JS entities.
    let s = replace_all(&NETSCAPE_ENTITY, &s, b"");
    // Defuse all HTML entities, then restore well-formed ones.
    let mut defused = Vec::with_capacity(s.len());
    for &b in &s {
        if b == b'&' {
            defused.extend_from_slice(b"&amp;");
        } else {
            defused.push(b);
        }
    }
    let s = replace_all(&DECIMAL_ENTITY, &defused, b"&#$1");
    let s = replace_all(&HEX_ENTITY, &s, b"&#x$1");
    let s = replace_all(&NAMED_ENTITY, &s, b"&$1");

    let mut out = Vec::with_capacity(s.len());
    let mut copied = 0;
    let mut i = 0;
    while i < s.len() {
        let Some(len) = tag_match_len(&s, i) else {
            i += 1;
            continue;
        };
        out.extend_from_slice(&s[copied..i]);
        out.extend_from_slice(&split(&s[i..i + len], tags, deny, protocols));
        i += len;
        copied = i;
    }
    out.extend_from_slice(&s[copied..]);
    match String::from_utf8(out) {
        Ok(text) => text,
        Err(e) => String::from_utf8_lossy(e.as_bytes()).into_owned(),
    }
}

/// The length of the match of the outer `Xss::filter()` pattern at `i`:
/// a lone `<`, a comment, `<` up to `>` or the end, or a lone `>`.
fn tag_match_len(s: &[u8], i: usize) -> Option<usize> {
    match s[i] {
        b'>' => Some(1),
        b'<' => {
            // `<(?=[^a-zA-Z!/])`
            if let Some(&next) = s.get(i + 1)
                && !(next.is_ascii_alphabetic() || next == b'!' || next == b'/')
            {
                return Some(1);
            }
            // `<!--.*?-->` (`.` does not match "\n").
            if s[i..].starts_with(b"<!--") {
                let body = &s[i + 4..];
                let end = body.windows(3).position(|w| w == b"-->");
                if let Some(end) = end
                    && !body[..end].contains(&b'\n')
                {
                    return Some(4 + end + 3);
                }
            }
            // `<[^>]*(>|$)`
            Some(match s[i..].iter().position(|b| *b == b'>') {
                Some(gt) => gt + 1,
                None => s.len() - i,
            })
        }
        _ => None,
    }
}

/// `Xss::split()`: one tag, comment, `<` or `>`.
fn split(string: &[u8], tags: &[&str], deny: bool, protocols: &AllowedProtocols) -> Vec<u8> {
    if string.first() != Some(&b'<') {
        return b"&gt;".to_vec();
    }
    if string.len() == 1 {
        return b"&lt;".to_vec();
    }
    let Some(m) = captures(&SPLIT, string) else {
        // Seriously malformed.
        return Vec::new();
    };
    let group = |n: usize| m.get(n).map_or(&b""[..], |g| g.as_bytes());
    let comment = group(4);
    let elem: &[u8] = if comment.is_empty() { group(2) } else { b"!--" };
    // Xss::needsRemoval(): not in the allowed list (lowercase compare);
    // negated in deny mode.
    let lower = elem.to_ascii_lowercase();
    if tags.iter().any(|t| t.as_bytes() == lower.as_slice()) == deny {
        return Vec::new();
    }
    if !comment.is_empty() {
        return comment.to_vec();
    }
    // `trim($matches[1])` is not empty for a closing tag.
    let slash = group(1);
    if slash
        .iter()
        .any(|b| !matches!(*b, b' ' | b'\t' | b'\n' | b'\r' | 0 | 0x0B))
    {
        let mut out = b"</".to_vec();
        out.extend_from_slice(elem);
        out.push(b'>');
        return out;
    }
    // Is there a closing XHTML slash at the end of the attributes?
    let attributes = group(3);
    let has_slash = XHTML_SLASH
        .as_ref()
        .is_some_and(|re| re.is_match(attributes));
    let attributes = replace_all(&XHTML_SLASH, attributes, b"$1");
    let attr2: Vec<u8> = attributes_list(&attributes, protocols)
        .join(&b' ')
        .into_iter()
        .filter(|b| *b != b'<' && *b != b'>')
        .collect();
    let mut out = b"<".to_vec();
    out.extend_from_slice(elem);
    if !attr2.is_empty() {
        out.push(b' ');
        out.extend_from_slice(&attr2);
    }
    if has_slash {
        out.extend_from_slice(b" /");
    }
    out.push(b'>');
    out
}

fn filter_value(
    value: &[u8],
    skip_protocol_filtering: bool,
    protocols: &AllowedProtocols,
) -> Vec<u8> {
    if skip_protocol_filtering {
        return value.to_vec();
    }
    let text = String::from_utf8_lossy(value);
    url_helper::filter_bad_protocol(&text, protocols).into_bytes()
}

/// Attribute parser state of `Xss::attributes()`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mode {
    /// Looking for an attribute name.
    Name,
    /// After a name: `=` or a valueless attribute.
    Equals,
    /// After `=`: the value.
    Value,
}

/// `Xss::attributes()`: the cleaned attributes of one tag.
fn attributes_list(attributes: &[u8], protocols: &AllowedProtocols) -> Vec<Vec<u8>> {
    let mut out: Vec<Vec<u8>> = Vec::new();
    let mut rest: &[u8] = attributes;
    let mut mode = Mode::Name;
    let mut name: Vec<u8> = Vec::new();
    let mut skip = false;
    let mut skip_protocol_filtering = false;

    while !rest.is_empty() {
        let mut working = false;
        match mode {
            Mode::Name => {
                if let Some(m) = ATTR_NAME.as_ref().and_then(|re| re.find(rest)) {
                    name = m.as_bytes().to_ascii_lowercase();
                    skip = name == b"style"
                        || name == b"srcdoc"
                        || name.starts_with(b"on")
                        || name.starts_with(b"data-hx")
                        || name.starts_with(b"hx")
                        || name.starts_with(b"-")
                        // Ignore long attributes to avoid processing overhead.
                        || name.len() > 96;
                    skip_protocol_filtering = name.starts_with(b"data-")
                        || [
                            &b"title"[..],
                            b"alt",
                            b"rel",
                            b"property",
                            b"class",
                            b"datetime",
                        ]
                        .contains(&name.as_slice());
                    working = true;
                    mode = Mode::Equals;
                    rest = &rest[m.end()..];
                }
            }
            Mode::Equals => {
                if let Some(m) = ATTR_EQUALS.as_ref().and_then(|re| re.find(rest)) {
                    working = true;
                    mode = Mode::Value;
                    rest = &rest[m.end()..];
                } else if let Some(m) = ATTR_SPACE.as_ref().and_then(|re| re.find(rest)) {
                    working = true;
                    mode = Mode::Name;
                    if !skip {
                        out.push(name.clone());
                    }
                    rest = &rest[m.end()..];
                }
            }
            Mode::Value => {
                mode = Mode::Name;
                working = true;
                let quoted = [
                    (&VALUE_DOUBLE, b'"'),
                    (&VALUE_SINGLE, b'\''),
                    (&VALUE_BARE, b'"'),
                ];
                for (pattern, quote) in quoted {
                    if let Some(c) = captures(pattern, rest) {
                        let raw = c.get(1).map_or(&b""[..], |g| g.as_bytes());
                        let value = filter_value(raw, skip_protocol_filtering, protocols);
                        if !skip {
                            let mut attr = name.clone();
                            attr.push(b'=');
                            attr.push(quote);
                            attr.extend_from_slice(&value);
                            attr.push(quote);
                            out.push(attr);
                        }
                        let end = c.get(0).map_or(0, |g| g.end());
                        rest = &rest[end..];
                        break;
                    }
                }
            }
        }
        if !working {
            // Not well-formed; remove and try again.
            rest = skip_garbage(rest);
            mode = Mode::Name;
        }
    }
    // The attribute list ends with a valueless attribute like "selected".
    if mode == Mode::Equals && !skip {
        out.push(name);
    }
    out
}

/// Quoted strings (`"..."` or `'...'`, the closing quote optional at the end)
/// from `pos`.
fn skip_quoted_run(s: &[u8], mut pos: usize) -> usize {
    while let Some(&q) = s.get(pos) {
        if q != b'"' && q != b'\'' {
            break;
        }
        pos = match s[pos + 1..].iter().position(|b| *b == q) {
            Some(close) => pos + 1 + close + 1,
            None => s.len(),
        };
    }
    pos
}

fn skip_space(s: &[u8], mut pos: usize) -> usize {
    while s.get(pos).is_some_and(|b| is_space(*b)) {
        pos += 1;
    }
    pos
}

/// The garbage removal of `Xss::attributes()`:
/// `preg_replace('/^("[^"]*("|$)|\'[^\']*(\'|$)||\S)*\s*/x', '', $s)`.
///
/// The empty alternative before `\S` ends the PCRE loop at the first
/// character that is not a quote, so the first match is only the leading
/// quoted strings and spaces. When that match is empty, `preg_replace()`
/// retries at the same offset and requires a non-empty match: then `\S`
/// takes one byte, followed by quoted strings and spaces. Verified in PHP 8.5
/// (`<a =x>` gives `<a x>`).
fn skip_garbage(s: &[u8]) -> &[u8] {
    let first = skip_space(s, skip_quoted_run(s, 0));
    if first > 0 {
        return &s[first..];
    }
    // Retry with a non-empty match: the first byte is not a space or quote.
    let pos = skip_space(s, skip_quoted_run(s, 1));
    s.get(pos..).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn patterns_compile() {
        for p in [
            &NETSCAPE_ENTITY,
            &DECIMAL_ENTITY,
            &HEX_ENTITY,
            &NAMED_ENTITY,
            &SPLIT,
            &XHTML_SLASH,
            &ATTR_NAME,
            &ATTR_EQUALS,
            &ATTR_SPACE,
            &VALUE_DOUBLE,
            &VALUE_SINGLE,
            &VALUE_BARE,
        ] {
            assert!(p.is_some());
        }
    }

    #[test]
    fn garbage() {
        assert_eq!(skip_garbage(b"=x"), b"x");
        assert_eq!(skip_garbage(b"\"a\"b c"), b"b c");
        assert_eq!(skip_garbage(b"'a' b"), b"b");
        assert_eq!(skip_garbage(b"\"unterminated x"), b"");
    }
}
