//! The `sql` ID map plugin (`Drupal\migrate\Plugin\migrate\id_map\Sql`):
//! the `migrate_map_<id>` and `migrate_message_<id>` tables with PHP's DDL
//! and rows, the map events that drush counts (`MAP_SAVE`, `MAP_DELETE`).

use rupal_database::Value as DbValue;
use rupal_php_compat::{ArrayKey, PhpArray, Value};

use crate::error::{MigrateError, Result, STATUS_NEEDS_UPDATE};
use crate::php;
use crate::row::Row;
use crate::site::MigrateSite;

/// `MigrateIdMapInterface::SOURCE_IDS_HASH`.
pub const SOURCE_IDS_HASH: &str = "source_ids_hash";

/// The `sql` ID map of one migration.
#[derive(Debug, Clone)]
pub struct SqlIdMap {
    /// `migrate_map_<id>`.
    pub map_table: String,
    /// `migrate_message_<id>`.
    pub message_table: String,
    /// The source ID definitions (`getIds()` of the source plugin).
    pub source_ids: PhpArray,
    /// The destination ID definitions (`getIds()` of the destination).
    pub dest_ids: PhpArray,
}

/// PHP DB value → PHP value (PDO strings).
pub fn php_of(v: Option<&str>) -> Value {
    v.map_or(Value::Null, Value::str)
}

/// A PHP value as a database value.
pub fn db(v: &Value) -> DbValue {
    match v {
        Value::Null => DbValue::Null,
        Value::Bool(b) => DbValue::Int(i64::from(*b)),
        Value::Int(i) => DbValue::Int(*i),
        Value::Float(f) => DbValue::Float(*f),
        other => DbValue::Str(php::strval(other)),
    }
}

/// A database row as a PHP array of PDO strings.
pub fn assoc(row: &rupal_database::Row) -> PhpArray {
    let mut a = PhpArray::new();
    for (k, v) in row.to_assoc() {
        a.insert(ArrayKey::php(k.as_bytes()), php_of(v.as_deref()));
    }
    a
}

/// `getFieldSchema()`: the column of an ID definition (`type` is a field
/// type, `type.column` picks a column; other keys are field settings or
/// extra schema keys).
fn field_schema(def: &Value) -> Result<PhpArray> {
    let def = def.as_array().cloned().unwrap_or_default();
    let ty = def.get("type").map(php::strval).unwrap_or_default();
    let (field_type, column) = ty.split_once('.').unwrap_or((ty.as_str(), "value"));
    let info = rupal_entity::field_type::field_type(field_type).ok_or_else(|| {
        MigrateError::PluginNotFound(format!("The \"{field_type}\" plugin does not exist."))
    })?;
    let mut settings = (info.storage_settings)();
    for (k, v) in (info.field_settings)().iter() {
        settings.insert(k.clone(), v.clone());
    }
    let defaults = settings.clone();
    let mut custom = PhpArray::new();
    for (k, v) in def.iter() {
        if php::key_text(k) == "type" {
            continue;
        }
        if defaults.contains_key(k.clone()) {
            settings.insert(k.clone(), v.clone());
        } else {
            custom.insert(k.clone(), v.clone());
        }
    }
    let columns = (info.columns)(rupal_entity::field_type::FieldTypeContext {
        settings: &settings,
        label: None,
    });
    let mut schema = columns
        .get(column)
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    // `$schema + $custom_settings`: Schema API ignores keys it does not
    // know (an `alias` of a SqlBase source); only schema keys are kept.
    const KEYS: &[&str] = &[
        "type",
        "size",
        "length",
        "unsigned",
        "not null",
        "default",
        "description",
        "binary",
        "precision",
        "scale",
    ];
    for (k, v) in custom.iter() {
        let name = php::key_text(k);
        if KEYS.contains(&name.as_str()) && !schema.contains_key(k.clone()) {
            schema.insert(k.clone(), v.clone());
        }
    }
    Ok(schema)
}

fn spec(pairs: &[(&str, Value)]) -> Value {
    let mut a = PhpArray::new();
    for (k, v) in pairs {
        a.insert(*k, v.clone());
    }
    Value::Array(a)
}

impl SqlIdMap {
    /// The map of migration `id`.
    pub fn new(id: &str, source_ids: PhpArray, dest_ids: PhpArray) -> Self {
        let machine = id.replace(':', "__").to_lowercase();
        let cut = |s: String| s.chars().take(63).collect::<String>();
        Self {
            map_table: cut(format!("migrate_map_{machine}")),
            message_table: cut(format!("migrate_message_{machine}")),
            source_ids,
            dest_ids,
        }
    }

    /// `sourceIdFields()`: source ID name → `sourceidN`.
    pub fn source_id_fields(&self) -> Vec<(String, String)> {
        self.source_ids
            .iter()
            .enumerate()
            .map(|(i, (k, _))| (php::key_text(k), format!("sourceid{}", i + 1)))
            .collect()
    }

    /// `destinationIdFields()`: destination ID name → `destidN`.
    pub fn destination_id_fields(&self) -> Vec<(String, String)> {
        self.dest_ids
            .iter()
            .enumerate()
            .map(|(i, (k, _))| (php::key_text(k), format!("destid{}", i + 1)))
            .collect()
    }

    /// `getSourceIdsHash()`: keyed values in source ID order, or a list.
    pub fn source_ids_hash(&self, values: &PhpArray) -> String {
        let list: Vec<Value> = if values.contains_key(ArrayKey::Int(0)) {
            values.iter().map(|(_, v)| v.clone()).collect()
        } else {
            self.source_id_fields()
                .iter()
                .map(|(name, _)| values.get(name.as_str()).cloned().unwrap_or(Value::Null))
                .collect()
        };
        let strs = php::list(list.iter().map(|v| Value::String(php::strval_bytes(v))));
        rupal_component::crypt::sha256_hex(&rupal_php_compat::serialize(&Value::Array(strs)))
    }

    /// `ensureTables()` (`getDatabase()`): creates the map and message
    /// tables.
    ///
    /// # Errors
    ///
    /// A database error; an unknown ID field type.
    pub async fn ensure_tables(&self, site: &MigrateSite<'_>) -> Result<()> {
        let conn = site.conn;
        if conn.table_exists(&self.map_table).await? {
            return Ok(());
        }
        let hash = spec(&[
            ("type", Value::str("varchar")),
            ("length", Value::str("64")),
            ("not null", Value::Bool(true)),
            (
                "description",
                Value::str("Hash of source ids. Used as primary key"),
            ),
        ]);
        let mut fields = PhpArray::new();
        fields.insert(SOURCE_IDS_HASH, hash.clone());
        let mut index = PhpArray::new();
        for (i, (_, def)) in self.source_ids.iter().enumerate() {
            let mut s = field_schema(def)?;
            s.insert("not null", Value::Bool(true));
            let key = format!("sourceid{}", i + 1);
            index.push(Value::str(&key));
            fields.insert(ArrayKey::php(key.as_bytes()), Value::Array(s));
        }
        for (i, (_, def)) in self.dest_ids.iter().enumerate() {
            let mut s = field_schema(def)?;
            s.insert("not null", Value::Bool(false));
            fields.insert(
                ArrayKey::php(format!("destid{}", i + 1).as_bytes()),
                Value::Array(s),
            );
        }
        fields.insert(
            "source_row_status",
            spec(&[
                ("type", Value::str("int")),
                ("size", Value::str("tiny")),
                ("unsigned", Value::Bool(true)),
                ("not null", Value::Bool(true)),
                ("default", Value::Int(0)),
                (
                    "description",
                    Value::str("Indicates current status of the source row"),
                ),
            ]),
        );
        fields.insert(
            "rollback_action",
            spec(&[
                ("type", Value::str("int")),
                ("size", Value::str("tiny")),
                ("unsigned", Value::Bool(true)),
                ("not null", Value::Bool(true)),
                ("default", Value::Int(0)),
                (
                    "description",
                    Value::str("Flag indicating what to do for this item on rollback"),
                ),
            ]),
        );
        fields.insert(
            "last_imported",
            spec(&[
                ("type", Value::str("int")),
                ("unsigned", Value::Bool(true)),
                ("not null", Value::Bool(true)),
                ("default", Value::Int(0)),
                (
                    "description",
                    Value::str("UNIX timestamp of the last time this row was imported"),
                ),
                ("size", Value::str("big")),
            ]),
        );
        fields.insert(
            "hash",
            spec(&[
                ("type", Value::str("varchar")),
                ("length", Value::str("64")),
                ("not null", Value::Bool(false)),
                (
                    "description",
                    Value::str("Hash of source row data, for detecting changes"),
                ),
            ]),
        );
        let mut indexes = PhpArray::new();
        if !index.is_empty() {
            indexes.insert("source", Value::Array(index));
        }
        let mut schema = PhpArray::new();
        schema.insert(
            "description",
            Value::str(
                "Mappings from source identifier value(s) to destination identifier value(s).",
            ),
        );
        schema.insert("fields", Value::Array(fields));
        schema.insert(
            "primary key",
            Value::Array(php::list([Value::str(SOURCE_IDS_HASH)])),
        );
        schema.insert("indexes", Value::Array(indexes));
        let table = rupal_installer::schema::table_spec(&schema)?;
        conn.create_table(&self.map_table, &table).await?;
        if !conn.table_exists(&self.message_table).await? {
            let mut fields = PhpArray::new();
            fields.insert(
                "msgid",
                spec(&[
                    ("type", Value::str("serial")),
                    ("unsigned", Value::Bool(true)),
                    ("not null", Value::Bool(true)),
                ]),
            );
            fields.insert(SOURCE_IDS_HASH, hash);
            fields.insert(
                "level",
                spec(&[
                    ("type", Value::str("int")),
                    ("unsigned", Value::Bool(true)),
                    ("not null", Value::Bool(true)),
                    ("default", Value::Int(1)),
                ]),
            );
            fields.insert(
                "message",
                spec(&[
                    ("type", Value::str("text")),
                    ("size", Value::str("medium")),
                    ("not null", Value::Bool(true)),
                ]),
            );
            let mut indexes = PhpArray::new();
            indexes.insert(
                SOURCE_IDS_HASH,
                Value::Array(php::list([Value::str(SOURCE_IDS_HASH)])),
            );
            let mut schema = PhpArray::new();
            schema.insert(
                "description",
                Value::str("Messages generated during a migration process"),
            );
            schema.insert("fields", Value::Array(fields));
            schema.insert(
                "primary key",
                Value::Array(php::list([Value::str("msgid")])),
            );
            schema.insert("indexes", Value::Array(indexes));
            let table = rupal_installer::schema::table_spec(&schema)?;
            conn.create_table(&self.message_table, &table).await?;
        }
        Ok(())
    }

    /// `getRowBySource()`: the map row, or an empty array.
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn row_by_source(
        &self,
        site: &MigrateSite<'_>,
        values: &PhpArray,
    ) -> Result<PhpArray> {
        self.ensure_tables(site).await?;
        let mut q = site.conn.select(&self.map_table, Some("map"));
        q.fields("map", &[]);
        q.condition(SOURCE_IDS_HASH, self.source_ids_hash(values), "=");
        let rows = site.conn.execute_select(&q).await?;
        Ok(rows.first().map(assoc).unwrap_or_default())
    }

    /// `getRowByDestination()`.
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn row_by_destination(
        &self,
        site: &MigrateSite<'_>,
        dest: &PhpArray,
    ) -> Result<PhpArray> {
        self.ensure_tables(site).await?;
        let mut q = site.conn.select(&self.map_table, Some("map"));
        q.fields("map", &[]);
        for (name, column) in self.destination_id_fields() {
            let Some(v) = dest
                .get(name.as_str())
                .filter(|v| !matches!(v, Value::Null))
            else {
                return Ok(PhpArray::new());
            };
            q.condition(&format!("map.{column}"), db(v), "=");
        }
        let rows = site.conn.execute_select(&q).await?;
        Ok(rows.first().map(assoc).unwrap_or_default())
    }

    /// `lookupDestinationIds()`: the destination ID lists of the source IDs
    /// (a list or keyed by source ID name).
    ///
    /// # Errors
    ///
    /// Extra values; a database error.
    pub async fn lookup_destination_ids(
        &self,
        site: &MigrateSite<'_>,
        values: &PhpArray,
    ) -> Result<Vec<Vec<Value>>> {
        if values.is_empty() {
            return Ok(Vec::new());
        }
        let associative = !values.contains_key(ArrayKey::Int(0));
        let mut rest = values.clone();
        let mut conditions: Vec<(String, Value)> = Vec::new();
        for (name, column) in self.source_id_fields() {
            if associative {
                if let Some(v) = rest.get(name.as_str()).cloned() {
                    if !matches!(v, Value::Null) {
                        conditions.push((column, v));
                    }
                    rest.remove(name.as_str());
                }
            } else {
                let Some((k, v)) = rest.iter().next().map(|(k, v)| (k.clone(), v.clone())) else {
                    break;
                };
                rest.remove(k);
                conditions.push((column, v));
            }
        }
        if !rest.is_empty() {
            // `array_shift()` renumbers the rest from 0.
            let rest = Value::Array(php::list(rest.iter().map(|(_, v)| v.clone())));
            return Err(MigrateError::migrate(format!(
                "Extra unknown items for map {} in source IDs: {}",
                self.map_table,
                php::var_export(&rest)
            )));
        }
        if !site.conn.table_exists(&self.map_table).await? {
            self.ensure_tables(site).await?;
        }
        let mut q = site.conn.select(&self.map_table, Some("map"));
        let dest: Vec<String> = self
            .destination_id_fields()
            .into_iter()
            .map(|(_, c)| c)
            .collect();
        let dest_refs: Vec<&str> = dest.iter().map(String::as_str).collect();
        q.fields("map", &dest_refs);
        if self.source_id_fields().len() == conditions.len() {
            let list = php::list(conditions.iter().map(|(_, v)| v.clone()));
            q.condition(SOURCE_IDS_HASH, self.source_ids_hash(&list), "=");
        } else {
            for (column, v) in &conditions {
                q.condition(column, db(v), "=");
            }
        }
        let rows = site.conn.execute_select(&q).await?;
        Ok(rows
            .iter()
            .map(|r| {
                dest.iter()
                    .map(|c| php_of(r.get(c).and_then(DbValue::to_php_string).as_deref()))
                    .collect()
            })
            .collect())
    }

    /// `lookupSourceId()`.
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn lookup_source_id(
        &self,
        site: &MigrateSite<'_>,
        dest: &PhpArray,
    ) -> Result<PhpArray> {
        self.ensure_tables(site).await?;
        let mut q = site.conn.select(&self.map_table, Some("map"));
        let fields = self.source_id_fields();
        for (_, column) in &fields {
            q.add_field("map", column, None);
        }
        for (name, column) in self.destination_id_fields() {
            let v = dest.get(name.as_str()).cloned().unwrap_or(Value::Null);
            q.condition(&format!("map.{column}"), db(&v), "=");
        }
        let rows = site.conn.execute_select(&q).await?;
        let mut out = PhpArray::new();
        if let Some(r) = rows.first() {
            for (name, column) in fields {
                let v = r.get(&column).and_then(DbValue::to_php_string);
                out.insert(ArrayKey::php(name.as_bytes()), php_of(v.as_deref()));
            }
        }
        Ok(out)
    }

    /// `saveIdMapping()`.
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn save_id_mapping(
        &self,
        site: &MigrateSite<'_>,
        row: &Row,
        dest_ids: &[Value],
        status: i64,
        rollback_action: i64,
    ) -> Result<()> {
        self.ensure_tables(site).await?;
        let source = row.source_id_values();
        let mut fields: Vec<(String, DbValue)> = Vec::new();
        for (name, column) in self.source_id_fields() {
            match source.get(name.as_str()) {
                Some(v) if !matches!(v, Value::Null) => fields.push((column, db(v))),
                _ => {
                    eprintln!(
                        " [error]  Did not save to map table due to NULL value for key field {name}"
                    );
                    return Ok(());
                }
            }
        }
        if fields.is_empty() {
            return Ok(());
        }
        fields.push(("source_row_status".into(), DbValue::Int(status)));
        fields.push(("rollback_action".into(), DbValue::Int(rollback_action)));
        fields.push(("hash".into(), db(&row.hash())));
        let dest_fields = self.destination_id_fields();
        for (i, v) in dest_ids.iter().enumerate() {
            fields.push((format!("destid{}", i + 1), db(v)));
        }
        if !dest_ids.is_empty() && dest_ids.len() != dest_fields.len() {
            eprintln!(" [error]  Could not save to map table due to missing destination id values");
            return Ok(());
        }
        fields.push((
            "last_imported".into(),
            DbValue::Int(
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_or(0, |d| d.as_secs() as i64),
            ),
        ));
        fields.push((
            SOURCE_IDS_HASH.into(),
            DbValue::Str(self.source_ids_hash(&source)),
        ));
        // MigrateEvents::MAP_SAVE (drush's counters).
        site.with_listener(|l| {
            if l.map_table == self.map_table {
                let s = usize::try_from(status).unwrap_or(0).min(3);
                if status == 0 && l.pre_existing {
                    l.saves[STATUS_NEEDS_UPDATE as usize] += 1;
                } else {
                    l.saves[s] += 1;
                }
            }
        });
        let names: Vec<&str> = fields.iter().map(|(n, _)| n.as_str()).collect();
        let mut q = site.conn.upsert(&self.map_table);
        q.key(SOURCE_IDS_HASH);
        q.fields(&names);
        q.values(fields.iter().map(|(_, v)| v.clone()).collect());
        site.conn.execute_upsert(&q).await?;
        Ok(())
    }

    /// `saveMessage()`.
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn save_message(
        &self,
        site: &MigrateSite<'_>,
        source: &PhpArray,
        message: &str,
        level: i64,
    ) -> Result<()> {
        for (name, _) in self.source_id_fields() {
            if source
                .get(name.as_str())
                .is_none_or(|v| matches!(v, Value::Null))
            {
                return Ok(());
            }
        }
        self.ensure_tables(site).await?;
        let mut q = site.conn.insert(&self.message_table);
        q.set([
            (SOURCE_IDS_HASH, DbValue::Str(self.source_ids_hash(source))),
            ("level", DbValue::Int(level)),
            ("message", DbValue::Str(message.to_owned())),
        ]);
        site.conn.execute_insert(&q).await?;
        Ok(())
    }

    /// `delete($source_id_values, $messages_only)`.
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn delete(
        &self,
        site: &MigrateSite<'_>,
        source: &PhpArray,
        messages_only: bool,
    ) -> Result<()> {
        if source.is_empty() {
            return Err(MigrateError::migrate(
                "Without source identifier values it is impossible to find the row to delete.",
            ));
        }
        self.ensure_tables(site).await?;
        let hash = self.source_ids_hash(source);
        if !messages_only {
            site.with_listener(|l| {
                if l.map_table == self.map_table {
                    l.deletes += 1;
                }
            });
            let mut q = site.conn.delete(&self.map_table);
            q.condition(SOURCE_IDS_HASH, hash.as_str(), "=");
            site.conn.execute_delete(&q).await?;
        }
        let mut q = site.conn.delete(&self.message_table);
        q.condition(SOURCE_IDS_HASH, hash.as_str(), "=");
        site.conn.execute_delete(&q).await?;
        Ok(())
    }

    /// `deleteDestination()`.
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn delete_destination(&self, site: &MigrateSite<'_>, dest: &PhpArray) -> Result<()> {
        let source = self.lookup_source_id(site, dest).await?;
        if source.is_empty() {
            return Ok(());
        }
        site.with_listener(|l| {
            if l.map_table == self.map_table {
                l.deletes += 1;
            }
        });
        let mut q = site.conn.delete(&self.map_table);
        for (name, column) in self.destination_id_fields() {
            let v = dest.get(name.as_str()).cloned().unwrap_or(Value::Null);
            q.condition(&column, db(&v), "=");
        }
        site.conn.execute_delete(&q).await?;
        let mut q = site.conn.delete(&self.message_table);
        q.condition(SOURCE_IDS_HASH, self.source_ids_hash(&source).as_str(), "=");
        site.conn.execute_delete(&q).await?;
        Ok(())
    }

    /// `prepareUpdate()`.
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn prepare_update(&self, site: &MigrateSite<'_>) -> Result<()> {
        self.ensure_tables(site).await?;
        let mut q = site.conn.update(&self.map_table);
        q.fields([("source_row_status", DbValue::Int(STATUS_NEEDS_UPDATE))]);
        site.conn.execute_update(&q).await?;
        Ok(())
    }

    /// `setUpdate()`.
    ///
    /// # Errors
    ///
    /// No values; a database error.
    pub async fn set_update(&self, site: &MigrateSite<'_>, source: &PhpArray) -> Result<()> {
        if source.is_empty() {
            return Err(MigrateError::migrate(
                "No source identifiers provided to update.",
            ));
        }
        self.ensure_tables(site).await?;
        let mut q = site.conn.update(&self.map_table);
        q.fields([("source_row_status", DbValue::Int(STATUS_NEEDS_UPDATE))]);
        for (name, column) in self.source_id_fields() {
            let v = source.get(name.as_str()).cloned().unwrap_or(Value::Null);
            q.condition(&column, db(&v), "=");
        }
        site.conn.execute_update(&q).await?;
        Ok(())
    }

    /// `countHelper()`: rows with one of the statuses (all rows for an
    /// empty list); 0 without the table (no `getDatabase()`).
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn count(
        &self,
        site: &MigrateSite<'_>,
        table: Option<&str>,
        statuses: &[i64],
    ) -> Result<i64> {
        let table = table.unwrap_or(&self.map_table);
        if !site.conn.table_exists(table).await? {
            return Ok(0);
        }
        let mut q = site.conn.select(table, None);
        if !statuses.is_empty() {
            q.condition(
                "source_row_status",
                rupal_database::CondValue::list(statuses.iter().copied()),
                "IN",
            );
        }
        let rows = site.conn.execute_select(&q.count_query()).await?;
        Ok(rows
            .first()
            .and_then(|r| r.columns().first().and_then(|(_, v)| v.as_i64()))
            .unwrap_or(0))
    }

    /// `processedCount()`.
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn processed_count(&self, site: &MigrateSite<'_>) -> Result<i64> {
        self.count(site, None, &[]).await
    }

    /// `importedCount()`.
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn imported_count(&self, site: &MigrateSite<'_>) -> Result<i64> {
        self.count(site, None, &[0, 1]).await
    }

    /// `messageCount()`.
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn message_count(&self, site: &MigrateSite<'_>) -> Result<i64> {
        let t = self.message_table.clone();
        self.count(site, Some(&t), &[]).await
    }

    /// `rewind()`: the source and destination IDs of the map rows by
    /// `destid1` (`currentSource()`, `currentDestination()`: NULL
    /// destination IDs left out).
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn rows(&self, site: &MigrateSite<'_>) -> Result<Vec<(PhpArray, PhpArray)>> {
        self.ensure_tables(site).await?;
        let mut q = site.conn.select(&self.map_table, Some("map"));
        let src = self.source_id_fields();
        let dst = self.destination_id_fields();
        let cols: Vec<&str> = src
            .iter()
            .chain(dst.iter())
            .map(|(_, c)| c.as_str())
            .collect();
        q.fields("map", &cols);
        q.order_by("destid1", "ASC");
        let rows = site.conn.execute_select(&q).await?;
        Ok(rows
            .iter()
            .map(|r| {
                let a = assoc(r);
                let mut s = PhpArray::new();
                for (name, column) in &src {
                    s.insert(
                        ArrayKey::php(name.as_bytes()),
                        a.get(column.as_str()).cloned().unwrap_or(Value::Null),
                    );
                }
                let mut d = PhpArray::new();
                for (name, column) in &dst {
                    if let Some(v) = a.get(column.as_str()).filter(|v| !matches!(v, Value::Null)) {
                        d.insert(ArrayKey::php(name.as_bytes()), v.clone());
                    }
                }
                (s, d)
            })
            .collect())
    }

    /// `getMessages()` joined with the map: `src_<id>`, `dest_<id>`,
    /// `msgid`, `source_ids_hash`, `level`, `message`.
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn messages(
        &self,
        site: &MigrateSite<'_>,
        source: Option<&PhpArray>,
    ) -> Result<Vec<PhpArray>> {
        self.ensure_tables(site).await?;
        let mut q = site.conn.select(&self.message_table, Some("msg"));
        q.left_join(
            &self.map_table,
            Some("map"),
            "[msg].[source_ids_hash] = [map].[source_ids_hash]",
            rupal_database::Args::new(),
        );
        for (name, column) in self.source_id_fields() {
            q.add_field("map", &column, Some(&format!("src_{name}")));
        }
        for (name, column) in self.destination_id_fields() {
            q.add_field("map", &column, Some(&format!("dest_{name}")));
        }
        q.fields("msg", &["msgid", SOURCE_IDS_HASH, "level", "message"]);
        if let Some(source) = source {
            q.condition("msg.source_ids_hash", self.source_ids_hash(source), "=");
        }
        q.order_by("msg.msgid", "ASC");
        let rows = site.conn.execute_select(&q).await?;
        Ok(rows.iter().map(assoc).collect())
    }
}
