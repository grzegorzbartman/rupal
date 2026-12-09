//! PHP built-in functions that Symfony YAML uses, with PHP 8.5 semantics.
//!
//! All functions work on bytes, as PHP strings do.

use rupal_php_compat::ArrayKey;

/// The characters that PHP `trim()` removes by default.
fn is_trim_char(b: u8) -> bool {
    matches!(b, b' ' | b'\t' | b'\n' | b'\r' | 0 | 0x0b)
}

/// PHP `trim($s)`.
pub(crate) fn trim(s: &[u8]) -> &[u8] {
    rtrim(ltrim(s))
}

/// PHP `ltrim($s)`.
pub(crate) fn ltrim(s: &[u8]) -> &[u8] {
    let start = s.iter().position(|b| !is_trim_char(*b)).unwrap_or(s.len());
    &s[start..]
}

/// PHP `rtrim($s)`.
pub(crate) fn rtrim(s: &[u8]) -> &[u8] {
    let end = s
        .iter()
        .rposition(|b| !is_trim_char(*b))
        .map_or(0, |p| p + 1);
    &s[..end]
}

/// The string without one leading `+` or `-`.
pub(crate) fn unsigned(s: &[u8]) -> &[u8] {
    s.strip_prefix(b"+")
        .or_else(|| s.strip_prefix(b"-"))
        .unwrap_or(s)
}

/// PHP `trim($s, $chars)` for a set of ASCII characters.
pub(crate) fn trim_chars<'a>(s: &'a [u8], chars: &[u8]) -> &'a [u8] {
    let start = s.iter().position(|b| !chars.contains(b)).unwrap_or(s.len());
    let s = &s[start..];
    let end = s
        .iter()
        .rposition(|b| !chars.contains(b))
        .map_or(0, |p| p + 1);
    &s[..end]
}

/// PHP `ltrim($s, ' ')`.
pub(crate) fn ltrim_spaces(s: &[u8]) -> &[u8] {
    &s[strspn(s, b" ", 0)..]
}

/// PHP `rtrim($s, $chars)` for a set of ASCII characters.
pub(crate) fn trim_chars_end<'a>(s: &'a [u8], chars: &[u8]) -> &'a [u8] {
    let end = s
        .iter()
        .rposition(|b| !chars.contains(b))
        .map_or(0, |p| p + 1);
    &s[..end]
}

/// PHP `strspn($s, $chars, $offset)`.
pub(crate) fn strspn(s: &[u8], chars: &[u8], offset: usize) -> usize {
    s.get(offset..)
        .map_or(0, |t| t.iter().take_while(|b| chars.contains(b)).count())
}

/// PHP `strcspn($s, $chars, $offset)`.
pub(crate) fn strcspn(s: &[u8], chars: &[u8], offset: usize) -> usize {
    s.get(offset..)
        .map_or(0, |t| t.iter().take_while(|b| !chars.contains(b)).count())
}

/// PHP `substr($s, $start)` for a non-negative start: empty past the end.
pub(crate) fn substr(s: &[u8], start: usize) -> &[u8] {
    s.get(start..).unwrap_or(&[])
}

/// True if `needle` occurs in `s`.
pub(crate) fn contains(s: &[u8], needle: &[u8]) -> bool {
    find(s, needle).is_some()
}

/// The first position of `needle` in `s`.
pub(crate) fn find(s: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() {
        return Some(0);
    }
    s.windows(needle.len()).position(|w| w == needle)
}

/// PCRE `\s` without the `u` modifier (ASCII white space).
pub(crate) fn is_pcre_space(b: u8) -> bool {
    matches!(b, b' ' | b'\t' | b'\n' | b'\r' | 0x0b | 0x0c)
}

/// PHP `ctype_digit($s)` for a string (false for the empty string).
pub(crate) fn ctype_digit(s: &[u8]) -> bool {
    !s.is_empty() && s.iter().all(u8::is_ascii_digit)
}

/// PHP 8 `is_numeric($s)` for a string.
///
/// Leading white space (" \t\n\r\v\f"), an optional sign, digits with an
/// optional decimal point and an optional exponent, then trailing white space.
pub(crate) fn is_numeric(s: &[u8]) -> bool {
    let ws = |b: &u8| matches!(*b, b' ' | b'\t' | b'\n' | b'\r' | 0x0b | 0x0c);
    let mut i = s.iter().take_while(|b| ws(b)).count();
    if matches!(s.get(i), Some(b'+' | b'-')) {
        i += 1;
    }
    let int_digits = s[i..].iter().take_while(|b| b.is_ascii_digit()).count();
    i += int_digits;
    let mut frac_digits = 0;
    if s.get(i) == Some(&b'.') {
        frac_digits = s[i + 1..].iter().take_while(|b| b.is_ascii_digit()).count();
        if int_digits == 0 && frac_digits == 0 {
            return false;
        }
        i += 1 + frac_digits;
    }
    if int_digits == 0 && frac_digits == 0 {
        return false;
    }
    if matches!(s.get(i), Some(b'e' | b'E')) {
        let mut j = i + 1;
        if matches!(s.get(j), Some(b'+' | b'-')) {
            j += 1;
        }
        let exp_digits = s
            .get(j..)
            .map_or(0, |t| t.iter().take_while(|b| b.is_ascii_digit()).count());
        if exp_digits > 0 {
            i = j + exp_digits;
        }
    }
    s[i..].iter().all(ws)
}

/// PHP `(float) $s` for a string that is numeric (Rust parses the same set after trimming).
pub(crate) fn to_float(s: &[u8]) -> f64 {
    let t = trim(s);
    std::str::from_utf8(t)
        .ok()
        .and_then(|t| t.parse::<f64>().ok())
        .unwrap_or(0.0)
}

/// An integer or a float, as PHP `hexdec()` and `octdec()` return.
pub(crate) enum IntOrFloat {
    Int(i64),
    Float(f64),
}

/// PHP `hexdec()` / `octdec()`: ignores invalid digits, returns a float on overflow.
pub(crate) fn base_dec(s: &[u8], base: u32) -> IntOrFloat {
    let mut int: i64 = 0;
    let mut float: Option<f64> = None;
    for b in s {
        let Some(d) = char::from(*b).to_digit(base) else {
            continue;
        };
        match float {
            Some(f) => float = Some(f * f64::from(base) + f64::from(d)),
            None => match int
                .checked_mul(i64::from(base))
                .and_then(|n| n.checked_add(i64::from(d)))
            {
                Some(n) => int = n,
                // i64 to f64 is the PHP conversion here.
                #[allow(clippy::cast_precision_loss)]
                None => float = Some(int as f64 * f64::from(base) + f64::from(d)),
            },
        }
    }
    match float {
        Some(f) => IntOrFloat::Float(f),
        None => IntOrFloat::Int(int),
    }
}

/// The key that PHP uses for `$array[$string]`: a canonical decimal integer
/// string in the `i64` range becomes an int key.
pub(crate) fn array_key(s: &[u8]) -> ArrayKey {
    let digits = s.strip_prefix(b"-").unwrap_or(s);
    let canonical = ctype_digit(digits)
        && (digits == b"0" && s.len() == 1 || digits[0] != b'0')
        && digits.len() <= 19;
    if canonical
        && let Some(n) = std::str::from_utf8(s)
            .ok()
            .and_then(|t| t.parse::<i64>().ok())
    {
        return ArrayKey::Int(n);
    }
    ArrayKey::Str(s.to_vec())
}

/// PHP `(string) $float` with the default `precision = 14` (`%.14G` with PHP's own `php_gcvt`).
pub(crate) fn float_to_string(f: f64) -> String {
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
    const PRECISION: i32 = 14;
    let sci = format!("{:.*e}", (PRECISION - 1) as usize, f.abs());
    let (mantissa, exp) = sci.split_once('e').unwrap_or((sci.as_str(), "0"));
    let exp: i32 = exp.parse().unwrap_or(0);
    let mut digits: String = mantissa.chars().filter(char::is_ascii_digit).collect();
    while digits.len() > 1 && digits.ends_with('0') {
        digits.pop();
    }
    let decpt = exp + 1;
    let mut s = String::with_capacity(digits.len() + 8);
    s.push_str(sign);
    if !(-3..=PRECISION).contains(&decpt) {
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

/// The parts of a YAML timestamp (`Inline::getTimestampRegex()`).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Timestamp {
    pub year: i64,
    pub month: i64,
    pub day: i64,
    /// Hour, minute, second, fraction digits and offset in seconds, if the time part is present.
    pub time: Option<(i64, i64, i64, Vec<u8>, i64)>,
    /// The time follows a `T` and has a `.fraction` (timelib then rejects month 0).
    pub iso_fraction: bool,
}

fn take_digits(s: &[u8], i: &mut usize, min: usize, max: usize) -> Option<i64> {
    let n = s[*i..]
        .iter()
        .take(max)
        .take_while(|b| b.is_ascii_digit())
        .count();
    if n < min {
        return None;
    }
    let v = s[*i..*i + n]
        .iter()
        .fold(0i64, |acc, b| acc * 10 + i64::from(b - b'0'));
    *i += n;
    Some(v)
}

/// Matches the Symfony timestamp regex. `$` also matches before a final "\n".
pub(crate) fn match_timestamp(s: &[u8]) -> Option<Timestamp> {
    let s = s.strip_suffix(b"\n").unwrap_or(s);
    let mut i = 0;
    let year = take_digits(s, &mut i, 4, 4)?;
    let sep = |i: &mut usize, c: u8| -> Option<()> { (s.get(*i) == Some(&c)).then(|| *i += 1) };
    sep(&mut i, b'-')?;
    let month = take_digits(s, &mut i, 1, 2)?;
    sep(&mut i, b'-')?;
    let day = take_digits(s, &mut i, 1, 2)?;
    if i == s.len() {
        return Some(Timestamp {
            year,
            month,
            day,
            time: None,
            iso_fraction: false,
        });
    }
    let mut iso = false;
    match s.get(i) {
        Some(b'T' | b't') => {
            iso = true;
            i += 1;
        }
        Some(b' ' | b'\t') => i += strspn(s, b" \t", i),
        _ => return None,
    }
    let hour = take_digits(s, &mut i, 1, 2)?;
    sep(&mut i, b':')?;
    let minute = take_digits(s, &mut i, 2, 2)?;
    sep(&mut i, b':')?;
    let second = take_digits(s, &mut i, 2, 2)?;
    let mut fraction = Vec::new();
    let has_fraction = s.get(i) == Some(&b'.');
    if s.get(i) == Some(&b'.') {
        let n = strspn(s, b"0123456789", i + 1);
        fraction = s[i + 1..i + 1 + n].to_vec();
        i += 1 + n;
    }
    let mut offset = 0;
    if i < s.len() {
        i += strspn(s, b" \t", i);
        match s.get(i) {
            Some(b'Z') => i += 1,
            Some(&c @ (b'+' | b'-')) => {
                i += 1;
                let h = take_digits(s, &mut i, 1, 2)?;
                let mut m = 0;
                if s.get(i) == Some(&b':') {
                    i += 1;
                    m = take_digits(s, &mut i, 2, 2)?;
                }
                offset = (h * 3600 + m * 60) * if c == b'-' { -1 } else { 1 };
            }
            _ => return None,
        }
    }
    (i == s.len()).then_some(Timestamp {
        year,
        month,
        day,
        time: Some((hour, minute, second, fraction, offset)),
        iso_fraction: iso && has_fraction,
    })
}

/// Days since 1970-01-01 of a proleptic Gregorian date (month and day can overflow).
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

impl Timestamp {
    /// The Unix time and the microseconds, as PHP `DateTimeImmutable($s, UTC)` gives them.
    /// `None` when PHP would reject the date.
    pub(crate) fn unix(&self) -> Option<(i64, i64)> {
        // PHP DateTimeImmutable accepts month 0 and day 0 (they overflow backwards).
        // timelib rejects month 0 in the ISO form with a fraction (`1970-0-01T10:00:00.5`).
        if self.month > 12 || self.day > 31 || (self.month == 0 && self.iso_fraction) {
            return None;
        }
        let days = days_from_civil(self.year, self.month, 1) + self.day - 1;
        let (h, mi, sec, frac, off) = match &self.time {
            Some((h, mi, sec, frac, off)) => (*h, *mi, *sec, frac.as_slice(), *off),
            None => (0, 0, 0, &[][..], 0),
        };
        if h > 24 || mi > 59 || sec > 60 {
            return None;
        }
        let mut micro = 0i64;
        for k in 0..6 {
            micro = micro * 10 + frac.get(k).map_or(0, |b| i64::from(b - b'0'));
        }
        Some((days * 86_400 + h * 3600 + mi * 60 + sec - off, micro))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numeric_strings() {
        for s in ["1", " 1", "1 ", "1.", ".5", "1e3", "-1.5E-3", "+1", "0x"] {
            assert_eq!(is_numeric(s.as_bytes()), s != "0x", "{s}");
        }
        for s in ["", ".", "1e", "e1", "+", "1_0", "0x1F", "1 1"] {
            assert!(!is_numeric(s.as_bytes()), "{s}");
        }
    }

    #[test]
    fn float_strings() {
        assert_eq!(float_to_string(0.1), "0.1");
        assert_eq!(float_to_string(1.0 / 3.0), "0.33333333333333");
        assert_eq!(float_to_string(1e15), "1.0E+15");
        assert_eq!(float_to_string(1e14), "1.0E+14");
        assert_eq!(float_to_string(1e13), "10000000000000");
        assert_eq!(float_to_string(0.0001), "0.0001");
        assert_eq!(float_to_string(0.00001), "1.0E-5");
        assert_eq!(float_to_string(-0.0), "-0");
    }

    #[test]
    fn keys() {
        assert_eq!(array_key(b"1"), ArrayKey::Int(1));
        assert_eq!(array_key(b"-1"), ArrayKey::Int(-1));
        assert_eq!(array_key(b"0"), ArrayKey::Int(0));
        assert_eq!(array_key(b"-0"), ArrayKey::str("-0"));
        assert_eq!(array_key(b"01"), ArrayKey::str("01"));
        assert_eq!(
            array_key(b"9223372036854775808"),
            ArrayKey::str("9223372036854775808")
        );
    }
}
