//! JSON form of PHP render array values (fixtures and the render cache).
//!
//! Same conventions as `tests/fixtures/generate.php`:
//! - `{"__markup": "..."}` is a `Markup` object;
//! - `{"__access": "allowed|neutral|forbidden", "contexts", "tags", "max-age"}`
//!   is an `AccessResult` object;
//! - a JSON array is a PHP list; object keys become PHP array keys
//!   (`"8"` is the integer key 8, as in PHP `json_decode($s, TRUE)`).

use crate::element::AccessResult;
use crate::markup::{markup_value, value_as_markup};
use rupal_php_compat::{ArrayKey, PhpArray, Value};
use serde_json::{Map, Number, Value as Json};

/// Decodes JSON into a PHP value.
pub fn value_from_json(v: &Json) -> Value {
    match v {
        Json::Null => Value::Null,
        Json::Bool(b) => Value::Bool(*b),
        Json::Number(n) => match n.as_i64() {
            Some(i) if !n.is_f64() => Value::Int(i),
            _ => Value::Float(n.as_f64().unwrap_or_default()),
        },
        Json::String(s) => Value::str(s),
        Json::Array(items) => {
            let mut a = PhpArray::new();
            for x in items {
                a.push(value_from_json(x));
            }
            Value::Array(a)
        }
        Json::Object(o) => {
            if let Some(Json::String(s)) = o.get("__markup") {
                return markup_value(s);
            }
            if let Some(Json::String(kind)) = o.get("__access") {
                return AccessResult::from_json(kind, o).to_value();
            }
            let mut a = PhpArray::new();
            for (k, x) in o {
                a.insert(ArrayKey::php(k.as_bytes()), value_from_json(x));
            }
            Value::Array(a)
        }
    }
}

/// Decodes a JSON object into a PHP array (`None` for other JSON values).
pub fn array_from_json(v: &Json) -> Option<PhpArray> {
    match value_from_json(v) {
        Value::Array(a) => Some(a),
        _ => None,
    }
}

fn is_list(a: &PhpArray) -> bool {
    a.iter()
        .enumerate()
        .all(|(i, (k, _))| *k == ArrayKey::Int(i as i64))
}

/// Encodes a PHP value as JSON (PHP `json_encode()` with
/// `JSON_PRESERVE_ZERO_FRACTION`).
pub fn value_to_json(v: &Value) -> Json {
    match v {
        Value::Null => Json::Null,
        Value::Bool(b) => Json::Bool(*b),
        Value::Int(i) => Json::Number((*i).into()),
        Value::Float(f) => Number::from_f64(*f).map_or(Json::Null, Json::Number),
        Value::String(s) => Json::String(String::from_utf8_lossy(s).into_owned()),
        Value::Array(a) => array_to_json(a),
        Value::Object(_) => {
            if let Some(s) = value_as_markup(v) {
                let mut m = Map::new();
                m.insert("__markup".into(), Json::String(s.to_owned()));
                return Json::Object(m);
            }
            if let Some(r) = AccessResult::from_value(v) {
                return r.to_json();
            }
            Json::Null
        }
        _ => Json::Null,
    }
}

/// Encodes a PHP array as JSON: a list as a JSON array, else an object.
pub fn array_to_json(a: &PhpArray) -> Json {
    if is_list(a) {
        Json::Array(a.iter().map(|(_, x)| value_to_json(x)).collect())
    } else {
        let mut m = Map::new();
        for (k, x) in a.iter() {
            let key = String::from_utf8_lossy(&k.to_php_string()).into_owned();
            m.insert(key, value_to_json(x));
        }
        Json::Object(m)
    }
}
