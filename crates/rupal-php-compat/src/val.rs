//! `Val`: a PHP value written as a Rust constant.
//!
//! Rupal declares PHP-shaped data in Rust source instead of embedding JSON or
//! YAML files: extension definitions (route
//! defaults and options, menu link definitions, the keys of extension info,
//! breakpoint and editor plugin definitions), element info, `hook_schema()`
//! arrays, plugin option defaults, form templates. A `Val` is the constant
//! form of [`Value`]: it compiles to static data, maps keep their key order,
//! keys convert like PHP's `$a[$key]` (`"8"` becomes the integer key 8),
//! lists get the keys `0..n`. [`to_source`] writes a value as a declaration
//! (for drafting one).
//!
//! ```
//! use rupal_php_compat::Value;
//! use rupal_php_compat::val::Val::{self, Bool, Int, List, Map, Str};
//!
//! static INFO: Val = Map(&[("#input", Bool(true)), ("#size", Int(60)), ("#process", List(&[Str("a")]))]);
//! assert_eq!(INFO.to_value().get("#size"), Some(&Value::Int(60)));
//! ```

use crate::{ArrayKey, PhpArray, Value};

/// The entries of a map, in order.
pub type Pairs = &'static [(&'static str, Val)];

/// A PHP value as a constant.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Val {
    /// `NULL` (`~` in YAML).
    Null,
    /// A boolean.
    Bool(bool),
    /// An integer.
    Int(i64),
    /// A float.
    Float(f64),
    /// A string.
    Str(&'static str),
    /// A list: the keys `0..n`.
    List(&'static [Val]),
    /// A map: string keys in order (numeric strings become integer keys).
    Map(Pairs),
}

impl Val {
    /// The PHP value.
    #[must_use]
    pub fn to_value(&self) -> Value {
        match *self {
            Self::Null => Value::Null,
            Self::Bool(b) => Value::Bool(b),
            Self::Int(i) => Value::Int(i),
            Self::Float(f) => Value::Float(f),
            Self::Str(s) => Value::String(s.as_bytes().to_vec()),
            Self::List(items) => {
                let mut a = PhpArray::with_capacity(items.len());
                for v in items {
                    a.push(v.to_value());
                }
                Value::Array(a)
            }
            Self::Map(pairs) => Value::Array(to_array(pairs)),
        }
    }

    /// The PHP array of a list or a map (an empty array for a scalar).
    #[must_use]
    pub fn to_array(&self) -> PhpArray {
        match self.to_value() {
            Value::Array(a) => a,
            _ => PhpArray::new(),
        }
    }

    /// The entries of a map (an empty slice otherwise).
    #[must_use]
    pub fn pairs(&self) -> Pairs {
        match *self {
            Self::Map(pairs) => pairs,
            _ => &[],
        }
    }

    /// Whether this is a list or a map.
    #[must_use]
    pub fn is_array(&self) -> bool {
        matches!(self, Self::List(_) | Self::Map(_))
    }

    /// The entry `key` of a map.
    #[must_use]
    pub fn get(&self, key: &str) -> Option<&'static Val> {
        match *self {
            Self::Map(pairs) => get(pairs, key),
            _ => None,
        }
    }

    /// The string, if this is a string.
    #[must_use]
    pub fn as_str(&self) -> Option<&'static str> {
        match *self {
            Self::Str(s) => Some(s),
            _ => None,
        }
    }

    /// The boolean, if this is a boolean.
    #[must_use]
    pub fn as_bool(&self) -> Option<bool> {
        match *self {
            Self::Bool(b) => Some(b),
            _ => None,
        }
    }

    /// The items of a list, or the values of a map, in order.
    #[must_use]
    pub fn values(&self) -> Vec<&'static Val> {
        match *self {
            Self::List(items) => items.iter().collect(),
            Self::Map(pairs) => pairs.iter().map(|(_, v)| v).collect(),
            _ => Vec::new(),
        }
    }

    /// The strings of a list (other items are skipped).
    #[must_use]
    pub fn strings(&self) -> Vec<&'static str> {
        self.values().into_iter().filter_map(Val::as_str).collect()
    }
}

/// The PHP array of a map's entries.
#[must_use]
pub fn to_array(pairs: Pairs) -> PhpArray {
    let mut a = PhpArray::with_capacity(pairs.len());
    for (k, v) in pairs {
        a.insert(ArrayKey::php(k.as_bytes()), v.to_value());
    }
    a
}

/// The entry `key` of a map.
#[must_use]
pub fn get(pairs: Pairs, key: &str) -> Option<&'static Val> {
    pairs.iter().find(|(k, _)| *k == key).map(|(_, v)| v)
}

/// Writes `value` as a [`Val`] declaration (Rust source with the variant
/// names in scope; the inverse of [`Val::to_value`]). For drafting a
/// declaration once. `None` for values that a `Val`
/// cannot hold (objects, non-UTF-8 strings, NaN or infinite floats).
#[must_use]
pub fn to_source(value: &Value) -> Option<String> {
    let mut out = String::new();
    write_source(value, &mut out)?;
    Some(out)
}

fn write_source(value: &Value, out: &mut String) -> Option<()> {
    match value {
        Value::Null => out.push_str("Null"),
        Value::Bool(b) => out.push_str(&format!("Bool({b})")),
        Value::Int(i) => out.push_str(&format!("Int({i})")),
        Value::Float(f) if f.is_finite() => out.push_str(&format!("Float({f:?})")),
        Value::String(s) => out.push_str(&format!("Str({:?})", std::str::from_utf8(s).ok()?)),
        Value::Array(a) => {
            let list = a
                .iter()
                .enumerate()
                .all(|(i, (k, _))| i64::try_from(i).is_ok_and(|i| *k == ArrayKey::Int(i)));
            out.push_str(if list { "List(&[" } else { "Map(&[" });
            for (n, (k, v)) in a.iter().enumerate() {
                if n > 0 {
                    out.push_str(", ");
                }
                if list {
                    write_source(v, out)?;
                } else {
                    let key = match k {
                        ArrayKey::Int(i) => i.to_string(),
                        ArrayKey::Str(s) => std::str::from_utf8(s).ok()?.to_owned(),
                    };
                    out.push_str(&format!("({key:?}, "));
                    write_source(v, out)?;
                    out.push(')');
                }
            }
            out.push_str("])");
        }
        _ => return None,
    }
    Some(())
}

#[cfg(test)]
mod tests {
    use super::Val::*;
    use super::*;

    #[test]
    fn converts_like_php_arrays() {
        const V: Val = Map(&[
            ("a", Str("x")),
            ("8", Int(1)),
            ("l", List(&[Bool(true), Null, Float(0.5)])),
        ]);
        let Value::Array(a) = V.to_value() else {
            panic!("array");
        };
        assert_eq!(a.get("a"), Some(&Value::str("x")));
        assert_eq!(a.get(ArrayKey::Int(8)), Some(&Value::Int(1)));
        let l = a.get("l").and_then(Value::as_array).unwrap();
        assert_eq!(l.get(ArrayKey::Int(2)), Some(&Value::Float(0.5)));
        assert_eq!(V.get("a").and_then(Val::as_str), Some("x"));
        assert_eq!(V.to_array().len(), 3);
        assert!(Str("x").to_array().is_empty());
    }

    #[test]
    fn source_round_trip() {
        const V: Val = Map(&[
            ("a", List(&[Int(1), Float(0.5), Null])),
            ("8", Str("e\"ight")),
            ("08", Bool(false)),
            ("m", Map(&[])),
        ]);
        assert_eq!(
            to_source(&V.to_value()).as_deref(),
            Some(
                r#"Map(&[("a", List(&[Int(1), Float(0.5), Null])), ("8", Str("e\"ight")), ("08", Bool(false)), ("m", List(&[]))])"#
            )
        );
    }
}
