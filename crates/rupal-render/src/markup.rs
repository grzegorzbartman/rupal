//! Safe strings (`MarkupInterface`, `Markup::create()`) and PHP value helpers.
//!
//! In a render array, a string is either a plain PHP string (the renderer
//! filters or escapes it) or a `Markup` object (already safe). In the
//! property map, a `Markup` object is a [`Value::Object`] of class
//! [`MARKUP_CLASS`] with the protected property `string`, which is also how
//! PHP `serialize()` writes it.

use rupal_php_compat::{ArrayKey, ClassName, PhpArray, PhpObject, Value, format_php_float};

/// The PHP class of `Markup::create()` objects.
pub const MARKUP_CLASS: &str = "Drupal\\Core\\Render\\Markup";

/// A string of a render array property: safe markup or a plain string.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RenderString {
    /// A `MarkupInterface` object: printed as is.
    Markup(String),
    /// A plain PHP string (or a scalar converted to a string).
    Plain(String),
}

impl RenderString {
    /// `Markup::create($s)`.
    pub fn markup(s: impl Into<String>) -> Self {
        Self::Markup(s.into())
    }

    /// A plain string.
    pub fn plain(s: impl Into<String>) -> Self {
        Self::Plain(s.into())
    }

    /// The text.
    pub fn as_str(&self) -> &str {
        match self {
            Self::Markup(s) | Self::Plain(s) => s,
        }
    }

    /// `true` for a `MarkupInterface` object.
    pub fn is_markup(&self) -> bool {
        matches!(self, Self::Markup(_))
    }

    /// The text.
    pub fn into_string(self) -> String {
        match self {
            Self::Markup(s) | Self::Plain(s) => s,
        }
    }

    /// The PHP value: a `Markup` object or a string.
    pub fn to_value(&self) -> Value {
        match self {
            Self::Markup(s) => markup_value(s),
            Self::Plain(s) => Value::str(s),
        }
    }

    /// Reads a PHP value: a `Markup` object, or a scalar converted to a
    /// string. Returns `None` for arrays, other objects and null.
    pub fn from_value(v: &Value) -> Option<Self> {
        if let Some(s) = value_as_markup(v) {
            return Some(Self::Markup(s.to_owned()));
        }
        scalar_to_string(v).map(Self::Plain)
    }
}

/// A `Markup` object value.
pub fn markup_value(s: &str) -> Value {
    let mut props = PhpArray::new();
    props.insert(ArrayKey::Str(b"\0*\0string".to_vec()), Value::str(s));
    Value::Object(PhpObject {
        class: ClassName::new(MARKUP_CLASS),
        props,
    })
}

/// The string of a `Markup` object value.
pub fn value_as_markup(v: &Value) -> Option<&str> {
    match v {
        Value::Object(o) if o.class.as_str() == MARKUP_CLASS => o.prop("string")?.as_str(),
        _ => None,
    }
}

/// `(string) $v` for a scalar (null is `""`). `None` for arrays and objects.
pub fn scalar_to_string(v: &Value) -> Option<String> {
    match v {
        Value::Null => Some(String::new()),
        Value::Bool(b) => Some(if *b { "1".into() } else { String::new() }),
        Value::Int(i) => Some(i.to_string()),
        Value::Float(f) => Some(php_float_to_string(*f)),
        Value::String(b) => Some(String::from_utf8_lossy(b).into_owned()),
        _ => value_as_markup(v).map(str::to_owned),
    }
}

/// `(string) $float` (precision 17 shortest round trip, like `serialize`).
pub fn php_float_to_string(f: f64) -> String {
    format_php_float(f)
}

/// PHP `empty($v)`.
pub fn php_empty(v: &Value) -> bool {
    match v {
        Value::Null => true,
        Value::Bool(b) => !b,
        Value::Int(i) => *i == 0,
        Value::Float(f) => *f == 0.0,
        Value::String(s) => s.is_empty() || s.as_slice() == b"0",
        Value::Array(a) => a.is_empty(),
        _ => false,
    }
}

/// PHP `empty()` of a string.
pub fn php_empty_str(s: &str) -> bool {
    s.is_empty() || s == "0"
}

/// PHP numeric value of `$v` for arithmetic (`$weight * 1000`).
pub fn php_number(v: &Value) -> f64 {
    match v {
        Value::Bool(b) => f64::from(u8::from(*b)),
        Value::Int(i) => *i as f64,
        Value::Float(f) => *f,
        Value::String(s) => String::from_utf8_lossy(s).trim().parse().unwrap_or(0.0),
        _ => 0.0,
    }
}

/// A list of strings from a PHP array value (non-strings are converted).
pub fn string_list(v: &Value) -> Option<Vec<String>> {
    let a = v.as_array()?;
    Some(a.iter().filter_map(|(_, x)| scalar_to_string(x)).collect())
}

/// A PHP list of strings.
pub fn list_value<S: AsRef<str>>(items: &[S]) -> Value {
    let mut a = PhpArray::new();
    for s in items {
        a.push(Value::str(s.as_ref()));
    }
    Value::Array(a)
}
