//! Drupal-compatible YAML for Rupal.
//!
//! The Rust equivalent of `Drupal\Component\Serialization\Yaml` in Drupal
//! 12.0.0-rc1, which uses Symfony YAML 8.2:
//!
//! - [`encode`]: `(new Dumper(2))->dump($data, PHP_INT_MAX, 0,
//!   DUMP_EXCEPTION_ON_INVALID_TYPE | DUMP_MULTI_LINE_LITERAL_BLOCK)`.
//!   The output is byte-identical to PHP (config export files).
//! - [`decode`]: `(new Parser())->parse($raw, PARSE_EXCEPTION_ON_INVALID_TYPE |
//!   PARSE_CUSTOM_TAGS | PARSE_CONSTANT)`. The value is the same PHP value
//!   (types, key types and key order).
//!
//! The data model is the PHP value model of `rupal-php-compat` ([`Value`],
//! [`PhpArray`]), so YAML config and PHP-serialized config are the same type.
//! A custom tag (`!foo bar`) is a `Symfony\Component\Yaml\Tag\TaggedValue`
//! object (see [`tagged`] and [`as_tagged`]).
//!
//! Not supported: `!php/const` and `!php/enum` (they need PHP code), and
//! `!php/object`. See `docs/guides/yaml.md`.

mod dump;
mod inline;
mod parser;
mod php;
mod tagged;

pub use dump::encode;
pub use rupal_php_compat::{ArrayKey, PhpArray, Value};
pub use tagged::{TAGGED_VALUE_CLASS, as_tagged, tagged};

/// An error from [`decode`] or [`encode`].
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{message}{}", line.map(|l| format!(" at line {l}")).unwrap_or_default())]
pub struct YamlError {
    /// The message (the Symfony message where Rupal has the same check).
    /// The fields are small (`Box<str>`, `u32`): the recursive parser's
    /// frames hold `Result`s of this type (deep nesting must not overflow
    /// the stack, `tests/robustness.rs`).
    pub message: Box<str>,
    /// The line number (1-based), if known.
    pub line: Option<u32>,
    /// The YAML snippet of Symfony's message (`(near "...")`), if any.
    pub snippet: Option<Box<str>>,
    /// The kind of error.
    pub kind: YamlErrorKind,
}

/// The kind of a [`YamlError`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum YamlErrorKind {
    /// Invalid YAML (Symfony `ParseException`).
    Parse,
    /// A value that YAML cannot hold (Symfony `DumpException`).
    Dump,
}

impl YamlError {
    pub(crate) fn parse(message: impl Into<String>) -> Self {
        Self {
            message: message.into().into_boxed_str(),
            line: None,
            snippet: None,
            kind: YamlErrorKind::Parse,
        }
    }

    pub(crate) fn dump(message: impl Into<String>) -> Self {
        Self {
            message: message.into().into_boxed_str(),
            line: None,
            snippet: None,
            kind: YamlErrorKind::Dump,
        }
    }

    pub(crate) fn with_snippet(mut self, snippet: &[u8]) -> Self {
        if self.snippet.is_none() && !snippet.is_empty() {
            self.snippet = Some(String::from_utf8_lossy(snippet).into());
        }
        self
    }

    /// `ParseException::getMessage()` of Symfony (`updateRepr()`): the
    /// message without its final dot, ` at line N`, ` (near "snippet")`,
    /// then the dot again.
    #[must_use]
    pub fn symfony_message(&self) -> String {
        let (base, dot) = match self.message.strip_suffix('.') {
            Some(b) => (b, true),
            None => (&*self.message, false),
        };
        let mut out = base.to_owned();
        if let Some(line) = self.line {
            out.push_str(&format!(" at line {line}"));
        }
        if let Some(s) = &self.snippet {
            out.push_str(&format!(" (near \"{s}\")"));
        }
        if dot {
            out.push('.');
        }
        out
    }

    /// `Parser::parseValue()`'s catch: `setParsedLine()` and
    /// `setSnippet()` replace what the error had.
    pub(crate) fn caught_at(mut self, line: usize, snippet: &[u8]) -> Self {
        self.line = Some(u32::try_from(line).unwrap_or(u32::MAX));
        self.snippet = (!snippet.is_empty()).then(|| String::from_utf8_lossy(snippet).into());
        self
    }

    pub(crate) fn at_line(mut self, line: usize) -> Self {
        if self.line.is_none() {
            self.line = Some(u32::try_from(line).unwrap_or(u32::MAX));
        }
        self
    }
}

/// Decodes YAML as Drupal does (`Drupal\Component\Serialization\Yaml::decode()`).
///
/// An empty document gives [`Value::Null`].
///
/// # Errors
///
/// [`YamlError`] for invalid YAML, input that is not UTF-8, and the PHP-only
/// tags `!php/const`, `!php/enum` and `!php/object`.
pub fn decode(raw: &[u8]) -> Result<Value, YamlError> {
    parser::parse(raw)
}
