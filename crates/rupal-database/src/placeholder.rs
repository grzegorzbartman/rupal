//! Named placeholders (`:name`) to driver placeholders (`?` or `$n`).
//!
//! Drupal passes named placeholders to PDO, which rewrites them for the
//! driver. sqlx has no named placeholders, so Rupal rewrites the SQL text
//! once before it binds the values in order.

use crate::driver::Driver;
use crate::value::{Args, Value};
use crate::{Error, Result};

/// SQL with driver placeholders and the values in bind order.
#[derive(Debug, Clone, PartialEq)]
pub struct Positional {
    /// SQL for the driver.
    pub sql: String,
    /// Values in bind order.
    pub values: Vec<Value>,
}

fn is_name_byte(c: u8) -> bool {
    c.is_ascii_alphanumeric() || c == b'_'
}

/// A piece of SQL text: text to copy, or a placeholder.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Piece<'a> {
    /// Text copied unchanged (also quoted strings and comments).
    Text(&'a str),
    /// A named placeholder (`:name`).
    Named(&'a str),
    /// A positional placeholder (`?`).
    Positional,
    /// A numbered PostgreSQL placeholder (`$n`, 1-based): the output of
    /// [`to_positional`] for [`Driver::PgSql`].
    Numbered(usize),
}

/// Splits SQL text into text and placeholders.
///
/// Text in `'...'` and `"..."` and `/* ... */` comments is text, `::`
/// (PostgreSQL casts) is not a placeholder. A doubled quote is part of a
/// string; MySQL also allows backslash escapes in `'...'` strings.
/// PostgreSQL (with `standard_conforming_strings` on): backslashes are plain bytes in `'...'`, but escape the next
/// byte in `E'...'`; `--` comments run to the end of the line; `$tag$ ...
/// $tag$` is a dollar-quoted string; `$n` is a numbered placeholder. All
/// delimiters are ASCII, so byte positions are UTF-8 boundaries.
fn lex<'a>(driver: Driver, sql: &'a str) -> Vec<Piece<'a>> {
    let b = sql.as_bytes();
    let mut pieces = Vec::new();
    let mut text = 0usize;
    let mut i = 0usize;
    let flush = |pieces: &mut Vec<Piece<'a>>, from: usize, to: usize| {
        if from < to {
            pieces.push(Piece::Text(&sql[from..to]));
        }
    };
    let pg = driver == Driver::PgSql;
    while i < b.len() {
        let c = b[i];
        // PostgreSQL `E'...'`: an `E` that does not continue an identifier.
        let e_string = pg
            && c == b'\''
            && i > 0
            && matches!(b[i - 1], b'E' | b'e')
            && (i < 2 || !(is_name_byte(b[i - 2]) || b[i - 2] == b'$'));
        if c == b'\'' || c == b'"' {
            let backslash = c == b'\'' && (driver == Driver::MySql || e_string);
            i += 1;
            while i < b.len() {
                let d = b[i];
                i += 1;
                if d == b'\\' && backslash && i < b.len() {
                    // The escaped byte is ASCII or a UTF-8 lead byte; a
                    // continuation byte never stops the string.
                    i += 1;
                    continue;
                }
                if d == c {
                    if i < b.len() && b[i] == c {
                        i += 1;
                        continue;
                    }
                    break;
                }
            }
            continue;
        }
        if c == b'/' && i + 1 < b.len() && b[i + 1] == b'*' {
            i += 2;
            while i + 1 < b.len() && !(b[i] == b'*' && b[i + 1] == b'/') {
                i += 1;
            }
            i = (i + 2).min(b.len());
            continue;
        }
        if pg && c == b'-' && b.get(i + 1) == Some(&b'-') {
            while i < b.len() && b[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        if pg && c == b'$' && (i == 0 || !is_name_byte(b[i - 1])) {
            let digits = b[i + 1..].iter().take_while(|x| x.is_ascii_digit()).count();
            if digits > 0 {
                flush(&mut pieces, text, i);
                let n = sql[i + 1..i + 1 + digits].parse().unwrap_or(0);
                pieces.push(Piece::Numbered(n));
                i += 1 + digits;
                text = i;
                continue;
            }
            // A dollar quote: `$` + an optional tag that does not start
            // with a digit + `$`, closed by the same delimiter.
            let tag = b[i + 1..].iter().take_while(|x| is_name_byte(**x)).count();
            if b.get(i + 1 + tag) == Some(&b'$') {
                let delim = &sql[i..i + 2 + tag];
                i += delim.len();
                i = sql[i..]
                    .find(delim)
                    .map_or(b.len(), |p| i + p + delim.len());
                continue;
            }
        }
        if c == b':' && i + 1 < b.len() && b[i + 1] == b':' {
            i += 2;
            continue;
        }
        if c == b':' && i + 1 < b.len() && is_name_byte(b[i + 1]) {
            flush(&mut pieces, text, i);
            let start = i;
            i += 1;
            while i < b.len() && is_name_byte(b[i]) {
                i += 1;
            }
            pieces.push(Piece::Named(&sql[start..i]));
            text = i;
            continue;
        }
        if c == b'?' {
            flush(&mut pieces, text, i);
            pieces.push(Piece::Positional);
            i += 1;
            text = i;
            continue;
        }
        i += 1;
    }
    flush(&mut pieces, text, b.len());
    pieces
}

/// Rewrites `:name` placeholders to `?` (MySQL, SQLite) or `$n` (PostgreSQL).
///
/// Text in `'...'` and `"..."` is copied unchanged, `::` (PostgreSQL casts)
/// is not a placeholder. A name that occurs twice is bound twice (`?`) or
/// reuses its number (`$n`). A name without an argument is an error.
/// Positional `?` placeholders (SQLite inserts) bind the arguments in order.
pub fn to_positional(driver: Driver, sql: &str, args: &Args) -> Result<Positional> {
    let mut out = String::with_capacity(sql.len());
    let mut values = Vec::new();
    let mut numbered: Vec<&str> = Vec::new();
    let mut positional = 0usize;
    for piece in lex(driver, sql) {
        match piece {
            Piece::Text(t) => out.push_str(t),
            Piece::Named(name) => {
                let value = named_value(args, name)?;
                match driver {
                    Driver::PgSql => {
                        let n = if let Some(p) = numbered.iter().position(|x| *x == name) {
                            p + 1
                        } else {
                            numbered.push(name);
                            values.push(value.clone());
                            values.len()
                        };
                        out.push_str(&format!("${n}"));
                    }
                    Driver::MySql | Driver::Sqlite => {
                        out.push('?');
                        values.push(value.clone());
                    }
                }
            }
            Piece::Numbered(n) => out.push_str(&format!("${n}")),
            Piece::Positional => {
                values.push(positional_value(args, positional)?.clone());
                positional += 1;
                match driver {
                    Driver::PgSql => out.push_str(&format!("${}", values.len())),
                    Driver::MySql | Driver::Sqlite => out.push('?'),
                }
            }
        }
    }
    Ok(Positional { sql: out, values })
}

fn named_value<'a>(args: &'a Args, name: &str) -> Result<&'a Value> {
    args.get(name)
        .ok_or_else(|| Error::InvalidQuery(format!("missing argument for placeholder {name}")))
}

fn positional_value(args: &Args, n: usize) -> Result<&Value> {
    args.get(&n.to_string())
        .ok_or_else(|| Error::InvalidQuery(format!("missing argument for ? #{n}")))
}

/// PDO MySQL's emulated prepare (`PDO::ATTR_EMULATE_PREPARES`): the SQL text with each placeholder replaced by its quoted
/// value ([`quote_mysql`]), as PDO sends it for Drupal's
/// `$statement->execute($args)`.
///
/// Placeholders are found like [`to_positional`] finds them (not in
/// strings or comments). `sql` must be preprocessed (`{table}`, `[ident]`).
pub fn interpolate_mysql(sql: &str, args: &Args) -> Result<String> {
    let mut out = String::with_capacity(sql.len() + 16 * args.len());
    let mut positional = 0usize;
    for piece in lex(Driver::MySql, sql) {
        match piece {
            Piece::Text(t) => out.push_str(t),
            Piece::Named(name) => quote_mysql(named_value(args, name)?, &mut out),
            Piece::Positional => {
                quote_mysql(positional_value(args, positional)?, &mut out);
                positional += 1;
            }
            Piece::Numbered(_) => {}
        }
    }
    Ok(out)
}

/// [`interpolate_mysql`] for the output of [`to_positional`]: each `?`
/// takes the next value. The lexer finds the same placeholders in the
/// rewritten text: a placeholder becomes `?` outside any string or comment,
/// which leaves the lexer state unchanged.
pub(crate) fn interpolate_positional_mysql(sql: &str, values: &[Value]) -> Result<String> {
    let mut out = String::with_capacity(sql.len() + 16 * values.len());
    let mut next = values.iter();
    for piece in lex(Driver::MySql, sql) {
        match piece {
            Piece::Text(t) => out.push_str(t),
            Piece::Named(name) => {
                return Err(Error::InvalidQuery(format!(
                    "unexpected named placeholder {name} in positional SQL"
                )));
            }
            Piece::Positional => {
                let v = next
                    .next()
                    .ok_or_else(|| Error::InvalidQuery("fewer values than placeholders".into()))?;
                quote_mysql(v, &mut out);
            }
            Piece::Numbered(_) => {}
        }
    }
    if next.next().is_some() {
        return Err(Error::InvalidQuery("more values than placeholders".into()));
    }
    Ok(out)
}

/// Writes a value as PDO MySQL quotes a `PDO::PARAM_STR` parameter in an
/// emulated prepare (Drupal binds every argument this way):
///
/// - `NULL` is `NULL`;
/// - integers and floats are PHP strings in quotes: `'1'`, `'-7'`, `'0.3'`,
///   `'1.0E+15'` (`(string) $float`, `precision = 14`);
/// - text is `mysql_real_escape_string()` with the connection character set
///   utf8mb4 in quotes: `\0`, `\n`, `\r`, `\`, `'`, `"`, `\x1a` get a
///   backslash (`\0`, `\n`, `\r`, `\\`, `\'`, `\"`, `\Z`); all other bytes
///   are copied. No UTF-8 code unit of a multi-byte character is below
///   0x80, so the byte-wise escape equals the charset-aware one;
/// - bytes that are valid UTF-8 are quoted like text; other bytes are a
///   hex literal `X'...'` (SQL text must be UTF-8 for sqlx; PDO sends the
///   raw bytes in quotes, which the server stores the same way in a binary
///   column).
///
/// The quoting is correct only without `NO_BACKSLASH_ESCAPES` in the
/// session's `sql_mode` (Rupal sets `ANSI,TRADITIONAL` on connect and
/// refuses statements that name `NO_BACKSLASH_ESCAPES`).
pub fn quote_mysql(value: &Value, out: &mut String) {
    match value {
        Value::Null => out.push_str("NULL"),
        Value::Int(i) => {
            out.push('\'');
            out.push_str(&i.to_string());
            out.push('\'');
        }
        Value::Float(f) => {
            out.push('\'');
            out.push_str(&rupal_php_compat::float_to_string(*f));
            out.push('\'');
        }
        Value::Str(s) => escape_mysql_str(s, out),
        Value::Bytes(b) => match std::str::from_utf8(b) {
            Ok(s) => escape_mysql_str(s, out),
            Err(_) => {
                out.push_str("X'");
                for byte in b {
                    out.push_str(&format!("{byte:02X}"));
                }
                out.push('\'');
            }
        },
    }
}

/// PDO pgsql's emulated prepare (`PDO::ATTR_EMULATE_PREPARES`): the SQL text with each named or `?`
/// placeholder replaced by its quoted value ([`quote_pgsql`]), as PDO sends
/// it for Drupal's `$statement->execute($args)` and its `PARAM_LOB` blob
/// fields (`Value::Bytes`).
///
/// # Errors
///
/// A missing argument; a text value with a NUL byte.
pub fn interpolate_pgsql(sql: &str, args: &Args) -> Result<String> {
    let mut out = String::with_capacity(sql.len() + 16 * args.len());
    let mut positional = 0usize;
    for piece in lex(Driver::PgSql, sql) {
        match piece {
            Piece::Text(t) => out.push_str(t),
            Piece::Named(name) => quote_pgsql(named_value(args, name)?, &mut out)?,
            Piece::Positional => {
                quote_pgsql(positional_value(args, positional)?, &mut out)?;
                positional += 1;
            }
            Piece::Numbered(n) => {
                return Err(Error::InvalidQuery(format!(
                    "unexpected numbered placeholder ${n} in named SQL"
                )));
            }
        }
    }
    Ok(out)
}

/// [`interpolate_pgsql`] for the output of [`to_positional`]: `$n` takes
/// the n-th value. The lexer finds the same placeholders in the rewritten
/// text: a placeholder becomes `$n` outside any string or comment.
pub(crate) fn interpolate_positional_pgsql(sql: &str, values: &[Value]) -> Result<String> {
    let mut out = String::with_capacity(sql.len() + 16 * values.len());
    let mut used = vec![false; values.len()];
    for piece in lex(Driver::PgSql, sql) {
        match piece {
            Piece::Text(t) => out.push_str(t),
            Piece::Numbered(n) => {
                let (i, v) = n
                    .checked_sub(1)
                    .and_then(|i| values.get(i).map(|v| (i, v)))
                    .ok_or_else(|| Error::InvalidQuery(format!("no value for ${n}")))?;
                if let Some(u) = used.get_mut(i) {
                    *u = true;
                }
                quote_pgsql(v, &mut out)?;
            }
            Piece::Named(name) => {
                return Err(Error::InvalidQuery(format!(
                    "unexpected named placeholder {name} in positional SQL"
                )));
            }
            Piece::Positional => {
                return Err(Error::InvalidQuery(
                    "unexpected ? placeholder in positional PostgreSQL SQL".into(),
                ));
            }
        }
    }
    if used.contains(&false) {
        return Err(Error::InvalidQuery("more values than placeholders".into()));
    }
    Ok(out)
}

/// Writes a value as PDO pgsql quotes it in an emulated prepare
/// (`pgsql_handle_quoter()`; golden `pdo_sent_pgsql.json`):
///
/// - `NULL` is `NULL`;
/// - integers and floats are PHP strings in quotes: `'1'`, `'0.3'`,
///   `'1.0E+15'` (an untyped literal: the server gives it the type that the
///   context needs, like for PHP);
/// - text is `PQescapeStringConn()` with `standard_conforming_strings` on,
///   in quotes: only `'` is doubled, backslashes stay. PostgreSQL text has
///   no NUL byte (libpq stops at it, the server refuses it): an error;
/// - bytes (Drupal's blob fields, `PDO::PARAM_LOB`) are
///   `PQescapeByteaConn()` in quotes: `'\x` + lower-case hex + `'`.
///
/// # Errors
///
/// A text value with a NUL byte.
pub fn quote_pgsql(value: &Value, out: &mut String) -> Result<()> {
    match value {
        Value::Null => out.push_str("NULL"),
        Value::Int(i) => {
            out.push('\'');
            out.push_str(&i.to_string());
            out.push('\'');
        }
        Value::Float(f) => {
            out.push('\'');
            out.push_str(&rupal_php_compat::float_to_string(*f));
            out.push('\'');
        }
        Value::Str(s) => {
            if s.contains('\0') {
                return Err(Error::InvalidQuery(
                    "PostgreSQL text cannot contain a NUL byte".into(),
                ));
            }
            out.reserve(s.len() + 2);
            out.push('\'');
            for c in s.chars() {
                if c == '\'' {
                    out.push('\'');
                }
                out.push(c);
            }
            out.push('\'');
        }
        Value::Bytes(b) => {
            out.reserve(2 * b.len() + 4);
            out.push_str("'\\x");
            for byte in b {
                out.push_str(&format!("{byte:02x}"));
            }
            out.push('\'');
        }
    }
    Ok(())
}

/// `true` when the SQL text names a setting that changes how PostgreSQL
/// reads string literals, or the client encoding (ASCII case insensitive):
/// [`quote_pgsql`] needs `standard_conforming_strings` on and UTF-8.
pub(crate) fn names_pgsql_quoting_setting(sql: &str) -> bool {
    contains_ignore_ascii_case(sql, b"STANDARD_CONFORMING_STRINGS")
        || contains_ignore_ascii_case(sql, b"CLIENT_ENCODING")
}

fn escape_mysql_str(s: &str, out: &mut String) {
    out.reserve(s.len() + 2);
    out.push('\'');
    for c in s.chars() {
        match c {
            '\0' => out.push_str("\\0"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\\' => out.push_str("\\\\"),
            '\'' => out.push_str("\\'"),
            '"' => out.push_str("\\\""),
            '\u{1a}' => out.push_str("\\Z"),
            c => out.push(c),
        }
    }
    out.push('\'');
}

/// `true` when the SQL text names `NO_BACKSLASH_ESCAPES` (ASCII case
/// insensitive). [`quote_mysql`] is not safe in that `sql_mode`.
pub(crate) fn names_no_backslash_escapes(sql: &str) -> bool {
    contains_ignore_ascii_case(sql, b"NO_BACKSLASH_ESCAPES")
}

/// `true` when the SQL text names `sql_mode` (ASCII case insensitive).
pub(crate) fn names_sql_mode(sql: &str) -> bool {
    contains_ignore_ascii_case(sql, b"SQL_MODE")
}

fn contains_ignore_ascii_case(sql: &str, needle: &[u8]) -> bool {
    sql.as_bytes()
        .windows(needle.len())
        .any(|w| w.eq_ignore_ascii_case(needle))
}

/// `Connection::expandArguments()`: `:name[]` with a list becomes
/// `:name__0, :name__1, ...`.
pub fn expand_list(sql: &str, name: &str, values: &[Value], args: &mut Args) -> Result<String> {
    if !name.ends_with("[]") {
        return Err(Error::InvalidQuery(
            "Placeholders must have a trailing [] if they are to be expanded with an array of values."
                .into(),
        ));
    }
    let base = name.replace("[]", "__");
    let mut names = Vec::with_capacity(values.len());
    for (i, v) in values.iter().enumerate() {
        let n = format!("{base}{i}");
        args.add(n.clone(), v.clone());
        names.push(n);
    }
    Ok(sql.replace(name, &names.join(", ")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::args;

    #[test]
    fn rewrites_named_placeholders() {
        let a = args![":a" => 1, ":b" => "x"];
        let p = to_positional(Driver::PgSql, "SELECT :a, ':a', :b, :a, x::text", &a).unwrap();
        assert_eq!(p.sql, "SELECT $1, ':a', $2, $1, x::text");
        assert_eq!(p.values.len(), 2);
        let m = to_positional(Driver::MySql, "SELECT :a, ':a', :b, :a", &a).unwrap();
        assert_eq!(m.sql, "SELECT ?, ':a', ?, ?");
        assert_eq!(m.values.len(), 3);
    }

    #[test]
    fn comments_are_not_scanned() {
        let a = args![":a" => 1];
        let p = to_positional(Driver::MySql, "/* see:x */ SELECT :a", &a).unwrap();
        assert_eq!(p.sql, "/* see:x */ SELECT ?");
    }

    #[test]
    fn interpolates_like_pdo() {
        let a = args![":a" => "x'y", ":b" => 2, ":n" => Value::Null];
        let s = interpolate_mysql("/* :a */ SELECT ':a', :a, :b, :n, :a", &a).unwrap();
        assert_eq!(s, "/* :a */ SELECT ':a', 'x\\'y', '2', NULL, 'x\\'y'");
        let p = to_positional(Driver::MySql, "SELECT 'it''s ?', :a, \"q?\", :b", &a).unwrap();
        let s = interpolate_positional_mysql(&p.sql, &p.values).unwrap();
        assert_eq!(s, "SELECT 'it''s ?', 'x\\'y', \"q?\", '2'");
        assert!(interpolate_positional_mysql("SELECT ?", &[]).is_err());
        assert!(interpolate_positional_mysql("SELECT 1", &[Value::Int(1)]).is_err());
    }

    #[test]
    fn quotes_bytes() {
        let mut s = String::new();
        quote_mysql(&Value::Bytes(vec![0xbf, b'\'', 0xc3]), &mut s);
        assert_eq!(s, "X'BF27C3'");
        s.clear();
        quote_mysql(&Value::Bytes(b"a'b".to_vec()), &mut s);
        assert_eq!(s, "'a\\'b'");
    }

    #[test]
    fn finds_no_backslash_escapes() {
        assert!(names_no_backslash_escapes(
            "SET sql_mode = 'no_backslash_escapes'"
        ));
        assert!(!names_no_backslash_escapes(
            "SET sql_mode = 'ANSI,TRADITIONAL'"
        ));
    }

    #[test]
    fn interpolates_like_pdo_pgsql() {
        let a = args![
            ":a" => "x'y\\z",
            ":b" => 2,
            ":n" => Value::Null,
            ":l" => Value::Bytes(vec![0, 0xff, b'\'']),
        ];
        let s = interpolate_pgsql("/* :a */ SELECT ':a', :a, :b, :n, :l, x::text", &a).unwrap();
        assert_eq!(
            s,
            "/* :a */ SELECT ':a', 'x''y\\z', '2', NULL, '\\x00ff27', x::text"
        );
        let p = to_positional(
            Driver::PgSql,
            "SELECT 'it''s $1 ?', :a, \"q:b\", :b, :a",
            &a,
        )
        .unwrap();
        assert_eq!(p.sql, "SELECT 'it''s $1 ?', $1, \"q:b\", $2, $1");
        let s = interpolate_positional_pgsql(&p.sql, &p.values).unwrap();
        assert_eq!(s, "SELECT 'it''s $1 ?', 'x''y\\z', \"q:b\", '2', 'x''y\\z'");
        assert!(interpolate_positional_pgsql("SELECT $2", &[Value::Int(1)]).is_err());
        assert!(interpolate_positional_pgsql("SELECT 1", &[Value::Int(1)]).is_err());
        assert!(quote_pgsql(&Value::Str("a\0b".into()), &mut String::new()).is_err());
    }

    #[test]
    fn pgsql_lexer_strings_comments_dollar_quotes() {
        let a = args![":a" => 1];
        // E'' strings escape with a backslash; '' strings do not.
        let p = to_positional(Driver::PgSql, "SELECT E'\\' :x', ':x\\', :a", &a).unwrap();
        assert_eq!(p.sql, "SELECT E'\\' :x', ':x\\', $1");
        // `--` comments, dollar quotes: `:x` and `$1` in them are text.
        let p = to_positional(
            Driver::PgSql,
            "SELECT $$ :x $1 $$, $t$:x$t$ -- :x $1\n, :a",
            &a,
        )
        .unwrap();
        assert_eq!(p.sql, "SELECT $$ :x $1 $$, $t$:x$t$ -- :x $1\n, $1");
        let s = interpolate_positional_pgsql(&p.sql, &p.values).unwrap();
        assert_eq!(s, "SELECT $$ :x $1 $$, $t$:x$t$ -- :x $1\n, '1'");
        // An identifier that ends in `e` before a quote is not an E string.
        let p = to_positional(Driver::PgSql, "SELECT note'\\', :a", &a).unwrap();
        assert_eq!(p.sql, "SELECT note'\\', $1");
    }

    #[test]
    fn finds_pgsql_quoting_settings() {
        assert!(names_pgsql_quoting_setting(
            "SET standard_conforming_strings = off"
        ));
        assert!(names_pgsql_quoting_setting("SET CLIENT_ENCODING TO 'SJIS'"));
        assert!(!names_pgsql_quoting_setting("SELECT 1"));
    }

    #[test]
    fn missing_argument_is_an_error() {
        assert!(to_positional(Driver::MySql, "SELECT :x", &Args::new()).is_err());
    }

    #[test]
    fn expands_lists() {
        let mut a = Args::new();
        let s = expand_list("x IN (:ids[])", ":ids[]", &[1.into(), 2.into()], &mut a).unwrap();
        assert_eq!(s, "x IN (:ids__0, :ids__1)");
        assert_eq!(a.len(), 2);
    }
}
