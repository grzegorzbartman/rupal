//! Ports of the PHP built-in functions that the utilities use:
//! `rawurlencode()`, `urldecode()`, `parse_str()`, `parse_url()`, string
//! conversion of scalars and loose string comparison.

use rupal_php_compat::{ArrayKey, PhpArray, Value};

/// PHP `rawurlencode()` (RFC 3986): all bytes except `A-Z a-z 0-9 - _ . ~`
/// become `%XX` (uppercase hex).
pub fn rawurlencode(s: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let mut out = String::with_capacity(s.len());
    for &b in s {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(char::from(b));
        } else {
            out.push('%');
            out.push(char::from(HEX[usize::from(b >> 4)]));
            out.push(char::from(HEX[usize::from(b & 15)]));
        }
    }
    out
}

/// PHP `urldecode()`: `+` is a space, `%XX` with two hex digits is a byte,
/// anything else stays.
pub fn urldecode(s: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(s.len());
    let mut i = 0;
    while i < s.len() {
        match s[i] {
            b'+' => out.push(b' '),
            b'%' if i + 2 < s.len() && hex(s[i + 1]).is_some() && hex(s[i + 2]).is_some() => {
                let (h, l) = (hex(s[i + 1]).unwrap_or(0), hex(s[i + 2]).unwrap_or(0));
                out.push(h * 16 + l);
                i += 2;
            }
            b => out.push(b),
        }
        i += 1;
    }
    out
}

fn hex(b: u8) -> Option<u8> {
    char::from(b)
        .to_digit(16)
        .and_then(|d| u8::try_from(d).ok())
}

/// The bytes before the first NUL (C string functions in PHP's C code).
fn c_str(s: &[u8]) -> &[u8] {
    match s.iter().position(|b| *b == 0) {
        Some(n) => &s[..n],
        None => s,
    }
}

/// PHP `max_input_nesting_level` default.
const MAX_INPUT_NESTING_LEVEL: usize = 64;

/// Symfony `Request::normalizeQueryString()` (the query of
/// `Request::getUri()`, the `location` of `watchdog` rows): the parsed
/// query with its top-level keys sorted (`ksort()`), built again by
/// `http_build_query(..., PHP_QUERY_RFC3986)` (`/` and `?` encoded).
#[must_use]
pub fn normalize_query_string(qs: &str) -> String {
    if qs.is_empty() {
        return String::new();
    }
    let parsed = parse_str(qs.as_bytes());
    let mut entries: Vec<(&ArrayKey, &Value)> = parsed.iter().map(|(k, v)| (k, v)).collect();
    entries.sort_by(|a, b| match (a.0, b.0) {
        (ArrayKey::Int(x), ArrayKey::Int(y)) => x.cmp(y),
        (x, y) => x.to_php_string().cmp(&y.to_php_string()),
    });
    fn build(out: &mut Vec<String>, name: &str, v: &Value) {
        match v {
            Value::Array(a) => {
                for (k, inner) in a.iter() {
                    let key = rawurlencode(&k.to_php_string());
                    build(out, &format!("{name}%5B{key}%5D"), inner);
                }
            }
            Value::String(s) => out.push(format!("{name}={}", rawurlencode(s))),
            Value::Int(i) => out.push(format!("{name}={i}")),
            // parse_str() gives strings and arrays only.
            _ => {}
        }
    }
    let mut out = Vec::new();
    for (k, v) in entries {
        build(&mut out, &rawurlencode(&k.to_php_string()), v);
    }
    out.join("&")
}

/// PHP `max_input_vars` default (php.ini). PHP added this limit against
/// hash collision denial of service; Rupal needs it as much: a
/// [`PhpArray`] insert is linear, so a body with a million variables
/// would take minutes.
pub const MAX_INPUT_VARS: usize = 1000;

/// PHP `parse_str($query, $result)` and the query string of a request
/// (`$_GET`): port of `php_default_treat_data()` and
/// `php_register_variable_ex()` (`main/php_variables.c`).
///
/// At most [`MAX_INPUT_VARS`] variables: PHP counts each non-empty token
/// (also one with an empty name, like `=x`) before it registers it, and
/// stops with the warning "Input variables exceeded 1000".
pub fn parse_str(query: &[u8]) -> PhpArray {
    let mut result = PhpArray::new();
    // php_strtok_r() on a C string: empty tokens are skipped.
    let pairs = c_str(query).split(|b| *b == b'&').filter(|p| !p.is_empty());
    for pair in pairs.take(MAX_INPUT_VARS) {
        let (name, value) = match pair.iter().position(|b| *b == b'=') {
            Some(eq) => (&pair[..eq], urldecode(&pair[eq + 1..])),
            None => (pair, Vec::new()),
        };
        let name = urldecode(name);
        register_variable(&mut result, c_str(&name), Value::String(value));
    }
    result
}

/// `$_POST` of an `application/x-www-form-urlencoded` body: port of
/// `add_post_vars()` / `add_post_var()` (`main/php_variables.c`).
///
/// Unlike [`parse_str`], the body is not a C string (a NUL byte stays in a
/// value), empty tokens (`&&`) count as variables, and PHP checks
/// `max_input_vars` after it registers a variable: it keeps
/// [`MAX_INPUT_VARS`] + 1 variables (checked with PHP 8.5).
pub fn parse_post_body(body: &[u8]) -> PhpArray {
    let mut result = PhpArray::new();
    if body.is_empty() {
        return result;
    }
    // `var->ptr >= var->end` ends the loop: a final `&` makes no token.
    let body = body.strip_suffix(b"&").unwrap_or(body);
    let mut count = 0usize;
    for pair in body.split(|b| *b == b'&') {
        let (name, value) = match pair.iter().position(|b| *b == b'=') {
            Some(eq) => (&pair[..eq], urldecode(&pair[eq + 1..])),
            None => (pair, Vec::new()),
        };
        let name = urldecode(name);
        register_variable(&mut result, c_str(&name), Value::String(value));
        count += 1;
        if count > MAX_INPUT_VARS {
            break;
        }
    }
    result
}

/// `php_register_variable_ex()` into an array: `a[b][]` names build nested
/// arrays like `$_POST` (also used for multipart bodies).
pub fn register_variable(track: &mut PhpArray, var_name: &[u8], val: Value) {
    // Ignore leading spaces in the variable name.
    let start = var_name
        .iter()
        .position(|b| *b != b' ')
        .unwrap_or(var_name.len());
    let mut var: Vec<u8> = var_name[start..].to_vec();
    // ' ' and '.' become '_' up to the first '['.
    let mut bracket = None;
    for (i, b) in var.iter_mut().enumerate() {
        match *b {
            b' ' | b'.' => *b = b'_',
            b'[' => {
                bracket = Some(i);
                break;
            }
            _ => {}
        }
    }
    let var_len = bracket.unwrap_or(var.len());
    if var_len == 0 {
        return;
    }
    let Some(first_bracket) = bracket else {
        track.insert(ArrayKey::php(&var), val);
        return;
    };

    // Indexes: Some(bytes) for "[x]", None for "[]".
    let mut indexes: Vec<Option<Vec<u8>>> = Vec::new();
    let mut base: Vec<u8> = var[..var_len].to_vec();
    // `ip` is the position of the '[' that opens the next index.
    let mut ip = first_bracket;
    loop {
        if indexes.len() + 1 > MAX_INPUT_NESTING_LEVEL {
            track.remove(ArrayKey::php(&base));
            return;
        }
        let index_start = ip + 1;
        let Some(close) = find(&var, index_start, var.len(), b']') else {
            // Not an index: un-terminate the name (only changes the name when
            // this is the first '[').
            if indexes.is_empty() {
                base.push(b'_');
                for b in &var[index_start..] {
                    base.push(if matches!(*b, b' ' | b'.' | b'[') {
                        b'_'
                    } else {
                        *b
                    });
                }
            }
            break;
        };
        indexes.push((close > index_start).then(|| var[index_start..close].to_vec()));
        // Text after ']' that does not start a new index is ignored.
        if var.get(close + 1) == Some(&b'[') {
            ip = close + 1;
        } else {
            break;
        }
    }

    // Walk/create the arrays: base, then all indexes but the last; the last
    // index (or the base, with no index) gets the value.
    let mut keys: Vec<Option<Vec<u8>>> = vec![Some(base)];
    keys.extend(indexes);
    let Some((last, path)) = keys.split_last() else {
        return;
    };
    let mut table = track;
    for key in path {
        let slot_key = match key {
            None => {
                let Some(i) = table.next_index() else {
                    return;
                };
                table.insert(ArrayKey::Int(i), Value::Array(PhpArray::new()));
                ArrayKey::Int(i)
            }
            Some(k) => {
                let k = ArrayKey::php(k);
                match table.get(k.clone()) {
                    Some(Value::Array(_)) => {}
                    _ => table.insert(k.clone(), Value::Array(PhpArray::new())),
                }
                k
            }
        };
        match table.get_mut(slot_key) {
            Some(Value::Array(a)) => table = a,
            _ => return,
        }
    }
    match last {
        None => {
            table.push(val);
        }
        Some(k) => table.insert(ArrayKey::php(k), val),
    }
}

/// The result of PHP `parse_url()`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct UrlComponents {
    /// `scheme`
    pub scheme: Option<Vec<u8>>,
    /// `host`
    pub host: Option<Vec<u8>>,
    /// `port`
    pub port: Option<u16>,
    /// `user`
    pub user: Option<Vec<u8>>,
    /// `pass`
    pub pass: Option<Vec<u8>>,
    /// `path`
    pub path: Option<Vec<u8>>,
    /// `query`
    pub query: Option<Vec<u8>>,
    /// `fragment`
    pub fragment: Option<Vec<u8>>,
}

/// `php_replace_controlchars_ex()`: control characters become `_`.
fn ctrl(s: &[u8]) -> Vec<u8> {
    s.iter()
        .map(|b| if b.is_ascii_control() { b'_' } else { *b })
        .collect()
}

fn find(s: &[u8], from: usize, to: usize, c: u8) -> Option<usize> {
    s.get(from..to)?
        .iter()
        .position(|b| *b == c)
        .map(|p| p + from)
}

fn rfind(s: &[u8], from: usize, to: usize, c: u8) -> Option<usize> {
    s.get(from..to)?
        .iter()
        .rposition(|b| *b == c)
        .map(|p| p + from)
}

/// A port as PHP reads it: `strtol()` (leading whitespace, sign, digits),
/// then `0..=65535` and at least one digit.
fn port_value(text: &[u8]) -> Option<u16> {
    let mut i = 0;
    while i < text.len() && matches!(text[i], b' ' | b'\t' | b'\n' | b'\r' | 0x0b | 0x0c) {
        i += 1;
    }
    let neg = match text.get(i) {
        Some(b'-') => {
            i += 1;
            true
        }
        Some(b'+') => {
            i += 1;
            false
        }
        _ => false,
    };
    let digits: Vec<u8> = text[i..]
        .iter()
        .take_while(|b| b.is_ascii_digit())
        .copied()
        .collect();
    if digits.is_empty() {
        return None;
    }
    let value: i64 = std::str::from_utf8(&digits).ok()?.parse().ok()?;
    let value = if neg { -value } else { value };
    u16::try_from(value).ok()
}

/// PHP `parse_url()`: port of `php_url_parse_ex2()` (`ext/standard/url.c`).
/// `None` where PHP returns `false`.
pub fn parse_url(url: &[u8]) -> Option<UrlComponents> {
    let mut ret = UrlComponents::default();
    let ue = url.len();
    let mut s = 0usize;
    let is_scheme_char = |b: u8| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'.' | b'-');

    enum Next {
        ParsePort(usize),
        ParseHost,
        JustPath,
    }

    let next = match find(url, 0, ue, b':') {
        Some(e) if e != 0 => {
            if !url[..e].iter().all(|b| is_scheme_char(*b)) {
                // C: `e < binary_strchr(s, length, '?')` is false when there is no '?'.
                if e + 1 < ue && find(url, 0, ue, b'?').is_some_and(|q| e < q) {
                    Next::ParsePort(e)
                } else if ue > 1 && url[0] == b'/' && url[1] == b'/' {
                    s = 2;
                    Next::ParseHost
                } else {
                    Next::JustPath
                }
            } else if e + 1 == ue {
                ret.scheme = Some(ctrl(&url[..e]));
                return Some(ret);
            } else if url[e + 1] != b'/' {
                let mut p = e + 1;
                while p < ue && url[p].is_ascii_digit() {
                    p += 1;
                }
                if (p == ue || url[p] == b'/') && p - e < 7 {
                    Next::ParsePort(e)
                } else {
                    ret.scheme = Some(ctrl(&url[..e]));
                    s = e + 1;
                    Next::JustPath
                }
            } else {
                ret.scheme = Some(ctrl(&url[..e]));
                if e + 2 < ue && url[e + 2] == b'/' {
                    s = e + 3;
                    let is_file = url[..e].eq_ignore_ascii_case(b"file");
                    if is_file && e + 3 < ue && url[e + 3] == b'/' {
                        if e + 5 < ue && url[e + 5] == b':' {
                            s = e + 4;
                        }
                        Next::JustPath
                    } else {
                        Next::ParseHost
                    }
                } else {
                    s = e + 1;
                    Next::JustPath
                }
            }
        }
        Some(e) => Next::ParsePort(e),
        None => {
            if ue > 1 && url[0] == b'/' && url[1] == b'/' {
                s = 2;
                Next::ParseHost
            } else {
                Next::JustPath
            }
        }
    };

    let mut do_host = matches!(next, Next::ParseHost);
    if let Next::ParsePort(e) = next {
        let p = e + 1;
        let mut pp = p;
        while pp < ue && pp - p < 6 && url[pp].is_ascii_digit() {
            pp += 1;
        }
        if pp - p > 0 && pp - p < 6 && (pp == ue || url[pp] == b'/') {
            let port = port_value(&url[p..pp])?;
            ret.port = Some(port);
            if s + 1 < ue && url[s] == b'/' && url[s + 1] == b'/' {
                s += 2;
            }
            do_host = true;
        } else if p == pp && pp == ue {
            return None;
        } else if s + 1 < ue && url[s] == b'/' && url[s + 1] == b'/' {
            s += 2;
            do_host = true;
        }
    }

    if do_host {
        let mut e = ue;
        for &c in b"/?#" {
            if let Some(p) = find(url, s, e, c) {
                e = p;
            }
        }
        if let Some(at) = rfind(url, s, e, b'@') {
            match find(url, s, at, b':') {
                Some(colon) => {
                    ret.user = Some(ctrl(&url[s..colon]));
                    ret.pass = Some(ctrl(&url[colon + 1..at]));
                }
                None => ret.user = Some(ctrl(&url[s..at])),
            }
            s = at + 1;
        }
        let ipv6 = s < ue && url[s] == b'[' && e > 0 && url[e - 1] == b']';
        let colon = if ipv6 { None } else { rfind(url, s, e, b':') };
        let host_end = match colon {
            Some(c) => {
                if ret.port.is_none() {
                    let digits = &url[c + 1..e];
                    if digits.len() > 5 {
                        return None;
                    }
                    if !digits.is_empty() {
                        ret.port = Some(port_value(digits)?);
                    }
                }
                c
            }
            None => e,
        };
        if host_end < s + 1 {
            return None;
        }
        ret.host = Some(ctrl(&url[s..host_end]));
        if e == ue {
            return Some(ret);
        }
        s = e;
    }

    // just_path:
    let mut e = ue;
    if let Some(p) = find(url, s, e, b'#') {
        ret.fragment = Some(ctrl(&url[p + 1..e]));
        e = p;
    }
    if let Some(p) = find(url, s, e, b'?') {
        ret.query = Some(ctrl(&url[p + 1..e]));
        e = p;
    }
    if s < e || s == ue {
        ret.path = Some(ctrl(&url[s..e]));
    }
    Some(ret)
}

/// PHP string conversion `(string) $value` for scalars. `None` for arrays and
/// objects.
pub fn to_php_string(v: &Value) -> Option<Vec<u8>> {
    match v {
        Value::Null => Some(Vec::new()),
        Value::Bool(true) => Some(b"1".to_vec()),
        Value::Bool(false) => Some(Vec::new()),
        Value::Int(i) => Some(i.to_string().into_bytes()),
        Value::Float(f) => Some(float_to_string(*f).into_bytes()),
        Value::String(s) => Some(s.clone()),
        _ => None,
    }
}

/// `(string) $float` with `precision = 14` (`%.14G`, PHP style exponent).
pub(crate) fn float_to_string(f: f64) -> String {
    if f.is_nan() {
        return "NAN".into();
    }
    if f.is_infinite() {
        return if f > 0.0 { "INF".into() } else { "-INF".into() };
    }
    if f == 0.0 {
        return if f.is_sign_negative() {
            "-0".into()
        } else {
            "0".into()
        };
    }
    let sci = format!("{f:.13e}");
    let (mantissa, exp) = sci.split_once('e').unwrap_or((&sci, "0"));
    let exp: i32 = exp.parse().unwrap_or(0);
    let neg = mantissa.starts_with('-');
    let digits: String = mantissa.chars().filter(char::is_ascii_digit).collect();
    let digits = digits.trim_end_matches('0');
    let digits = if digits.is_empty() { "0" } else { digits };
    let sign = if neg { "-" } else { "" };
    if !(-4..14).contains(&exp) {
        let (first, rest) = digits.split_at(1);
        let rest = if rest.is_empty() { "0" } else { rest };
        let esign = if exp < 0 { '-' } else { '+' };
        return format!("{sign}{first}.{rest}E{esign}{}", exp.abs());
    }
    if exp < 0 {
        let zeros = "0".repeat(usize::try_from(-exp - 1).unwrap_or(0));
        return format!("{sign}0.{zeros}{digits}");
    }
    let int_len = usize::try_from(exp + 1).unwrap_or(1);
    if digits.len() <= int_len {
        format!("{sign}{digits}{}", "0".repeat(int_len - digits.len()))
    } else {
        format!("{sign}{}.{}", &digits[..int_len], &digits[int_len..])
    }
}

/// A PHP numeric string as a number (PHP 8 rules: optional leading and
/// trailing whitespace, sign, digits, fraction, exponent).
fn numeric(s: &[u8]) -> Option<f64> {
    let t = std::str::from_utf8(s).ok()?;
    let t = t.trim_matches(|c| matches!(c, ' ' | '\t' | '\n' | '\r' | '\x0b' | '\x0c'));
    let body = t.strip_prefix(['+', '-']).unwrap_or(t);
    let valid = !body.is_empty()
        && body
            .chars()
            .all(|c| c.is_ascii_digit() || matches!(c, '.' | 'e' | 'E' | '+' | '-'))
        && body.starts_with(|c: char| c.is_ascii_digit() || c == '.')
        && !body.eq_ignore_ascii_case("inf")
        && !body.eq_ignore_ascii_case("nan");
    if !valid {
        return None;
    }
    t.parse::<f64>().ok()
}

/// PHP 8 loose comparison `$a == $b` of two strings: numeric strings compare
/// as numbers, other strings as bytes.
pub fn loose_str_eq(a: &[u8], b: &[u8]) -> bool {
    match (numeric(a), numeric(b)) {
        (Some(x), Some(y)) => x == y,
        _ => a == b,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The `location` of PHP's `watchdog` row of the node bulk delete
    /// confirm form (`Request::getUri()`).
    #[test]
    fn normalize_query_string_like_symfony() {
        assert_eq!(
            normalize_query_string(
                "destination=/admin/content%3Ftitle%3Dvb&view_id=content&display_id=page_1"
            ),
            "destination=%2Fadmin%2Fcontent%3Ftitle%3Dvb&display_id=page_1&view_id=content"
        );
        assert_eq!(normalize_query_string(""), "");
        assert_eq!(normalize_query_string("b[x]=1&a=a+b"), "a=a%20b&b%5Bx%5D=1");
        assert_eq!(
            normalize_query_string(&normalize_query_string("q=%2F&p=1")),
            "p=1&q=%2F"
        );
    }

    #[test]
    fn float_strings() {
        assert_eq!(float_to_string(1.5), "1.5");
        assert_eq!(float_to_string(0.1 + 0.2), "0.3");
        assert_eq!(float_to_string(1e25), "1.0E+25");
        assert_eq!(float_to_string(100.0), "100");
        assert_eq!(float_to_string(0.0001), "0.0001");
        assert_eq!(float_to_string(0.00001), "1.0E-5");
    }

    #[test]
    fn parse_url_basics() {
        let u = parse_url(b"http://u:p@h:80/x?q#f").unwrap_or_default();
        assert_eq!(u.host.as_deref(), Some(&b"h"[..]));
        assert_eq!(u.port, Some(80));
        assert_eq!(u.path.as_deref(), Some(&b"/x"[..]));
        assert_eq!(u.query.as_deref(), Some(&b"q"[..]));
    }

    fn vars(n: usize) -> Vec<u8> {
        (1..=n)
            .map(|i| format!("v{i}=1"))
            .collect::<Vec<_>>()
            .join("&")
            .into_bytes()
    }

    // Results of PHP 8.5.13 with `-d max_input_vars=1000`.
    #[test]
    fn parse_str_stops_at_max_input_vars() {
        assert_eq!(parse_str(&vars(1005)).len(), 1000);
        let q = parse_str(&b"a[]=1&".repeat(1003));
        assert_eq!(
            q.get("a").and_then(Value::as_array).map(PhpArray::len),
            Some(1000)
        );
        // Empty tokens do not count; tokens with an empty name do.
        let mut q = b"&".repeat(1500);
        q.extend_from_slice(b"y=2");
        assert_eq!(parse_str(&q).len(), 1);
        let mut q = b"=&".repeat(1500);
        q.extend_from_slice(b"y=2");
        assert!(parse_str(&q).is_empty());
        let mut q = b"=1&".repeat(999);
        q.extend_from_slice(b"y=2");
        assert!(parse_str(&q).contains_key("y"));
    }

    #[test]
    fn post_body_keeps_one_more_variable() {
        // add_post_vars() checks the limit after the variable: 1001 in $_POST.
        assert_eq!(parse_post_body(&vars(1005)).len(), 1001);
        assert_eq!(parse_post_body(&vars(3)).len(), 3);
        // Not a C string: a NUL byte stays in the value.
        let p = parse_post_body(b"a=x\0y&b=2&");
        assert_eq!(p.get("a"), Some(&Value::String(b"x\0y".to_vec())));
        assert_eq!(p.len(), 2);
        // A million variables parse quickly (PhpArray inserts are linear).
        let start = std::time::Instant::now();
        let p = parse_post_body(&b"a=1&".repeat(1_000_000));
        assert_eq!(p.len(), 1);
        let p = parse_str(&vars(200_000));
        assert_eq!(p.len(), 1000);
        assert!(start.elapsed() < std::time::Duration::from_secs(5));
    }
}
