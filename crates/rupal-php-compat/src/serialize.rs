//! Writer for PHP `serialize()` data.

use std::io::Write as _;

use crate::value::{ArrayKey, PhpArray, Value};

/// Serializes a value in the PHP `serialize()` format.
///
/// The output is byte-equal to PHP 8.5 `serialize()` with the default
/// `serialize_precision = -1` for all values that [`crate::unserialize`]
/// produces from PHP output.
pub fn serialize(value: &Value) -> Vec<u8> {
    let mut out = Vec::new();
    write_value(&mut out, value);
    out
}

fn write_value(out: &mut Vec<u8>, value: &Value) {
    match value {
        Value::Null => out.extend_from_slice(b"N;"),
        Value::Bool(b) => out.extend_from_slice(if *b { b"b:1;" } else { b"b:0;" }),
        Value::Int(n) => write_int(out, b'i', *n),
        Value::Float(f) => {
            out.extend_from_slice(b"d:");
            out.extend_from_slice(format_php_float(*f).as_bytes());
            out.push(b';');
        }
        Value::String(s) => write_str(out, s),
        Value::Array(a) => {
            // `write!` into a Vec cannot fail.
            let _ = write!(out, "a:{}:", a.len());
            write_entries(out, a);
        }
        Value::Object(o) => {
            out.push(b'O');
            write_len_quoted(out, o.class.as_str().as_bytes());
            let _ = write!(out, ":{}:", o.props.len());
            write_entries(out, &o.props);
        }
        Value::Custom { class, data } => {
            out.push(b'C');
            write_len_quoted(out, class.as_str().as_bytes());
            let _ = write!(out, ":{}:{{", data.len());
            out.extend_from_slice(data);
            out.push(b'}');
        }
        Value::Enum { class, case } => {
            let raw = format!("{class}:{case}");
            out.push(b'E');
            write_len_quoted(out, raw.as_bytes());
            out.push(b';');
        }
        Value::Reference(n) => {
            let _ = write!(out, "R:{n};");
        }
        Value::ObjectReference(n) => {
            let _ = write!(out, "r:{n};");
        }
    }
}

fn write_int(out: &mut Vec<u8>, tag: u8, n: i64) {
    out.push(tag);
    let _ = write!(out, ":{n};");
}

fn write_len_quoted(out: &mut Vec<u8>, s: &[u8]) {
    let _ = write!(out, ":{}:\"", s.len());
    out.extend_from_slice(s);
    out.push(b'"');
}

fn write_str(out: &mut Vec<u8>, s: &[u8]) {
    out.push(b's');
    write_len_quoted(out, s);
    out.push(b';');
}

fn write_entries(out: &mut Vec<u8>, a: &PhpArray) {
    out.push(b'{');
    for (k, v) in a.iter() {
        match k {
            ArrayKey::Int(n) => write_int(out, b'i', *n),
            ArrayKey::Str(s) => write_str(out, s),
        }
        write_value(out, v);
    }
    out.push(b'}');
}

/// Formats a float like PHP `serialize()` and `var_export()` with
/// `serialize_precision = -1`.
///
/// PHP calls `zend_gcvt(value, 17, '.', 'E')` with the shortest round-trip
/// digits (`zend_dtoa` mode 0). The rules:
/// - exponent form when the decimal point position `decpt` is `< -3` or `> 17`:
///   `1.0E+17`, `1.5E-7`, `5.0E-324` (one digit, `.`, rest or `0`, `E`, sign, exponent);
/// - else plain form without a trailing `.0`: `100`, `0.1`, `0.0001`, `10000000000000000`;
/// - `-0`, `INF`, `-INF`, `NAN`.
pub fn format_php_float(f: f64) -> String {
    if f.is_nan() {
        return "NAN".to_owned();
    }
    if f.is_infinite() {
        return if f > 0.0 { "INF" } else { "-INF" }.to_owned();
    }
    let sign = if f.is_sign_negative() { "-" } else { "" };
    if f == 0.0 {
        return format!("{sign}0");
    }
    // Rust prints the shortest digits that round-trip, the same digits as
    // zend_dtoa mode 0. Format: `d[.ddd]e<exp>`.
    gcvt(sign, &format!("{:e}", f.abs()), 17)
}

/// PHP `(string) $float` (also `strval()`, string interpolation, and the
/// values that PDO's emulated prepares put into SQL text): `zend_gcvt()`
/// with `precision = 14` (php.ini default).
///
/// - 14 significant digits, correctly rounded (`0.1 + 0.2` is `0.3`,
///   `1767225600.1234567` is `1767225600.1235`), trailing zeros removed;
/// - exponent form when the decimal point position is `< -3` or `> 14`:
///   `1.0E+14`, `1.2345678901234E+14`, `1.0E-5`;
/// - `-0`, `INF`, `-INF`, `NAN`.
pub fn float_to_string(f: f64) -> String {
    if f.is_nan() {
        return "NAN".to_owned();
    }
    if f.is_infinite() {
        return if f > 0.0 { "INF" } else { "-INF" }.to_owned();
    }
    let sign = if f.is_sign_negative() { "-" } else { "" };
    if f == 0.0 {
        return format!("{sign}0");
    }
    // zend_dtoa mode 2 with 14 digits: Rust rounds the exact binary value
    // to 14 significant digits (ties to even, like dtoa).
    let sci = format!("{:.13e}", f.abs());
    let (mantissa, exp) = sci.split_once('e').unwrap_or((sci.as_str(), "0"));
    let digits = mantissa.trim_end_matches('0').trim_end_matches('.');
    gcvt(sign, &format!("{digits}e{exp}"), 14)
}

/// `zend_gcvt()` layout of `sci` (Rust `d[.ddd]e<exp>`) with `ndigit`
/// significant digits.
fn gcvt(sign: &str, sci: &str, ndigit: i32) -> String {
    let (mantissa, exp) = sci.split_once('e').unwrap_or((sci, "0"));
    let exp: i32 = exp.parse().unwrap_or(0);
    let digits: String = mantissa.chars().filter(char::is_ascii_digit).collect();
    let decpt = exp + 1;
    let mut s = String::with_capacity(digits.len() + 8);
    s.push_str(sign);
    if !(-3..=ndigit).contains(&decpt) {
        let (first, rest) = digits.split_at(1);
        s.push_str(first);
        s.push('.');
        s.push_str(if rest.is_empty() { "0" } else { rest });
        s.push('E');
        s.push(if exp < 0 { '-' } else { '+' });
        s.push_str(&exp.unsigned_abs().to_string());
    } else if decpt <= 0 {
        s.push_str("0.");
        for _ in 0..-decpt {
            s.push('0');
        }
        s.push_str(&digits);
    } else {
        let decpt = decpt.unsigned_abs() as usize;
        if digits.len() <= decpt {
            s.push_str(&digits);
            for _ in digits.len()..decpt {
                s.push('0');
            }
        } else {
            s.push_str(&digits[..decpt]);
            s.push('.');
            s.push_str(&digits[decpt..]);
        }
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn floats_like_php() {
        let cases = [
            (0.1, "0.1"),
            (1.0, "1"),
            (-0.0, "-0"),
            (100.0, "100"),
            (1e15, "1000000000000000"),
            (1e16, "10000000000000000"),
            (1e17, "1.0E+17"),
            (1e100, "1.0E+100"),
            (0.0001, "0.0001"),
            (0.00001, "1.0E-5"),
            (1.5e-7, "1.5E-7"),
            (5e-324, "5.0E-324"),
            (f64::MAX, "1.7976931348623157E+308"),
            (123_456_789_012_345_680.0, "1.2345678901234568E+17"),
            (123.456, "123.456"),
            (f64::INFINITY, "INF"),
            (f64::NEG_INFINITY, "-INF"),
            (f64::NAN, "NAN"),
        ];
        for (f, want) in cases {
            assert_eq!(format_php_float(f), want, "{f:?}");
        }
    }

    /// Golden: PHP 8.5 `(string) $float` and PDO MySQL's emulated prepare
    /// (`crates/rupal-database/tests/fixtures/emulated_prepares/`).
    #[test]
    fn float_to_string_like_php() {
        let cases = [
            (0.1 + 0.2, "0.3"),
            (1e15, "1.0E+15"),
            (1e14, "1.0E+14"),
            (123_456_789_012_345.0, "1.2345678901234E+14"),
            (12_345_678_901_234.5, "12345678901234"),
            (1_767_225_600.123, "1767225600.123"),
            (1_767_225_600.123_456_7, "1767225600.1235"),
            (0.0001, "0.0001"),
            (0.00001, "1.0E-5"),
            (-0.0, "-0"),
            (-1.5e-7, "-1.5E-7"),
            (1.0, "1"),
            (100.0, "100"),
            (3.0e300, "3.0E+300"),
            (2.5, "2.5"),
            (0.000_123_456_789_012_345_68, "0.00012345678901235"),
            (99_999_999_999_999.9, "1.0E+14"),
            (f64::INFINITY, "INF"),
            (f64::NEG_INFINITY, "-INF"),
            (f64::NAN, "NAN"),
        ];
        for (f, want) in cases {
            assert_eq!(float_to_string(f), want, "{f:?}");
        }
    }
}
