//! PHP value semantics that Twig templates depend on (string conversion,
//! truthiness, loose comparison, `htmlspecialchars`).

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use minijinja::value::{Value, ValueKind};

use crate::attribute::Attribute;

/// `htmlspecialchars($s, ENT_QUOTES | ENT_SUBSTITUTE, 'UTF-8')` (also `Html::escape()`).
pub fn html_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#039;"),
            c => out.push(c),
        }
    }
    out
}

/// PHP truthiness of a string: `""` and `"0"` are false.
pub fn string_is_truthy(s: &str) -> bool {
    !s.is_empty() && s != "0"
}

/// PHP `(string) $value` for scalars and Twig-visible objects.
pub fn to_string(v: &Value) -> String {
    match v.kind() {
        ValueKind::Undefined | ValueKind::None => String::new(),
        ValueKind::Bool => {
            if v.is_true() {
                "1".into()
            } else {
                String::new()
            }
        }
        ValueKind::Number => {
            if v.is_integer()
                && let Some(i) = v.as_i64()
            {
                i.to_string()
            } else if let Ok(f) = f64::try_from(v.clone()) {
                float_to_string(f)
            } else {
                v.to_string()
            }
        }
        ValueKind::String => v.as_str().unwrap_or_default().to_string(),
        ValueKind::Seq | ValueKind::Map | ValueKind::Iterable => {
            if let Some(a) = v.downcast_object_ref::<Attribute>() {
                return a.render_html();
            }
            if v.as_object().is_some() && v.kind() != ValueKind::Seq && v.kind() != ValueKind::Map {
                return v.to_string();
            }
            "Array".into()
        }
        _ => v.to_string(),
    }
}

/// PHP `(string) $float` (`precision` = 14, `zend_gcvt`):
/// [`rupal_php_compat::float_to_string`] (`1.0E+14`, `0.3`, `-0`, `1.0E-5`).
/// Twig prints floats with PHP's `echo`, which uses this conversion.
pub fn float_to_string(f: f64) -> String {
    rupal_php_compat::float_to_string(f)
}

/// A PHP number: `int` or `float`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Num {
    /// PHP `int`.
    Int(i64),
    /// PHP `float`.
    Float(f64),
}

impl Num {
    /// As a float.
    pub fn as_f64(self) -> f64 {
        match self {
            Num::Int(i) => i as f64,
            Num::Float(f) => f,
        }
    }

    /// As a template value.
    pub fn into_value(self) -> Value {
        match self {
            Num::Int(i) => Value::from(i),
            Num::Float(f) => Value::from(f),
        }
    }
}

/// A numeric string (`is_numeric()`): leading/trailing whitespace allowed.
pub fn numeric_string(s: &str) -> Option<Num> {
    let t = s.trim_matches([' ', '\t', '\n', '\r', '\x0B', '\x0C']);
    if t.is_empty() {
        return None;
    }
    let body = t.strip_prefix(['+', '-']).unwrap_or(t);
    if body.is_empty() || !body.starts_with(|c: char| c.is_ascii_digit() || c == '.') {
        return None;
    }
    if body.bytes().all(|b| b.is_ascii_digit()) {
        return Some(match t.parse::<i64>() {
            Ok(i) => Num::Int(i),
            Err(_) => Num::Float(t.parse::<f64>().ok()?),
        });
    }
    if body
        .bytes()
        .all(|b| b.is_ascii_digit() || matches!(b, b'.' | b'e' | b'E' | b'+' | b'-'))
    {
        return t.parse::<f64>().ok().map(Num::Float);
    }
    None
}

/// The number of a value in PHP arithmetic (`$a + $b`): `null` is 0, bools
/// are 0/1, numeric strings are numbers, a leading-numeric string ("5 apples")
/// is its number and other strings are 0 (PHP warns). Arrays and objects
/// fail ("Unsupported operand types").
pub fn to_num(v: &Value) -> Result<Num, String> {
    match v.kind() {
        ValueKind::Undefined | ValueKind::None => Ok(Num::Int(0)),
        ValueKind::Bool => Ok(Num::Int(i64::from(v.is_true()))),
        ValueKind::Number => {
            if v.is_integer()
                && let Some(i) = v.as_i64()
            {
                return Ok(Num::Int(i));
            }
            Ok(Num::Float(f64::try_from(v.clone()).unwrap_or(0.0)))
        }
        ValueKind::String => {
            let s = v.as_str().unwrap_or_default();
            if let Some(n) = numeric_string(s) {
                return Ok(n);
            }
            // Leading-numeric prefix.
            let t = s.trim_start_matches([' ', '\t', '\n', '\r', '\x0B', '\x0C']);
            let end = t
                .char_indices()
                .take_while(|(i, c)| c.is_ascii_digit() || (*i == 0 && (*c == '-' || *c == '+')))
                .count();
            Ok(numeric_string(&t[..end]).unwrap_or(Num::Int(0)))
        }
        _ => Err(format!(
            "Unsupported operand types: {}",
            match v.kind() {
                ValueKind::Seq | ValueKind::Map => "array",
                _ => "object",
            }
        )),
    }
}

/// `preg_match($pattern, $subject)` on fancy-regex: delimiters (also bracket
/// pairs), flags `i`, `m`, `s`, `x`, `u`, `D`. An invalid or unsupported
/// pattern is an error (PHP: a warning and `false`, which Twig turns into a
/// `RuntimeError`).
pub fn preg_match(pattern: &str, subject: &str) -> Result<bool, String> {
    let re = match cached_regex(pattern) {
        Some(re) => re,
        None => {
            let re = Arc::new(compile_preg(pattern)?);
            store_regex(pattern, &re);
            re
        }
    };
    re.is_match(subject)
        .map_err(|e| format!("preg_match(): Matching failed: {e}"))
}

/// The most compiled `preg_match()` patterns kept; the cache is cleared when
/// it is full (templates use a few constant patterns).
const REGEX_CACHE_SIZE: usize = 256;

type RegexCache = Mutex<Option<HashMap<String, Arc<fancy_regex::Regex>>>>;

/// Compiled patterns by their PHP source (a pattern was compiled on every
/// call, about 3.6 % of the CPU of a full page render).
static REGEX_CACHE: RegexCache = Mutex::new(None);

fn cached_regex(pattern: &str) -> Option<Arc<fancy_regex::Regex>> {
    let cache = REGEX_CACHE.lock().unwrap_or_else(|e| e.into_inner());
    cache.as_ref()?.get(pattern).cloned()
}

fn store_regex(pattern: &str, re: &Arc<fancy_regex::Regex>) {
    let mut cache = REGEX_CACHE.lock().unwrap_or_else(|e| e.into_inner());
    let map = cache.get_or_insert_with(HashMap::new);
    if map.len() >= REGEX_CACHE_SIZE {
        map.clear();
    }
    map.insert(pattern.to_owned(), Arc::clone(re));
}

/// Compiles a PHP pattern with its delimiters and flags.
fn compile_preg(pattern: &str) -> Result<fancy_regex::Regex, String> {
    let mut chars = pattern.trim_start().chars();
    let Some(open) = chars.next() else {
        return Err("preg_match(): Empty regular expression".into());
    };
    if open.is_ascii_alphanumeric() || open == '\\' {
        return Err("preg_match(): Delimiter must not be alphanumeric, backslash, or NUL".into());
    }
    let close = match open {
        '(' => ')',
        '{' => '}',
        '[' => ']',
        '<' => '>',
        c => c,
    };
    let rest = &pattern.trim_start()[open.len_utf8()..];
    let Some(end) = rest.rfind(close) else {
        return Err(format!("preg_match(): No ending delimiter '{close}' found"));
    };
    let body = &rest[..end];
    let flags = &rest[end + close.len_utf8()..];
    let mut prefix = String::new();
    for f in flags.chars() {
        match f {
            'u' | 'D' | '\n' | ' ' => {}
            'i' | 's' | 'm' | 'x' => prefix.push_str(&format!("(?{f})")),
            other => return Err(format!("preg_match(): Unknown modifier '{other}'")),
        }
    }
    // PCRE `$` also matches before a final newline (without the D flag).
    let body = if !flags.contains('D') && body.ends_with('$') && !body.ends_with("\\$") {
        format!("{}(?:\\n)?\\z", &body[..body.len() - 1])
    } else {
        body.to_string()
    };
    fancy_regex::Regex::new(&format!("{prefix}{body}"))
        .map_err(|e| format!("preg_match(): Compilation failed: {e}"))
}

/// PHP truthiness.
pub fn truthy(v: &Value) -> bool {
    match v.kind() {
        ValueKind::Undefined | ValueKind::None => false,
        ValueKind::Bool => v.is_true(),
        ValueKind::Number => v.is_true(),
        ValueKind::String => string_is_truthy(v.as_str().unwrap_or_default()),
        ValueKind::Seq | ValueKind::Map => {
            if v.downcast_object_ref::<Attribute>().is_some() {
                return true;
            }
            v.len().is_none_or(|l| l > 0)
        }
        _ => true,
    }
}

fn as_number(v: &Value) -> Option<f64> {
    match v.kind() {
        ValueKind::Number => f64::try_from(v.clone()).ok(),
        ValueKind::String => {
            let s = v.as_str()?.trim();
            if s.is_empty() {
                None
            } else {
                s.parse::<f64>().ok()
            }
        }
        _ => None,
    }
}

/// PHP 8 loose comparison `==` (simplified: scalars, null, bool, arrays by value).
pub fn loose_eq(a: &Value, b: &Value) -> bool {
    let (ka, kb) = (a.kind(), b.kind());
    let is_nullish = |k: ValueKind| matches!(k, ValueKind::None | ValueKind::Undefined);
    if is_nullish(ka) || is_nullish(kb) || ka == ValueKind::Bool || kb == ValueKind::Bool {
        if is_nullish(ka) && is_nullish(kb) {
            return true;
        }
        // null == "" is true, null == "0" is false; null/bool compare as bool otherwise.
        if (is_nullish(ka) && kb == ValueKind::String)
            || (is_nullish(kb) && ka == ValueKind::String)
        {
            let s = if ka == ValueKind::String { a } else { b };
            return s.as_str().unwrap_or_default().is_empty();
        }
        return truthy(a) == truthy(b);
    }
    if let (Some(x), Some(y)) = (as_number(a), as_number(b)) {
        // Two numeric operands (numbers or numeric strings) compare as numbers.
        if ka == ValueKind::Number
            || kb == ValueKind::Number
            || (ka == ValueKind::String && kb == ValueKind::String)
        {
            return x == y;
        }
    }
    if ka == ValueKind::Number || kb == ValueKind::Number {
        // PHP 8: number vs non-numeric string compares the number as a string.
        return to_string(a) == to_string(b);
    }
    if ka == ValueKind::String && kb == ValueKind::String {
        return a.as_str() == b.as_str();
    }
    a == b
}

/// Twig `empty` test: null, false, '', [] and countables with 0 items.
pub fn is_empty(v: &Value) -> bool {
    match v.kind() {
        ValueKind::Undefined | ValueKind::None => true,
        ValueKind::Bool => !v.is_true(),
        ValueKind::String => v.as_str().unwrap_or_default().is_empty(),
        ValueKind::Seq | ValueKind::Map => {
            if v.downcast_object_ref::<Attribute>().is_some() {
                return false;
            }
            v.len() == Some(0)
        }
        _ => false,
    }
}

/// `Html::cleanCssIdentifier()` with the default filter.
pub fn clean_css_identifier(identifier: &str) -> String {
    let had_double = identifier.contains("__");
    let mut s = identifier.replace("__", "##");
    s = s.replace([' ', '_', '/', '['], "-").replace(']', "");
    if had_double {
        s = s.replace("##", "__");
    }
    let mut out: String = s
        .chars()
        .filter(|&c| {
            let u = c as u32;
            c == '-'
                || c.is_ascii_digit()
                || c.is_ascii_uppercase()
                || c == '_'
                || c.is_ascii_lowercase()
                || (0xA1..=0xFFFF).contains(&u)
        })
        .collect();
    if out.starts_with(|c: char| c.is_ascii_digit()) {
        out.replace_range(0..1, "_");
    } else if out.starts_with("--")
        || (out.starts_with('-') && out[1..].starts_with(|c: char| c.is_ascii_digit()))
    {
        out.replace_range(0..2, "__");
    }
    out
}

/// `Html::getClass()`.
pub fn get_class(class: &str) -> String {
    clean_css_identifier(&class.to_lowercase())
}

/// `Html::getId()`.
pub fn get_id(id: &str) -> String {
    let lowered = id.to_lowercase();
    let replaced = lowered.replace([' ', '_', '['], "-").replace(']', "");
    let mut out: String = replaced
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .collect();
    while out.contains("--") {
        out = out.replace("--", "-");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::preg_match;

    #[test]
    fn preg_match_caches_compiled_patterns_and_not_errors() {
        // The second call uses the cached regex and gives the same answers.
        for _ in 0..2 {
            assert_eq!(preg_match("/^a+$/i", "AAA"), Ok(true));
            assert_eq!(preg_match("/^a+$/i", "b"), Ok(false));
            assert_eq!(preg_match("{x$}", "x\n"), Ok(true));
            assert_eq!(preg_match("{x$}D", "x\n"), Ok(false));
            assert!(preg_match("/(/", "x").is_err());
            assert!(preg_match("/a/q", "a").is_err());
        }
    }
}
