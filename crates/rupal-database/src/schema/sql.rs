//! DDL text of the driver `Schema` classes (`createTableSql()`,
//! `createFieldSql()`, `processField()`, `getFieldTypeMap()`, key SQL).

use base64::Engine;
use sha2::{Digest, Sha256};

use super::definition::{ColumnSize, ColumnType, DefaultValue, FieldSpec, KeyColumn, TableSpec};
use crate::driver::{Driver, Prefix};
use crate::value::format_float;
use crate::{Error, Result};

/// PostgreSQL `max_identifier_length` (default build).
pub const PGSQL_MAX_IDENTIFIER_LENGTH: usize = 63;

const MYSQL_COMMENT_MAX_TABLE: usize = 60;
const MYSQL_COMMENT_MAX_COLUMN: usize = 255;
const MYSQL_STRING_TYPES: &[&str] = &[
    "VARCHAR",
    "CHAR",
    "TINYTEXT",
    "MEDIUMTEXT",
    "LONGTEXT",
    "TEXT",
];

/// Quotes a string literal like `PDO::quote()` of the driver.
pub fn quote_literal(driver: Driver, s: &str) -> String {
    match driver {
        Driver::MySql => {
            let mut out = String::with_capacity(s.len() + 2);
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
            out
        }
        Driver::PgSql | Driver::Sqlite => format!("'{}'", s.replace('\'', "''")),
    }
}

/// `Schema::escapeDefaultValue()`.
fn escape_default(driver: Driver, v: &DefaultValue) -> String {
    match v {
        DefaultValue::Null => "NULL".into(),
        DefaultValue::Str(s) => quote_literal(driver, s),
        DefaultValue::Int(i) => i.to_string(),
        DefaultValue::Float(f) => format_float(*f),
    }
}

/// `Unicode::truncate($s, $max, TRUE, TRUE)` (word-safe, with ellipsis): the
/// one port in rupal-component (a cut before a word boundary keeps the
/// space, `... to show …`).
fn truncate_comment(s: &str, max: usize) -> String {
    rupal_component::unicode::truncate(s, i64::try_from(max).unwrap_or(i64::MAX), true, true, 1)
}

/// `prepareComment()`.
fn comment(driver: Driver, prefix: &Prefix, s: &str, max: Option<usize>) -> String {
    let mut c = s.to_owned();
    if let Some(m) = max {
        c = truncate_comment(&prefix.prefix_tables(&c), m);
    }
    quote_literal(driver, &c.replace(';', "."))
}

fn type_map(driver: Driver, t: ColumnType, size: ColumnSize) -> Option<&'static str> {
    use ColumnSize as S;
    use ColumnType as T;
    Some(match driver {
        Driver::MySql => match (t, size) {
            (T::VarcharAscii | T::Varchar, S::Normal) => "VARCHAR",
            (T::Char, S::Normal) => "CHAR",
            (T::Text, S::Tiny | S::Small) => "TINYTEXT",
            (T::Text, S::Medium) => "MEDIUMTEXT",
            (T::Text, S::Big) => "LONGTEXT",
            (T::Text, S::Normal) => "TEXT",
            (T::Serial | T::Int, S::Tiny) => "TINYINT",
            (T::Serial | T::Int, S::Small) => "SMALLINT",
            (T::Serial | T::Int, S::Medium) => "MEDIUMINT",
            (T::Serial | T::Int, S::Big) => "BIGINT",
            (T::Serial | T::Int, S::Normal) => "INT",
            (T::Float, S::Big) => "DOUBLE",
            (T::Float, _) => "FLOAT",
            (T::Numeric, S::Normal) => "DECIMAL",
            (T::Blob, S::Big) => "LONGBLOB",
            (T::Blob, S::Normal) => "BLOB",
            _ => return None,
        },
        Driver::PgSql => match (t, size) {
            (T::VarcharAscii | T::Varchar, S::Normal) => "varchar",
            (T::Char, S::Normal) => "character",
            (T::Text, _) => "text",
            (T::Int, S::Tiny | S::Small) => "smallint",
            (T::Int, S::Medium | S::Normal) => "int",
            (T::Int, S::Big) => "bigint",
            (T::Float, S::Big) => "double precision",
            (T::Float, _) => "real",
            (T::Numeric, S::Normal) => "numeric",
            (T::Blob, S::Big | S::Normal) => "bytea",
            (T::Serial, S::Big) => "bigserial",
            (T::Serial, _) => "serial",
            _ => return None,
        },
        Driver::Sqlite => match (t, size) {
            (T::VarcharAscii | T::Varchar, S::Normal) => "VARCHAR",
            (T::Char, S::Normal) => "CHAR",
            (T::Text, _) => "TEXT",
            (T::Serial | T::Int, _) => "INTEGER",
            (T::Float, _) => "FLOAT",
            (T::Numeric, S::Normal) => "NUMERIC",
            (T::Blob, S::Big | S::Normal) => "BLOB",
            _ => return None,
        },
    })
}

/// `processField()`: the driver type name of a field.
fn driver_type(driver: Driver, name: &str, f: &FieldSpec) -> Result<String> {
    let custom = match driver {
        Driver::MySql => f.mysql_type.as_ref().map(|t| t.to_uppercase()),
        Driver::PgSql => f.pgsql_type.as_ref().map(|t| t.to_lowercase()),
        Driver::Sqlite => f.sqlite_type.as_ref().map(|t| t.to_uppercase()),
    };
    if let Some(t) = custom {
        return Ok(t);
    }
    let t = f
        .type_
        .ok_or_else(|| Error::Schema(format!("field '{name}' has no type")))?;
    let mut out = type_map(driver, t, f.size_or_normal())
        .ok_or_else(|| {
            Error::Schema(format!(
                "no {driver} type for '{}:{}' (field '{name}')",
                t.as_str(),
                f.size_or_normal().as_str()
            ))
        })?
        .to_owned();
    if driver == Driver::PgSql && f.unsigned == Some(true) {
        out = match out.as_str() {
            "smallint" => "int".into(),
            "int" => "bigint".into(),
            _ => out,
        };
    }
    if driver == Driver::Sqlite && out == "NUMERIC" && f.scale.is_some() {
        out = "FLOAT".into();
    }
    Ok(out)
}

/// `createFieldSql()` of a driver (raw, with `[ident]` for MySQL).
pub fn field_sql(driver: Driver, prefix: &Prefix, name: &str, f: &FieldSpec) -> Result<String> {
    let ty = driver_type(driver, name, f)?;
    let serial = f.type_ == Some(ColumnType::Serial);
    let unsigned = f.unsigned == Some(true);
    match driver {
        Driver::MySql => {
            let mut sql = format!("[{name}] {ty}");
            if MYSQL_STRING_TYPES.contains(&ty.as_str()) {
                if let Some(l) = f.length {
                    sql.push_str(&format!("({l})"));
                }
                let ascii = f.type_ == Some(ColumnType::VarcharAscii);
                if ascii {
                    sql.push_str(" CHARACTER SET ascii");
                }
                if f.binary == Some(true) {
                    sql.push_str(" BINARY");
                } else if ascii {
                    sql.push_str(" COLLATE ascii_general_ci");
                }
            } else if let (Some(p), Some(s)) = (f.precision, f.scale) {
                sql.push_str(&format!("({p}, {s})"));
            }
            if unsigned {
                sql.push_str(" unsigned");
            }
            match f.not_null {
                Some(true) => sql.push_str(" NOT NULL"),
                Some(false) => sql.push_str(" NULL"),
                None => {}
            }
            if serial {
                sql.push_str(" auto_increment");
            }
            if let Some(d) = &f.default {
                sql.push_str(" DEFAULT ");
                sql.push_str(&escape_default(driver, d));
            }
            if f.not_null != Some(true) && matches!(f.default, None | Some(DefaultValue::Null)) {
                sql.push_str(" DEFAULT NULL");
            }
            if let Some(d) = f.description.as_deref().filter(|d| !d.is_empty()) {
                sql.push_str(" COMMENT ");
                sql.push_str(&comment(driver, prefix, d, Some(MYSQL_COMMENT_MAX_COLUMN)));
            }
            Ok(sql)
        }
        Driver::PgSql => {
            let mut sql = format!("\"{name}\" {ty}");
            if (ty == "varchar" || ty == "character") && f.length.is_some() {
                if let Some(l) = f.length {
                    sql.push_str(&format!("({l})"));
                }
            } else if let (Some(p), Some(s)) = (f.precision, f.scale) {
                sql.push_str(&format!("({p}, {s})"));
            }
            if unsigned {
                sql.push_str(&format!(" CHECK (\"{name}\" >= 0)"));
            }
            if !serial {
                match f.not_null {
                    Some(true) => sql.push_str(" NOT NULL"),
                    Some(false) => sql.push_str(" NULL"),
                    None => {}
                }
            }
            if let Some(d) = &f.default {
                sql.push_str(&format!(" default {}", escape_default(driver, d)));
            }
            Ok(sql)
        }
        Driver::Sqlite => {
            let n = crate::driver::escape_field(name);
            if serial {
                let mut sql = format!("{n} INTEGER PRIMARY KEY AUTOINCREMENT");
                if unsigned {
                    sql.push_str(&format!(" CHECK ({n}>= 0)"));
                }
                return Ok(sql);
            }
            let mut sql = format!("{n} {ty}");
            if ty == "VARCHAR" || ty == "TEXT" {
                if let Some(l) = f.length {
                    sql.push_str(&format!("({l})"));
                }
                if f.binary == Some(false) {
                    sql.push_str(" COLLATE NOCASE_UTF8");
                }
            }
            match f.not_null {
                Some(true) => sql.push_str(" NOT NULL"),
                Some(false) => sql.push_str(" NULL"),
                None => {}
            }
            if unsigned {
                sql.push_str(&format!(" CHECK ({n}>= 0)"));
            }
            let has_default = matches!(f.default, Some(ref d) if *d != DefaultValue::Null);
            if let Some(d) = f.default.as_ref().filter(|d| **d != DefaultValue::Null) {
                sql.push_str(" DEFAULT ");
                sql.push_str(&escape_default(driver, d));
            }
            if f.not_null != Some(true) && !has_default {
                sql.push_str(" DEFAULT NULL");
            }
            Ok(sql)
        }
    }
}

/// MySQL `getNormalizedIndexes()` for one index: string columns longer than
/// 191 characters (not `varchar_ascii`) get a 191 prefix.
fn mysql_normalize_index(
    spec: &TableSpec,
    index: &str,
    cols: &[KeyColumn],
) -> Result<Vec<KeyColumn>> {
    let mut out = Vec::with_capacity(cols.len());
    for c in cols {
        let f = spec.field(&c.name).ok_or_else(|| {
            Error::Schema(format!(
                "MySQL needs the '{}' field specification in order to normalize the '{index}' index",
                c.name
            ))
        })?;
        let ty = driver_type(Driver::MySql, &c.name, f)?;
        let mut c = c.clone();
        if MYSQL_STRING_TYPES.contains(&ty.as_str())
            && f.type_ != Some(ColumnType::VarcharAscii)
            && f.length.is_none_or(|l| l > 191)
        {
            c.length = Some(c.length.map_or(191, |l| l.min(191)));
        }
        out.push(c);
    }
    Ok(out)
}

/// MySQL `createKeySql()`.
pub fn mysql_key_sql(cols: &[KeyColumn]) -> String {
    cols.iter()
        .map(|c| match c.length {
            Some(l) => format!("[{}] ({l})", c.name),
            None => format!("[{}]", c.name),
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// MySQL `createKeysSql()`.
pub fn mysql_keys_sql(spec: &TableSpec) -> Result<Vec<String>> {
    let mut keys = Vec::new();
    if !spec.primary_key.is_empty() {
        keys.push(format!(
            "PRIMARY KEY ({})",
            mysql_key_sql(&spec.primary_key)
        ));
    }
    for (name, cols) in &spec.unique_keys {
        keys.push(format!("UNIQUE KEY [{name}] ({})", mysql_key_sql(cols)));
    }
    for (name, cols) in &spec.indexes {
        let cols = mysql_normalize_index(spec, name, cols)?;
        keys.push(format!("INDEX [{name}] ({})", mysql_key_sql(&cols)));
    }
    Ok(keys)
}

/// MySQL `ALTER TABLE ... ADD INDEX` for `addIndex()`.
pub fn mysql_add_index_sql(
    table: &str,
    name: &str,
    cols: &[KeyColumn],
    spec: &TableSpec,
) -> Result<String> {
    let cols = mysql_normalize_index(spec, name, cols)?;
    Ok(format!(
        "ALTER TABLE {{{table}}} ADD INDEX [{name}] ({})",
        mysql_key_sql(&cols)
    ))
}

/// PostgreSQL `hashBase64()`.
fn pg_hash_base64(data: &str) -> String {
    let hash = Sha256::digest(data.as_bytes());
    base64::engine::general_purpose::STANDARD
        .encode(hash)
        .replace(['+', '/'], "_")
        .replace('=', "")
}

/// PostgreSQL `ensureIdentifiersLength()`.
pub fn pg_identifier(prefix: &Prefix, table: &str, column: &str, tag: &str) -> String {
    let name = format!("{}__{column}__{tag}", prefix.table_name(table));
    if name.len() > PGSQL_MAX_IDENTIFIER_LENGTH {
        format!("\"drupal_{}_{tag}\"", pg_hash_base64(&name))
    } else {
        name
    }
}

fn pg_primary_key_sql(cols: &[KeyColumn]) -> String {
    cols.iter()
        .map(|c| format!("\"{}\"", c.name))
        .collect::<Vec<_>>()
        .join(", ")
}

/// PostgreSQL `_createKeySql()`.
fn pg_key_sql(cols: &[KeyColumn]) -> String {
    cols.iter()
        .map(|c| match c.length {
            Some(l) => format!("substr({}, 1, {l})", c.name),
            None => format!("\"{}\"", c.name),
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// PostgreSQL `_createIndexSql()`.
pub fn pg_index_sql(prefix: &Prefix, table: &str, name: &str, cols: &[KeyColumn]) -> String {
    format!(
        "CREATE INDEX {} ON {{{table}}} ({})",
        pg_identifier(prefix, table, name, "idx"),
        pg_key_sql(cols)
    )
}

/// SQLite `createKeySql()` (prefix lengths are ignored).
fn sqlite_key_sql(cols: &[KeyColumn]) -> String {
    cols.iter()
        .map(|c| format!("[{}]", c.name))
        .collect::<Vec<_>>()
        .join(", ")
}

/// SQLite `createIndexSql()` for unique keys and indexes.
pub fn sqlite_index_sql(
    prefix: &Prefix,
    table: &str,
    unique: &[(String, Vec<KeyColumn>)],
    indexes: &[(String, Vec<KeyColumn>)],
) -> Vec<String> {
    let schema = prefix.sqlite_schema();
    let mut out = Vec::new();
    for (kind, list) in [("UNIQUE INDEX", unique), ("INDEX", indexes)] {
        for (key, cols) in list {
            out.push(format!(
                "CREATE {kind} [{schema}].[{table}_{key}] ON [{table}] ({})\n",
                sqlite_key_sql(cols)
            ));
        }
    }
    out
}

fn ensure_not_null_primary_key(spec: &TableSpec) -> Result<()> {
    for k in &spec.primary_key {
        if let Some(f) = spec.field(&k.name)
            && f.not_null != Some(true)
        {
            return Err(Error::Schema(format!(
                "The '{}' field specification does not define 'not null' as TRUE.",
                k.name
            )));
        }
    }
    Ok(())
}

/// `createTableSql()`: the raw statements (with `{table}` and `[ident]`).
pub fn create_table_sql(
    driver: Driver,
    prefix: &Prefix,
    name: &str,
    spec: &TableSpec,
) -> Result<Vec<String>> {
    ensure_not_null_primary_key(spec)?;
    match driver {
        Driver::MySql => {
            let mut sql = format!("CREATE TABLE {{{name}}} (\n");
            for (fname, f) in &spec.fields {
                sql.push_str(&field_sql(driver, prefix, fname, f)?);
                sql.push_str(", \n");
            }
            let keys = mysql_keys_sql(spec)?;
            if !keys.is_empty() {
                sql.push_str(&keys.join(", \n"));
                sql.push_str(", \n");
            }
            sql.truncate(sql.len() - 3);
            sql.push_str("\n) ");
            sql.push_str(&format!(
                "ENGINE = {} DEFAULT CHARACTER SET {}",
                spec.mysql_engine.as_deref().unwrap_or("InnoDB"),
                spec.mysql_character_set.as_deref().unwrap_or("utf8mb4")
            ));
            if let Some(d) = spec.description.as_deref().filter(|d| !d.is_empty()) {
                sql.push_str(" COMMENT ");
                sql.push_str(&comment(driver, prefix, d, Some(MYSQL_COMMENT_MAX_TABLE)));
            }
            Ok(vec![sql])
        }
        Driver::PgSql => {
            let mut fields = Vec::with_capacity(spec.fields.len());
            for (fname, f) in &spec.fields {
                fields.push(field_sql(driver, prefix, fname, f)?);
            }
            let mut keys = Vec::new();
            if !spec.primary_key.is_empty() {
                keys.push(format!(
                    "CONSTRAINT {} PRIMARY KEY ({})",
                    pg_identifier(prefix, name, "", "pkey"),
                    pg_primary_key_sql(&spec.primary_key)
                ));
            }
            for (k, cols) in &spec.unique_keys {
                keys.push(format!(
                    "CONSTRAINT {} UNIQUE ({})",
                    pg_identifier(prefix, name, k, "key"),
                    pg_primary_key_sql(cols)
                ));
            }
            let mut sql = format!("CREATE TABLE {{{name}}} (\n\t");
            sql.push_str(&fields.join(",\n\t"));
            if !keys.is_empty() {
                sql.push_str(",\n\t");
            }
            sql.push_str(&keys.join(",\n\t"));
            sql.push_str("\n)");
            let mut out = vec![sql];
            for (k, cols) in &spec.indexes {
                out.push(pg_index_sql(prefix, name, k, cols));
            }
            if let Some(d) = spec.description.as_deref().filter(|d| !d.is_empty()) {
                out.push(format!(
                    "COMMENT ON TABLE {{{name}}} IS {}",
                    comment(driver, prefix, d, None)
                ));
            }
            for (fname, f) in &spec.fields {
                if let Some(d) = f.description.as_deref().filter(|d| !d.is_empty()) {
                    out.push(format!(
                        "COMMENT ON COLUMN {{{name}}}.{fname} IS {}",
                        comment(driver, prefix, d, None)
                    ));
                }
            }
            Ok(out)
        }
        Driver::Sqlite => {
            let mut cols = Vec::with_capacity(spec.fields.len() + 1);
            let mut pk = spec.primary_key.clone();
            for (fname, f) in &spec.fields {
                if f.type_ == Some(ColumnType::Serial) {
                    pk.retain(|k| k.name != *fname);
                }
                cols.push(field_sql(driver, prefix, fname, f)?);
            }
            if !pk.is_empty() {
                cols.push(format!(" PRIMARY KEY ({})", sqlite_key_sql(&pk)));
            }
            let mut out = vec![format!(
                "CREATE TABLE {{{name}}} (\n{}\n)\n",
                cols.join(", \n")
            )];
            out.extend(sqlite_index_sql(
                prefix,
                name,
                &spec.unique_keys,
                &spec.indexes,
            ));
            Ok(out)
        }
    }
}
