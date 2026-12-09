//! sqlx pools per driver (one enum, no `sqlx::Any`), binding and row decoding.

use sqlx::{AssertSqlSafe, Column, Row as _, TypeInfo, ValueRef};

use super::{ConnectionOptions, ExecResult};
use crate::driver::Driver;
use crate::value::Value;
use crate::{Error, Result};

/// One result row: column names and values in select order.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Row(Vec<(String, Value)>);

impl Row {
    /// The value of a column.
    ///
    /// With duplicate column names the last one wins, like PDO `FETCH_ASSOC`.
    pub fn get(&self, column: &str) -> Option<&Value> {
        self.0
            .iter()
            .rev()
            .find(|(c, _)| c == column)
            .map(|(_, v)| v)
    }

    /// A text column.
    pub fn get_str(&self, column: &str) -> Option<&str> {
        self.get(column).and_then(Value::as_str)
    }

    /// An integer column (any integer type, also numeric text).
    pub fn get_i64(&self, column: &str) -> Option<i64> {
        self.get(column).and_then(Value::as_i64)
    }

    /// Columns and values.
    pub fn columns(&self) -> &[(String, Value)] {
        &self.0
    }

    /// The values in column order.
    pub fn into_values(self) -> Vec<Value> {
        self.0.into_iter().map(|(_, v)| v).collect()
    }

    /// All values as PHP PDO strings (`NULL` is `None`).
    pub fn to_strings(&self) -> Vec<(String, Option<String>)> {
        self.0
            .iter()
            .map(|(c, v)| (c.clone(), v.to_php_string()))
            .collect()
    }

    /// The row like PDO `FETCH_ASSOC`: one entry per column name, at the
    /// position of its first column, with the value of its last column.
    pub fn to_assoc(&self) -> Vec<(String, Option<String>)> {
        let mut out: Vec<(String, Option<String>)> = Vec::with_capacity(self.0.len());
        for (c, v) in &self.0 {
            let s = v.to_php_string();
            if let Some(slot) = out.iter_mut().find(|(k, _)| k == c) {
                slot.1 = s;
            } else {
                out.push((c.clone(), s));
            }
        }
        out
    }
}

/// The pool of one driver.
#[derive(Debug)]
pub(crate) enum Backend {
    #[cfg(feature = "mysql")]
    MySql(sqlx::MySqlPool),
    #[cfg(feature = "postgres")]
    Pg(sqlx::PgPool),
    #[cfg(feature = "sqlite")]
    Sqlite(sqlx::SqlitePool),
}

/// A connection taken from the pool for a transaction.
#[derive(Debug)]
pub(crate) enum TxConn {
    #[cfg(feature = "mysql")]
    MySql(sqlx::pool::PoolConnection<sqlx::MySql>),
    #[cfg(feature = "postgres")]
    Pg(sqlx::pool::PoolConnection<sqlx::Postgres>),
    #[cfg(feature = "sqlite")]
    Sqlite(sqlx::pool::PoolConnection<sqlx::Sqlite>),
}

macro_rules! bind_values {
    ($q:expr, $values:expr, $null:expr) => {{
        let mut q = $q;
        for v in $values {
            q = match v {
                Value::Null => q.bind($null),
                Value::Int(i) => q.bind(*i),
                Value::Float(f) => q.bind(*f),
                Value::Str(s) => q.bind(s.clone()),
                Value::Bytes(b) => q.bind(b.clone()),
            };
        }
        q
    }};
}

/// MySQL and MariaDB: PDO's emulated prepares (`PDO::ATTR_EMULATE_PREPARES`). The values go into the SQL text as quoted
/// literals and the statement is sent with the text protocol (`COM_QUERY`),
/// so the server plans the same statement text as for PHP Drupal; a
/// server-side prepared statement can get another plan and another row
/// order. This also runs `SAVEPOINT` and the DDL that
/// MySQL refuses as prepared statements (error 1295).
#[cfg(feature = "mysql")]
fn emulate_prepare(sql: &str, values: &[Value]) -> Result<String> {
    if crate::placeholder::names_no_backslash_escapes(sql) {
        return Err(Error::InvalidQuery(
            "NO_BACKSLASH_ESCAPES is not supported: values are quoted with backslash escapes \
             (emulated prepares)"
                .into(),
        ));
    }
    if values.is_empty() {
        return Ok(sql.to_owned());
    }
    // A value could turn the mode on (`SET sql_mode = :mode`); values are
    // data, so only the statement text is checked, and no statement that
    // names `sql_mode` may take values.
    if crate::placeholder::names_sql_mode(sql) {
        return Err(Error::InvalidQuery(
            "set sql_mode with literal text, not with placeholders".into(),
        ));
    }
    crate::placeholder::interpolate_positional_mysql(sql, values)
}

/// PostgreSQL: PDO pgsql's emulated prepares (Drupal also sets
/// `PDO::ATTR_EMULATE_PREPARES`). The
/// values go into the SQL text as untyped quoted literals (blob fields as
/// `'\x..'`) and the statement is sent with the simple query protocol, so
/// the server types and plans the same statement text as for PHP Drupal.
#[cfg(feature = "postgres")]
fn emulate_prepare_pgsql(sql: &str, values: &[Value]) -> Result<String> {
    // `standard_conforming_strings` off (or another client encoding) would
    // make the quoting unsafe: no statement may name them; the connection
    // turns the setting on when it opens.
    if crate::placeholder::names_pgsql_quoting_setting(sql) {
        return Err(Error::InvalidQuery(
            "standard_conforming_strings and client_encoding cannot be changed: values are \
             quoted for standard_conforming_strings = on and UTF-8"
                .into(),
        ));
    }
    if values.is_empty() {
        return Ok(sql.to_owned());
    }
    crate::placeholder::interpolate_positional_pgsql(sql, values)
}

#[cfg(feature = "mysql")]
fn mysql_value(row: &sqlx::mysql::MySqlRow, i: usize) -> Result<Value> {
    let raw = row.try_get_raw(i)?;
    if raw.is_null() {
        return Ok(Value::Null);
    }
    let ty = raw.type_info().name().to_owned();
    let t = ty.as_str();
    if t.contains("INT") && t.contains("UNSIGNED") {
        let v: u64 = row.try_get(i)?;
        return Ok(Value::from(v));
    }
    if t.contains("INT") || t == "YEAR" {
        return Ok(Value::Int(row.try_get::<i64, _>(i)?));
    }
    if t == "FLOAT" || t == "DOUBLE" {
        return Ok(Value::Float(row.try_get::<f64, _>(i)?));
    }
    if t.contains("BLOB") || t.contains("BINARY") {
        return Ok(Value::Bytes(row.try_get_unchecked::<Vec<u8>, _>(i)?));
    }
    // Text, DECIMAL, dates: the bytes are the text form.
    let b: Vec<u8> = row.try_get_unchecked(i)?;
    Ok(Value::Str(String::from_utf8_lossy(&b).into_owned()))
}

#[cfg(feature = "postgres")]
fn pg_value(row: &sqlx::postgres::PgRow, i: usize) -> Result<Value> {
    let raw = row.try_get_raw(i)?;
    if raw.is_null() {
        return Ok(Value::Null);
    }
    let ty = raw.type_info().name().to_owned();
    Ok(match ty.as_str() {
        "INT2" => Value::Int(i64::from(row.try_get::<i16, _>(i)?)),
        "INT4" => Value::Int(i64::from(row.try_get::<i32, _>(i)?)),
        "INT8" => Value::Int(row.try_get::<i64, _>(i)?),
        "OID" => Value::Int(i64::from(
            row.try_get::<sqlx::postgres::types::Oid, _>(i)?.0,
        )),
        "FLOAT4" => Value::Float(f64::from(row.try_get::<f32, _>(i)?)),
        "FLOAT8" => Value::Float(row.try_get::<f64, _>(i)?),
        "BOOL" => Value::Int(i64::from(row.try_get::<bool, _>(i)?)),
        "BYTEA" => Value::Bytes(row.try_get::<Vec<u8>, _>(i)?),
        "TEXT" | "VARCHAR" | "BPCHAR" | "NAME" | "CHAR" | "UNKNOWN" => {
            Value::Str(row.try_get::<String, _>(i)?)
        }
        // Drupal's `numeric` type (`cache_*.created`): the text form, as PDO
        // gives it to PHP (and as MySQL's DECIMAL reads above). Rows come
        // from the simple query protocol (`raw_sql`), whose values are text.
        "NUMERIC" if raw.format() == sqlx::postgres::PgValueFormat::Text => Value::Str(
            raw.as_str()
                .map_err(|e| Error::Connection(e.to_string()))?
                .to_owned(),
        ),
        other => {
            return Err(Error::Connection(format!(
                "cannot decode PostgreSQL type {other}; cast the column to text"
            )));
        }
    })
}

#[cfg(feature = "sqlite")]
fn sqlite_value(row: &sqlx::sqlite::SqliteRow, i: usize) -> Result<Value> {
    let raw = row.try_get_raw(i)?;
    if raw.is_null() {
        return Ok(Value::Null);
    }
    let ty = raw.type_info().name().to_owned();
    Ok(match ty.as_str() {
        "INTEGER" => Value::Int(row.try_get_unchecked::<i64, _>(i)?),
        "REAL" => Value::Float(row.try_get_unchecked::<f64, _>(i)?),
        "BLOB" => Value::Bytes(row.try_get_unchecked::<Vec<u8>, _>(i)?),
        _ => Value::Str(row.try_get_unchecked::<String, _>(i)?),
    })
}

macro_rules! rows {
    ($rows:expr, $decode:ident) => {{
        let mut out = Vec::with_capacity($rows.len());
        for r in &$rows {
            let mut cols = Vec::with_capacity(r.columns().len());
            for (i, c) in r.columns().iter().enumerate() {
                cols.push((c.name().to_owned(), $decode(r, i)?));
            }
            out.push(Row(cols));
        }
        Ok(out)
    }};
}

impl Backend {
    pub(crate) async fn connect(
        url: &str,
        options: &ConnectionOptions,
    ) -> Result<(Self, Driver, String)> {
        let max = options.max_connections.unwrap_or(5);
        let scheme = url.split(':').next().unwrap_or_default();
        match scheme {
            #[cfg(feature = "mysql")]
            "mysql" | "mariadb" => {
                use sqlx::mysql::{MySqlConnectOptions, MySqlPoolOptions};
                let url = url.replacen("mariadb:", "mysql:", 1);
                let opts: MySqlConnectOptions = url.parse()?;
                let opts = opts
                    .pipes_as_concat(false)
                    .no_engine_substitution(false)
                    .found_rows(true)
                    .charset("utf8mb4");
                let database = opts.get_database().unwrap_or_default().to_owned();
                let pool = MySqlPoolOptions::new()
                    .max_connections(max)
                    .after_connect(|conn, _meta| {
                        Box::pin(async move {
                            sqlx::query("SET sql_mode = 'ANSI,TRADITIONAL'")
                                .execute(&mut *conn)
                                .await?;
                            Ok(())
                        })
                    })
                    .connect_with(opts)
                    .await?;
                Ok((Backend::MySql(pool), Driver::MySql, database))
            }
            #[cfg(feature = "postgres")]
            "postgres" | "postgresql" | "pgsql" => {
                use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
                let url = url.replacen("pgsql:", "postgres:", 1);
                let opts: PgConnectOptions = url.parse()?;
                let pool = PgPoolOptions::new()
                    .max_connections(max)
                    .after_connect(|conn, _meta| {
                        Box::pin(async move {
                            // The default since PostgreSQL 9.1; quote_pgsql()
                            // needs it.
                            // Rows come in the text format of the simple
                            // query protocol: sqlx decodes `bytea` only in
                            // the hex output (Drupal's installer sets the
                            // database default to `escape`).
                            sqlx::raw_sql(
                                "SET standard_conforming_strings = on; SET bytea_output = 'hex'",
                            )
                            .execute(&mut *conn)
                            .await?;
                            Ok(())
                        })
                    })
                    .connect_with(opts)
                    .await?;
                Ok((Backend::Pg(pool), Driver::PgSql, "public".to_owned()))
            }
            #[cfg(feature = "sqlite")]
            "sqlite" => {
                use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions};
                let opts: SqliteConnectOptions = url.parse()?;
                let opts = opts
                    .create_if_missing(true)
                    .journal_mode(SqliteJournalMode::Wal)
                    .collation("NOCASE_UTF8", |a: &str, b: &str| {
                        a.to_lowercase().cmp(&b.to_lowercase())
                    });
                // SQLite allows one writer: a pool of one connection keeps
                // transactions and `ATTACH` on the same connection.
                let pool = SqlitePoolOptions::new()
                    .max_connections(1)
                    .connect_with(opts)
                    .await?;
                Ok((Backend::Sqlite(pool), Driver::Sqlite, "main".to_owned()))
            }
            other => Err(Error::Connection(format!(
                "unsupported database URL scheme `{other}` (or the Cargo feature is off)"
            ))),
        }
    }

    pub(crate) async fn acquire(&self) -> Result<TxConn> {
        Ok(match self {
            #[cfg(feature = "mysql")]
            Backend::MySql(p) => TxConn::MySql(p.acquire().await?),
            #[cfg(feature = "postgres")]
            Backend::Pg(p) => TxConn::Pg(p.acquire().await?),
            #[cfg(feature = "sqlite")]
            Backend::Sqlite(p) => TxConn::Sqlite(p.acquire().await?),
        })
    }

    pub(crate) async fn execute(&self, sql: &str, values: &[Value]) -> Result<ExecResult> {
        let mut c = self.acquire().await?;
        c.execute(sql, values).await
    }

    pub(crate) async fn fetch_all(&self, sql: &str, values: &[Value]) -> Result<Vec<super::Row>> {
        let mut c = self.acquire().await?;
        c.fetch_all(sql, values).await
    }
}

impl TxConn {
    /// Closes the connection when it is dropped instead of returning it to
    /// the pool: the server then rolls back its open transaction.
    pub(crate) fn close_on_drop(&mut self) {
        match self {
            #[cfg(feature = "mysql")]
            TxConn::MySql(c) => c.close_on_drop(),
            #[cfg(feature = "postgres")]
            TxConn::Pg(c) => c.close_on_drop(),
            #[cfg(feature = "sqlite")]
            TxConn::Sqlite(c) => c.close_on_drop(),
        }
    }

    pub(crate) async fn execute(&mut self, sql: &str, values: &[Value]) -> Result<ExecResult> {
        let sql = sql.to_owned();
        match self {
            #[cfg(feature = "mysql")]
            TxConn::MySql(c) => {
                let sql = emulate_prepare(&sql, values)?;
                let r = sqlx::raw_sql(AssertSqlSafe(sql)).execute(&mut **c).await?;
                let id = i64::try_from(r.last_insert_id()).ok().filter(|i| *i != 0);
                Ok(ExecResult {
                    rows_affected: r.rows_affected(),
                    last_insert_id: id,
                })
            }
            #[cfg(feature = "postgres")]
            TxConn::Pg(c) => {
                let sql = emulate_prepare_pgsql(&sql, values)?;
                let r = sqlx::raw_sql(AssertSqlSafe(sql)).execute(&mut **c).await?;
                Ok(ExecResult {
                    rows_affected: r.rows_affected(),
                    last_insert_id: None,
                })
            }
            #[cfg(feature = "sqlite")]
            TxConn::Sqlite(c) => {
                let q = bind_values!(sqlx::query(AssertSqlSafe(sql)), values, None::<String>);
                let r = q.execute(&mut **c).await?;
                Ok(ExecResult {
                    rows_affected: r.rows_affected(),
                    last_insert_id: Some(r.last_insert_rowid()).filter(|i| *i != 0),
                })
            }
        }
    }

    pub(crate) async fn fetch_all(
        &mut self,
        sql: &str,
        values: &[Value],
    ) -> Result<Vec<super::Row>> {
        let sql = sql.to_owned();
        match self {
            #[cfg(feature = "mysql")]
            TxConn::MySql(c) => {
                let sql = emulate_prepare(&sql, values)?;
                let rows = sqlx::raw_sql(AssertSqlSafe(sql))
                    .fetch_all(&mut **c)
                    .await?;
                rows!(rows, mysql_value)
            }
            #[cfg(feature = "postgres")]
            TxConn::Pg(c) => {
                let sql = emulate_prepare_pgsql(&sql, values)?;
                let rows = sqlx::raw_sql(AssertSqlSafe(sql))
                    .fetch_all(&mut **c)
                    .await?;
                rows!(rows, pg_value)
            }
            #[cfg(feature = "sqlite")]
            TxConn::Sqlite(c) => {
                let q = bind_values!(sqlx::query(AssertSqlSafe(sql)), values, None::<String>);
                let rows = q.fetch_all(&mut **c).await?;
                rows!(rows, sqlite_value)
            }
        }
    }
}
