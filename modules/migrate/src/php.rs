//! PHP value semantics that migrate's plugins rely on: truthiness, string
//! casts, array keys, `var_export()`, Drupal's `Variable::export()`,
//! `print_r()`, `json_encode()` and the functions of the `callback` process
//! plugin that Rupal has.

use rupal_php_compat::{ArrayKey, PhpArray, Value};

/// A PHP string value from text.
pub fn s(text: &str) -> Value {
    Value::str(text)
}

/// `(bool) $value` (`!empty()` of a set value).
pub fn truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Int(i) => *i != 0,
        Value::Float(f) => *f != 0.0,
        Value::String(b) => !(b.is_empty() || b.as_slice() == b"0"),
        Value::Array(a) => !a.is_empty(),
        _ => true,
    }
}

/// `empty($array[$key])` of an optional value.
pub fn empty(v: Option<&Value>) -> bool {
    v.is_none_or(|v| !truthy(v))
}

/// `(string) $value` for scalars (`NULL` is `''`, `TRUE` is `'1'`).
pub fn strval(v: &Value) -> String {
    match v {
        Value::Null | Value::Bool(false) => String::new(),
        Value::Bool(true) => "1".into(),
        Value::Int(i) => i.to_string(),
        Value::Float(f) => rupal_php_compat::float_to_string(*f),
        Value::String(b) => String::from_utf8_lossy(b).into_owned(),
        Value::Array(_) => "Array".into(),
        _ => String::new(),
    }
}

/// The bytes of `(string) $value`.
pub fn strval_bytes(v: &Value) -> Vec<u8> {
    match v {
        Value::String(b) => b.clone(),
        other => strval(other).into_bytes(),
    }
}

/// `gettype()`.
pub fn gettype(v: &Value) -> &'static str {
    match v {
        Value::Null => "NULL",
        Value::Bool(_) => "boolean",
        Value::Int(_) => "integer",
        Value::Float(_) => "double",
        Value::String(_) => "string",
        Value::Array(_) => "array",
        _ => "object",
    }
}

/// The array key PHP makes of a value (`$a[$value]`): numeric strings
/// become integers, booleans 0/1, `NULL` `''`, floats are truncated.
pub fn key_of(v: &Value) -> ArrayKey {
    match v {
        Value::Int(i) => ArrayKey::Int(*i),
        Value::Bool(b) => ArrayKey::Int(i64::from(*b)),
        // Truncation toward zero is PHP's float-to-key cast.
        #[allow(clippy::cast_possible_truncation)]
        Value::Float(f) => ArrayKey::Int(*f as i64),
        Value::Null => ArrayKey::php(b""),
        other => ArrayKey::php(&strval_bytes(other)),
    }
}

/// The text of an array key.
pub fn key_text(k: &ArrayKey) -> String {
    String::from_utf8_lossy(&k.to_php_string()).into_owned()
}

/// A key as a PHP value (`array_keys()`).
pub fn key_value(k: &ArrayKey) -> Value {
    match k {
        ArrayKey::Int(i) => Value::Int(*i),
        other => Value::String(other.to_php_string()),
    }
}

/// `array_is_list()`.
pub fn is_list(a: &PhpArray) -> bool {
    a.iter()
        .enumerate()
        .all(|(n, (k, _))| matches!(k, ArrayKey::Int(i) if usize::try_from(*i).ok() == Some(n)))
}

/// A list of values as a PHP array.
pub fn list(values: impl IntoIterator<Item = Value>) -> PhpArray {
    let mut a = PhpArray::new();
    for v in values {
        a.push(v);
    }
    a
}

/// `explode('/', $property)` as array keys for `NestedArray`.
pub fn path(property: &str) -> Vec<ArrayKey> {
    property
        .split('/')
        .map(|p| ArrayKey::php(p.as_bytes()))
        .collect()
}

/// PHP 8 loose equality (`==`) of scalars and arrays.
pub fn loose_eq(a: &Value, b: &Value) -> bool {
    use Value as V;
    match (a, b) {
        (V::Null, V::Null) => true,
        (V::Bool(x), y) | (y, V::Bool(x)) => *x == truthy(y),
        (V::Null, V::String(s)) | (V::String(s), V::Null) => s.is_empty(),
        (V::Null, y) | (y, V::Null) => !truthy(y),
        (V::Int(x), V::Int(y)) => x == y,
        #[allow(clippy::cast_precision_loss)]
        (V::Int(x), V::Float(y)) | (V::Float(y), V::Int(x)) => (*x as f64) == *y,
        (V::Float(x), V::Float(y)) => x == y,
        (V::String(x), V::String(y)) => match (numeric(x), numeric(y)) {
            (Some(p), Some(q)) => p == q,
            _ => x == y,
        },
        (V::String(x), n @ (V::Int(_) | V::Float(_)))
        | (n @ (V::Int(_) | V::Float(_)), V::String(x)) => match numeric(x) {
            Some(p) => Some(p) == number(n),
            None => x.as_slice() == strval(n).as_bytes(),
        },
        (V::Array(x), V::Array(y)) => {
            x.len() == y.len()
                && x.iter()
                    .all(|(k, v)| y.get(k.clone()).is_some_and(|w| loose_eq(v, w)))
        }
        _ => false,
    }
}

fn number(v: &Value) -> Option<f64> {
    match v {
        #[allow(clippy::cast_precision_loss)]
        Value::Int(i) => Some(*i as f64),
        Value::Float(f) => Some(*f),
        _ => None,
    }
}

/// `is_numeric()` of a string: its number.
pub fn numeric(s: &[u8]) -> Option<f64> {
    let t = std::str::from_utf8(s).ok()?;
    let t = t.trim_start_matches([' ', '\t', '\n', '\r', '\u{b}', '\u{c}']);
    let t = t.trim_end_matches([' ', '\t', '\n', '\r', '\u{b}', '\u{c}']);
    if t.is_empty()
        || t.contains(['x', 'X'])
        || t.eq_ignore_ascii_case("inf")
        || t.eq_ignore_ascii_case("nan")
    {
        return None;
    }
    let ok = t
        .chars()
        .all(|c| c.is_ascii_digit() || matches!(c, '+' | '-' | '.' | 'e' | 'E'));
    if !ok {
        return None;
    }
    t.parse::<f64>().ok()
}

/// `intval()`.
pub fn intval(v: &Value) -> i64 {
    match v {
        Value::Null => 0,
        Value::Bool(b) => i64::from(*b),
        Value::Int(i) => *i,
        #[allow(clippy::cast_possible_truncation)]
        Value::Float(f) => *f as i64,
        Value::String(b) => {
            let t = String::from_utf8_lossy(b);
            let t = t.trim_start_matches([' ', '\t', '\n', '\r', '\u{b}', '\u{c}']);
            let mut end = 0;
            for (i, c) in t.char_indices() {
                if c.is_ascii_digit() || (i == 0 && (c == '-' || c == '+')) {
                    end = i + c.len_utf8();
                } else {
                    break;
                }
            }
            t[..end].parse().unwrap_or(0)
        }
        Value::Array(a) => i64::from(!a.is_empty()),
        _ => 1,
    }
}

/// `floatval()`.
pub fn floatval(v: &Value) -> f64 {
    match v {
        Value::Float(f) => *f,
        Value::String(b) => {
            let t = String::from_utf8_lossy(b);
            let t = t.trim_start();
            let mut end = 0;
            let mut seen_dot = false;
            let mut seen_e = false;
            let bytes = t.as_bytes();
            let mut i = 0;
            while i < bytes.len() {
                let c = bytes[i];
                let ok = c.is_ascii_digit()
                    || ((c == b'-' || c == b'+')
                        && (i == 0 || matches!(bytes[i - 1], b'e' | b'E')))
                    || (c == b'.' && !seen_dot && !seen_e)
                    || ((c == b'e' || c == b'E') && !seen_e && i > 0);
                if !ok {
                    break;
                }
                seen_dot |= c == b'.';
                seen_e |= c == b'e' || c == b'E';
                i += 1;
                end = i;
            }
            t[..end].parse().unwrap_or(0.0)
        }
        #[allow(clippy::cast_precision_loss)]
        other => intval(other) as f64,
    }
}

fn escape_single(s: &str) -> String {
    s.replace('\\', "\\\\").replace('\'', "\\'")
}

/// `var_export($value, TRUE)`.
pub fn var_export(v: &Value) -> String {
    var_export_indent(v, 0)
}

fn var_export_indent(v: &Value, indent: usize) -> String {
    match v {
        Value::Null => "NULL".into(),
        Value::Bool(true) => "true".into(),
        Value::Bool(false) => "false".into(),
        Value::Int(i) => i.to_string(),
        Value::Float(f) => {
            let s = rupal_php_compat::format_php_float(*f);
            if s.contains(['.', 'E', 'e', 'N', 'I']) {
                s
            } else {
                format!("{s}.0")
            }
        }
        Value::String(b) => format!("'{}'", escape_single(&String::from_utf8_lossy(b))),
        Value::Array(a) => {
            let pad = " ".repeat(indent);
            let mut out = String::from("array (\n");
            for (k, v) in a.iter() {
                let key = match k {
                    ArrayKey::Int(i) => i.to_string(),
                    other => format!("'{}'", escape_single(&key_text(other))),
                };
                let inner = var_export_indent(v, indent + 2);
                let sep = if matches!(v, Value::Array(_)) {
                    format!("\n{pad}  ")
                } else {
                    String::new()
                };
                out.push_str(&format!("{pad}  {key} => {sep}{inner},\n"));
            }
            out.push_str(&format!("{pad})"));
            out
        }
        _ => "NULL".into(),
    }
}

/// `Drupal\Component\Utility\Variable::export($var, $prefix)`.
pub fn variable_export(v: &Value, prefix: &str) -> String {
    let output = match v {
        Value::Array(a) if a.is_empty() => "[]".to_owned(),
        Value::Array(a) => {
            let mut out = String::from("[\n");
            let export_keys = !is_list(a);
            for (k, v) in a.iter() {
                out.push_str("  ");
                if export_keys {
                    out.push_str(&variable_export(&key_value(k), ""));
                    out.push_str(" => ");
                }
                out.push_str(&variable_export(v, "  "));
                out.push_str(",\n");
            }
            out.push(']');
            out
        }
        Value::Bool(b) => if *b { "TRUE" } else { "FALSE" }.to_owned(),
        Value::String(b) => {
            let t = String::from_utf8_lossy(b);
            if t.contains('\n') || t.contains('\'') {
                let e = t
                    .replace('\\', "\\\\")
                    .replace('$', "\\$")
                    .replace('"', "\\\"")
                    .replace('\n', "\\n")
                    .replace('\r', "\\r")
                    .replace('\t', "\\t");
                format!("\"{e}\"")
            } else {
                format!("'{t}'")
            }
        }
        other => var_export(other),
    };
    if prefix.is_empty() {
        output
    } else {
        output.replace('\n', &format!("\n{prefix}"))
    }
}

/// `print_r($value, TRUE)`.
pub fn print_r(v: &Value) -> String {
    print_r_indent(v, 0)
}

fn print_r_indent(v: &Value, indent: usize) -> String {
    match v {
        Value::Array(a) => {
            let pad = " ".repeat(indent);
            let mut out = format!("Array\n{pad}(\n");
            for (k, v) in a.iter() {
                out.push_str(&format!(
                    "{pad}    [{}] => {}\n",
                    key_text(k),
                    print_r_indent(v, indent + 8)
                ));
            }
            out.push_str(&format!("{pad})\n"));
            out
        }
        other => strval(other),
    }
}

/// `json_encode($value)` with no flags (slashes and non-ASCII escaped).
pub fn json_encode(v: &Value) -> String {
    let mut out = String::new();
    json_walk(&mut out, v);
    out
}

fn json_string(out: &mut String, s: &str) {
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '/' => out.push_str("\\/"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            c if (c as u32) < 0x20 || (c as u32) > 0x7e => {
                let mut buf = [0u16; 2];
                for u in c.encode_utf16(&mut buf) {
                    out.push_str(&format!("\\u{u:04x}"));
                }
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

fn json_walk(out: &mut String, v: &Value) {
    match v {
        Value::Null => out.push_str("null"),
        Value::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        Value::Int(i) => out.push_str(&i.to_string()),
        Value::Float(f) => {
            let s = rupal_php_compat::format_php_float(*f);
            if s.contains(['.', 'E', 'e']) {
                out.push_str(&s);
            } else {
                out.push_str(&s);
                out.push_str(".0");
            }
        }
        Value::String(b) => json_string(out, &String::from_utf8_lossy(b)),
        Value::Array(a) if is_list(a) => {
            out.push('[');
            for (n, (_, x)) in a.iter().enumerate() {
                if n > 0 {
                    out.push(',');
                }
                json_walk(out, x);
            }
            out.push(']');
        }
        Value::Array(a) => {
            out.push('{');
            for (n, (k, x)) in a.iter().enumerate() {
                if n > 0 {
                    out.push(',');
                }
                json_string(out, &key_text(k));
                out.push(':');
                json_walk(out, x);
            }
            out.push('}');
        }
        _ => out.push_str("{}"),
    }
}

/// PHP 8 `strtoupper()`/`strtolower()`: ASCII only (locale-insensitive).
pub fn ascii_case(b: &[u8], upper: bool) -> Vec<u8> {
    b.iter()
        .map(|c| {
            if upper {
                c.to_ascii_uppercase()
            } else {
                c.to_ascii_lowercase()
            }
        })
        .collect()
}

/// `mb_substr($value, $start, $length)`.
pub fn mb_substr(text: &str, start: i64, length: Option<i64>) -> String {
    let chars: Vec<char> = text.chars().collect();
    let n = i64::try_from(chars.len()).unwrap_or(i64::MAX);
    let mut from = if start < 0 {
        (n + start).max(0)
    } else {
        start.min(n)
    };
    let to = match length {
        None => n,
        Some(l) if l < 0 => (n + l).max(from),
        Some(l) => (from + l).min(n),
    };
    if from > to {
        from = to;
    }
    let (from, to) = (
        usize::try_from(from).unwrap_or(0),
        usize::try_from(to).unwrap_or(0),
    );
    chars[from..to].iter().collect()
}

/// `trim()` with PHP's default characters.
pub fn php_trim(b: &[u8]) -> Vec<u8> {
    let ws = |c: &u8| matches!(c, b' ' | b'\t' | b'\n' | b'\r' | 0 | 0x0b);
    let start = b.iter().position(|c| !ws(c)).unwrap_or(b.len());
    let end = b.iter().rposition(|c| !ws(c)).map_or(start, |e| e + 1);
    b[start..end.max(start)].to_vec()
}

/// The functions that the `callback` process plugin may call (PHP allows
/// any callable; Rupal has these). `None`: not a function Rupal has.
pub fn call_function(name: &str, args: &[Value]) -> Option<Result<Value, String>> {
    let a0 = args.first().cloned().unwrap_or(Value::Null);
    let bytes = || strval_bytes(&a0);
    let text = || strval(&a0);
    let out = match name.trim_start_matches('\\') {
        "strtoupper" => Value::String(ascii_case(&bytes(), true)),
        "strtolower" => Value::String(ascii_case(&bytes(), false)),
        "mb_strtoupper" => Value::str(&text().to_uppercase()),
        "mb_strtolower" => Value::str(&text().to_lowercase()),
        "ucfirst" => {
            let mut b = bytes();
            if let Some(c) = b.first_mut() {
                *c = c.to_ascii_uppercase();
            }
            Value::String(b)
        }
        "lcfirst" => {
            let mut b = bytes();
            if let Some(c) = b.first_mut() {
                *c = c.to_ascii_lowercase();
            }
            Value::String(b)
        }
        "ucwords" => {
            let mut b = bytes();
            let mut up = true;
            for c in &mut b {
                if up {
                    *c = c.to_ascii_uppercase();
                }
                up = matches!(*c, b' ' | b'\t' | b'\r' | b'\n' | 0x0b | 0x0c);
            }
            Value::String(b)
        }
        "trim" if args.len() == 1 => Value::String(php_trim(&bytes())),
        "ltrim" if args.len() == 1 => {
            let b = bytes();
            let start = b
                .iter()
                .position(|c| !matches!(c, b' ' | b'\t' | b'\n' | b'\r' | 0 | 0x0b))
                .unwrap_or(b.len());
            Value::String(b[start..].to_vec())
        }
        "rtrim" if args.len() == 1 => {
            let b = bytes();
            let end = b
                .iter()
                .rposition(|c| !matches!(c, b' ' | b'\t' | b'\n' | b'\r' | 0 | 0x0b))
                .map_or(0, |e| e + 1);
            Value::String(b[..end].to_vec())
        }
        "intval" => Value::Int(intval(&a0)),
        "floatval" | "doubleval" => Value::Float(floatval(&a0)),
        "boolval" => Value::Bool(truthy(&a0)),
        "strval" => Value::str(&text()),
        "strlen" => Value::Int(i64::try_from(bytes().len()).unwrap_or(0)),
        "mb_strlen" => Value::Int(i64::try_from(text().chars().count()).unwrap_or(0)),
        "strrev" => {
            let mut b = bytes();
            b.reverse();
            Value::String(b)
        }
        "str_repeat" => {
            let times = args.get(1).map_or(0, intval);
            if times < 0 {
                return Some(Err(
                    "str_repeat(): Argument #2 ($times) must be greater than or equal to 0".into(),
                ));
            }
            Value::String(bytes().repeat(usize::try_from(times).unwrap_or(0)))
        }
        "json_encode" => Value::str(&json_encode(&a0)),
        "strip_tags" => Value::str(&strip_tags(&text())),
        "urlencode" => Value::str(&urlencode(&bytes())),
        "rawurlencode" => Value::str(&rupal_component::php::rawurlencode(&bytes())),
        "urldecode" => Value::String(rupal_component::php::urldecode(&bytes())),
        "abs" => match a0 {
            Value::Float(f) => Value::Float(f.abs()),
            ref other => Value::Int(intval(other).abs()),
        },
        "count" => match &a0 {
            Value::Array(a) => Value::Int(i64::try_from(a.len()).unwrap_or(0)),
            _ => {
                return Some(Err(format!(
                    "count(): Argument #1 ($value) must be of type Countable|array, {} given",
                    gettype(&a0)
                        .replace("integer", "int")
                        .replace("boolean", "bool")
                )));
            }
        },
        "array_filter" => match &a0 {
            Value::Array(a) => Value::Array(a.iter().filter(|(_, v)| truthy(v)).cloned().collect()),
            _ => {
                return Some(Err(
                    "array_filter(): Argument #1 ($array) must be of type array".into(),
                ));
            }
        },
        "array_values" => match &a0 {
            Value::Array(a) => Value::Array(list(a.iter().map(|(_, v)| v.clone()))),
            _ => {
                return Some(Err(
                    "array_values(): Argument #1 ($array) must be of type array".into(),
                ));
            }
        },
        "array_keys" => match &a0 {
            Value::Array(a) => Value::Array(list(a.iter().map(|(k, _)| key_value(k)))),
            _ => {
                return Some(Err(
                    "array_keys(): Argument #1 ($array) must be of type array".into(),
                ));
            }
        },
        "array_unique" => match &a0 {
            Value::Array(a) => {
                let mut seen: Vec<String> = Vec::new();
                let mut out = PhpArray::new();
                for (k, v) in a.iter() {
                    let t = strval(v);
                    if !seen.contains(&t) {
                        seen.push(t);
                        out.insert(k.clone(), v.clone());
                    }
                }
                Value::Array(out)
            }
            _ => {
                return Some(Err(
                    "array_unique(): Argument #1 ($array) must be of type array".into(),
                ));
            }
        },
        "implode" if args.len() == 2 => {
            let (glue, pieces) = match (&args[0], &args[1]) {
                (Value::Array(p), g) | (g, Value::Array(p)) => (strval(g), p.clone()),
                _ => {
                    return Some(Err(
                        "implode(): Argument #2 ($array) must be of type ?array".into(),
                    ));
                }
            };
            Value::str(
                &pieces
                    .iter()
                    .map(|(_, v)| strval(v))
                    .collect::<Vec<_>>()
                    .join(&glue),
            )
        }
        "nl2br" => Value::str(
            &text()
                .replace("\r\n", "<br />\r\n")
                .replace('\n', "<br />\n"),
        ),
        "html_entity_decode" if args.len() == 1 => {
            Value::str(&rupal_component::html::decode_entities(&text()))
        }
        "htmlspecialchars" if args.len() == 1 => {
            Value::str(&rupal_component::html::escape(&text()))
        }
        "is_numeric" => Value::Bool(match &a0 {
            Value::Int(_) | Value::Float(_) => true,
            Value::String(b) => numeric(b).is_some(),
            _ => false,
        }),
        "base64_encode" => Value::str(&base64(&bytes())),
        _ => return None,
    };
    Some(Ok(out))
}

/// `urlencode()`.
pub fn urlencode(b: &[u8]) -> String {
    let mut out = String::new();
    for &c in b {
        match c {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' => out.push(c as char),
            b' ' => out.push('+'),
            _ => out.push_str(&format!("%{c:02X}")),
        }
    }
    out
}

fn base64(b: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in b.chunks(3) {
        let n = match chunk.len() {
            3 => (u32::from(chunk[0]) << 16) | (u32::from(chunk[1]) << 8) | u32::from(chunk[2]),
            2 => (u32::from(chunk[0]) << 16) | (u32::from(chunk[1]) << 8),
            _ => u32::from(chunk[0]) << 16,
        };
        let idx = |shift: u32| T[((n >> shift) & 63) as usize] as char;
        out.push(idx(18));
        out.push(idx(12));
        out.push(if chunk.len() > 1 { idx(6) } else { '=' });
        out.push(if chunk.len() > 2 { idx(0) } else { '=' });
    }
    out
}

/// `strip_tags()` without allowed tags.
pub fn strip_tags(s: &str) -> String {
    let mut out = String::new();
    let mut in_tag = false;
    for c in s.chars() {
        match c {
            '<' => in_tag = true,
            '>' if in_tag => in_tag = false,
            c if !in_tag => out.push(c),
            _ => {}
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn variable_export_matches_php() {
        let mut a = PhpArray::new();
        a.insert("other", Value::Int(1));
        assert_eq!(
            variable_export(&Value::Array(a), ""),
            "[\n  'other' => 1,\n]"
        );
        assert_eq!(variable_export(&s("archived"), ""), "'archived'");
    }

    #[test]
    fn json_and_case() {
        let mut a = PhpArray::new();
        a.insert("one", Value::Int(1));
        a.insert("two", Value::Int(2));
        assert_eq!(json_encode(&Value::Array(a)), "{\"one\":1,\"two\":2}");
        assert_eq!(json_encode(&Value::Array(PhpArray::new())), "[]");
        assert_eq!(
            String::from_utf8(ascii_case("Crème Brûlée & Co".as_bytes(), true)).unwrap_or_default(),
            "CRèME BRûLéE & CO"
        );
        assert_eq!(mb_substr("creme_brulee_co", 0, Some(12)), "creme_brulee");
    }
}
