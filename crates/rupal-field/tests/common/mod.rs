//! Helpers of the parity tests.

#![allow(dead_code, clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use rupal_php_compat::{PhpArray, Value};
use rupal_typed_data::DataDefinition;
use rupal_typed_data::php::to_json;
use serde_json::{Value as J, json};

/// Order-sensitive JSON text; `{}` and `[]` are the same empty PHP array.
pub fn text(v: &J) -> String {
    fn norm(v: &J) -> J {
        match v {
            J::Object(m) if m.is_empty() => J::Array(Vec::new()),
            J::Object(m) => J::Object(m.iter().map(|(k, v)| (k.clone(), norm(v))).collect()),
            J::Array(a) => J::Array(a.iter().map(norm).collect()),
            other => other.clone(),
        }
    }
    serde_json::to_string(&norm(v)).unwrap()
}

/// JSON of a PHP array.
pub fn php(a: &PhpArray) -> J {
    to_json(&Value::Array(a.clone()))
}

/// Records a difference.
pub fn diff(errors: &mut Vec<String>, what: String, rust: &J, php: &J) {
    if text(rust) != text(php) {
        errors.push(format!(
            "{what}\n   rust: {}\n   php:  {}",
            text(rust),
            text(php)
        ));
    }
}

/// The JSON of property definitions, like the fixture scripts write it.
pub fn properties(defs: &[(String, DataDefinition)]) -> J {
    J::Array(
        defs.iter()
            .map(|(name, d)| {
                json!({
                    "name": name,
                    "type": d.data_type,
                    "label": d.label,
                    "required": d.required,
                    "computed": d.computed,
                    "read_only": d.read_only,
                    "internal": d.internal,
                    "constraints": php(&d.get_constraints()),
                    "settings": php(&d.settings),
                })
            })
            .collect(),
    )
}

/// The schema keys sorted (PHP's `+=` puts the default keys last; the order
/// of the top-level schema keys has no meaning).
pub fn schema_json(schema: &J) -> J {
    let mut m: Vec<(String, J)> = schema
        .as_object()
        .map(|o| o.iter().map(|(k, v)| (k.clone(), v.clone())).collect())
        .unwrap_or_default();
    m.sort_by(|a, b| a.0.cmp(&b.0));
    J::Object(m.into_iter().collect())
}
