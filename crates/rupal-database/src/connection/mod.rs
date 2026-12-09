//! Database connections: pools per driver, execution, rows, transactions.

mod backend;
mod schema;
mod transaction;

use std::collections::HashMap;
use std::sync::{Arc, Mutex as StdMutex};

pub use backend::Row;
pub use transaction::Transaction;
pub(crate) use transaction::TxScope;

use crate::driver::{Driver, Prefix, preprocess};
use crate::placeholder::to_positional;
use crate::query::{Delete, Insert, Merge, MergeStatus, Select, Truncate, Update, Upsert};
use crate::scope::{self, ScopeLookup};
use crate::value::{Args, Value};
use crate::{Error, Result};
use backend::Backend;

/// Source of [`Connection`] IDs (the key of a connection's state in a
/// [`crate::DatabaseScope`]).
static NEXT_CONNECTION_ID: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

/// The result of a statement that returns no rows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ExecResult {
    /// Affected rows (MySQL: matched rows, like `MYSQL_ATTR_FOUND_ROWS`).
    pub rows_affected: u64,
    /// The last insert ID, if the driver reports one.
    pub last_insert_id: Option<i64>,
}

/// The hook point for query alter hooks (`hook_query_alter()`,
/// `hook_query_TAG_alter()`). Called for tagged select queries before they
/// run (Drupal: `Select::preExecute()`).
pub trait QueryAlter: Send + Sync + std::fmt::Debug {
    /// Alters a select query. `tags` is the hook list: `query`, then
    /// `query_<tag>` for each tag.
    fn alter(&self, hooks: &[String], query: &mut Select);
}

/// Options of a connection.
#[derive(Debug, Clone, Default)]
pub struct ConnectionOptions {
    /// Table prefix (`$databases['default']['default']['prefix']`).
    pub prefix: String,
    /// Maximum pool size (default 5).
    pub max_connections: Option<u32>,
}

/// PostgreSQL table information (Drupal: `queryTableInformation()`).
#[derive(Debug, Clone, Default)]
pub(crate) struct TableInfo {
    pub(crate) serial_fields: Vec<String>,
    pub(crate) sequences: Vec<String>,
    pub(crate) blob_fields: Vec<String>,
}

/// A connection to one database (Drupal: `Database\Connection`).
#[derive(Debug)]
pub struct Connection {
    driver: Driver,
    prefix: Prefix,
    backend: Backend,
    database: String,
    /// The key of this connection's transaction state in a scope.
    id: u64,
    /// The transaction state of code that runs outside any
    /// [`crate::DatabaseScope`] (CLI, tests, installer).
    default_tx: Arc<TxScope>,
    alter: Option<Arc<dyn QueryAlter>>,
    table_info: StdMutex<HashMap<String, TableInfo>>,
}

impl Connection {
    /// Connects with a URL: `mysql://user:pass@host:port/db`,
    /// `postgres://...` (or `pgsql://`), `sqlite://path` (or `sqlite::memory:`).
    pub async fn connect(url: &str, options: ConnectionOptions) -> Result<Self> {
        let (backend, driver, database) = Backend::connect(url, &options).await?;
        let conn = Self {
            driver,
            prefix: Prefix::new(driver, options.prefix.clone()),
            backend,
            database,
            id: NEXT_CONNECTION_ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
            default_tx: Arc::new(TxScope::default()),
            alter: None,
            table_info: StdMutex::new(HashMap::new()),
        };
        if driver == Driver::Sqlite && !options.prefix.is_empty() {
            conn.attach_sqlite_prefix(url, &options.prefix).await?;
        }
        Ok(conn)
    }

    async fn attach_sqlite_prefix(&self, url: &str, prefix: &str) -> Result<()> {
        let path = url
            .trim_start_matches("sqlite://")
            .trim_start_matches("sqlite:");
        let file = if path == ":memory:" {
            path.to_owned()
        } else {
            format!("{path}-{prefix}")
        };
        let args = crate::args![":database_file" => file, ":database" => prefix];
        self.query("ATTACH DATABASE :database_file AS :database", &args)
            .await?;
        Ok(())
    }

    /// Sets the query alter hook point.
    pub fn set_query_alter(&mut self, alter: Arc<dyn QueryAlter>) {
        self.alter = Some(alter);
    }

    /// The driver.
    pub fn driver(&self) -> Driver {
        self.driver
    }

    /// The table prefix.
    pub fn prefix(&self) -> &Prefix {
        &self.prefix
    }

    /// The database name (MySQL) or schema (`public` for PostgreSQL, `main`
    /// for SQLite).
    pub fn database(&self) -> &str {
        &self.database
    }

    /// `prefixTables()` and `quoteIdentifiers()`.
    pub fn preprocess(&self, sql: &str) -> Result<String> {
        preprocess(&self.prefix, sql)
    }

    /// `select($table, $alias)`.
    pub fn select(&self, table: &str, alias: Option<&str>) -> Select {
        Select::new(self.driver, table, alias)
    }

    /// `insert($table)`.
    pub fn insert(&self, table: &str) -> Insert {
        Insert::new(self.driver, table)
    }

    /// `update($table)`.
    pub fn update(&self, table: &str) -> Update {
        Update::new(self.driver, table)
    }

    /// `delete($table)`.
    pub fn delete(&self, table: &str) -> Delete {
        Delete::new(self.driver, table)
    }

    /// `merge($table)`.
    pub fn merge(&self, table: &str) -> Merge {
        Merge::new(self.driver, table)
    }

    /// `upsert($table)`.
    pub fn upsert(&self, table: &str) -> Upsert {
        Upsert::new(self.driver, table)
    }

    /// `truncate($table)`.
    pub fn truncate(&self, table: &str) -> Truncate {
        Truncate::new(self.driver, table)
    }

    /// The transaction state of the current scope for this connection;
    /// `None` when the current [`crate::DatabaseScope`] has no transaction
    /// state for it (then statements go straight to the pool).
    pub(crate) fn tx_scope(&self) -> Option<Arc<TxScope>> {
        match scope::lookup(self.id, false) {
            ScopeLookup::Scoped(s) => s,
            ScopeLookup::Unscoped => Some(Arc::clone(&self.default_tx)),
        }
    }

    /// Like [`Self::tx_scope`], but makes the state in the current scope.
    pub(crate) fn tx_scope_or_create(&self) -> Arc<TxScope> {
        match scope::lookup(self.id, true) {
            ScopeLookup::Scoped(Some(s)) => s,
            ScopeLookup::Scoped(None) | ScopeLookup::Unscoped => Arc::clone(&self.default_tx),
        }
    }

    /// Runs a statement that returns no rows. `sql` may contain `{table}`,
    /// `[ident]` and `:name` placeholders.
    pub async fn query(&self, sql: &str, args: &Args) -> Result<ExecResult> {
        let sql = self.preprocess(sql)?;
        let p = to_positional(self.driver, &sql, args)?;
        scope::count_query(&p.sql, &p.values);
        if let Some(tx) = self.tx_scope() {
            let mut state = tx.tx.lock().await;
            tx.flush_pending(&mut state).await?;
            if let Some(c) = state.conn.as_mut() {
                return c.execute(&p.sql, &p.values).await;
            }
            // No transaction: the lock is released before the query, so
            // concurrent statements use the pool in parallel.
        }
        self.backend.execute(&p.sql, &p.values).await
    }

    /// Runs a statement and returns all rows.
    pub async fn fetch_all(&self, sql: &str, args: &Args) -> Result<Vec<Row>> {
        let sql = self.preprocess(sql)?;
        let p = to_positional(self.driver, &sql, args)?;
        scope::count_query(&p.sql, &p.values);
        if let Some(tx) = self.tx_scope() {
            let mut state = tx.tx.lock().await;
            tx.flush_pending(&mut state).await?;
            if let Some(c) = state.conn.as_mut() {
                return c.fetch_all(&p.sql, &p.values).await;
            }
        }
        self.backend.fetch_all(&p.sql, &p.values).await
    }

    /// Runs a statement and returns the first column of the first row.
    pub async fn fetch_field(&self, sql: &str, args: &Args) -> Result<Option<Value>> {
        let rows = self.fetch_all(sql, args).await?;
        Ok(rows
            .into_iter()
            .next()
            .and_then(|r| r.into_values().into_iter().next()))
    }

    /// Executes a select query (runs the alter hook point for tagged queries).
    pub async fn execute_select(&self, query: &Select) -> Result<Vec<Row>> {
        let mut q = query.clone();
        if let Some(alter) = &self.alter
            && !q.tags().is_empty()
        {
            let mut hooks = vec!["query".to_owned()];
            hooks.extend(q.tags().iter().map(|t| format!("query_{t}")));
            alter.alter(&hooks, &mut q);
        }
        let (sql, args) = q.to_sql()?;
        self.fetch_all(&sql, &args).await
    }

    /// Executes an insert. Returns the last insert ID (Drupal: `execute()`).
    pub async fn execute_insert(&self, query: &Insert) -> Result<Option<i64>> {
        let mut q = query.clone();
        match self.driver {
            Driver::PgSql => {
                let info = self.pg_table_info(&q.table).await?;
                q.returning(info.serial_fields.first().map(String::as_str));
                for row in &mut q.values {
                    for (i, f) in q.insert_fields.iter().enumerate() {
                        if info.blob_fields.contains(f)
                            && let Some(Value::Str(s)) = row.get(i)
                        {
                            row[i] = Value::Bytes(s.clone().into_bytes());
                        }
                    }
                }
                let s = q.to_sql()?;
                let args = s.args.into_iter().next().unwrap_or_default();
                let id = if q.returning.is_some() {
                    self.fetch_field(&s.sql, &args)
                        .await?
                        .and_then(|v| v.as_i64())
                } else {
                    self.query(&s.sql, &args).await?;
                    None
                };
                // Explicit serial values: move the sequence (Drupal: setval).
                for (idx, serial) in info.serial_fields.iter().enumerate() {
                    if (q.insert_fields.contains(serial) || q.from.is_some())
                        && let Some(seq) = info.sequences.get(idx)
                    {
                        let sql = format!(
                            "SELECT setval('{seq}', GREATEST(MAX({serial}), 1)) FROM {{{}}}",
                            q.table
                        );
                        self.query(&sql, &Args::new()).await?;
                    }
                }
                Ok(id)
            }
            Driver::Sqlite => {
                let s = q.to_sql()?;
                if s.args.is_empty() {
                    // Fields but no rows: Drupal runs nothing.
                    return Ok(None);
                }
                if s.args.len() > 1 {
                    let tx = self.start_transaction(None).await?;
                    let mut last = None;
                    for a in &s.args {
                        match self.query(&s.sql, a).await {
                            Ok(r) => last = r.last_insert_id,
                            Err(e) => {
                                tx.rollback(self).await?;
                                return Err(e);
                            }
                        }
                    }
                    tx.commit(self).await?;
                    Ok(last)
                } else {
                    let a = s.args.into_iter().next().unwrap_or_default();
                    Ok(self.query(&s.sql, &a).await?.last_insert_id)
                }
            }
            Driver::MySql => {
                let s = q.to_sql()?;
                let a = s.args.into_iter().next().unwrap_or_default();
                Ok(self.query(&s.sql, &a).await?.last_insert_id)
            }
        }
    }

    /// Executes an update. Returns the number of matched rows.
    pub async fn execute_update(&self, query: &Update) -> Result<u64> {
        let mut query = query.clone();
        if self.driver == Driver::PgSql {
            let info = self.pg_table_info(query.table()).await?;
            query.convert_blobs(&info.blob_fields);
        }
        let (sql, args) = query.to_sql()?;
        Ok(self.query(&sql, &args).await?.rows_affected)
    }

    /// Executes a delete. Returns the number of deleted rows.
    pub async fn execute_delete(&self, query: &Delete) -> Result<u64> {
        let (sql, args) = query.to_sql()?;
        Ok(self.query(&sql, &args).await?.rows_affected)
    }

    /// Executes a truncate.
    pub async fn execute_truncate(&self, query: &Truncate) -> Result<()> {
        let in_tx = self.in_transaction().await;
        self.query(&query.to_sql(in_tx), &Args::new()).await?;
        Ok(())
    }

    /// Executes an upsert. Returns the affected rows.
    pub async fn execute_upsert(&self, query: &Upsert) -> Result<u64> {
        let mut query = query.clone();
        if self.driver == Driver::PgSql {
            let info = self.pg_table_info(query.table()).await?;
            query.convert_blobs(&info.blob_fields);
        }
        let (sql, args) = query.to_sql()?;
        Ok(self.query(&sql, &args).await?.rows_affected)
    }

    /// Executes a merge (Drupal: `Merge::execute()`, pgsql native `MERGE`).
    pub async fn execute_merge(&self, query: &Merge) -> Result<Option<MergeStatus>> {
        let mut query = query.clone();
        if self.driver == Driver::PgSql {
            let info = self.pg_table_info(&query.table).await?;
            query.convert_blobs(&info.blob_fields);
        }
        let query = &query;
        if self.driver == Driver::PgSql && query.is_native() {
            let info = self.pg_table_info(&query.table).await?;
            let serial_in_insert = info
                .serial_fields
                .iter()
                .any(|s| query.insert_fields.iter().any(|(f, _)| f == s));
            if !serial_in_insert {
                let (sql, args) = query.native_sql()?;
                let status = match self.fetch_field(&sql, &args).await {
                    Ok(v) => v,
                    Err(Error::IntegrityConstraintViolation(_)) => {
                        self.fetch_field(&sql, &args).await?
                    }
                    Err(e) => return Err(e),
                };
                return Ok(match status.as_ref().and_then(Value::as_str) {
                    Some("INSERT") => Some(MergeStatus::Insert),
                    Some("UPDATE") => Some(MergeStatus::Update),
                    _ => None,
                });
            }
        }
        let select = query.select_query()?;
        let exists = |rows: Vec<Row>| !rows.is_empty();
        if !exists(self.execute_select(&select).await?) {
            match self.execute_insert(&query.insert_query()).await {
                Ok(_) => return Ok(Some(MergeStatus::Insert)),
                Err(Error::IntegrityConstraintViolation(e)) => {
                    if !exists(self.execute_select(&select).await?) {
                        return Err(Error::IntegrityConstraintViolation(e));
                    }
                }
                Err(e) => return Err(e),
            }
        }
        if let Some(update) = query.update_query() {
            self.execute_update(&update).await?;
            return Ok(Some(MergeStatus::Update));
        }
        Ok(None)
    }

    /// `true` inside a transaction.
    pub async fn in_transaction(&self) -> bool {
        match self.tx_scope() {
            Some(tx) => tx.tx.lock().await.conn.is_some(),
            None => false,
        }
    }

    /// PostgreSQL `queryTableInformation()` (cached).
    pub(crate) async fn pg_table_info(&self, table: &str) -> Result<TableInfo> {
        if let Ok(cache) = self.table_info.lock()
            && let Some(i) = cache.get(table)
        {
            return Ok(i.clone());
        }
        let full = self.prefix.table_name(table);
        let rows = self
            .fetch_all(
                "SELECT column_name::text AS column_name, data_type::text AS data_type, column_default::text AS column_default FROM information_schema.columns \
                 WHERE table_schema = :schema AND table_name = :table \
                 AND (data_type = 'bytea' OR column_default LIKE :default)",
                &crate::args![":schema" => self.database.clone(), ":table" => full, ":default" => "nextval%"],
            )
            .await?;
        let mut info = TableInfo::default();
        for r in rows {
            let name = r.get_str("column_name").unwrap_or_default().to_owned();
            if r.get_str("data_type") == Some("bytea") {
                info.blob_fields.push(name);
            } else if let Some(d) = r.get_str("column_default") {
                // nextval('seq_name'::regclass)
                let seq = d.split('\'').nth(1).unwrap_or_default().to_owned();
                info.serial_fields.push(name);
                info.sequences.push(seq);
            }
        }
        if let Ok(mut cache) = self.table_info.lock() {
            cache.insert(table.to_owned(), info.clone());
        }
        Ok(info)
    }

    pub(crate) fn reset_table_info(&self, table: &str) {
        if let Ok(mut cache) = self.table_info.lock() {
            cache.remove(table);
        }
    }

    pub(crate) fn backend(&self) -> &Backend {
        &self.backend
    }
}
