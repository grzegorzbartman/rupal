//! Schema operations that need a database (Drupal: driver `Schema` classes).

use super::Connection;
use crate::driver::Driver;
use crate::schema::sql::{
    create_table_sql, field_sql, mysql_add_index_sql, mysql_keys_sql, pg_identifier, pg_index_sql,
    quote_literal, sqlite_index_sql,
};
use crate::schema::{FieldSpec, KeyColumn, Table, TableSpec};
use crate::value::Args;
use crate::{Error, Result, args};

impl Connection {
    async fn ddl(&self, sql: &str) -> Result<()> {
        self.query(sql, &Args::new()).await.map(|_| ())
    }

    async fn exists(&self, sql: &str, args: &Args) -> Result<bool> {
        Ok(self
            .fetch_field(sql, args)
            .await?
            .is_some_and(|v| !v.is_null()))
    }

    /// PHP's `catchException()` decision for a statement on `table` that
    /// failed with `e`: `true` when the table is missing (the caller reads
    /// no rows or makes the table), `false` when `e` is a real error.
    ///
    /// The error decides first ([`Error::is_missing_table`]). Tables such as
    /// `key_value_expire`, `queue` and the cache bins are made on their
    /// first write: when another request or the after-response cron run
    /// makes one between the statement and the check, `tableExists()` finds
    /// it, although the statement found nothing. Only an
    /// error that does not say falls back to `tableExists()`, like PHP.
    ///
    /// # Errors
    ///
    /// A database error of the `tableExists()` fallback.
    pub async fn missing_table(&self, table: &str, e: &Error) -> Result<bool> {
        if e.is_missing_table() {
            return Ok(true);
        }
        Ok(!self.table_exists(table).await?)
    }

    /// `tableExists($table)`.
    pub async fn table_exists(&self, table: &str) -> Result<bool> {
        let full = self.prefix().table_name(table);
        match self.driver() {
            Driver::MySql => {
                let a = args![
                    ":db_condition_placeholder_0" => self.database().to_owned(),
                    ":db_condition_placeholder_1" => full,
                    ":db_condition_placeholder_2" => "BASE TABLE",
                ];
                self.exists(
                    "SELECT 1 FROM information_schema.tables WHERE (table_schema = :db_condition_placeholder_0) AND (table_name = :db_condition_placeholder_1) AND (table_type = :db_condition_placeholder_2)",
                    &a,
                )
                .await
            }
            Driver::PgSql => {
                let a = args![":schema" => self.database().to_owned(), ":table" => full];
                self.exists(
                    "SELECT 1 FROM pg_tables WHERE schemaname = :schema AND tablename = :table",
                    &a,
                )
                .await
            }
            Driver::Sqlite => {
                let a = args![":type" => "table", ":name" => full];
                let sql = format!(
                    "SELECT 1 FROM [{}].sqlite_master WHERE type = :type AND name = :name",
                    self.prefix().sqlite_schema()
                );
                self.exists(&sql, &a).await
            }
        }
    }

    /// `fieldExists($table, $column)`.
    pub async fn field_exists(&self, table: &str, column: &str) -> Result<bool> {
        let full = self.prefix().table_name(table);
        match self.driver() {
            Driver::MySql => {
                let a = args![
                    ":db_condition_placeholder_0" => self.database().to_owned(),
                    ":db_condition_placeholder_1" => full,
                    ":db_condition_placeholder_2" => column,
                ];
                self.exists(
                    "SELECT 1 FROM information_schema.columns WHERE (table_schema = :db_condition_placeholder_0) AND (table_name = :db_condition_placeholder_1) AND (column_name = :db_condition_placeholder_2)",
                    &a,
                )
                .await
            }
            Driver::PgSql => {
                if !self.table_exists(table).await? {
                    return Ok(false);
                }
                let a = args![":key" => format!("{}.{full}", self.database()), ":column" => column];
                self.exists(
                    "SELECT 1 FROM pg_attribute WHERE attrelid = :key::regclass AND attname = :column AND NOT attisdropped AND attnum > 0",
                    &a,
                )
                .await
            }
            Driver::Sqlite => {
                let sql = format!(
                    "PRAGMA [{}].table_xinfo([{full}])",
                    self.prefix().sqlite_schema()
                );
                let rows = self.fetch_all(&sql, &Args::new()).await?;
                Ok(rows.iter().any(|r| r.get_str("name") == Some(column)))
            }
        }
    }

    /// `indexExists($table, $name)`.
    pub async fn index_exists(&self, table: &str, name: &str) -> Result<bool> {
        match self.driver() {
            Driver::MySql => {
                let sql = format!(
                    "SHOW INDEX FROM {{{table}}} WHERE key_name = {}",
                    quote_literal(Driver::MySql, name)
                );
                let rows = self.fetch_all(&sql, &Args::new()).await?;
                Ok(!rows.is_empty())
            }
            Driver::PgSql => {
                let index = pg_identifier(self.prefix(), table, name, "idx").replace('"', "");
                let a = args![
                    ":schema" => self.database().to_owned(),
                    ":table" => self.prefix().table_name(table),
                    ":index" => index,
                ];
                self.exists(
                    "SELECT 1 FROM pg_indexes WHERE schemaname = :schema AND tablename = :table AND indexname = :index",
                    &a,
                )
                .await
            }
            Driver::Sqlite => {
                let sql = format!(
                    "PRAGMA [{}].index_info([{table}_{name}])",
                    self.prefix().sqlite_schema()
                );
                Ok(!self.fetch_all(&sql, &Args::new()).await?.is_empty())
            }
        }
    }

    /// `createTable($name, $table)` from the array form.
    pub async fn create_table(&self, name: &str, spec: &TableSpec) -> Result<()> {
        if self.table_exists(name).await? {
            return Err(Error::SchemaObjectExists(format!(
                "Table '{name}' already exists."
            )));
        }
        for sql in create_table_sql(self.driver(), self.prefix(), name, spec)? {
            self.ddl(&sql).await?;
        }
        self.reset_table_info(name);
        Ok(())
    }

    /// `createTableFromDefinition()` from a `SchemaDefinition\Table`.
    pub async fn create_table_from_definition(&self, table: &Table) -> Result<()> {
        table.validate()?;
        self.create_table(&table.name, &table.to_spec()).await
    }

    /// `dropTable($table)`: `false` if the table does not exist.
    pub async fn drop_table(&self, table: &str) -> Result<bool> {
        if !self.table_exists(table).await? {
            return Ok(false);
        }
        self.ddl(&format!("DROP TABLE {{{table}}}")).await?;
        self.reset_table_info(table);
        Ok(true)
    }

    /// `renameTable($table, $new_name)` of the three drivers: MySQL renames
    /// the table; PostgreSQL also renames the table's indexes (their names
    /// are global; names shortened to `drupal_<hash>` keep their name, and
    /// serial sequences are not renamed: field tables have none); SQLite
    /// drops the table's indexes and creates them again under the new name
    /// (there is no `RENAME INDEX`).
    ///
    /// # Errors
    ///
    /// PHP's `SchemaObjectDoesNotExistException`/`SchemaObjectExistsException`
    /// messages, or a database error.
    pub async fn rename_table(&self, table: &str, new_name: &str) -> Result<()> {
        if !self.table_exists(table).await? {
            return Err(Error::SchemaObjectDoesNotExist(format!(
                "Cannot rename '{table}' to '{new_name}': table '{table}' doesn't exist."
            )));
        }
        if self.table_exists(new_name).await? {
            return Err(Error::SchemaObjectExists(format!(
                "Cannot rename '{table}' to '{new_name}': table '{new_name}' already exists."
            )));
        }
        let full_new = self.prefix().table_name(new_name);
        match self.driver() {
            Driver::MySql => {
                self.ddl(&format!("ALTER TABLE {{{table}}} RENAME TO [{full_new}]"))
                    .await?;
            }
            Driver::PgSql => {
                let full_old = self.prefix().table_name(table);
                let rows = self
                    .fetch_all(
                        "SELECT indexname FROM pg_indexes WHERE schemaname = :schema AND tablename = :table",
                        &args![":schema" => self.database().to_owned(), ":table" => full_old.clone()],
                    )
                    .await?;
                let lead = format!("{full_old}__");
                for r in &rows {
                    let Some(index) = r.get_str("indexname") else {
                        continue;
                    };
                    let Some((middle, tag)) = index
                        .strip_prefix(&lead)
                        .and_then(|rest| rest.rsplit_once("__"))
                    else {
                        continue;
                    };
                    let renamed = pg_identifier(self.prefix(), new_name, middle, tag);
                    self.ddl(&format!(
                        "ALTER INDEX \"{}\".\"{index}\" RENAME TO {renamed}",
                        self.database()
                    ))
                    .await?;
                }
                self.ddl(&format!("ALTER TABLE {{{table}}} RENAME TO \"{full_new}\""))
                    .await?;
            }
            Driver::Sqlite => {
                let schema = self.prefix().sqlite_schema().to_owned();
                let indexes = self
                    .fetch_all(
                        &format!(
                            "PRAGMA [{schema}].index_list([{}])",
                            self.prefix().table_name(table)
                        ),
                        &Args::new(),
                    )
                    .await?;
                let mut keys = Vec::new();
                for r in &indexes {
                    if r.get_str("origin") != Some("c") {
                        continue;
                    }
                    let Some(index) = r.get_str("name") else {
                        continue;
                    };
                    let Some(key) = index.strip_prefix(&format!("{table}_")) else {
                        continue;
                    };
                    let unique = r.get("unique").and_then(crate::Value::as_i64) == Some(1);
                    let cols = self
                        .fetch_all(
                            &format!("PRAGMA [{schema}].index_info([{index}])"),
                            &Args::new(),
                        )
                        .await?
                        .iter()
                        .filter_map(|c| c.get_str("name").map(|n| format!("[{n}]")))
                        .collect::<Vec<_>>();
                    keys.push((index.to_owned(), key.to_owned(), unique, cols));
                }
                self.ddl(&format!("ALTER TABLE {{{table}}} RENAME TO [{full_new}]"))
                    .await?;
                for (index, key, unique, cols) in keys {
                    self.ddl(&format!("DROP INDEX [{schema}].[{index}]"))
                        .await?;
                    self.ddl(&format!(
                        "CREATE {}INDEX [{schema}].[{new_name}_{key}] ON [{full_new}] ({})",
                        if unique { "UNIQUE " } else { "" },
                        cols.join(", ")
                    ))
                    .await?;
                }
            }
        }
        self.reset_table_info(table);
        self.reset_table_info(new_name);
        Ok(())
    }

    /// `addField($table, $field, $spec, $keys_new)`.
    pub async fn add_field(
        &self,
        table: &str,
        field: &str,
        spec: &FieldSpec,
        keys_new: Option<&TableSpec>,
    ) -> Result<()> {
        if !self.table_exists(table).await? {
            return Err(Error::SchemaObjectDoesNotExist(format!(
                "Cannot add field '{table}.{field}': table doesn't exist."
            )));
        }
        if self.field_exists(table, field).await? {
            return Err(Error::SchemaObjectExists(format!(
                "Cannot add field '{table}.{field}': field already exists."
            )));
        }
        let is_pk = keys_new.is_some_and(|k| k.primary_key.iter().any(|c| c.name == field));
        let mut spec = spec.clone();
        let fix_null = spec.not_null == Some(true) && spec.default.is_none() && !is_pk;
        if fix_null {
            spec.not_null = Some(false);
        }
        let d = self.driver();
        match d {
            Driver::MySql => {
                let mut q = format!(
                    "ALTER TABLE {{{table}}} ADD {}",
                    field_sql(d, self.prefix(), field, &spec)?
                );
                if let Some(k) = keys_new {
                    let mut kspec = k.clone();
                    kspec.fields.push((field.to_owned(), spec.clone()));
                    let keys = mysql_keys_sql(&kspec)?;
                    if !keys.is_empty() {
                        if !k.primary_key.is_empty() && self.index_exists(table, "PRIMARY").await? {
                            q.push_str(", DROP PRIMARY KEY");
                        }
                        q.push_str(", ADD ");
                        q.push_str(&keys.join(", ADD "));
                    }
                }
                self.ddl(&q).await?;
            }
            Driver::PgSql => {
                let q = format!(
                    "ALTER TABLE {{{table}}} ADD COLUMN {}",
                    field_sql(d, self.prefix(), field, &spec)?
                );
                self.ddl(&q).await?;
            }
            Driver::Sqlite => {
                if fix_null || keys_new.is_some() {
                    return Err(Error::Schema(
                        "SQLite addField with NOT NULL without default or new keys needs a table rebuild (not ported yet)".into(),
                    ));
                }
                let q = format!(
                    "ALTER TABLE {{{table}}} ADD {}",
                    field_sql(d, self.prefix(), field, &spec)?
                );
                self.ddl(&q).await?;
            }
        }
        if let Some(from) = &spec.initial_from_field {
            let mut u = self.update(table);
            match &spec.initial {
                Some(v) => u.expression(
                    field,
                    &format!("COALESCE({from}, :default_initial_value)"),
                    args![":default_initial_value" => v.clone()],
                ),
                None => u.expression(field, from, Args::new()),
            };
            self.execute_update(&u).await?;
        } else if let Some(v) = &spec.initial {
            let sql = format!("UPDATE {{{table}}} SET [{field}]=:db_update_placeholder_0");
            self.query(&sql, &args![":db_update_placeholder_0" => v.clone()])
                .await?;
        }
        if fix_null {
            let mut full = spec.clone();
            full.not_null = Some(true);
            match d {
                Driver::MySql => {
                    let q = format!(
                        "ALTER TABLE {{{table}}} CHANGE [{field}] {}",
                        field_sql(d, self.prefix(), field, &full)?
                    );
                    self.ddl(&q).await?;
                }
                Driver::PgSql => {
                    self.ddl(&format!(
                        "ALTER TABLE {{{table}}} ALTER {field} SET NOT NULL"
                    ))
                    .await?;
                }
                Driver::Sqlite => {}
            }
        }
        if d == Driver::PgSql {
            if let Some(k) = keys_new {
                for (name, cols) in &k.indexes {
                    self.ddl(&pg_index_sql(self.prefix(), table, name, cols))
                        .await?;
                }
            }
            if let Some(desc) = spec.description.as_deref().filter(|s| !s.is_empty()) {
                let q = format!(
                    "COMMENT ON COLUMN {{{table}}}.{field} IS {}",
                    quote_literal(d, &desc.replace(';', "."))
                );
                self.ddl(&q).await?;
            }
        }
        self.reset_table_info(table);
        Ok(())
    }

    /// `dropField($table, $field)`: `false` if the field does not exist.
    ///
    /// SQLite: Drupal rebuilds the table; Rupal drops the indexes that use
    /// the column, runs `ALTER TABLE ... DROP COLUMN` (SQLite 3.35+), and
    /// creates the indexes again without the column.
    pub async fn drop_field(&self, table: &str, field: &str) -> Result<bool> {
        if !self.field_exists(table, field).await? {
            return Ok(false);
        }
        match self.driver() {
            Driver::MySql => {
                let pk = self
                    .fetch_all(
                        &format!("SHOW KEYS FROM {{{table}}} WHERE Key_name = 'PRIMARY'"),
                        &Args::new(),
                    )
                    .await?;
                let cols: Vec<String> = pk
                    .iter()
                    .filter_map(|r| r.get_str("Column_name").map(str::to_owned))
                    .collect();
                if cols.len() > 1 && cols.iter().any(|c| c == field) {
                    self.ddl(&format!("ALTER TABLE {{{table}}} DROP PRIMARY KEY"))
                        .await?;
                }
                self.ddl(&format!("ALTER TABLE {{{table}}} DROP [{field}]"))
                    .await?;
            }
            Driver::PgSql => {
                self.ddl(&format!("ALTER TABLE {{{table}}} DROP COLUMN \"{field}\""))
                    .await?;
            }
            Driver::Sqlite => {
                let schema = self.prefix().sqlite_schema().to_owned();
                let list = self
                    .fetch_all(
                        &format!("PRAGMA [{schema}].index_list([{table}])"),
                        &Args::new(),
                    )
                    .await?;
                let mut rebuild: Vec<(String, bool, Vec<KeyColumn>)> = Vec::new();
                for idx in &list {
                    let Some(iname) = idx.get_str("name").map(str::to_owned) else {
                        continue;
                    };
                    if iname.starts_with("sqlite_autoindex") {
                        continue;
                    }
                    let unique = idx.get_i64("unique") == Some(1);
                    let info = self
                        .fetch_all(
                            &format!("PRAGMA [{schema}].index_info([{iname}])"),
                            &Args::new(),
                        )
                        .await?;
                    let cols: Vec<String> = info
                        .iter()
                        .filter_map(|r| r.get_str("name").map(str::to_owned))
                        .collect();
                    if cols.iter().any(|c| c == field) {
                        self.ddl(&format!("DROP INDEX [{schema}].[{iname}]"))
                            .await?;
                        let rest = cols
                            .iter()
                            .filter(|c| *c != field)
                            .map(|c| KeyColumn::new(c))
                            .collect::<Vec<_>>();
                        let key = iname
                            .strip_prefix(&format!("{table}_"))
                            .unwrap_or(&iname)
                            .to_owned();
                        if !rest.is_empty() {
                            rebuild.push((key, unique, rest));
                        }
                    }
                }
                self.ddl(&format!("ALTER TABLE {{{table}}} DROP COLUMN [{field}]"))
                    .await?;
                for (key, unique, cols) in rebuild {
                    let k = vec![(key, cols)];
                    let (u, i): (&[_], &[_]) = if unique { (&k, &[]) } else { (&[], &k) };
                    for sql in sqlite_index_sql(self.prefix(), table, u, i) {
                        self.ddl(&sql).await?;
                    }
                }
            }
        }
        self.reset_table_info(table);
        Ok(true)
    }

    /// `addIndex($table, $name, $fields, $spec)`. MySQL needs the field specs
    /// in `spec` to shorten long string columns.
    pub async fn add_index(
        &self,
        table: &str,
        name: &str,
        fields: &[KeyColumn],
        spec: &TableSpec,
    ) -> Result<()> {
        if !self.table_exists(table).await? {
            return Err(Error::SchemaObjectDoesNotExist(format!(
                "Cannot add index '{name}' to table '{table}': table doesn't exist."
            )));
        }
        if self.index_exists(table, name).await? {
            return Err(Error::SchemaObjectExists(format!(
                "Cannot add index '{name}' to table '{table}': index already exists."
            )));
        }
        match self.driver() {
            Driver::MySql => {
                self.ddl(&mysql_add_index_sql(table, name, fields, spec)?)
                    .await?
            }
            Driver::PgSql => {
                self.ddl(&pg_index_sql(self.prefix(), table, name, fields))
                    .await?
            }
            Driver::Sqlite => {
                let idx = vec![(name.to_owned(), fields.to_vec())];
                for sql in sqlite_index_sql(self.prefix(), table, &[], &idx) {
                    self.ddl(&sql).await?;
                }
            }
        }
        Ok(())
    }

    /// `dropIndex($table, $name)`: `false` if the index does not exist.
    pub async fn drop_index(&self, table: &str, name: &str) -> Result<bool> {
        if !self.index_exists(table, name).await? {
            return Ok(false);
        }
        let sql = match self.driver() {
            Driver::MySql => format!("ALTER TABLE {{{table}}} DROP INDEX [{name}]"),
            Driver::PgSql => format!(
                "DROP INDEX {}.{}",
                self.database(),
                pg_identifier(self.prefix(), table, name, "idx")
            ),
            Driver::Sqlite => format!(
                "DROP INDEX [{}].[{table}_{name}]",
                self.prefix().sqlite_schema()
            ),
        };
        self.ddl(&sql).await?;
        Ok(true)
    }

    /// Column information for tests and tools, in the same shape as the
    /// golden fixtures (`information_schema` / `PRAGMA table_info`).
    pub async fn introspect_columns(&self, table: &str) -> Result<Vec<crate::Row>> {
        let full = self.prefix().table_name(table);
        match self.driver() {
            Driver::MySql => {
                self.fetch_all(
                    "SELECT column_name AS name, column_type AS type, is_nullable AS nullable, column_default AS dflt, extra AS extra, collation_name AS coll, column_comment AS comment FROM information_schema.columns WHERE table_schema = DATABASE() AND table_name = :t ORDER BY ordinal_position",
                    &args![":t" => full],
                )
                .await
            }
            Driver::PgSql => {
                self.fetch_all(
                    "SELECT column_name::text AS name, data_type::text AS type, character_maximum_length::int8 AS len, numeric_precision::int8 AS prec, numeric_scale::int8 AS scale, is_nullable::text AS nullable, column_default::text AS dflt FROM information_schema.columns WHERE table_schema = 'public' AND table_name = :t ORDER BY ordinal_position",
                    &args![":t" => full],
                )
                .await
            }
            Driver::Sqlite => {
                self.fetch_all(&format!("PRAGMA table_info([{full}])"), &Args::new())
                    .await
            }
        }
    }
}
