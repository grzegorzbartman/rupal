//! Schema casting before a config save (`StorableConfigBase::castValue()`).
//!
//! `Config::save()` casts each primitive value to its schema type (`'5'` to
//! `5` for an integer, `''` to `NULL` for numbers), sorts mapping keys in
//! schema order and sorts sequences with `orderby: key` / `orderby: value`.

use std::cmp::Ordering;

use rupal_php_compat::{ArrayKey, PhpArray, Value};

use super::registry::SchemaRegistry;
use super::resolve::php_string;
use super::typed::{ElementClass, NodeId, TypedConfig};
use super::validate::{php_string_to_float, php_string_to_int};
use super::{SchemaError, key_str};

/// `StorableConfigBase::castValue(NULL, $data)` for config `name`.
pub fn cast_config(
    registry: &SchemaRegistry,
    name: &str,
    data: &Value,
) -> Result<Value, SchemaError> {
    let tree = TypedConfig::create_from_name_and_data(registry, name, data)?;
    cast_value(&tree, None, data)
}

/// `ArrayElement::get($name)`: a dotted path from the root.
fn lookup(tree: &TypedConfig, key: &str) -> Result<NodeId, SchemaError> {
    tree.get(key).ok_or_else(|| {
        SchemaError::Logic(format!("The configuration property {key} doesn't exist."))
    })
}

fn cast_value(tree: &TypedConfig, key: Option<&str>, value: &Value) -> Result<Value, SchemaError> {
    let element = match key {
        Some(k) => lookup(tree, k)?,
        None => tree.root(),
    };
    let node = tree.node(element);
    if matches!(node.class, ElementClass::Undefined | ElementClass::Ignore) {
        return Ok(value.clone());
    }
    match value {
        Value::Null | Value::Bool(_) | Value::Int(_) | Value::Float(_) | Value::String(_) => {
            if !node.class.is_primitive() {
                return Ok(value.clone());
            }
            let numeric = matches!(
                node.class,
                ElementClass::Integer | ElementClass::Timestamp | ElementClass::Float
            );
            let empty = matches!(value, Value::String(s) if s.is_empty()) && numeric;
            if matches!(value, Value::Null) || empty {
                return Ok(Value::Null);
            }
            Ok(casted(&node.class, value))
        }
        Value::Array(array) => {
            let mut out = PhpArray::new();
            for (k, v) in array.iter() {
                let nested = key_str(k);
                // `$key ? "$key.$nested" : $nested`: "0" is falsy in PHP.
                let lookup_key = match key {
                    Some(parent) if !parent.is_empty() && parent != "0" => {
                        format!("{parent}.{nested}")
                    }
                    _ => nested,
                };
                out.insert(k.clone(), cast_value(tree, Some(&lookup_key), v)?);
            }
            if node.class == ElementClass::Mapping
                && out.len() > 1
                && let Some(Value::Array(mapping)) = node.definition.get("mapping")
            {
                // array_replace(array_intersect_key($mapping, $value), $value)
                let mut sorted = PhpArray::new();
                for (k, _) in mapping.iter() {
                    if let Some(v) = out.get(k.clone()) {
                        sorted.insert(k.clone(), v.clone());
                    }
                }
                for (k, v) in out.iter() {
                    if !sorted.contains_key(k.clone()) {
                        sorted.insert(k.clone(), v.clone());
                    }
                }
                out = sorted;
            }
            if node.class == ElementClass::Sequence {
                match node.definition.get("orderby").and_then(Value::as_str) {
                    Some("key") => {
                        let mut entries: Vec<(ArrayKey, Value)> = out.into_iter().collect();
                        entries.sort_by(|a, b| compare_keys(&a.0, &b.0));
                        out = entries.into_iter().collect();
                    }
                    Some("value") => {
                        let mut values: Vec<Value> = out.into_iter().map(|(_, v)| v).collect();
                        values.sort_by(php_compare);
                        out = PhpArray::new();
                        for v in values {
                            out.push(v);
                        }
                    }
                    _ => {}
                }
            }
            Ok(Value::Array(out))
        }
        _ => Err(SchemaError::Logic(format!(
            "Invalid data type for config element {}",
            key.unwrap_or_default()
        ))),
    }
}

/// `PrimitiveInterface::getCastedValue()`.
fn casted(class: &ElementClass, value: &Value) -> Value {
    match class {
        ElementClass::Boolean => Value::Bool(rupal_component::nested_array::php_truthy(value)),
        ElementClass::Integer | ElementClass::Timestamp => Value::Int(match value {
            Value::Int(i) => *i,
            Value::Bool(b) => i64::from(*b),
            #[allow(clippy::cast_possible_truncation)]
            Value::Float(f) if f.is_finite() => *f as i64,
            Value::String(s) => php_string_to_int(&String::from_utf8_lossy(s)),
            _ => 0,
        }),
        ElementClass::Float => Value::Float(match value {
            #[allow(clippy::cast_precision_loss)]
            Value::Int(i) => *i as f64,
            Value::Float(f) => *f,
            Value::Bool(b) => f64::from(u8::from(*b)),
            Value::String(s) => php_string_to_float(&String::from_utf8_lossy(s)),
            _ => 0.0,
        }),
        // `StringData::getCastedValue()`: `(string) FALSE` is '' (a views
        // wizard filter's `expose: {operator: FALSE}` is saved as '').
        _ if matches!(value, Value::Bool(false)) => Value::str(""),
        _ => Value::str(&php_string(value).unwrap_or_default()),
    }
}

/// PHP 8 comparison of two array keys (`ksort()`, `SORT_REGULAR`).
fn compare_keys(a: &ArrayKey, b: &ArrayKey) -> Ordering {
    match (a, b) {
        (ArrayKey::Int(x), ArrayKey::Int(y)) => x.cmp(y),
        _ => php_compare(&key_value(a), &key_value(b)),
    }
}

fn key_value(k: &ArrayKey) -> Value {
    match k {
        ArrayKey::Int(i) => Value::Int(*i),
        ArrayKey::Str(s) => Value::String(s.clone()),
    }
}

/// A PHP numeric string as a number.
fn numeric(s: &[u8]) -> Option<f64> {
    let t = std::str::from_utf8(s).ok()?;
    let trimmed = t.trim_matches([' ', '\t', '\n', '\r', '\x0b', '\x0c']);
    let valid = !trimmed.is_empty()
        && trimmed
            .trim_start_matches(['+', '-'])
            .chars()
            .all(|c| c.is_ascii_digit() || matches!(c, '.' | 'e' | 'E' | '+' | '-'))
        && trimmed.chars().any(|c| c.is_ascii_digit());
    if valid { trimmed.parse().ok() } else { None }
}

/// PHP 8 `<=>` for scalars (`sort()`, `SORT_REGULAR`).
fn php_compare(a: &Value, b: &Value) -> Ordering {
    let num = |v: &Value| -> Option<f64> {
        match v {
            #[allow(clippy::cast_precision_loss)]
            Value::Int(i) => Some(*i as f64),
            Value::Float(f) => Some(*f),
            _ => None,
        }
    };
    match (a, b) {
        (Value::Int(x), Value::Int(y)) => x.cmp(y),
        (Value::String(x), Value::String(y)) => match (numeric(x), numeric(y)) {
            (Some(p), Some(q)) => p.partial_cmp(&q).unwrap_or(Ordering::Equal),
            _ => x.cmp(y),
        },
        (Value::String(s), other) | (other, Value::String(s)) if num(other).is_some() => {
            let flip = matches!(a, Value::String(_));
            let n = num(other).unwrap_or_default();
            let ord = match numeric(s) {
                Some(p) => p.partial_cmp(&n).unwrap_or(Ordering::Equal),
                // A non-numeric string is compared with the number as a string.
                None => s
                    .as_slice()
                    .cmp(php_string(other).unwrap_or_default().as_bytes()),
            };
            if flip { ord } else { ord.reverse() }
        }
        _ => match (num(a), num(b)) {
            (Some(x), Some(y)) => x.partial_cmp(&y).unwrap_or(Ordering::Equal),
            _ => Ordering::Equal,
        },
    }
}
