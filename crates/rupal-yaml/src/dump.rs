//! The encoder: Symfony `Dumper` with indentation 2, `$inline = PHP_INT_MAX`,
//! and the flags `DUMP_EXCEPTION_ON_INVALID_TYPE | DUMP_MULTI_LINE_LITERAL_BLOCK`.
//!
//! Ported from `Dumper::doDump()`, `Inline::dump()` and `Escaper`.

use base64::Engine as _;
use rupal_php_compat::{ArrayKey, PhpArray, Value};

use crate::YamlError;
use crate::php;
use crate::tagged::as_tagged;

/// The indentation of nested nodes (`new Dumper(2)`).
const INDENTATION: usize = 2;

/// Encodes a value as Drupal does (`Drupal\Component\Serialization\Yaml::encode()`).
///
/// # Errors
///
/// [`YamlError`] for objects other than tagged values, enums, custom objects
/// and references (Symfony throws a `DumpException` for these).
pub fn encode(value: &Value) -> Result<String, YamlError> {
    let mut out = String::new();
    do_dump(&mut out, value, 0)?;
    Ok(out)
}

fn push_indent(out: &mut String, indent: usize) {
    for _ in 0..indent {
        out.push(' ');
    }
}

fn do_dump(out: &mut String, input: &Value, indent: usize) -> Result<(), YamlError> {
    if let Some((tag, inner)) = as_tagged(input) {
        return dump_tagged_value(out, tag, inner, indent);
    }
    let array = match input {
        Value::Array(a) if !a.is_empty() => a,
        _ => {
            push_indent(out, indent);
            out.push_str(&inline_dump(input)?);
            return Ok(());
        }
    };
    let dump_as_map = is_hash(array);
    for (key, value) in array.iter() {
        if !out.is_empty() && !out.ends_with('\n') {
            out.push('\n');
        }
        let key_prefix = if dump_as_map {
            format!("{}:", dump_key(key)?)
        } else {
            "-".to_owned()
        };
        if let Value::String(s) = value
            && can_be_dumped_as_literal_block(s)
        {
            push_indent(out, indent);
            out.push_str(&key_prefix);
            out.push_str(" |");
            out.push_str(block_indentation_indicator(s));
            out.push_str(block_chomping_indicator(s));
            dump_block_scalar_lines(out, s, indent);
            continue;
        }
        if let Some((tag, inner)) = as_tagged(value) {
            push_indent(out, indent);
            out.push_str(&key_prefix);
            out.push_str(" !");
            out.push_str(&String::from_utf8_lossy(tag));
            if let Value::String(s) = inner
                && can_be_dumped_as_literal_block(s)
            {
                out.push_str(" |");
                out.push_str(block_indentation_indicator(s));
                out.push_str(block_chomping_indicator(s));
                dump_block_scalar_lines(out, s, indent);
                continue;
            }
            if is_scalar_or_null(inner) {
                out.push(' ');
                do_dump(out, inner, 0)?;
                out.push('\n');
            } else {
                out.push('\n');
                do_dump(out, inner, indent + INDENTATION)?;
            }
            continue;
        }
        let will_be_inlined =
            !matches!(value, Value::Array(a) if !a.is_empty()) && as_tagged(value).is_none();
        push_indent(out, indent);
        out.push_str(&key_prefix);
        if will_be_inlined {
            out.push(' ');
            do_dump(out, value, 0)?;
            out.push('\n');
        } else {
            out.push('\n');
            do_dump(out, value, indent + INDENTATION)?;
        }
    }
    Ok(())
}

fn is_scalar_or_null(v: &Value) -> bool {
    matches!(
        v,
        Value::Null | Value::Bool(_) | Value::Int(_) | Value::Float(_) | Value::String(_)
    )
}

fn dump_tagged_value(
    out: &mut String,
    tag: &[u8],
    inner: &Value,
    indent: usize,
) -> Result<(), YamlError> {
    if indent > 0 {
        push_indent(out, indent);
        out.push(' ');
    }
    out.push('!');
    out.push_str(&String::from_utf8_lossy(tag));
    if let Value::String(s) = inner
        && can_be_dumped_as_literal_block(s)
    {
        out.push_str(" |");
        out.push_str(block_indentation_indicator(s));
        out.push_str(block_chomping_indicator(s));
        dump_block_scalar_lines(out, s, indent);
        return Ok(());
    }
    if is_scalar_or_null(inner) {
        out.push(' ');
        do_dump(out, inner, 0)?;
        out.push('\n');
        return Ok(());
    }
    out.push('\n');
    do_dump(out, inner, indent)
}

fn block_chomping_indicator(s: &[u8]) -> &'static str {
    if s == b"\n" || s.ends_with(b"\n\n") {
        "+"
    } else if s.ends_with(b"\n") {
        ""
    } else {
        "-"
    }
}

fn block_indentation_indicator(s: &[u8]) -> &'static str {
    // The first line that is not empty decides (even a line of spaces only).
    match s.split(|b| *b == b'\n').find(|line| !line.is_empty()) {
        Some(line) if line.starts_with(b" ") => "2",
        _ => "",
    }
}

fn dump_block_scalar_lines(out: &mut String, s: &[u8], indent: usize) {
    for row in s.split(|b| *b == b'\n') {
        out.push('\n');
        if !row.is_empty() {
            push_indent(out, indent + INDENTATION);
            out.push_str(&String::from_utf8_lossy(row));
        }
    }
}

/// `Dumper::canBeDumpedAsLiteralBlock()`.
fn can_be_dumped_as_literal_block(s: &[u8]) -> bool {
    let Ok(text) = std::str::from_utf8(s) else {
        return false;
    };
    text.contains('\n')
        && !text.chars().any(|c| {
            matches!(c, '\u{0}'..='\u{8}' | '\u{b}'..='\u{1f}' | '\u{7f}' | '\u{85}' | '\u{2028}' | '\u{2029}')
        })
}

/// `Inline::isHash()`: false only for keys 0, 1, 2, ... in order.
pub(crate) fn is_hash(a: &PhpArray) -> bool {
    a.iter()
        .enumerate()
        .any(|(i, (k, _))| *k != ArrayKey::Int(i64::try_from(i).unwrap_or(-1)))
}

fn dump_key(key: &ArrayKey) -> Result<String, YamlError> {
    match key {
        ArrayKey::Int(n) => Ok(n.to_string()),
        ArrayKey::Str(s) => Ok(dump_string(s)),
    }
}

/// `Inline::dump()` for one value.
fn inline_dump(value: &Value) -> Result<String, YamlError> {
    if let Some((tag, inner)) = as_tagged(value) {
        return Ok(format!(
            "!{} {}",
            String::from_utf8_lossy(tag),
            inline_dump(inner)?
        ));
    }
    Ok(match value {
        Value::Null => "null".to_owned(),
        Value::Bool(true) => "true".to_owned(),
        Value::Bool(false) => "false".to_owned(),
        Value::Int(n) => n.to_string(),
        Value::Float(f) => dump_float(*f),
        Value::String(s) => dump_string(s),
        Value::Array(a) => dump_array(a)?,
        Value::Object(_)
        | Value::Custom { .. }
        | Value::Enum { .. }
        | Value::Reference(_)
        | Value::ObjectReference(_) => {
            return Err(YamlError::dump(
                "Object support when dumping a YAML file has been disabled.",
            ));
        }
    })
}

fn dump_float(f: f64) -> String {
    if f.is_nan() {
        return ".NaN".to_owned();
    }
    let repr = php::float_to_string(f);
    if f.is_infinite() {
        return repr.replace("INF", ".Inf");
    }
    if f.floor() == f && !repr.contains('E') {
        return repr + ".0";
    }
    repr
}

fn dump_array(a: &PhpArray) -> Result<String, YamlError> {
    if !a.is_empty() && !is_hash(a) {
        let items: Result<Vec<_>, _> = a.iter().map(|(_, v)| inline_dump(v)).collect();
        return Ok(format!("[{}]", items?.join(", ")));
    }
    let mut items = Vec::with_capacity(a.len());
    for (k, v) in a.iter() {
        items.push(format!("{}: {}", dump_key(k)?, inline_dump(v)?));
    }
    if items.is_empty() {
        return Ok("{}".to_owned());
    }
    Ok(format!("{{ {} }}", items.join(", ")))
}

/// `Inline::dump()` for a string.
pub(crate) fn dump_string(s: &[u8]) -> String {
    if php::is_numeric(s)
        && !s
            .iter()
            .any(|b| matches!(b, 0x0c | b'\n' | b'\r' | b'\t' | 0x0b))
    {
        return format!("'{}'", String::from_utf8_lossy(s));
    }
    if s.is_empty() {
        return "''".to_owned();
    }
    let Some(text) = std::str::from_utf8(s).ok().filter(|_| !is_binary(s)) else {
        return format!(
            "!!binary {}",
            base64::engine::general_purpose::STANDARD.encode(s)
        );
    };
    if requires_double_quoting(text) {
        return escape_with_double_quotes(text);
    }
    if requires_single_quoting(text) {
        let single = escape_with_single_quotes(text);
        if !text.contains('\'') {
            return single;
        }
        let double = escape_with_double_quotes(text);
        return if double.len() < single.len() {
            double
        } else {
            single
        };
    }
    if looks_like_number_or_date(s) {
        return escape_with_single_quotes(text);
    }
    text.to_owned()
}

/// `Inline::isBinaryString()` for valid UTF-8: a byte outside `[\x00\x07-\x0d\x1B\x20-\xff]`.
fn is_binary(s: &[u8]) -> bool {
    s.iter()
        .any(|b| matches!(b, 0x01..=0x06 | 0x0e..=0x1a | 0x1c..=0x1f))
}

/// `Escaper::requiresDoubleQuoting()`.
fn requires_double_quoting(s: &str) -> bool {
    s.chars().any(|c| {
        matches!(
            c,
            '\u{0}'..='\u{1f}' | '\u{7f}' | '\u{85}' | '\u{a0}' | '\u{2028}' | '\u{2029}'
        )
    })
}

/// `Escaper::escapeWithDoubleQuotes()`.
fn escape_with_double_quotes(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\u{0}' => out.push_str("\\0"),
            '\u{7}' => out.push_str("\\a"),
            '\u{8}' => out.push_str("\\b"),
            '\t' => out.push_str("\\t"),
            '\n' => out.push_str("\\n"),
            '\u{b}' => out.push_str("\\v"),
            '\u{c}' => out.push_str("\\f"),
            '\r' => out.push_str("\\r"),
            '\u{1b}' => out.push_str("\\e"),
            '\u{85}' => out.push_str("\\N"),
            '\u{a0}' => out.push_str("\\_"),
            '\u{2028}' => out.push_str("\\L"),
            '\u{2029}' => out.push_str("\\P"),
            '\u{1}'..='\u{1f}' | '\u{7f}' => out.push_str(&format!("\\x{:02x}", u32::from(c))),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// `Escaper::requiresSingleQuoting()`.
fn requires_single_quoting(s: &str) -> bool {
    let lower = s.to_lowercase();
    if [
        "null", "~", "true", "false", "y", "n", "yes", "no", "on", "off", ".inf", ".nan", "...",
    ]
    .contains(&lower.as_str())
    {
        return true;
    }
    // `[\s'":{}\[\],&*#?]` anywhere (`\s` with Unicode white space: PCRE `u` sets UCP).
    if s.chars().any(|c| {
        c.is_whitespace()
            || matches!(
                c,
                '\'' | '"' | ':' | '{' | '}' | '[' | ']' | ',' | '&' | '*' | '#' | '?'
            )
    }) {
        return true;
    }
    // `\A[\-?|<>=!%@`\p{Zs}\x{FEFF}]`.
    s.chars().next().is_some_and(|c| {
        matches!(
            c,
            '-' | '?' | '|' | '<' | '>' | '=' | '!' | '%' | '@' | '`' | '\u{feff}'
        ) || is_zs(c)
    })
}

/// Unicode category Zs (space separators).
fn is_zs(c: char) -> bool {
    matches!(
        c,
        ' ' | '\u{a0}' | '\u{1680}' | '\u{2000}'
            ..='\u{200a}' | '\u{202f}' | '\u{205f}' | '\u{3000}'
    )
}

/// `Escaper::escapeWithSingleQuotes()`.
fn escape_with_single_quotes(s: &str) -> String {
    format!("'{}'", s.replace('\'', "''"))
}

/// The last regexes of `Inline::dump()`: numbers with `_`, octal `0o`, hex `0x`, timestamps.
fn looks_like_number_or_date(s: &[u8]) -> bool {
    // `$` matches before a final "\n" too, but strings with "\n" are double-quoted before.
    let unsigned = php::unsigned;
    // ^[+-]?[0-9][0-9_]*(\.[0-9_]+)?$
    let t = unsigned(s);
    let int_part = t
        .iter()
        .take_while(|b| b.is_ascii_digit() || **b == b'_')
        .count();
    if t.first().is_some_and(u8::is_ascii_digit) {
        let rest = &t[int_part..];
        if rest.is_empty() {
            return true;
        }
        if let Some(frac) = rest.strip_prefix(b".")
            && !frac.is_empty()
            && frac.iter().all(|b| b.is_ascii_digit() || *b == b'_')
        {
            return true;
        }
    }
    // ^[+-]?0o[0-7_]++$
    if let Some(oct) = unsigned(s).strip_prefix(b"0o")
        && !oct.is_empty()
        && oct.iter().all(|b| (b'0'..=b'7').contains(b) || *b == b'_')
    {
        return true;
    }
    // ^0x[0-9a-fA-F_]++$
    if let Some(hex) = s.strip_prefix(b"0x")
        && !hex.is_empty()
        && hex.iter().all(|b| b.is_ascii_hexdigit() || *b == b'_')
    {
        return true;
    }
    php::match_timestamp(s).is_some()
}
