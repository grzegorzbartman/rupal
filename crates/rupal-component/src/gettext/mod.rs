//! Port of `Drupal\Component\Gettext`: `PoHeader` (with the plural formula
//! parser), `PoItem`, `PoStreamReader`, `PoStreamWriter`, `PoMemoryWriter`.
//!
//! Strings are UTF-8 (`String`). PHP works on bytes; escapes like `\xff` in a
//! `.po` file give bytes that are not UTF-8, which are replaced with U+FFFD
//! here (Drupal stores translations in a UTF-8 database).

mod plural;
mod reader;

pub use plural::{PluralForms, PluralFormulaError, parse_plural_forms};
pub use reader::{PoReadError, PoReadErrorKind, PoStreamReader};

use indexmap::IndexMap;
use rupal_php_compat::ArrayKey;

/// `PoItem::DELIMITER`: separates plural variants in a joined string.
pub const DELIMITER: char = '\u{3}';

/// A source or translation of a [`PoItem`]: one string, or the plural
/// variants keyed like PHP (`msgstr[0]`, `msgstr[1]`, ...).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PoValue {
    Text(String),
    List(Vec<(ArrayKey, String)>),
}

impl PoValue {
    /// A list keyed 0, 1, 2, ...
    pub fn list<I: IntoIterator<Item = String>>(items: I) -> Self {
        PoValue::List((0..).map(ArrayKey::Int).zip(items).collect())
    }

    /// `implode(PoItem::DELIMITER, ...)` for a list, the text otherwise.
    pub fn joined(&self) -> String {
        match self {
            PoValue::Text(s) => s.clone(),
            PoValue::List(l) => {
                let parts: Vec<&str> = l.iter().map(|(_, s)| s.as_str()).collect();
                parts.join(&DELIMITER.to_string())
            }
        }
    }
}

/// `PoItem`: one translation item.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PoItem {
    pub langcode: Option<String>,
    pub context: String,
    pub source: Option<PoValue>,
    pub translation: Option<PoValue>,
    pub plural: bool,
    pub comment: Option<String>,
}

/// The values of `PoItem::setFromArray()`.
#[derive(Debug, Clone, Default)]
pub struct PoItemValues {
    pub context: Option<String>,
    pub source: Option<String>,
    pub translation: Option<String>,
    pub comment: Option<String>,
}

/// `PoItem::__toString()` failed: PHP throws a `TypeError` (a list where a
/// string is needed).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PoFormatError;

impl std::fmt::Display for PoFormatError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("a plural list cannot be formatted as a singular string")
    }
}

impl std::error::Error for PoFormatError {}

/// PHP `empty($s)` for a string.
fn php_empty(s: &str) -> bool {
    s.is_empty() || s == "0"
}

impl PoItem {
    /// `PoItem::setFromArray()`: a joined source (`"a\x03b"`) makes a plural
    /// item; the translation is split the same way.
    pub fn set_from_array(&mut self, values: PoItemValues) {
        if let Some(c) = values.context {
            self.context = c;
        }
        if let Some(s) = values.source {
            self.source = Some(PoValue::Text(s));
        }
        if let Some(t) = values.translation {
            self.translation = Some(PoValue::Text(t));
        }
        if let Some(c) = values.comment {
            self.comment = Some(c);
        }
        if let Some(PoValue::Text(source)) = &self.source
            && source.contains(DELIMITER)
        {
            let parts: Vec<String> = source.split(DELIMITER).map(str::to_owned).collect();
            let plural = parts.len() > 1;
            let translation = match &self.translation {
                Some(PoValue::Text(t)) => t.clone(),
                _ => String::new(),
            };
            self.source = Some(PoValue::list(parts));
            self.translation = Some(PoValue::list(
                translation.split(DELIMITER).map(str::to_owned),
            ));
            self.plural = plural;
        }
    }

    /// `PoItem::__toString()`: the item in `.po` format, ending with an
    /// empty line.
    pub fn format(&self) -> Result<String, PoFormatError> {
        let mut out = String::new();
        if !php_empty(&self.context) {
            out.push_str("msgctxt ");
            out.push_str(&format_string(&self.context));
        }
        if self.plural {
            // `$this->source[0]`: a list element, or a byte of a string.
            let part = |k: i64| -> String {
                match &self.source {
                    Some(PoValue::List(l)) => l
                        .iter()
                        .find(|(key, _)| *key == ArrayKey::Int(k))
                        .map(|(_, s)| s.clone())
                        .unwrap_or_default(),
                    Some(PoValue::Text(s)) => usize::try_from(k)
                        .ok()
                        .and_then(|i| s.as_bytes().get(i))
                        .map(|b| String::from_utf8_lossy(&[*b]).into_owned())
                        .unwrap_or_default(),
                    None => String::new(),
                }
            };
            out.push_str("msgid ");
            out.push_str(&format_string(&part(0)));
            out.push_str("msgid_plural ");
            out.push_str(&format_string(&part(1)));
            if let Some(PoValue::List(l)) = &self.translation {
                for (key, trans) in l {
                    out.push_str("msgstr[");
                    out.push_str(&String::from_utf8_lossy(&key.to_php_string()));
                    out.push_str("] ");
                    out.push_str(&format_string(trans));
                }
            }
        } else {
            let source = match &self.source {
                Some(PoValue::Text(s)) => s.as_str(),
                None => "",
                Some(PoValue::List(_)) => return Err(PoFormatError),
            };
            out.push_str("msgid ");
            out.push_str(&format_string(source));
            out.push_str("msgstr ");
            match &self.translation {
                Some(PoValue::Text(t)) => out.push_str(&format_string(t)),
                None => out.push_str("\"\"\n"),
                Some(PoValue::List(_)) => return Err(PoFormatError),
            }
        }
        out.push('\n');
        Ok(out)
    }
}

/// `PoItem::formatString()`: escapes, then wraps at 70 bytes; multi-line
/// strings start with `""`.
fn format_string(s: &str) -> String {
    let escaped = addcslashes_po(s.as_bytes());
    let replaced = replace_bytes(&escaped, b"\\n", b"\\n\n");
    let wrapped = wordwrap(&replaced, 70, b" \n");
    let parts: Vec<&[u8]> = wrapped.split(|b| *b == b'\n').collect();
    let mut out = Vec::new();
    if parts.len() > 1 {
        out.extend_from_slice(b"\"\"\n\"");
        out.extend_from_slice(&parts.join(&b"\"\n\""[..]));
        out.extend_from_slice(b"\"\n");
    } else {
        out.push(b'"');
        out.extend_from_slice(parts.first().copied().unwrap_or_default());
        out.extend_from_slice(b"\"\n");
    }
    // Only ASCII is inserted at ASCII positions: still UTF-8.
    String::from_utf8_lossy(&out).into_owned()
}

/// `addcslashes($s, "\0..\37\\\"")`.
fn addcslashes_po(s: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(s.len());
    for &c in s {
        if c < 32 {
            out.push(b'\\');
            match c {
                b'\n' => out.push(b'n'),
                b'\t' => out.push(b't'),
                b'\r' => out.push(b'r'),
                0x07 => out.push(b'a'),
                0x0b => out.push(b'v'),
                0x08 => out.push(b'b'),
                0x0c => out.push(b'f'),
                _ => out.extend_from_slice(format!("{c:03o}").as_bytes()),
            }
        } else if c == b'\\' || c == b'"' {
            out.push(b'\\');
            out.push(c);
        } else {
            out.push(c);
        }
    }
    out
}

/// `str_replace($from, $to, $s)`, left to right, no overlaps.
fn replace_bytes(s: &[u8], from: &[u8], to: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(s.len());
    let mut i = 0;
    while i < s.len() {
        if s[i..].starts_with(from) {
            out.extend_from_slice(to);
            i += from.len();
        } else {
            out.push(s[i]);
            i += 1;
        }
    }
    out
}

/// PHP `wordwrap($text, $width, $break, false)` for a break longer than one
/// byte (the general branch of `php_wordwrap`).
fn wordwrap(text: &[u8], width: usize, brk: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(text.len() + text.len() / width.max(1) * brk.len());
    let (mut laststart, mut lastspace) = (0usize, 0usize);
    let mut current = 0usize;
    while current < text.len() {
        if text[current] == brk[0]
            && current + brk.len() < text.len()
            && text[current..].starts_with(brk)
        {
            out.extend_from_slice(&text[laststart..current + brk.len()]);
            current += brk.len() - 1;
            laststart = current + 1;
            lastspace = current + 1;
        } else if text[current] == b' ' {
            if current - laststart >= width {
                out.extend_from_slice(&text[laststart..current]);
                out.extend_from_slice(brk);
                laststart = current + 1;
            }
            lastspace = current;
        } else if current - laststart >= width && laststart < lastspace {
            out.extend_from_slice(&text[laststart..lastspace]);
            out.extend_from_slice(brk);
            lastspace += 1;
            laststart = lastspace;
        }
        current += 1;
    }
    if laststart != current {
        out.extend_from_slice(&text[laststart..current]);
    }
    out
}

/// `PoHeader`: the header item of a `.po` file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PoHeader {
    pub langcode: Option<String>,
    /// The `Plural-Forms` value (default `nplurals=2; plural=(n > 1);`).
    pub plural_forms: String,
    pub authors: Vec<String>,
    /// `date("Y-m-d H:iO")` when the header was made.
    pub po_date: String,
    pub language_name: Option<String>,
    pub project_name: Option<String>,
}

impl PoHeader {
    /// `new PoHeader($langcode)` with the creation date `po_date`
    /// (PHP: `date("Y-m-d H:iO")`, for example `2026-12-02 04:00+0000`).
    pub fn new(langcode: Option<String>, po_date: impl Into<String>) -> Self {
        PoHeader {
            langcode,
            plural_forms: "nplurals=2; plural=(n > 1);".to_owned(),
            authors: Vec::new(),
            po_date: po_date.into(),
            language_name: None,
            project_name: None,
        }
    }

    /// `PoHeader::setFromString()`: only `Plural-Forms` is read.
    pub fn set_from_string(&mut self, header: &str) {
        let mut plural_forms = None;
        for line in header.split('\n').map(php_trim) {
            if php_empty(line) {
                continue;
            }
            let (tag, contents) = line.split_once(':').unwrap_or((line, ""));
            if php_trim(tag) == "Plural-Forms" {
                plural_forms = Some(php_trim(contents).to_owned());
            }
        }
        if let Some(p) = plural_forms.filter(|p| !php_empty(p)) {
            self.plural_forms = p;
        }
    }

    /// `PoHeader::parsePluralForms()` of this header's `Plural-Forms`.
    pub fn parse_plural_forms(&self) -> Result<Option<PluralForms>, PluralFormulaError> {
        parse_plural_forms(&self.plural_forms)
    }
}

impl std::fmt::Display for PoHeader {
    /// `PoHeader::__toString()`.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let language = self.language_name.as_deref().filter(|l| !php_empty(l));
        let (lang, project) = match language {
            Some(l) => (l, self.project_name.as_deref().unwrap_or("")),
            None => ("LANGUAGE", "PROJECT"),
        };
        writeln!(f, "# {lang} translation of {project}")?;
        if !self.authors.is_empty() {
            writeln!(f, "# Generated by {}", self.authors.join("\n# "))?;
        }
        f.write_str("#\nmsgid \"\"\nmsgstr \"\"\n\"Project-Id-Version: PROJECT VERSION\\n\"\n")?;
        writeln!(f, "\"POT-Creation-Date: {}\\n\"", self.po_date)?;
        writeln!(f, "\"PO-Revision-Date: {}\\n\"", self.po_date)?;
        f.write_str(
            "\"Last-Translator: NAME <EMAIL@ADDRESS>\\n\"\n\"Language-Team: LANGUAGE <EMAIL@ADDRESS>\\n\"\n\"MIME-Version: 1.0\\n\"\n\"Content-Type: text/plain; charset=utf-8\\n\"\n\"Content-Transfer-Encoding: 8bit\\n\"\n",
        )?;
        writeln!(f, "\"Plural-Forms: {}\\n\"", self.plural_forms)?;
        f.write_str("\n")
    }
}

/// PHP `trim()` (" \t\n\r\0\x0B").
pub(crate) fn php_trim(s: &str) -> &str {
    s.trim_matches(|c| matches!(c, ' ' | '\t' | '\n' | '\r' | '\0' | '\x0b'))
}

/// `PoStreamWriter`: the header, then each item, as one `.po` text.
///
/// PHP writes to a stream; this returns the bytes to write.
pub fn write_po<'a>(
    header: &PoHeader,
    items: impl IntoIterator<Item = &'a PoItem>,
) -> Result<String, PoFormatError> {
    let mut out = header.to_string();
    for item in items {
        out.push_str(&item.format()?);
    }
    Ok(out)
}

/// `PoMemoryWriter::getData()`: context → source → translation, plural
/// variants joined with [`DELIMITER`]. A later item with the same context
/// and source replaces the translation in place.
pub fn memory_data<'a>(
    items: impl IntoIterator<Item = &'a PoItem>,
) -> IndexMap<String, IndexMap<String, PoValue>> {
    let mut data: IndexMap<String, IndexMap<String, PoValue>> = IndexMap::new();
    for item in items {
        let (source, translation) = match &item.source {
            Some(PoValue::List(_)) => (
                item.source
                    .as_ref()
                    .map(PoValue::joined)
                    .unwrap_or_default(),
                PoValue::Text(
                    item.translation
                        .as_ref()
                        .map(PoValue::joined)
                        .unwrap_or_default(),
                ),
            ),
            other => (
                match other {
                    Some(PoValue::Text(s)) => s.clone(),
                    _ => String::new(),
                },
                item.translation
                    .clone()
                    .unwrap_or(PoValue::Text(String::new())),
            ),
        };
        data.entry(item.context.clone())
            .or_default()
            .insert(source, translation);
    }
    data
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn format_singular_and_plural() {
        let mut item = PoItem::default();
        item.set_from_array(PoItemValues {
            source: Some("Installed theme\u{3}Installed themes".into()),
            translation: Some("Thème installé\u{3}Thèmes installés".into()),
            ..Default::default()
        });
        assert_eq!(
            item.format().unwrap(),
            "msgid \"Installed theme\"\nmsgid_plural \"Installed themes\"\nmsgstr[0] \"Thème installé\"\nmsgstr[1] \"Thèmes installés\"\n\n"
        );
    }

    #[test]
    fn wordwrap_like_php() {
        assert_eq!(wordwrap(b"aaa bbb ccc", 3, b" \n"), b"aaa \nbbb \nccc");
    }
}
