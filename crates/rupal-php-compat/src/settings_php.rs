//! Reader for Drupal `settings.php` files.
//!
//! Rust cannot run PHP. This reader understands the common subset of
//! `settings.php`: assignments to `$databases`, `$settings`, `$config` and
//! other variables with literal values (strings, numbers, booleans, `NULL`,
//! `array(...)` and `[...]`). It reports every other statement (`if`,
//! `include`, function calls, string interpolation, constants) as
//! [`Skipped`], with the line number, so that a person can check it.
//! The importer shows this list in its report.

use crate::value::{ArrayKey, PhpArray, Value};
use std::collections::BTreeMap;

/// The result of reading a `settings.php` file.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct SettingsPhp {
    /// Top-level variables, for example `databases`, `settings`, `config`.
    pub variables: BTreeMap<String, Value>,
    /// Statements that the reader did not run.
    pub skipped: Vec<Skipped>,
}

impl SettingsPhp {
    /// The value of a top-level variable, for example `"settings"`.
    pub fn var(&self, name: &str) -> Option<&Value> {
        self.variables.get(name)
    }

    /// `$settings[name]`.
    pub fn setting(&self, name: &str) -> Option<&Value> {
        match self.variables.get("settings") {
            Some(Value::Array(a)) => a.get(ArrayKey::str(name)),
            _ => None,
        }
    }
}

/// A statement that the reader did not run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Skipped {
    /// 1-based line number of the statement start.
    pub line: usize,
    /// The statement text (shortened to 200 characters).
    pub text: String,
    /// Why the reader skipped it.
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq)]
enum Tok {
    Var(String),
    Str(String),
    Int(i64),
    Float(f64),
    Ident(String),
    Sym(&'static str),
}

#[derive(Debug, Clone)]
struct Token {
    tok: Tok,
    line: usize,
    start: usize,
    end: usize,
}

/// Reads a `settings.php` source text.
pub fn read_settings_php(source: &str) -> SettingsPhp {
    let tokens = tokenize(source);
    let mut out = SettingsPhp::default();
    let mut i = 0;
    while i < tokens.len() {
        // Find the end of the statement: `;` at bracket depth 0, or the end
        // of a `{ ... }` block for control structures.
        let (end, is_block) = statement_end(&tokens, i);
        let stmt = &tokens[i..end.min(tokens.len())];
        if !stmt.is_empty()
            && let Err(reason) = run_assignment(stmt, &mut out.variables)
        {
            {
                let first = &stmt[0];
                let last = &stmt[stmt.len() - 1];
                let text: String = source
                    .get(first.start..last.end)
                    .unwrap_or_default()
                    .chars()
                    .take(200)
                    .collect();
                out.skipped.push(Skipped {
                    line: first.line,
                    text,
                    reason: if is_block {
                        "control structure".to_string()
                    } else {
                        reason
                    },
                });
            }
        }
        i = end + 1;
    }
    out
}

fn statement_end(tokens: &[Token], start: usize) -> (usize, bool) {
    let mut depth = 0i32;
    let mut saw_brace = false;
    let mut j = start;
    while j < tokens.len() {
        match tokens[j].tok {
            Tok::Sym("(") | Tok::Sym("[") => depth += 1,
            Tok::Sym(")") | Tok::Sym("]") => depth -= 1,
            Tok::Sym("{") => {
                depth += 1;
                saw_brace = true;
            }
            Tok::Sym("}") => {
                depth -= 1;
                if depth == 0 && saw_brace {
                    // `} else {` continues the same control structure.
                    let next_is_else = matches!(
                        tokens.get(j + 1).map(|t| &t.tok),
                        Some(Tok::Ident(id)) if id.eq_ignore_ascii_case("else") || id.eq_ignore_ascii_case("elseif")
                    );
                    if !next_is_else {
                        return (j, true);
                    }
                }
            }
            Tok::Sym(";") if depth == 0 => return (j, saw_brace),
            _ => {}
        }
        j += 1;
    }
    (j, saw_brace)
}

/// Runs `$name[k1][k2]... = expr` (or `$name[] = expr`). Returns the reason on failure.
fn run_assignment(stmt: &[Token], vars: &mut BTreeMap<String, Value>) -> Result<(), String> {
    let Some(Tok::Var(name)) = stmt.first().map(|t| &t.tok) else {
        return Err("not an assignment".to_string());
    };
    let mut keys: Vec<Option<ArrayKey>> = Vec::new();
    let mut i = 1;
    while matches!(stmt.get(i).map(|t| &t.tok), Some(Tok::Sym("["))) {
        match (
            stmt.get(i + 1).map(|t| &t.tok),
            stmt.get(i + 2).map(|t| &t.tok),
        ) {
            (Some(Tok::Sym("]")), _) => {
                keys.push(None);
                i += 2;
            }
            (Some(Tok::Str(s)), Some(Tok::Sym("]"))) => {
                keys.push(Some(ArrayKey::from_php_source(s)));
                i += 3;
            }
            (Some(Tok::Int(n)), Some(Tok::Sym("]"))) => {
                keys.push(Some(ArrayKey::Int(*n)));
                i += 3;
            }
            _ => return Err("dynamic array key".to_string()),
        }
    }
    if !matches!(stmt.get(i).map(|t| &t.tok), Some(Tok::Sym("="))) {
        return Err("not a plain assignment".to_string());
    }
    let (value, used) = parse_expr(&stmt[i + 1..], 0)?;
    if i + 1 + used != stmt.len() {
        return Err("expression is not a literal".to_string());
    }
    let mut slot = vars.entry(name.clone()).or_insert(Value::Null);
    for key in keys {
        if !matches!(slot, Value::Array(_)) {
            *slot = Value::Array(PhpArray::new());
        }
        let Value::Array(arr) = slot else {
            return Err("internal: not an array".to_string());
        };
        let key = match key {
            Some(k) => k,
            None => ArrayKey::Int(arr.next_index().ok_or("array index overflow")?),
        };
        slot = arr.entry(key);
    }
    *slot = value;
    Ok(())
}

/// The nesting limit of array literals: deeper input is skipped, not a
/// stack overflow (found by the `settings_php` fuzz target).
const MAX_ARRAY_DEPTH: usize = 128;

/// Parses a literal expression. Returns the value and the number of tokens used.
fn parse_expr(t: &[Token], depth: usize) -> Result<(Value, usize), String> {
    let first = t.first().ok_or("empty expression")?;
    match &first.tok {
        Tok::Str(s) => Ok((Value::str(s), 1)),
        Tok::Int(n) => Ok((Value::Int(*n), 1)),
        Tok::Float(f) => Ok((Value::Float(*f), 1)),
        Tok::Sym("-") => match t.get(1).map(|x| &x.tok) {
            Some(Tok::Int(n)) => Ok((Value::Int(-n), 2)),
            Some(Tok::Float(f)) => Ok((Value::Float(-f), 2)),
            _ => Err("unsupported unary minus".to_string()),
        },
        Tok::Ident(id) => {
            let lower = id.to_ascii_lowercase();
            match lower.as_str() {
                "true" => Ok((Value::Bool(true), 1)),
                "false" => Ok((Value::Bool(false), 1)),
                "null" => Ok((Value::Null, 1)),
                "array" if matches!(t.get(1).map(|x| &x.tok), Some(Tok::Sym("("))) => {
                    let (arr, used) = parse_array(&t[2..], ")", depth + 1)?;
                    Ok((Value::Array(arr), used + 2))
                }
                _ => Err(format!("constant or function `{id}`")),
            }
        }
        Tok::Sym("[") => {
            let (arr, used) = parse_array(&t[1..], "]", depth + 1)?;
            Ok((Value::Array(arr), used + 1))
        }
        Tok::Var(v) => Err(format!("variable `${v}` in expression")),
        Tok::Sym(s) => Err(format!("unsupported token `{s}`")),
    }
}

/// Parses array items up to the closing symbol. Returns tokens used, closing symbol included.
fn parse_array(
    t: &[Token],
    close: &'static str,
    depth: usize,
) -> Result<(PhpArray, usize), String> {
    if depth > MAX_ARRAY_DEPTH {
        return Err("arrays nested too deep".to_string());
    }
    let mut arr = PhpArray::new();
    let mut i = 0;
    loop {
        match t.get(i).map(|x| &x.tok) {
            None => return Err("unclosed array".to_string()),
            Some(Tok::Sym(s)) if *s == close => return Ok((arr, i + 1)),
            _ => {}
        }
        let (first, used) = parse_expr(&t[i..], depth)?;
        i += used;
        if matches!(t.get(i).map(|x| &x.tok), Some(Tok::Sym("=>"))) {
            let key = match first {
                Value::Int(n) => ArrayKey::Int(n),
                Value::String(bytes) => ArrayKey::from_php_source(&String::from_utf8_lossy(&bytes)),
                Value::Bool(b) => ArrayKey::Int(i64::from(b)),
                _ => return Err("unsupported array key type".to_string()),
            };
            let (value, used) = parse_expr(&t[i + 1..], depth)?;
            i += 1 + used;
            arr.insert(key, value);
        } else {
            if !arr.push(first) {
                return Err("array index overflow".to_string());
            }
        }
        match t.get(i).map(|x| &x.tok) {
            Some(Tok::Sym(",")) => i += 1,
            Some(Tok::Sym(s)) if *s == close => return Ok((arr, i + 1)),
            _ => return Err("expected `,` or end of array".to_string()),
        }
    }
}

/// A PHP integer literal: decimal, `0x` hex, `0b` binary, `0o` or leading-zero
/// octal (`0775`). `None` for floats and invalid literals.
fn php_int_literal(text: &str) -> Option<i64> {
    let lower = text.to_ascii_lowercase();
    if let Some(hex) = lower.strip_prefix("0x") {
        return i64::from_str_radix(hex, 16).ok();
    }
    if let Some(bin) = lower.strip_prefix("0b") {
        return i64::from_str_radix(bin, 2).ok();
    }
    if let Some(oct) = lower.strip_prefix("0o") {
        return i64::from_str_radix(oct, 8).ok();
    }
    if lower.len() > 1 && lower.starts_with('0') && lower.bytes().all(|b| b.is_ascii_digit()) {
        return i64::from_str_radix(&lower[1..], 8).ok();
    }
    lower.parse::<i64>().ok()
}

fn tokenize(src: &str) -> Vec<Token> {
    let bytes = src.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    let mut line = 1;
    let mut in_php = false;
    while i < bytes.len() {
        if !in_php {
            if bytes[i..].starts_with(b"<?php") {
                in_php = true;
                i += 5;
            } else {
                if bytes[i] == b'\n' {
                    line += 1;
                }
                i += 1;
            }
            continue;
        }
        let c = bytes[i];
        let start = i;
        let start_line = line;
        match c {
            b'\n' => {
                line += 1;
                i += 1;
            }
            b' ' | b'\t' | b'\r' => i += 1,
            b'#' => i = skip_line(bytes, i),
            b'/' if bytes.get(i + 1) == Some(&b'/') => i = skip_line(bytes, i),
            b'/' if bytes.get(i + 1) == Some(&b'*') => {
                i += 2;
                while i < bytes.len() && !(bytes[i] == b'*' && bytes.get(i + 1) == Some(&b'/')) {
                    if bytes[i] == b'\n' {
                        line += 1;
                    }
                    i += 1;
                }
                i = (i + 2).min(bytes.len());
            }
            b'?' if bytes.get(i + 1) == Some(&b'>') => {
                in_php = false;
                i += 2;
            }
            b'$' => {
                i += 1;
                while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                    i += 1;
                }
                out.push(Token {
                    tok: Tok::Var(src[start + 1..i].to_string()),
                    line: start_line,
                    start,
                    end: i,
                });
            }
            b'\'' | b'"' => {
                let quote = c;
                let mut s = String::new();
                let mut interpolated = false;
                i += 1;
                while i < bytes.len() && bytes[i] != quote {
                    if bytes[i] == b'\\' && i + 1 < bytes.len() {
                        let n = bytes[i + 1];
                        let esc = if quote == b'\'' {
                            match n {
                                b'\'' | b'\\' => Some(n as char),
                                _ => None,
                            }
                        } else {
                            match n {
                                b'n' => Some('\n'),
                                b't' => Some('\t'),
                                b'r' => Some('\r'),
                                b'"' | b'\\' | b'$' => Some(n as char),
                                _ => None,
                            }
                        };
                        if let Some(e) = esc {
                            s.push(e);
                            i += 2;
                            continue;
                        }
                    }
                    if quote == b'"' && bytes[i] == b'$' {
                        interpolated = true;
                    }
                    if bytes[i] == b'\n' {
                        line += 1;
                    }
                    // Copy one UTF-8 character.
                    let ch_len = utf8_len(bytes[i]);
                    s.push_str(src.get(i..i + ch_len).unwrap_or("\u{fffd}"));
                    i += ch_len;
                }
                i = (i + 1).min(bytes.len());
                let tok = if interpolated {
                    Tok::Ident("<interpolated string>".to_string())
                } else {
                    Tok::Str(s)
                };
                out.push(Token {
                    tok,
                    line: start_line,
                    start,
                    end: i,
                });
            }
            b'0'..=b'9' => {
                while i < bytes.len()
                    && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'.' || bytes[i] == b'_')
                {
                    i += 1;
                }
                let text = src[start..i].replace('_', "");
                let tok = if let Some(n) = php_int_literal(&text) {
                    Tok::Int(n)
                } else if let Ok(f) = text.parse::<f64>() {
                    Tok::Float(f)
                } else {
                    Tok::Ident(text)
                };
                out.push(Token {
                    tok,
                    line: start_line,
                    start,
                    end: i,
                });
            }
            c if c.is_ascii_alphabetic() || c == b'_' || c == b'\\' => {
                while i < bytes.len()
                    && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_' || bytes[i] == b'\\')
                {
                    i += 1;
                }
                out.push(Token {
                    tok: Tok::Ident(src[start..i].to_string()),
                    line: start_line,
                    start,
                    end: i,
                });
            }
            _ => {
                const SYMS: &[&str] = &[
                    "=>", "===", "!==", "==", "!=", "&&", "||", "::", "->", ".=", "??", "(", ")",
                    "[", "]", "{", "}", ";", ",", "=", "-", "+", ".", "!", "<", ">", "?", ":", "&",
                    "|", "*", "/", "%", "@",
                ];
                let sym = SYMS.iter().find(|s| bytes[i..].starts_with(s.as_bytes()));
                match sym {
                    Some(s) => {
                        i += s.len();
                        out.push(Token {
                            tok: Tok::Sym(s),
                            line: start_line,
                            start,
                            end: i,
                        });
                    }
                    None => i += utf8_len(c),
                }
            }
        }
    }
    out
}

fn skip_line(bytes: &[u8], mut i: usize) -> usize {
    while i < bytes.len() && bytes[i] != b'\n' {
        i += 1;
    }
    i
}

fn utf8_len(first: u8) -> usize {
    match first {
        0xF0..=0xFF => 4,
        0xE0..=0xEF => 3,
        0xC0..=0xDF => 2,
        _ => 1,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_databases_and_settings() {
        let src = r#"<?php
// Comment.
$databases['default']['default'] = array (
  'database' => 'db',
  'username' => 'db',
  'password' => 'db',
  'prefix' => '',
  'host' => 'db',
  'port' => 3306,
  'driver' => 'mysql',
  'namespace' => 'Drupal\\mysql\\Driver\\Database\\mysql',
);
$settings['hash_salt'] = 'abc';
$settings['trusted_host_patterns'] = ['^example\.com$'];
$settings['file_scan_ignore_directories'] = [
  'node_modules',
  'bower_components',
];
$settings['update_free_access'] = FALSE;
$config['system.site']['name'] = "My site";
$settings['rupal_parity_clock'] = 1767225600;
"#;
        let s = read_settings_php(src);
        assert!(s.skipped.is_empty(), "{:?}", s.skipped);
        assert_eq!(s.setting("hash_salt"), Some(&Value::str("abc")));
        assert_eq!(s.setting("update_free_access"), Some(&Value::Bool(false)));
        assert_eq!(
            s.setting("rupal_parity_clock"),
            Some(&Value::Int(1_767_225_600))
        );
        let Some(Value::Array(db)) = s.var("databases") else {
            panic!("no databases");
        };
        let Some(Value::Array(default)) = db.get(ArrayKey::str("default")) else {
            panic!("no default");
        };
        let Some(Value::Array(conn)) = default.get(ArrayKey::str("default")) else {
            panic!("no default.default");
        };
        assert_eq!(conn.get(ArrayKey::str("port")), Some(&Value::Int(3306)));
        assert_eq!(
            conn.get(ArrayKey::str("namespace")),
            Some(&Value::str("Drupal\\mysql\\Driver\\Database\\mysql"))
        );
        let Some(Value::Array(dirs)) = s.setting("file_scan_ignore_directories") else {
            panic!("no dirs");
        };
        assert_eq!(dirs.get(1i64), Some(&Value::str("bower_components")));
    }

    #[test]
    fn reads_octal_hex_and_binary_integers() {
        // default.settings.php: `$settings['file_chmod_directory'] = 0775;`
        let s = read_settings_php(
            "<?php\n$settings['d'] = 0775;\n$settings['h'] = 0x1F;\n$settings['b'] = 0b101;\n$settings['o'] = 0o17;\n$settings['z'] = 0;\n$settings['n'] = 1_000;\n$settings['f'] = 0.5;\n",
        );
        assert_eq!(s.setting("d"), Some(&Value::Int(0o775)));
        assert_eq!(s.setting("h"), Some(&Value::Int(31)));
        assert_eq!(s.setting("b"), Some(&Value::Int(5)));
        assert_eq!(s.setting("o"), Some(&Value::Int(15)));
        assert_eq!(s.setting("z"), Some(&Value::Int(0)));
        assert_eq!(s.setting("n"), Some(&Value::Int(1000)));
        assert_eq!(s.setting("f"), Some(&Value::Float(0.5)));
    }

    #[test]
    fn reports_control_structures_and_includes() {
        let src = r#"<?php
$settings['a'] = 1;
if (file_exists($app_root . '/' . $site_path . '/settings.local.php')) {
  include $app_root . '/' . $site_path . '/settings.local.php';
}
$settings['config_sync_directory'] = $app_root . '/../config';
$settings['b'] = "x$y";
$settings['c'][] = 'one';
$settings['c'][] = 'two';
"#;
        let s = read_settings_php(src);
        assert_eq!(s.skipped.len(), 3, "{:?}", s.skipped);
        assert_eq!(s.skipped[0].line, 3);
        assert_eq!(s.skipped[0].reason, "control structure");
        assert_eq!(s.skipped[1].line, 6);
        assert_eq!(s.setting("a"), Some(&Value::Int(1)));
        let Some(Value::Array(c)) = s.setting("c") else {
            panic!("no c");
        };
        assert_eq!(c.get(0i64), Some(&Value::str("one")));
        assert_eq!(c.get(1i64), Some(&Value::str("two")));
    }

    #[test]
    fn numeric_string_keys_become_int_keys() {
        let s = read_settings_php("<?php $settings['x']['8'] = 1; $settings['x']['08'] = 2;");
        let Some(Value::Array(x)) = s.setting("x") else {
            panic!("no x");
        };
        assert_eq!(x.get(8i64), Some(&Value::Int(1)));
        assert_eq!(x.get(ArrayKey::str("08")), Some(&Value::Int(2)));
    }

    // Found by the `settings_php` fuzz target.
    #[test]
    fn multibyte_text_outside_php_does_not_panic() {
        let s = read_settings_php("é<?php $settings['a'] = 'ü'; ?>ñ<?php $settings['b'] = 2;");
        assert_eq!(s.setting("a"), Some(&Value::str("ü")));
        assert_eq!(s.setting("b"), Some(&Value::Int(2)));
        let s = read_settings_php("<?php $settings['x'] = 1 ‡ 2;");
        assert!(s.setting("x").is_none());
    }

    #[test]
    fn deeply_nested_arrays_are_skipped_not_a_stack_overflow() {
        let deep = format!(
            "<?php $settings['x'] = {}{};",
            "[".repeat(100_000),
            "]".repeat(100_000)
        );
        let s = read_settings_php(&deep);
        assert!(s.setting("x").is_none());
        assert_eq!(s.skipped.len(), 1);
        let ok = format!(
            "<?php $settings['y'] = {}1{};",
            "[".repeat(100),
            "]".repeat(100)
        );
        assert!(read_settings_php(&ok).setting("y").is_some());
    }
}
