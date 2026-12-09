//! Database drivers and the SQL text rules that depend on them.
//!
//! Drupal: `Connection::escapeTable()`, `escapeField()`, `escapeAlias()`,
//! `escapeLike()`, `prefixTables()`, `quoteIdentifiers()`, `makeComment()` and
//! `preprocessStatement()`. All three core drivers use `"` as identifier quote
//! (MySQL runs in `ANSI` SQL mode).

use std::fmt;

/// A database driver (Drupal: `Connection::driver()`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Driver {
    /// MySQL and MariaDB (`mysql`).
    MySql,
    /// PostgreSQL (`pgsql`).
    PgSql,
    /// SQLite (`sqlite`).
    Sqlite,
}

impl Driver {
    /// The Drupal driver name: `mysql`, `pgsql` or `sqlite`.
    pub fn name(self) -> &'static str {
        match self {
            Driver::MySql => "mysql",
            Driver::PgSql => "pgsql",
            Driver::Sqlite => "sqlite",
        }
    }

    /// Parses a Drupal driver name.
    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "mysql" => Some(Driver::MySql),
            "pgsql" => Some(Driver::PgSql),
            "sqlite" => Some(Driver::Sqlite),
            _ => None,
        }
    }
}

impl fmt::Display for Driver {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

/// The identifier quote of all core drivers.
pub const QUOTE: char = '"';

fn keep(s: &str, dot: bool) -> String {
    s.chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '_' || (dot && *c == '.'))
        .collect()
}

/// `Connection::escapeTable()`: keeps `[A-Za-z0-9_.]`, no quotes.
pub fn escape_table(table: &str) -> String {
    keep(table, true)
}

/// `Connection::escapeField()`: keeps `[A-Za-z0-9_.]` and quotes each part.
/// The empty string stays empty (used by `EXISTS` conditions).
pub fn escape_field(field: &str) -> String {
    if field.is_empty() {
        return String::new();
    }
    let escaped = keep(field, true);
    format!("{QUOTE}{}{QUOTE}", escaped.replace('.', "\".\""))
}

/// `Connection::escapeAlias()`: keeps `[A-Za-z0-9_]` and quotes.
pub fn escape_alias(alias: &str) -> String {
    format!("{QUOTE}{}{QUOTE}", keep(alias, false))
}

/// `Connection::escapeLike()`: `addcslashes($string, '\%_')`.
pub fn escape_like(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        if matches!(c, '\\' | '%' | '_') {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// The pattern of a `LIKE` for the values that start with `prefix`:
/// `escape_like(prefix) . '%'`. A raw statement adds
/// [`Driver::like_escape()`] after the placeholder.
pub fn like_prefix(prefix: &str) -> String {
    format!("{}%", escape_like(prefix))
}

impl Driver {
    /// The `ESCAPE` clause of a `LIKE` in a raw statement whose pattern is
    /// escaped with [`escape_like()`] (escape character `\`, like the
    /// condition builder): MySQL ` ESCAPE '\\'`, SQLite ` ESCAPE '\'`
    /// (SQLite has no escape character without it), PostgreSQL none (its
    /// default escape character is `\`).
    pub fn like_escape(self) -> &'static str {
        match self {
            Driver::MySql => " ESCAPE '\\\\'",
            Driver::Sqlite => " ESCAPE '\\'",
            Driver::PgSql => "",
        }
    }
}

/// `Connection::makeComment()`: `/* a. b */ ` with `*` and `;` filtered.
pub fn make_comment(comments: &[String]) -> String {
    if comments.is_empty() {
        return String::new();
    }
    let comment = comments.join(". ");
    let filtered = comment.replace('*', " * ").replace(';', ".");
    format!("/* {filtered} */ ")
}

/// Table prefix rules of one connection (Drupal: `setPrefix()`, `prefixTables()`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Prefix {
    driver: Driver,
    prefix: String,
}

impl Prefix {
    /// A prefix for a driver. The empty string means no prefix.
    pub fn new(driver: Driver, prefix: impl Into<String>) -> Self {
        Self {
            driver,
            prefix: prefix.into(),
        }
    }

    /// The prefix as configured (`pfx_`).
    pub fn as_str(&self) -> &str {
        &self.prefix
    }

    /// The prefix that Drupal puts in front of table names. SQLite attaches a
    /// database for a prefix, so `pfx_` becomes the schema `pfx_.`.
    fn effective(&self) -> String {
        if self.driver == Driver::Sqlite && !self.prefix.is_empty() {
            format!("{}.", self.prefix)
        } else {
            self.prefix.clone()
        }
    }

    /// The text that replaces `{`.
    fn open(&self) -> String {
        format!("{QUOTE}{}", self.effective().replace('.', "\".\""))
    }

    /// `Connection::prefixTables()`: `{node}` becomes `"pfx_node"`.
    pub fn prefix_tables(&self, sql: &str) -> String {
        let open = self.open();
        let mut out = String::with_capacity(sql.len() + 16);
        for c in sql.chars() {
            match c {
                '{' => out.push_str(&open),
                '}' => out.push(QUOTE),
                _ => out.push(c),
            }
        }
        out
    }

    /// The table name with the prefix, without quotes (`pfx_node`). For SQLite
    /// the prefix is a schema name, so the table name is unchanged.
    pub fn table_name(&self, table: &str) -> String {
        if self.driver == Driver::Sqlite {
            table.to_owned()
        } else {
            format!("{}{table}", self.prefix)
        }
    }

    /// The schema of a table for SQLite (`main`, or the prefix).
    pub fn sqlite_schema(&self) -> &str {
        if self.prefix.is_empty() {
            "main"
        } else {
            &self.prefix
        }
    }
}

/// `Connection::quoteIdentifiers()`: `[x]` becomes `"x"`.
pub fn quote_identifiers(sql: &str) -> String {
    sql.replace(['[', ']'], "\"")
}

/// `Connection::preprocessStatement()` with default options: trims trailing
/// whitespace and `;`, refuses a `;` inside, replaces `{table}` and `[ident]`.
pub fn preprocess(prefix: &Prefix, sql: &str) -> Result<String, crate::Error> {
    let trimmed = sql.trim_end_matches([' ', '\u{a0}', '\t', '\n', '\r', '\0', '\u{b}', ';']);
    if trimmed.contains(';') {
        return Err(crate::Error::InvalidQuery(
            "; is not supported in SQL strings. Use only one statement at a time.".into(),
        ));
    }
    Ok(quote_identifiers(&prefix.prefix_tables(trimmed)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escape_rules() {
        assert_eq!(escape_field("n.nid"), "\"n\".\"nid\"");
        assert_eq!(escape_field(""), "");
        assert_eq!(escape_alias("n.nid"), "\"nnid\"");
        assert_eq!(escape_table("my-table!"), "mytable");
        assert_eq!(escape_like("50%_off"), "50\\%\\_off");
    }

    #[test]
    fn prefix_rules() {
        let p = Prefix::new(Driver::MySql, "pfx_");
        assert_eq!(p.prefix_tables("{node} n"), "\"pfx_node\" n");
        let s = Prefix::new(Driver::Sqlite, "pfx_");
        assert_eq!(s.prefix_tables("{node} n"), "\"pfx_\".\"node\" n");
    }
}
