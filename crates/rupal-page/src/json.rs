//! `Drupal\Component\Serialization\Json::encode()`: PHP `json_encode()` with
//! `JSON_HEX_TAG | JSON_HEX_APOS | JSON_HEX_AMP | JSON_HEX_QUOT`.

use std::fmt::Write as _;

use rupal_php_compat::{ArrayKey, PhpArray, Value};
use rupal_render::markup::value_as_markup;

/// Encodes a PHP value like `Json::encode()`.
pub fn encode(v: &Value) -> String {
    let mut out = String::new();
    write_value(&mut out, v);
    out
}

fn is_list(a: &PhpArray) -> bool {
    a.iter()
        .enumerate()
        .all(|(i, (k, _))| *k == ArrayKey::Int(i as i64))
}

fn write_value(out: &mut String, v: &Value) {
    match v {
        Value::Null => out.push_str("null"),
        Value::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        Value::Int(i) => {
            let _ = write!(out, "{i}");
        }
        Value::Float(f) => {
            if f.is_finite() && f.fract() == 0.0 && f.abs() < 1e15 {
                let _ = write!(out, "{f:.1}");
            } else {
                out.push_str(&rupal_render::markup::php_float_to_string(*f));
            }
        }
        Value::String(s) => write_string(out, &String::from_utf8_lossy(s)),
        Value::Array(a) => {
            if is_list(a) {
                out.push('[');
                for (i, (_, x)) in a.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    write_value(out, x);
                }
                out.push(']');
            } else {
                write_object(out, a);
            }
        }
        Value::Object(o) => {
            if let Some(s) = value_as_markup(v) {
                // MarkupInterface implements JsonSerializable: the string.
                write_string(out, s);
            } else if o.class.as_str() == "stdClass" {
                match o.prop("storage") {
                    Some(Value::Array(a)) => write_object(out, a),
                    _ => out.push_str("{}"),
                }
            } else {
                out.push_str("{}");
            }
        }
        #[allow(unreachable_patterns)]
        _ => out.push_str("null"),
    }
}

/// Writes an array as a JSON object (PHP `(object) $array`).
pub fn write_object(out: &mut String, a: &PhpArray) {
    out.push('{');
    for (i, (k, x)) in a.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        write_string(out, &String::from_utf8_lossy(&k.to_php_string()));
        out.push(':');
        write_value(out, x);
    }
    out.push('}');
}

/// Symfony's `new JsonResponse($data, $status)`: the body of
/// [`encode`] with `Content-Type: application/json`, sent like any response
/// that is not `CacheableResponseInterface`.
#[must_use]
pub fn json_response(status: u16, data: &Value) -> crate::ControllerResponse {
    crate::ControllerResponse::Binary {
        status,
        headers: vec![("content-type".into(), "application/json".into())],
        body: encode(data).into_bytes(),
    }
}

fn write_string(out: &mut String, s: &str) {
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\u0022"),
            '\\' => out.push_str("\\\\"),
            '/' => out.push_str("\\/"),
            '<' => out.push_str("\\u003C"),
            '>' => out.push_str("\\u003E"),
            '&' => out.push_str("\\u0026"),
            '\'' => out.push_str("\\u0027"),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 || (c as u32) > 0x7f => {
                let mut buf = [0u16; 2];
                for unit in c.encode_utf16(&mut buf) {
                    let _ = write!(out, "\\u{unit:04x}");
                }
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn php_flags() {
        let mut a = PhpArray::new();
        a.insert("baseUrl", Value::str("/"));
        a.insert("d", Value::str("\u{3}<a href='x'>&\"é"));
        a.insert("l", Value::Array(PhpArray::new()));
        assert_eq!(
            encode(&Value::Array(a)),
            concat!(
                r#"{"baseUrl":"\/","d":"\u0003"#,
                r#"\u003Ca href=\u0027x\u0027\u003E\u0026\u0022\u00e9","l":[]}"#
            )
        );
    }
}
