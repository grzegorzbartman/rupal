//! PHP value semantics that TypedData and the validators need: casts,
//! `is_numeric()`, `filter_var()`, Symfony `formatValue()`, the Drupal
//! translator (`DrupalTranslator` + `FormattableMarkup`), `preg_match()`.
//!
//! The same rules exist in `rupal-config` (`schema/validate.rs`), written
//! before this crate. `rupal-config` should switch to these functions (see
//! `docs/guides/entity-typed-data.md`).

use std::sync::LazyLock;

use regex::Regex;
use rupal_component::html::escape;
use rupal_php_compat::{ArrayKey, PhpArray, Value, format_php_float};

static NUMERIC: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"^[+-]?([0-9]+(\.[0-9]*)?|\.[0-9]+)([eE][+-]?[0-9]+)?$").ok());
static LEADING_NUMBER: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"^[+-]?([0-9]+(\.[0-9]*)?|\.[0-9]+)([eE][+-]?[0-9]+)?").ok());
static INT: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(r"^[+-]?(0|[1-9][0-9]*)$").ok());

const WS: [char; 6] = [' ', '\t', '\n', '\r', '\x0b', '\x0c'];

/// `(string) $float` in PHP 8 (shortest round trip, `-0`, `1.0E+20`).
#[must_use]
pub fn float_to_string(f: f64) -> String {
    let s = format_php_float(f);
    s.strip_suffix(".0").map(str::to_string).unwrap_or(s)
}

/// PHP `(string)` of a scalar. `None` for objects; arrays give `"Array"`
/// (PHP warns).
#[must_use]
pub fn to_string(v: &Value) -> Option<String> {
    Some(match v {
        Value::Null => String::new(),
        Value::Bool(b) => if *b { "1" } else { "" }.to_string(),
        Value::Int(i) => i.to_string(),
        Value::Float(f) => float_to_string(*f),
        Value::String(s) => String::from_utf8_lossy(s).into_owned(),
        Value::Array(_) => "Array".to_string(),
        _ => return None,
    })
}

/// PHP `(bool)`.
#[must_use]
pub fn to_bool(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Int(i) => *i != 0,
        Value::Float(f) => *f != 0.0,
        Value::String(s) => !(s.is_empty() || s == b"0"),
        Value::Array(a) => !a.is_empty(),
        _ => true,
    }
}

/// PHP `(int) "<string>"`: leading whitespace, then the longest numeric
/// prefix (an integer, or a float such as `1e3` that is truncated).
#[must_use]
pub fn string_to_int(s: &str) -> i64 {
    let t = s.trim_start_matches(WS);
    let Some(m) = LEADING_NUMBER.as_ref().and_then(|re| re.find(t)) else {
        return 0;
    };
    let text = m.as_str();
    if let Ok(i) = text.parse::<i64>() {
        return i;
    }
    match text.parse::<f64>() {
        Ok(f) => float_to_int(f),
        _ => 0,
    }
}

/// PHP 8 `(int) $float` on 64-bit (`zend_dval_to_lval`): truncation;
/// out-of-range finite values wrap modulo 2^64; NaN and infinities give 0.
#[must_use]
#[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)]
pub fn float_to_int(f: f64) -> i64 {
    if !f.is_finite() {
        return 0;
    }
    if (-9.223_372_036_854_776e18..9.223_372_036_854_776e18).contains(&f) {
        return f as i64;
    }
    let two64 = 18_446_744_073_709_551_616.0_f64;
    let mut dmod = f.trunc() % two64;
    if dmod < 0.0 {
        // We're going to make this number positive; call ourselves recursively
        // if the result is -zend_long_MIN (PHP comment).
        dmod += two64;
    }
    if dmod > 9.223_372_036_854_776e18 {
        dmod -= two64;
    }
    dmod as i64
}

/// PHP `(int)`.
#[must_use]
pub fn to_int(v: &Value) -> i64 {
    match v {
        Value::Null => 0,
        Value::Bool(b) => i64::from(*b),
        Value::Int(i) => *i,
        Value::Float(f) => float_to_int(*f),
        Value::String(s) => string_to_int(&String::from_utf8_lossy(s)),
        Value::Array(a) => i64::from(!a.is_empty()),
        _ => 1,
    }
}

/// PHP `(float) "<string>"`: the longest numeric prefix, or 0.
#[must_use]
pub fn string_to_float(s: &str) -> f64 {
    let t = s.trim_start_matches(WS);
    LEADING_NUMBER
        .as_ref()
        .and_then(|re| re.find(t))
        .and_then(|m| m.as_str().parse().ok())
        .unwrap_or(0.0)
}

/// PHP `(float)`.
#[must_use]
#[allow(clippy::cast_precision_loss)]
pub fn to_float(v: &Value) -> f64 {
    match v {
        Value::Null => 0.0,
        Value::Bool(b) => f64::from(u8::from(*b)),
        Value::Int(i) => *i as f64,
        Value::Float(f) => *f,
        Value::String(s) => string_to_float(&String::from_utf8_lossy(s)),
        Value::Array(a) => f64::from(u8::from(!a.is_empty())),
        _ => 1.0,
    }
}

/// `is_numeric()` and the number.
#[must_use]
#[allow(clippy::cast_precision_loss)]
pub fn numeric(v: &Value) -> Option<f64> {
    match v {
        Value::Int(i) => Some(*i as f64),
        Value::Float(f) => Some(*f),
        Value::String(s) => {
            let t = std::str::from_utf8(s).ok()?;
            let t = t.trim_start_matches(WS).trim_end_matches(WS);
            if NUMERIC.as_ref()?.is_match(t) {
                t.parse().ok()
            } else {
                None
            }
        }
        _ => None,
    }
}

/// `get_debug_type()`.
#[must_use]
pub fn debug_type(v: &Value) -> &'static str {
    match v {
        Value::Null => "null",
        Value::Bool(_) => "bool",
        Value::Int(_) => "int",
        Value::Float(_) => "float",
        Value::String(_) => "string",
        Value::Array(_) => "array",
        _ => "object",
    }
}

/// Symfony `ConstraintValidator::formatValue()` (no flags).
#[must_use]
pub fn format_value(v: &Value) -> String {
    match v {
        Value::Null => "null".into(),
        Value::Bool(true) => "true".into(),
        Value::Bool(false) => "false".into(),
        Value::Int(i) => i.to_string(),
        Value::Float(f) => float_to_string(*f),
        Value::String(s) => format!("\"{}\"", String::from_utf8_lossy(s)),
        Value::Array(_) => "array".into(),
        _ => "object".into(),
    }
}

/// A scalar as `(string)` for validators that take strings (Symfony:
/// `is_scalar() || Stringable`), or `None` for arrays and objects.
#[must_use]
pub fn scalar_string(v: &Value) -> Option<String> {
    match v {
        Value::Bool(_) | Value::Int(_) | Value::Float(_) | Value::String(_) | Value::Null => {
            to_string(v)
        }
        _ => None,
    }
}

fn filter_text(v: &Value) -> Option<String> {
    match v {
        Value::Bool(true) => Some("1".into()),
        Value::Bool(false) => Some(String::new()),
        Value::Int(_) | Value::Float(_) | Value::String(_) => to_string(v),
        _ => None,
    }
}

fn filter_trim(s: &str) -> &str {
    s.trim_matches([' ', '\t', '\n', '\r', '\x0b'])
}

/// `filter_var($v, FILTER_VALIDATE_INT) !== FALSE`.
#[must_use]
pub fn filter_int(v: &Value) -> bool {
    if let Value::Int(_) = v {
        return true;
    }
    let Some(text) = filter_text(v) else {
        return false;
    };
    let t = filter_trim(&text);
    INT.as_ref().is_some_and(|re| re.is_match(t)) && t.parse::<i64>().is_ok()
}

/// `filter_var($v, FILTER_VALIDATE_FLOAT) !== FALSE`.
#[must_use]
pub fn filter_float(v: &Value) -> bool {
    if let Value::Int(_) | Value::Float(_) = v {
        return true;
    }
    let Some(text) = filter_text(v) else {
        return false;
    };
    let t = filter_trim(&text);
    NUMERIC.as_ref().is_some_and(|re| re.is_match(t))
}

/// `filter_var($v, FILTER_VALIDATE_BOOLEAN, FILTER_NULL_ON_FAILURE) !== NULL`
/// as `PrimitiveTypeConstraintValidator` uses it for booleans.
#[must_use]
pub fn filter_bool(v: &Value) -> bool {
    match v {
        Value::Bool(_) | Value::Null => true,
        Value::Int(_) | Value::Float(_) | Value::String(_) => {
            let t = filter_text(v).unwrap_or_default();
            let t = filter_trim(&t).to_ascii_lowercase();
            matches!(
                t.as_str(),
                "1" | "true" | "on" | "yes" | "0" | "false" | "off" | "no" | ""
            )
        }
        _ => false,
    }
}

/// `parse_url($value, PHP_URL_SCHEME)` is not NULL/FALSE.
#[must_use]
pub fn uri_has_scheme(s: &str) -> bool {
    let Some(colon) = s.find(':') else {
        return false;
    };
    let scheme = &s[..colon];
    if scheme.is_empty()
        || !scheme
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
    {
        return false;
    }
    // parse_url() treats "host:port" with a numeric port as a host, not a scheme.
    let rest = &s[colon + 1..];
    let port_digits = rest.chars().take_while(char::is_ascii_digit).count();
    !(port_digits > 0 && (port_digits == rest.len() || rest[port_digits..].starts_with('/')))
}

/// Symfony `UuidValidator` (strict mode, all versions).
#[must_use]
pub fn uuid_strict_valid(s: &str) -> bool {
    let b = s.as_bytes();
    if b.len() != 36 {
        return false;
    }
    for (i, c) in b.iter().enumerate() {
        let ok = match i {
            8 | 13 | 18 | 23 => *c == b'-',
            _ => c.is_ascii_hexdigit(),
        };
        if !ok {
            return false;
        }
    }
    (b'1'..=b'8').contains(&b[14]) && matches!(b[19], b'8' | b'9' | b'a' | b'b' | b'A' | b'B')
}

/// Egulias `EmailValidator` with `RFCValidation` (Drupal `EmailValidator`),
/// simplified: one `@`, a dot-atom local part and a hostname.
#[must_use]
pub fn email_valid(s: &str) -> bool {
    let Some((local, domain)) = s.rsplit_once('@') else {
        return false;
    };
    if local.is_empty() || domain.is_empty() || local.len() > 64 {
        return false;
    }
    let atom_ok = |part: &str| {
        !part.is_empty()
            && part
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "!#$%&'*+/=?^_`{|}~-".contains(c))
    };
    local.split('.').all(atom_ok)
        && domain.split('.').all(|l| {
            !l.is_empty()
                && l.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
                && !l.starts_with('-')
        })
}

/// `preg_match()` for simple PCRE patterns (delimiters and the `i`, `s`, `m`,
/// `x`, `u`, `D` flags). `None` if the pattern is not supported.
#[must_use]
pub fn preg_match(pattern: &str, subject: &str) -> Option<bool> {
    let delimiter = pattern.chars().next()?;
    let end = pattern.rfind(delimiter)?;
    if end == 0 {
        return None;
    }
    let body = &pattern[delimiter.len_utf8()..end];
    let flags = &pattern[end + delimiter.len_utf8()..];
    let mut prefix = String::new();
    for f in flags.chars() {
        match f {
            'u' | 'D' => {}
            'i' => prefix.push_str("(?i)"),
            's' => prefix.push_str("(?s)"),
            'm' => prefix.push_str("(?m)"),
            'x' => prefix.push_str("(?x)"),
            _ => return None,
        }
    }
    // PCRE `$` also matches before a final newline (no `D` flag).
    let body = if !flags.contains('D') && body.ends_with('$') && !body.ends_with("\\$") {
        format!("{}(?:\\n)?\\z", &body[..body.len() - 1])
    } else {
        body.to_string()
    };
    let re = fancy_regex::Regex::new(&format!("{prefix}{body}")).ok()?;
    re.is_match(subject).ok()
}

/// PHP `strtr($input, $pairs)`: longest match first, no rescans.
#[must_use]
pub fn strtr(input: &str, pairs: &[(String, String)]) -> String {
    let mut out = String::with_capacity(input.len());
    let mut i = 0;
    while i < input.len() {
        let rest = &input[i..];
        let best = pairs
            .iter()
            .filter(|(k, _)| !k.is_empty() && rest.starts_with(k.as_str()))
            .max_by_key(|(k, _)| k.len());
        if let Some((k, v)) = best {
            out.push_str(v);
            i += k.len();
        } else if let Some(ch) = rest.chars().next() {
            out.push(ch);
            i += ch.len_utf8();
        } else {
            break;
        }
    }
    out
}

/// `DrupalTranslator::trans()` + `FormattableMarkup::placeholderFormat()`:
/// Symfony parameters `{{ x }}` become `%x`; a template with `|` is plural
/// (`formatPlural()` with `plural`); `%x` is wrapped in
/// `<em class="placeholder">`, `@x` and `:x` are escaped.
#[must_use]
pub fn translate(template: &str, params: &[(&str, String)], plural: Option<i64>) -> String {
    let mut template = template.to_string();
    let mut pairs: Vec<(String, String)> = params
        .iter()
        .map(|(key, value)| {
            let key = key
                .strip_prefix("{{ ")
                .and_then(|k| k.strip_suffix(" }}"))
                .map_or_else(|| (*key).to_string(), |inner| format!("%{inner}"));
            (key, value.clone())
        })
        .collect();
    if let Some(count) = plural
        && let Some((one, many)) = template.split_once('|')
    {
        template = if count == 1 { one } else { many }.to_string();
        pairs.push(("@count".into(), count.to_string()));
    }
    let formatted: Vec<(String, String)> = pairs
        .into_iter()
        .filter_map(|(k, v)| {
            let replacement = match k.chars().next()? {
                '@' | ':' => escape(&v),
                '%' => format!("<em class=\"placeholder\">{}</em>", escape(&v)),
                _ => return None,
            };
            Some((k, replacement))
        })
        .collect();
    strtr(&template, &formatted)
}

/// True if a PHP array is a list (keys 0..n-1 in order).
#[must_use]
pub fn is_list(a: &PhpArray) -> bool {
    a.iter()
        .enumerate()
        .all(|(i, (k, _))| matches!(k, ArrayKey::Int(n) if usize::try_from(*n).ok() == Some(i)))
}

/// `json_encode()` of a PHP value (lists become JSON arrays, other arrays
/// objects; non-UTF-8 strings are replaced lossily). For golden fixtures.
#[must_use]
pub fn to_json(v: &Value) -> serde_json::Value {
    use serde_json::Value as J;
    match v {
        Value::Null => J::Null,
        Value::Bool(b) => J::Bool(*b),
        Value::Int(i) => J::from(*i),
        Value::Float(f) => serde_json::Number::from_f64(*f).map_or(J::Null, J::Number),
        Value::String(s) => J::String(String::from_utf8_lossy(s).into_owned()),
        Value::Array(a) => {
            if is_list(a) {
                J::Array(a.iter().map(|(_, x)| to_json(x)).collect())
            } else {
                J::Object(
                    a.iter()
                        .map(|(k, x)| {
                            (
                                String::from_utf8_lossy(&k.to_php_string()).into_owned(),
                                to_json(x),
                            )
                        })
                        .collect(),
                )
            }
        }
        _ => J::Null,
    }
}

/// A PHP value from JSON (`json_decode($json, TRUE)`): objects become
/// string-keyed arrays (numeric string keys become integer keys, as in PHP).
#[must_use]
pub fn from_json(v: &serde_json::Value) -> Value {
    use serde_json::Value as J;
    match v {
        J::Null => Value::Null,
        J::Bool(b) => Value::Bool(*b),
        J::Number(n) => n
            .as_i64()
            .map_or_else(|| Value::Float(n.as_f64().unwrap_or(0.0)), Value::Int),
        J::String(s) => Value::str(s),
        J::Array(items) => {
            let mut a = PhpArray::new();
            for item in items {
                a.push(from_json(item));
            }
            Value::Array(a)
        }
        J::Object(map) => {
            let mut a = PhpArray::new();
            for (k, x) in map {
                a.insert(ArrayKey::php(k.as_bytes()), from_json(x));
            }
            Value::Array(a)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn translate_formats_placeholders() {
        assert_eq!(
            translate(
                "This value is too long. It should have %limit character or less.|This value is too long. It should have %limit characters or less.",
                &[("{{ limit }}", "5".into())],
                Some(5)
            ),
            "This value is too long. It should have <em class=\"placeholder\">5</em> characters or less."
        );
    }

    #[test]
    fn casts() {
        assert_eq!(string_to_int(" 12abc"), 12);
        assert_eq!(string_to_int("1e3"), 1000);
        assert_eq!(to_string(&Value::Float(1e20)).as_deref(), Some("1.0E+20"));
        assert_eq!(to_string(&Value::Bool(false)).as_deref(), Some(""));
    }
}
