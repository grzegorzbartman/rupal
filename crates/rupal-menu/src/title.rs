//! Titles and descriptions of menu links, local tasks and actions: a
//! `TranslatableMarkup` from YAML discovery (`title`, `title_context`) or a
//! plain string (alters, `menu_link_content`).

use rupal_php_compat::{ArrayKey, ClassName, PhpArray, PhpObject, Value};

/// `Drupal\Core\StringTranslation\TranslatableMarkup`.
pub const TRANSLATABLE_MARKUP: &str = "Drupal\\Core\\StringTranslation\\TranslatableMarkup";

/// A title or description.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Title {
    /// `new TranslatableMarkup($string, [], $options)` (Rupal has no
    /// translations: the text is the source string).
    Translatable {
        /// The source string.
        string: String,
        /// `$options['context']`, when the definition has a `*_context` key.
        context: Option<String>,
    },
    /// A plain string (`''` by default).
    Plain(String),
}

impl Default for Title {
    fn default() -> Self {
        Self::Plain(String::new())
    }
}

impl Title {
    /// A translatable title without context.
    pub fn t(s: &str) -> Self {
        Self::Translatable {
            string: s.to_owned(),
            context: None,
        }
    }

    /// `(string) $title`.
    pub fn text(&self) -> &str {
        match self {
            Self::Translatable { string, .. } | Self::Plain(string) => string,
        }
    }

    /// `(string) $title` in the request's interface language: a
    /// translatable title is translated.
    pub fn translated(&self) -> String {
        match self {
            Self::Translatable { string, context } => {
                rupal_string_translation::translate(string, context.as_deref().unwrap_or(""))
                    .into_owned()
            }
            Self::Plain(s) => s.clone(),
        }
    }

    /// PHP `empty()` of the title.
    pub fn is_empty(&self) -> bool {
        match self {
            Self::Translatable { .. } => false,
            Self::Plain(s) => s.is_empty() || s == "0",
        }
    }

    /// The PHP value (a `TranslatableMarkup` object, as `serialize()`
    /// writes it, or a string).
    pub fn to_php(&self) -> Value {
        match self {
            Self::Plain(s) => Value::str(s),
            Self::Translatable { string, context } => {
                let mut props = PhpArray::new();
                props.insert(ArrayKey::php(b"\0*\0string"), Value::str(string));
                props.insert(
                    ArrayKey::php(b"\0*\0arguments"),
                    Value::Array(PhpArray::new()),
                );
                let mut options = PhpArray::new();
                if let Some(c) = context {
                    options.insert("context", Value::str(c));
                }
                props.insert(ArrayKey::php(b"\0*\0options"), Value::Array(options));
                Value::Object(PhpObject {
                    class: ClassName::new(TRANSLATABLE_MARKUP),
                    props,
                })
            }
        }
    }

    /// From a PHP value (unserialized `menu_tree` column).
    pub fn from_php(v: &Value) -> Self {
        match v {
            Value::Object(o) if o.class.as_str() == TRANSLATABLE_MARKUP => Self::Translatable {
                string: o
                    .prop("string")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_owned(),
                context: o
                    .prop("options")
                    .and_then(Value::as_array)
                    .and_then(|a| a.get("context"))
                    .and_then(Value::as_str)
                    .map(str::to_owned),
            },
            other => Self::Plain(php_string(other)),
        }
    }

    /// The title as a template value: translatable markup is safe markup
    /// (`MarkupInterface`), a plain string is escaped.
    pub fn to_markup_value(&self) -> Value {
        match self {
            Self::Translatable { .. } => rupal_render::markup::markup_value(&self.translated()),
            Self::Plain(s) => Value::str(s),
        }
    }
}

/// PHP `(string)` of a scalar.
pub fn php_string(v: &Value) -> String {
    match v {
        Value::String(s) => String::from_utf8_lossy(s).into_owned(),
        Value::Int(i) => i.to_string(),
        Value::Float(f) => rupal_php_compat::format_php_float(*f),
        Value::Bool(true) => "1".to_owned(),
        Value::Object(o) => o.prop("string").map(php_string).unwrap_or_default(),
        _ => String::new(),
    }
}
