//! Rupal port of the Drupal core module `serialization`, read side:
//! the normalizers of primitive typed data that
//! JSON:API's field item normalizer delegates to.
//!
//! - `PrimitiveDataNormalizer`: `boolean`, `integer`, `float` and string
//!   types are cast like PHP's `getCastedValue()` (JSON:API returns typed
//!   values: `true`, `1`, not `"1"`).
//! - `TimestampNormalizer`: a `timestamp` value is RFC 3339
//!   (`Y-m-d\TH:i:sP`) in **UTC** (`getNormalizationTimezone()` returns
//!   UTC, not the site time zone).
//! - [`xml`]: the `xml` encoder and decoder (Symfony's `XmlEncoder`).

rupal_hook::module!("serialization");

pub mod help;
pub mod xml;

use rupal_database::Value as DbValue;
use rupal_php_compat::Value;

// `serialization.exception.default` (`DefaultExceptionSubscriber`): the HTTP exceptions of a request in a format of
// the serializer's encoders (`json`, `xml`) as `['message' => ...]` in that
// format.
inventory::submit! {
    rupal_page::exception_format::ExceptionEncoder {
        module: "serialization",
        format: "json",
        content_type: "application/json",
        encode: encode_json,
    }
}

inventory::submit! {
    rupal_page::exception_format::ExceptionEncoder {
        module: "serialization",
        format: "xml",
        content_type: xml::CONTENT_TYPE,
        encode: encode_xml,
    }
}

/// serialization's `JsonEncoder`: `Json::encode()`'s flags.
fn encode_json(data: &Value) -> Result<String, String> {
    Ok(rupal_page::json::encode(data))
}

/// serialization's `XmlEncoder`.
fn encode_xml(data: &Value) -> Result<String, String> {
    xml::encode(data).map_err(|e| e.0)
}

/// `TimestampNormalizer::normalize()`: `2026-01-01T00:00:00+00:00`.
#[must_use]
pub fn timestamp_rfc3339(timestamp: i64) -> String {
    let days = timestamp.div_euclid(86_400);
    let secs = timestamp.rem_euclid(86_400);
    let (y, m, d) = civil_from_days(days);
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}+00:00",
        secs / 3600,
        (secs % 3600) / 60,
        secs % 60
    )
}

/// Howard Hinnant's `civil_from_days` (proleptic Gregorian calendar).
fn civil_from_days(z: i64) -> (i64, i64, i64) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (if m <= 2 { y + 1 } else { y }, m, d)
}

fn as_i64(v: &DbValue) -> Option<i64> {
    match v {
        DbValue::Int(i) => Some(*i),
        DbValue::Float(f) => Some(*f as i64),
        DbValue::Str(s) => s.trim().parse().ok(),
        DbValue::Bytes(b) => std::str::from_utf8(b).ok()?.trim().parse().ok(),
        DbValue::Null => None,
    }
}

fn as_text(v: &DbValue) -> Option<String> {
    match v {
        DbValue::Null => None,
        DbValue::Bytes(b) => Some(String::from_utf8_lossy(b).into_owned()),
        other => other.to_php_string(),
    }
}

/// The normalized value of one stored property of a typed data type
/// (`PrimitiveDataNormalizer`, `TimestampNormalizer`). `NULL` stays `null`.
#[must_use]
pub fn normalize_primitive(data_type: &str, value: &DbValue) -> Value {
    if matches!(value, DbValue::Null) {
        return Value::Null;
    }
    match data_type {
        "boolean" => Value::Bool(as_i64(value).is_some_and(|i| i != 0)),
        "integer" => as_i64(value).map_or(Value::Null, Value::Int),
        "float" => match value {
            DbValue::Float(f) => Value::Float(*f),
            other => as_text(other)
                .and_then(|s| s.trim().parse::<f64>().ok())
                .map_or(Value::Null, Value::Float),
        },
        "timestamp" => as_i64(value).map_or(Value::Null, |t| Value::str(&timestamp_rfc3339(t))),
        _ => as_text(value).map_or(Value::Null, |s| Value::str(&s)),
    }
}

// Update registrations of the module.
mod updates;

#[cfg(test)]
mod tests {
    use super::*;

    /// Golden values from PHP 8.5 `gmdate('Y-m-d\TH:i:sP', ...)` with
    /// `+00:00` (TimestampNormalizer, jsonapi scratch site responses).
    #[test]
    fn timestamps() {
        assert_eq!(timestamp_rfc3339(0), "1970-01-01T00:00:00+00:00");
        assert_eq!(
            timestamp_rfc3339(1_767_225_600),
            "2026-01-01T00:00:00+00:00"
        );
        assert_eq!(
            timestamp_rfc3339(1_767_100_000),
            "2025-12-30T13:06:40+00:00"
        );
        assert_eq!(
            timestamp_rfc3339(1_767_000_000),
            "2025-12-29T09:20:00+00:00"
        );
        assert_eq!(timestamp_rfc3339(951_782_400), "2000-02-29T00:00:00+00:00");
    }

    #[test]
    fn casts() {
        assert_eq!(
            normalize_primitive("boolean", &DbValue::Str("1".into())),
            Value::Bool(true)
        );
        assert_eq!(
            normalize_primitive("integer", &DbValue::Str("70".into())),
            Value::Int(70)
        );
        assert_eq!(normalize_primitive("string", &DbValue::Null), Value::Null);
    }
}
