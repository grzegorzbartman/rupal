//! `SqlContentEntityStorage` on `rupal-database` (MySQL/MariaDB,
//! PostgreSQL, SQLite): load the default revision of a content entity in the
//! PHP table layout, and insert a new one.
//!
//! Values are the stored values (`toArray()` of the loaded entity, without
//! computed fields): field name => items => property => value. PDO returns
//! every column as text or NULL, so loaded values are [`DbValue`]s as the
//! database layer returns them.

use std::collections::BTreeMap;

use rupal_database::{Args, Connection, Value as DbValue};
use rupal_php_compat::{PhpArray, Value, unserialize};

use crate::base_field::FieldStorage;
use crate::entity_type::EntityTypeDefinition;
use crate::table_mapping::{
    TableMapping, allows_shared_table_storage, requires_dedicated_table_storage,
};

/// An error of the SQL storage.
#[derive(Debug, thiserror::Error)]
pub enum SqlStorageError {
    /// A database error.
    #[error(transparent)]
    Database(#[from] rupal_database::Error),
    /// A config row of a field storage is not valid.
    #[error("config `{0}`: invalid field storage")]
    Config(String),
    /// An entity query is not valid (PHP `QueryException`).
    #[error("{0}")]
    Query(String),
    /// An entity query specifier reaches this entity type, but its storage
    /// was not given (`EntityQuery::build_with`; `related_storages()` loads it).
    #[error("entity query: the storage of the related entity type `{0}` is not loaded")]
    RelatedStorage(String),
    /// A save that Rupal does not port (an entity of a bundle that a content
    /// moderation workflow moderates).
    #[error("not implemented: {0}")]
    NotImplemented(String),
}

/// One field item: property => stored value.
pub type Item = Vec<(String, DbValue)>;

/// The stored values of one entity (default translation, default revision),
/// in field definition order.
pub type EntityValues = Vec<(String, Vec<Item>)>;

/// The SQL storage of one content entity type.
#[derive(Debug)]
pub struct SqlContentEntityStorage<'c> {
    conn: &'c Connection,
    entity_type: &'static EntityTypeDefinition,
    mapping: TableMapping,
}

/// Deletes a content entity's rows from its tables by ID
/// (`SqlContentEntityStorage::doDeleteFieldItems()` + `delete()` of the base
/// rows): the dedicated field tables, then the revision data, data,
/// revision and base tables, in one transaction; the entity's memory cache
/// item is reset. The hooks of other modules are the caller's
/// (`rupal_entity_form::delete_entity()`).
///
/// # Errors
///
/// A database error.
pub async fn delete_entity_rows(
    conn: &Connection,
    storage: &SqlContentEntityStorage<'_>,
    id: i64,
) -> Result<(), String> {
    let t = storage.entity_type();
    let id_key = t.key("id").unwrap_or("id");
    let mut tables: Vec<String> = [t.base_table]
        .into_iter()
        .chain(t.revision_table)
        .chain(t.data_table)
        .chain(t.revision_data_table)
        .map(str::to_owned)
        .collect();
    // EditorHooks::entityDelete().
    storage
        .editor_entity_delete(id)
        .await
        .map_err(|e| e.to_string())?;
    let mapping = storage.table_mapping();
    for s in mapping.storages() {
        if crate::table_mapping::requires_dedicated_table_storage(s) {
            for table in [
                mapping.dedicated_data_table_name(s),
                mapping.dedicated_revision_table_name(s),
            ] {
                if mapping.table(&table).is_some() {
                    tables.push(table);
                }
            }
        }
    }
    let tx = conn
        .start_transaction(None)
        .await
        .map_err(|e| e.to_string())?;
    for table in tables.iter().rev() {
        // Dedicated field tables (`<entity type>__<field>`, `<entity type>_revision__<field>`;
        // the entity type ID, not the base table: `taxonomy_term__parent`).
        let column = if table.contains("__") {
            "entity_id"
        } else {
            id_key
        };
        let mut q = conn.delete(table);
        q.condition(column, id, "=");
        if let Err(e) = conn.execute_delete(&q).await {
            let _ = tx.rollback(conn).await;
            return Err(e.to_string());
        }
    }
    tx.commit(conn).await.map_err(|e| e.to_string())?;
    crate::memory_cache::reset_cache(conn, t.id, &[id]).await;
    Ok(())
}

/// Reads the configurable field storages of an entity type from the
/// `config` table (`field.storage.<entity_type>.*`), sorted by field name.
///
/// # Errors
///
/// A database error or an invalid config row.
pub async fn configurable_field_storages(
    conn: &Connection,
    entity_type: &str,
) -> Result<Vec<FieldStorage>, SqlStorageError> {
    let mut args = Args::new();
    // The prefix is escaped: `_` of a name is no wildcard (security review
    // S-07).
    args.add(
        ":name",
        rupal_database::like_prefix(&format!("field.storage.{entity_type}.")),
    );
    args.add(":collection", "");
    let rows = conn
        .fetch_all(
            &format!(
                "SELECT name, data FROM {{config}} WHERE collection = :collection AND name LIKE :name{} ORDER BY name",
                conn.driver().like_escape()
            ),
            &args,
        )
        .await?;
    parse_field_storages(&config_rows(&rows))
}

/// The `(name, data)` pairs of `config` rows.
fn config_rows(rows: &[rupal_database::Row]) -> Vec<(String, Vec<u8>)> {
    rows.iter()
        .map(|row| {
            let name = row
                .get("name")
                .and_then(DbValue::to_php_string)
                .unwrap_or_default();
            let bytes = match row.get("data") {
                Some(DbValue::Bytes(b)) => b.clone(),
                Some(v) => v.to_php_string().unwrap_or_default().into_bytes(),
                None => Vec::new(),
            };
            (name, bytes)
        })
        .collect()
}

/// The field storages of `field.storage.*` config rows (`(name, data)`,
/// sorted by name).
fn parse_field_storages(rows: &[(String, Vec<u8>)]) -> Result<Vec<FieldStorage>, SqlStorageError> {
    let mut out = Vec::new();
    for (name, bytes) in rows {
        let data = unserialize(bytes).map_err(|_| SqlStorageError::Config(name.clone()))?;
        let field = |k: &str| data.get(k).cloned().unwrap_or(Value::Null);
        let settings = match field("settings") {
            Value::Array(a) => a,
            _ => PhpArray::new(),
        };
        out.push(FieldStorage::configurable(
            field("field_name").as_str().unwrap_or_default(),
            field("type").as_str().unwrap_or_default(),
            field("cardinality").as_int().unwrap_or(1),
            &settings,
            field("uuid").as_str().unwrap_or_default(),
        ));
    }
    Ok(out)
}

/// The fields of a bundle whose values all translations share
/// (`!$definition->isTranslatable()`): the untranslatable base fields and the
/// configurable fields whose `FieldConfig` says `translatable: false`.
/// Base field overrides are not read.
///
/// # Errors
///
/// A database error.
pub async fn untranslatable_fields(
    conn: &Connection,
    entity_type: &EntityTypeDefinition,
    bundle: &str,
) -> Result<Vec<String>, SqlStorageError> {
    // The request's memory cache (PHP: the entity field manager's field
    // definitions of the bundle, read once per request).
    if let Some(names) = crate::memory_cache::untranslatable(entity_type.id, bundle) {
        return Ok(names);
    }
    let mut out: Vec<String> = entity_type
        .base_field_definitions()
        .iter()
        .filter(|f| !f.translatable)
        .map(|f| f.name.clone())
        .collect();
    // The field configs of the entity type that the request read with its
    // field storages (the persistent entity cache, [`FieldInputs`]).
    if let Some(inputs) = crate::memory_cache::field_inputs(entity_type.id) {
        let prefix = format!("field.field.{}.{bundle}.", entity_type.id);
        for (name, bytes) in &inputs.fields {
            if !name.starts_with(&prefix) {
                continue;
            }
            if let Ok(data) = unserialize(bytes)
                && !config_translatable(&data)
                && let Some(field) = data.get("field_name").and_then(Value::as_str)
            {
                out.push(field.to_owned());
            }
        }
        crate::memory_cache::set_untranslatable(entity_type.id, bundle, &out);
        return Ok(out);
    }
    let mut args = Args::new();
    args.add(
        ":name",
        rupal_database::like_prefix(&format!("field.field.{}.{bundle}.", entity_type.id)),
    );
    let rows = conn
        .fetch_all(
            &format!(
                "SELECT name, data FROM {{config}} WHERE collection = '' AND name LIKE :name{} ORDER BY name",
                conn.driver().like_escape()
            ),
            &args,
        )
        .await?;
    for row in rows {
        let bytes = match row.get("data") {
            Some(DbValue::Bytes(b)) => b.clone(),
            Some(v) => v.to_php_string().unwrap_or_default().into_bytes(),
            None => Vec::new(),
        };
        let Ok(data) = unserialize(&bytes) else {
            continue;
        };
        if !config_translatable(&data)
            && let Some(name) = data.get("field_name").and_then(Value::as_str)
        {
            out.push(name.to_owned());
        }
    }
    crate::memory_cache::set_untranslatable(entity_type.id, bundle, &out);
    Ok(out)
}

/// `FieldConfig::isTranslatable()` of a `field.field.*` config value.
fn config_translatable(data: &Value) -> bool {
    data.get("translatable")
        .is_none_or(|v| matches!(v, Value::Bool(true) | Value::Int(1)))
}

/// What the field definitions of an entity type are built from: the
/// installed content translation metadata fields, whether workspaces adds
/// its field, and the `field.storage.<type>.*` and `field.field.<type>.*`
/// config rows (`(name, data)`, default collection, sorted by name). PHP
/// keeps the built definitions in `cache_discovery` (`EntityFieldManager`,
/// tag `entity_field_info`); Rupal keeps these inputs in its persistent
/// entity cache item `field_definitions:<type>`
/// ([`crate::persistent_cache::field_inputs`]) and in the request's memory
/// cache.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct FieldInputs {
    /// The names of the installed metadata fields
    /// (`translation::metadata_field_definitions()`).
    pub metadata: Vec<String>,
    /// Whether workspaces adds its revision metadata field.
    pub workspace: bool,
    /// The `field.storage.<type>.*` rows.
    pub storages: Vec<(String, Vec<u8>)>,
    /// The `field.field.<type>.*` rows.
    pub fields: Vec<(String, Vec<u8>)>,
}

impl FieldInputs {
    /// Reads the inputs of `entity_type` from the database (4 statements
    /// at most).
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn read(
        conn: &Connection,
        entity_type: &EntityTypeDefinition,
    ) -> Result<Self, SqlStorageError> {
        let metadata = crate::translation::metadata_field_definitions(conn, entity_type)
            .await?
            .into_iter()
            .map(|f| f.name)
            .collect();
        let workspace = crate::workspaces::is_entity_type_supported(entity_type)
            && crate::workspaces::installed(conn).await?;
        let mut parts = Vec::new();
        for prefix in [
            format!("field.storage.{}.", entity_type.id),
            format!("field.field.{}.", entity_type.id),
        ] {
            let mut args = Args::new();
            args.add(":name", rupal_database::like_prefix(&prefix));
            let rows = conn
                .fetch_all(
                    &format!(
                        "SELECT name, data FROM {{config}} WHERE collection = '' AND name LIKE :name{} ORDER BY name",
                        conn.driver().like_escape()
                    ),
                    &args,
                )
                .await?;
            parts.push(config_rows(&rows));
        }
        let fields = parts.pop().unwrap_or_default();
        let storages = parts.pop().unwrap_or_default();
        Ok(Self {
            metadata,
            workspace,
            storages,
            fields,
        })
    }

    /// The field storages after the base fields, in the order of
    /// [`SqlContentEntityStorage::new`]: the metadata fields, workspaces'
    /// field, the configurable fields.
    ///
    /// # Errors
    ///
    /// An invalid field storage config row.
    pub fn storages(
        &self,
        entity_type: &EntityTypeDefinition,
    ) -> Result<Vec<FieldStorage>, SqlStorageError> {
        let mut c: Vec<FieldStorage> = crate::translation::metadata_fields(entity_type.id)
            .iter()
            .filter(|f| self.metadata.contains(&f.name))
            .map(|f| FieldStorage::from_base_field(entity_type.id, f))
            .collect();
        if self.workspace {
            c.push(FieldStorage::from_base_field(
                entity_type.id,
                &crate::workspaces::revision_metadata_field(),
            ));
        }
        c.extend(parse_field_storages(&self.storages)?);
        Ok(c)
    }
}

/// The names of the configurable fields of a bundle
/// (`field.field.<entity_type>.<bundle>.*`).
///
/// # Errors
///
/// A database error.
pub async fn bundle_field_names(
    conn: &Connection,
    entity_type: &str,
    bundle: &str,
) -> Result<Vec<String>, SqlStorageError> {
    if let Some(names) = crate::memory_cache::bundle_fields(entity_type, bundle) {
        return Ok(names);
    }
    let prefix = format!("field.field.{entity_type}.{bundle}.");
    if let Some(inputs) = crate::memory_cache::field_inputs(entity_type) {
        let names: Vec<String> = inputs
            .fields
            .iter()
            .filter_map(|(n, _)| n.strip_prefix(&prefix).map(str::to_owned))
            .collect();
        crate::memory_cache::set_bundle_fields(entity_type, bundle, &names);
        return Ok(names);
    }
    let mut args = Args::new();
    args.add(":name", rupal_database::like_prefix(&prefix));
    let rows = conn
        .fetch_all(
            &format!(
                "SELECT name FROM {{config}} WHERE name LIKE :name{} ORDER BY name",
                conn.driver().like_escape()
            ),
            &args,
        )
        .await?;
    let names: Vec<String> = rows
        .iter()
        .filter_map(|r| r.get("name").and_then(DbValue::to_php_string))
        .filter_map(|n| n.strip_prefix(&prefix).map(str::to_owned))
        .collect();
    crate::memory_cache::set_bundle_fields(entity_type, bundle, &names);
    Ok(names)
}

/// The non-empty `default_value` and the `default_value_callback` of the
/// configurable fields of a bundle (`field.field.<type>.<bundle>.*`):
/// `(field name, default value literal, callback)`.
///
/// # Errors
///
/// A database error or a config row that does not unserialize.
pub async fn bundle_field_defaults(
    conn: &Connection,
    entity_type: &str,
    bundle: &str,
) -> Result<Vec<(String, PhpArray, String)>, SqlStorageError> {
    let prefix = format!("field.field.{entity_type}.{bundle}.");
    let rows = match crate::memory_cache::field_inputs(entity_type) {
        Some(inputs) => inputs
            .fields
            .iter()
            .filter(|(n, _)| n.starts_with(&prefix))
            .cloned()
            .collect(),
        None => {
            let mut args = Args::new();
            args.add(":name", rupal_database::like_prefix(&prefix));
            args.add(":collection", "");
            let rows = conn
                .fetch_all(
                    &format!(
                        "SELECT name, data FROM {{config}} WHERE collection = :collection AND name LIKE :name{} ORDER BY name",
                        conn.driver().like_escape()
                    ),
                    &args,
                )
                .await?;
            config_rows(&rows)
        }
    };
    let mut out = Vec::new();
    for (name, bytes) in rows {
        let data = unserialize(&bytes).map_err(|_| SqlStorageError::Config(name.clone()))?;
        let default = match data.get("default_value") {
            Some(Value::Array(a)) => a.clone(),
            _ => PhpArray::new(),
        };
        let callback = data
            .get("default_value_callback")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned();
        if default.is_empty() && callback.is_empty() {
            continue;
        }
        let field = name.strip_prefix(&prefix).unwrap_or_default().to_owned();
        out.push((field, default, callback));
    }
    Ok(out)
}

impl<'c> SqlContentEntityStorage<'c> {
    /// The storage with the base fields and the configurable fields of the
    /// database.
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn new(
        conn: &'c Connection,
        entity_type: &'static EntityTypeDefinition,
    ) -> Result<Self, SqlStorageError> {
        let mut storages: Vec<FieldStorage> = entity_type
            .base_field_definitions()
            .iter()
            .map(|f| FieldStorage::from_base_field(entity_type.id, f))
            .collect();
        // The content_translation metadata fields
        // (`ContentTranslationHooks::entityBaseFieldInfo()`) come after the
        // base fields, then the configurable fields.
        let configurable = match crate::memory_cache::storages(entity_type.id) {
            Some(c) => c,
            // With the persistent entity cache: the field definition inputs
            // from one cache item instead of 3-4 statements per request.
            None if crate::persistent_cache::enabled(conn).await => {
                let inputs = crate::persistent_cache::field_inputs(conn, entity_type).await?;
                let c = inputs.storages(entity_type)?;
                crate::memory_cache::set_storages(entity_type.id, &c);
                crate::memory_cache::set_field_inputs(entity_type.id, inputs);
                c
            }
            None => {
                let mut c: Vec<FieldStorage> =
                    crate::translation::metadata_field_definitions(conn, entity_type)
                        .await?
                        .iter()
                        .map(|f| FieldStorage::from_base_field(entity_type.id, f))
                        .collect();
                // workspaces' `workspace` revision metadata field.
                if crate::workspaces::is_entity_type_supported(entity_type)
                    && crate::workspaces::installed(conn).await?
                {
                    c.push(FieldStorage::from_base_field(
                        entity_type.id,
                        &crate::workspaces::revision_metadata_field(),
                    ));
                }
                c.extend(configurable_field_storages(conn, entity_type.id).await?);
                crate::memory_cache::set_storages(entity_type.id, &c);
                c
            }
        };
        storages.extend(configurable);
        let mapping = TableMapping::create(entity_type, storages, "");
        Ok(Self {
            conn,
            entity_type,
            mapping,
        })
    }

    /// The storage with the given field storages (the base fields first),
    /// without reading the database: the SQL goldens of the entity query.
    #[must_use]
    pub fn with_storages(
        conn: &'c Connection,
        entity_type: &'static EntityTypeDefinition,
        storages: Vec<FieldStorage>,
    ) -> Self {
        let mapping = TableMapping::create(entity_type, storages, "");
        Self {
            conn,
            entity_type,
            mapping,
        }
    }

    /// The table mapping.
    #[must_use]
    pub fn table_mapping(&self) -> &TableMapping {
        &self.mapping
    }

    /// The entity type.
    #[must_use]
    pub fn entity_type(&self) -> &'static EntityTypeDefinition {
        self.entity_type
    }

    /// The database connection.
    #[must_use]
    pub fn connection(&self) -> &'c Connection {
        self.conn
    }

    async fn row(
        &self,
        table: &str,
        key: &str,
        id: &DbValue,
        extra: Option<(&str, DbValue)>,
    ) -> Result<Option<BTreeMap<String, DbValue>>, SqlStorageError> {
        let mut sql = format!("SELECT * FROM {{{table}}} WHERE \"{key}\" = :id");
        let mut args = Args::new();
        args.add(":id", id.clone());
        if let Some((col, v)) = extra {
            sql.push_str(&format!(" AND \"{col}\" = :extra"));
            args.add(":extra", v);
        }
        let rows = self.conn.fetch_all(&sql, &args).await?;
        Ok(rows.into_iter().next().map(|r| {
            r.columns()
                .iter()
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect()
        }))
    }

    /// Loads the default revision, default translation, of an entity
    /// (`load($id)`): the stored values of the base fields of the bundle and
    /// its configurable fields. `None` if it does not exist.
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn load(&self, id: i64) -> Result<Option<EntityValues>, SqlStorageError> {
        // EntityStorageBase::load(): the request's memory cache first.
        if let Some(values) = crate::memory_cache::get(self.entity_type.id, id) {
            return Ok(Some(values));
        }
        // workspaces' entityPreload(): the revision that the active
        // workspace tracks.
        let values =
            match crate::workspaces::active_revision(self.conn, self.entity_type, id).await? {
                Some(rev) => self.load_values(id, Some(rev), None).await?,
                None => self.load_persistent_or_storage(id).await?,
            };
        if let Some(v) = &values {
            crate::memory_cache::set(self.entity_type.id, id, v);
        }
        Ok(values)
    }

    /// The default revision from the persistent entity cache
    /// (`getFromPersistentCache()`, [`crate::persistent_cache`]), else from
    /// the tables; a loaded entity is written to the persistent cache with
    /// its translations' langcodes (`setPersistentCache()`).
    async fn load_persistent_or_storage(
        &self,
        id: i64,
    ) -> Result<Option<EntityValues>, SqlStorageError> {
        if !crate::persistent_cache::enabled(self.conn).await {
            return self.load_from_storage(id).await;
        }
        let t = self.entity_type.id;
        if let Some(cached) = crate::persistent_cache::get_multiple(t, &[id])
            .await
            .remove(&id)
        {
            crate::memory_cache::set_langcodes(t, id, &cached.langcodes);
            let mut entities = vec![(id, cached.values)];
            self.compute_paths(&mut entities).await;
            return Ok(entities.pop().map(|(_, v)| v));
        }
        let values = self.load_from_storage(id).await?;
        if let Some(v) = &values {
            let langcodes = self.translation_langcodes(id, None).await?;
            crate::persistent_cache::set_multiple(
                t,
                &[(
                    id,
                    crate::persistent_cache::CachedEntity {
                        values: self.without_computed(v),
                        langcodes,
                    },
                )],
            )
            .await;
        }
        Ok(values)
    }

    /// The name of the computed `path` field (`PathFieldItemList`), if the
    /// entity type has one.
    fn path_field(&self) -> Option<&str> {
        self.mapping
            .storages()
            .iter()
            .find(|s| s.custom_storage && s.field_type == "path")
            .map(|s| s.name.as_str())
    }

    /// The values for the persistent entity cache: the computed `path`
    /// field without items. PHP caches the entity before its computed
    /// fields are computed; an alias saved without saving the entity
    /// (the path alias UI, PHP) must not leave a stale alias in the item.
    fn without_computed(&self, values: &EntityValues) -> EntityValues {
        let mut out = values.clone();
        if let Some(path) = self.path_field() {
            for (name, items) in &mut out {
                if name == path {
                    items.clear();
                }
            }
        }
        out
    }

    /// Computes the `path` field of entities from the persistent entity
    /// cache (`PathFieldItemList::computeValue()`, as a load does), with
    /// one statement per langcode.
    async fn compute_paths(&self, entities: &mut [(i64, EntityValues)]) {
        let Some(path) = self.path_field().map(str::to_owned) else {
            return;
        };
        let langcode_key = self.entity_type.key("langcode");
        let langcode_of = |values: &EntityValues| -> String {
            langcode_key
                .and_then(|k| values.iter().find(|(n, _)| n == k))
                .and_then(|(_, items)| items.first())
                .and_then(|item| item.iter().find(|(p, _)| p == "value"))
                .and_then(|(_, v)| v.to_php_string())
                .unwrap_or_default()
        };
        let pairs: Vec<(i64, String)> = entities
            .iter()
            .filter(|(_, v)| v.iter().any(|(n, _)| *n == path))
            .map(|(id, v)| (*id, langcode_of(v)))
            .collect();
        if pairs.is_empty() {
            return;
        }
        let t = self.entity_type.id;
        let mut items = if pairs.len() == 1 {
            std::collections::HashMap::new()
        } else {
            self.path_items_multiple(t, &pairs).await
        };
        for (id, values) in entities.iter_mut() {
            let Some((_, langcode)) = pairs.iter().find(|(p, _)| p == id) else {
                continue;
            };
            let item = match items.remove(id) {
                Some(item) => item,
                None => self.path_item(t, &DbValue::Int(*id), langcode).await,
            };
            for (name, list) in values.iter_mut() {
                if *name == path {
                    *list = vec![item.clone()];
                }
            }
        }
    }

    /// `loadMultiple($ids)`: the default revision, default translation, of
    /// each entity of `ids` that exists, in the order of `ids` (duplicates
    /// once). The request's memory cache first; the others with one
    /// statement per table (`SqlContentEntityStorage::doLoadMultiple()`:
    /// base, revision and data table rows, then each dedicated table with
    /// `entity_id IN (...)`) instead of one load per entity. The values
    /// are equal to [`Self::load`]'s. In a workspace
    /// each entity loads alone (`entityPreload()` of the tracked revision).
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn load_multiple(
        &self,
        ids: &[i64],
    ) -> Result<Vec<(i64, EntityValues)>, SqlStorageError> {
        let mut unique: Vec<i64> = Vec::with_capacity(ids.len());
        for id in ids {
            if !unique.contains(id) {
                unique.push(*id);
            }
        }
        let mut found: std::collections::HashMap<i64, EntityValues> =
            std::collections::HashMap::new();
        let mut missing = Vec::new();
        for id in &unique {
            match crate::memory_cache::get(self.entity_type.id, *id) {
                Some(v) => {
                    found.insert(*id, v);
                }
                None => missing.push(*id),
            }
        }
        if crate::workspaces::active().is_some()
            && crate::workspaces::is_entity_type_supported(self.entity_type)
        {
            for id in missing {
                if let Some(v) = self.load(id).await? {
                    found.insert(id, v);
                }
            }
        } else {
            // The persistent entity cache (`getFromPersistentCache()`).
            let t = self.entity_type.id;
            let persistent = crate::persistent_cache::enabled(self.conn).await;
            if persistent && !missing.is_empty() {
                let mut cached = crate::persistent_cache::get_multiple(t, &missing).await;
                let mut hits: Vec<(i64, EntityValues)> = Vec::new();
                missing.retain(|id| match cached.remove(id) {
                    Some(c) => {
                        crate::memory_cache::set_langcodes(t, *id, &c.langcodes);
                        hits.push((*id, c.values));
                        false
                    }
                    None => true,
                });
                self.compute_paths(&mut hits).await;
                for (id, values) in hits {
                    crate::memory_cache::set(t, id, &values);
                    found.insert(id, values);
                }
            }
            // Chunks keep the placeholder count below every driver's limit.
            for chunk in missing.chunks(500) {
                let loaded = self.load_default_values_multiple(chunk).await?;
                for (id, v) in &loaded {
                    crate::memory_cache::set(t, *id, v);
                    found.insert(*id, v.clone());
                }
                if persistent && !loaded.is_empty() {
                    // `setPersistentCache()`, with the translations'
                    // langcodes (one statement for the chunk).
                    let ids: Vec<i64> = loaded.iter().map(|(id, _)| *id).collect();
                    let mut langcodes = self.translation_langcodes_multiple(&ids).await?;
                    let items: Vec<(i64, crate::persistent_cache::CachedEntity)> = loaded
                        .into_iter()
                        .map(|(id, values)| {
                            (
                                id,
                                crate::persistent_cache::CachedEntity {
                                    values: self.without_computed(&values),
                                    langcodes: langcodes.remove(&id).unwrap_or_default(),
                                },
                            )
                        })
                        .collect();
                    crate::persistent_cache::set_multiple(t, &items).await;
                }
            }
        }
        Ok(unique
            .into_iter()
            .filter_map(|id| found.remove(&id).map(|v| (id, v)))
            .collect())
    }

    /// The `IN (...)` list of `ids` as named placeholders `:<name>__<n>`.
    fn in_list(name: &str, ids: &[DbValue], args: &mut Args) -> String {
        let mut out = String::new();
        for (i, id) in ids.iter().enumerate() {
            if i > 0 {
                out.push_str(", ");
            }
            let p = format!(":{name}__{i}");
            out.push_str(&p);
            args.add(p, id.clone());
        }
        out
    }

    /// The rows of `table` whose `key` is one of `values` (`extra`: one
    /// more equality condition), keyed by the value of `key` as text.
    async fn rows_in(
        &self,
        table: &str,
        key: &str,
        values: &[DbValue],
        extra: Option<(&str, DbValue)>,
    ) -> Result<std::collections::HashMap<String, BTreeMap<String, DbValue>>, SqlStorageError> {
        let mut out = std::collections::HashMap::new();
        if values.is_empty() {
            return Ok(out);
        }
        let mut args = Args::new();
        let list = Self::in_list("ids", values, &mut args);
        let mut sql = format!("SELECT * FROM {{{table}}} WHERE \"{key}\" IN ({list})");
        if let Some((col, v)) = extra {
            sql.push_str(&format!(" AND \"{col}\" = :extra"));
            args.add(":extra", v);
        }
        for r in self.conn.fetch_all(&sql, &args).await? {
            let row: BTreeMap<String, DbValue> = r
                .columns()
                .iter()
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect();
            let Some(k) = row.get(key).and_then(DbValue::to_php_string) else {
                continue;
            };
            // `row()` reads the first row of a key.
            out.entry(k).or_insert(row);
        }
        Ok(out)
    }

    /// [`Self::load_values`] of the default revision and default
    /// translation of several entities, with one statement per table.
    async fn load_default_values_multiple(
        &self,
        ids: &[i64],
    ) -> Result<Vec<(i64, EntityValues)>, SqlStorageError> {
        let t = self.entity_type;
        let id_key = t.key("id").unwrap_or_default();
        let id_values: Vec<DbValue> = ids.iter().map(|id| DbValue::Int(*id)).collect();
        let mut base_rows = self.rows_in(t.base_table, id_key, &id_values, None).await?;
        let rev_key = t.key("revision");
        let mut revision_rows = match (t.revision_table, rev_key) {
            (Some(table), Some(rev_key)) => {
                let revs: Vec<DbValue> = ids
                    .iter()
                    .filter_map(|id| base_rows.get(&id.to_string()))
                    .filter_map(|r| r.get(rev_key).cloned())
                    .filter(|v| !v.is_null())
                    .collect();
                self.rows_in(table, rev_key, &revs, None).await?
            }
            _ => std::collections::HashMap::new(),
        };
        let default = t.key("default_langcode").unwrap_or("default_langcode");
        let mut data_rows = match t.data_table {
            Some(table) => {
                let present: Vec<DbValue> = ids
                    .iter()
                    .filter(|id| base_rows.contains_key(&id.to_string()))
                    .map(|id| DbValue::Int(*id))
                    .collect();
                self.rows_in(table, id_key, &present, Some((default, DbValue::Int(1))))
                    .await?
            }
            None => std::collections::HashMap::new(),
        };
        // Per entity: the shared table rows, its langcode and bundle.
        struct Loaded<'a> {
            id: i64,
            rows: Vec<(&'a str, BTreeMap<String, DbValue>)>,
            langcode: String,
            bundle_fields: Vec<String>,
        }
        let mut loaded: Vec<Loaded<'_>> = Vec::new();
        for id in ids {
            let key = id.to_string();
            let Some(base) = base_rows.remove(&key) else {
                continue;
            };
            let mut rows: Vec<(&str, BTreeMap<String, DbValue>)> = Vec::new();
            let revision_id = rev_key
                .and_then(|k| base.get(k))
                .and_then(DbValue::to_php_string);
            let bundle = t
                .key("bundle")
                .and_then(|k| base.get(k))
                .and_then(DbValue::to_php_string)
                .unwrap_or_else(|| t.id.to_owned());
            rows.push((t.base_table, base));
            if let (Some(table), Some(rev)) = (t.revision_table, revision_id) {
                // Two entities never share a revision row.
                if let Some(row) = revision_rows.remove(&rev) {
                    rows.push((table, row));
                }
            }
            if let Some(table) = t.data_table
                && let Some(row) = data_rows.remove(&key)
            {
                rows.push((table, row));
            }
            let langcode = rows
                .iter()
                .find_map(|(_, r)| {
                    t.key("langcode")
                        .and_then(|k| r.get(k))
                        .and_then(DbValue::to_php_string)
                })
                .unwrap_or_default();
            let bundle_fields = bundle_field_names(self.conn, t.id, &bundle).await?;
            loaded.push(Loaded {
                id: *id,
                rows,
                langcode,
                bundle_fields,
            });
        }
        // The dedicated tables: one statement per field for the entities
        // whose bundle has it; the rows of each entity's langcode, by delta.
        let mut dedicated: std::collections::HashMap<(String, i64), Vec<Item>> =
            std::collections::HashMap::new();
        for s in self.mapping.storages() {
            if s.custom_storage
                || allows_shared_table_storage(s)
                || !requires_dedicated_table_storage(s)
            {
                continue;
            }
            let with: Vec<&Loaded<'_>> = loaded
                .iter()
                .filter(|l| s.base_field || l.bundle_fields.contains(&s.name))
                .collect();
            if with.is_empty() {
                continue;
            }
            let table = self.mapping.dedicated_data_table_name(s);
            let mut args = Args::new();
            let entity_ids: Vec<DbValue> = with.iter().map(|l| DbValue::Int(l.id)).collect();
            let list = Self::in_list("ids", &entity_ids, &mut args);
            let mut langcodes: Vec<DbValue> = Vec::new();
            for l in &with {
                let lc = DbValue::Str(l.langcode.clone());
                if !langcodes.contains(&lc) {
                    langcodes.push(lc);
                }
            }
            let lcs = Self::in_list("langcodes", &langcodes, &mut args);
            let rows = self
                .conn
                .fetch_all(
                    &format!("SELECT * FROM {{{table}}} WHERE entity_id IN ({list}) AND deleted = 0 AND langcode IN ({lcs}) ORDER BY delta"),
                    &args,
                )
                .await?;
            let columns = self.mapping.column_names(&s.name);
            for r in &rows {
                let (Some(entity_id), Some(langcode)) = (
                    r.get("entity_id").and_then(DbValue::as_i64),
                    r.get("langcode").and_then(DbValue::to_php_string),
                ) else {
                    continue;
                };
                if !with
                    .iter()
                    .any(|l| l.id == entity_id && l.langcode == langcode)
                {
                    continue;
                }
                dedicated
                    .entry((s.name.clone(), entity_id))
                    .or_default()
                    .push(
                        columns
                            .iter()
                            .map(|(p, c)| (p.clone(), r.get(c).cloned().unwrap_or(DbValue::Null)))
                            .collect(),
                    );
            }
        }
        let has_path = self
            .mapping
            .storages()
            .iter()
            .any(|s| s.custom_storage && s.field_type == "path");
        let mut paths = if has_path {
            let pairs: Vec<(i64, String)> =
                loaded.iter().map(|l| (l.id, l.langcode.clone())).collect();
            self.path_items_multiple(t.id, &pairs).await
        } else {
            std::collections::HashMap::new()
        };
        let mut out = Vec::with_capacity(loaded.len());
        for l in &loaded {
            let idv = DbValue::Int(l.id);
            let mut values = EntityValues::new();
            for s in self.mapping.storages() {
                if !s.base_field && !l.bundle_fields.contains(&s.name) {
                    continue;
                }
                let items = if s.custom_storage {
                    if s.field_type == "path" {
                        match paths.remove(&l.id) {
                            Some(item) => vec![item],
                            None => vec![self.path_item(t.id, &idv, &l.langcode).await],
                        }
                    } else {
                        Vec::new()
                    }
                } else if allows_shared_table_storage(s) {
                    self.shared_items(s, &l.rows)
                } else if requires_dedicated_table_storage(s) {
                    dedicated
                        .remove(&(s.name.clone(), l.id))
                        .unwrap_or_default()
                } else {
                    Vec::new()
                };
                values.push((s.name.clone(), items));
            }
            out.push((l.id, values));
        }
        Ok(out)
    }

    /// Loads a revision, default translation (`loadRevision($vid)`): the
    /// revision tables' rows instead of the data tables'. `None` if the
    /// revision does not exist. Not cached (PHP does not cache revisions).
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn load_revision(
        &self,
        revision_id: i64,
    ) -> Result<Option<EntityValues>, SqlStorageError> {
        let t = self.entity_type;
        let (Some(table), Some(rev_key), Some(id_key)) =
            (t.revision_table, t.key("revision"), t.key("id"))
        else {
            return Ok(None);
        };
        let Some(row) = self
            .row(table, rev_key, &DbValue::Int(revision_id), None)
            .await?
        else {
            return Ok(None);
        };
        let Some(id) = row.get(id_key).and_then(DbValue::as_i64) else {
            return Ok(None);
        };
        self.load_values(id, Some(revision_id), None).await
    }

    async fn load_from_storage(&self, id: i64) -> Result<Option<EntityValues>, SqlStorageError> {
        self.load_values(id, None, None).await
    }

    /// The langcodes of the translations other than the default one of the
    /// default revision (`revision: None`) or of a revision, sorted (PHP
    /// reads the data table ordered by ID; InnoDB returns the rows of one
    /// entity in primary key order, `langcode`).
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn translation_langcodes(
        &self,
        id: i64,
        revision: Option<i64>,
    ) -> Result<Vec<String>, SqlStorageError> {
        let t = self.entity_type;
        let (Some(langcode), Some(default)) = (t.key("langcode"), t.key("default_langcode")) else {
            return Ok(Vec::new());
        };
        let (table, key, value) = match (revision, t.revision_data_table, t.key("revision")) {
            (Some(rev), Some(table), Some(rev_key)) => (table, rev_key, rev),
            _ => match t.data_table {
                Some(table) => (table, t.key("id").unwrap_or_default(), id),
                None => return Ok(Vec::new()),
            },
        };
        // The default revision's translations: the request's memory cache,
        // forgotten with the entity's values (`resetCache([$id])`).
        if revision.is_none()
            && let Some(cached) = crate::memory_cache::langcodes(t.id, id)
        {
            return Ok(cached);
        }
        let mut args = Args::new();
        args.add(":id", value);
        let rows = self
            .conn
            .fetch_all(
                &format!(
                    "SELECT \"{langcode}\" AS lc FROM {{{table}}} WHERE \"{key}\" = :id AND \"{default}\" = 0"
                ),
                &args,
            )
            .await?;
        let mut out: Vec<String> = rows
            .iter()
            .filter_map(|r| r.get("lc").and_then(DbValue::to_php_string))
            .collect();
        out.sort();
        if revision.is_none() {
            crate::memory_cache::set_langcodes(t.id, id, &out);
        }
        Ok(out)
    }

    /// The values of one translation other than the default one
    /// (`getTranslation($langcode)` of a loaded entity): the translation's
    /// data table row and dedicated rows; the fields of `untranslatable`
    /// come from the default translation. `None` if the translation does not
    /// exist.
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn load_translation_values(
        &self,
        id: i64,
        revision: Option<i64>,
        langcode: &str,
        untranslatable: &[String],
    ) -> Result<Option<EntityValues>, SqlStorageError> {
        let Some(mut values) = self.load_values(id, revision, Some(langcode)).await? else {
            return Ok(None);
        };
        if !untranslatable.is_empty() {
            let default = match revision {
                Some(rev) => self.load_values(id, Some(rev), None).await?,
                None => self.load(id).await?,
            };
            if let Some(default) = default {
                for (name, items) in &mut values {
                    if untranslatable.contains(name)
                        && let Some((_, d)) = default.iter().find(|(n, _)| n == name)
                    {
                        items.clone_from(d);
                    }
                }
            }
        }
        Ok(Some(values))
    }

    /// The values of the default revision (`revision: None`) or of a
    /// revision, default translation (`translation: None`) or one translation.
    async fn load_values(
        &self,
        id: i64,
        revision: Option<i64>,
        translation: Option<&str>,
    ) -> Result<Option<EntityValues>, SqlStorageError> {
        let t = self.entity_type;
        let id_key = t.key("id").unwrap_or_default();
        let idv = DbValue::Int(id);
        let Some(mut base) = self.row(t.base_table, id_key, &idv, None).await? else {
            return Ok(None);
        };
        if let (Some(rev), Some(rev_key)) = (revision, t.key("revision")) {
            // The base table holds the default revision's ID.
            base.insert(rev_key.to_owned(), DbValue::Int(rev));
        }
        let mut rows: Vec<(&str, BTreeMap<String, DbValue>)> = vec![(t.base_table, base.clone())];
        let revision_id = t.key("revision").and_then(|k| base.get(k).cloned());
        if let (Some(table), Some(rev_key), Some(rev)) =
            (t.revision_table, t.key("revision"), revision_id.clone())
            && let Some(row) = self.row(table, rev_key, &rev, None).await?
        {
            rows.push((table, row));
        }
        let default = t.key("default_langcode").unwrap_or("default_langcode");
        // The data row of the default translation, or of `translation`.
        let which = match (translation, t.key("langcode")) {
            (Some(lc), Some(key)) => (key, DbValue::Str(lc.to_owned())),
            _ => (default, DbValue::Int(1)),
        };
        match (
            revision,
            t.revision_data_table,
            t.key("revision"),
            &revision_id,
        ) {
            (Some(_), Some(table), Some(rev_key), Some(rev)) => {
                // loadFromSharedTables(): the fields that are not
                // revisionable (a term's `weight`) come from the data table;
                // the revision data row wins for the others (the last row
                // with a field is read).
                if let Some(row) = self.row(table, rev_key, rev, Some(which.clone())).await? {
                    if let Some(data) = t.data_table
                        && let Some(data_row) =
                            self.row(data, id_key, &idv, Some(which.clone())).await?
                    {
                        rows.push((data, data_row));
                    }
                    rows.push((table, row));
                }
            }
            _ => {
                if let Some(table) = t.data_table
                    && let Some(row) = self.row(table, id_key, &idv, Some(which)).await?
                {
                    rows.push((table, row));
                }
            }
        }
        let found_data_row = rows.iter().any(|(table, _)| {
            Some(*table) == t.data_table || Some(*table) == t.revision_data_table
        });
        if translation.is_some() && !found_data_row {
            return Ok(None);
        }
        let langcode = match translation {
            Some(lc) => lc.to_owned(),
            None => rows
                .iter()
                .find_map(|(_, r)| {
                    t.key("langcode")
                        .and_then(|k| r.get(k))
                        .and_then(DbValue::to_php_string)
                })
                .unwrap_or_default(),
        };
        let bundle = t
            .key("bundle")
            .and_then(|k| base.get(k))
            .and_then(DbValue::to_php_string)
            .unwrap_or_else(|| t.id.to_owned());
        let bundle_fields = bundle_field_names(self.conn, t.id, &bundle).await?;
        let mut out = EntityValues::new();
        for s in self.mapping.storages() {
            if !s.base_field && !bundle_fields.contains(&s.name) {
                continue;
            }
            let items = if s.custom_storage {
                // Computed fields: `path` (PathFieldItemList::computeValue()).
                if s.field_type == "path" {
                    vec![self.path_item(t.id, &idv, &langcode).await]
                } else {
                    Vec::new()
                }
            } else if allows_shared_table_storage(s) {
                self.shared_items(s, &rows)
            } else if requires_dedicated_table_storage(s) {
                match revision {
                    Some(rev) => self.dedicated_revision_items(s, rev, &langcode).await?,
                    None => self.dedicated_items(s, &idv, &langcode).await?,
                }
            } else {
                Vec::new()
            };
            out.push((s.name.clone(), items));
        }
        Ok(Some(out))
    }

    /// `PathFieldItemList::computeValue()`: the alias of the entity's
    /// internal path in `langcode` (`AliasRepository::lookupBySystemPath()`:
    /// published aliases in the language or `und`, the language first, the
    /// newest), else an item with the langcode only. Entity types without a
    /// known internal path, and lookup errors, give the langcode item.
    async fn path_item(&self, entity_type: &str, id: &DbValue, langcode: &str) -> Item {
        let fallback = vec![("langcode".to_owned(), DbValue::Str(langcode.to_owned()))];
        let Some(id) = id.to_php_string() else {
            return fallback;
        };
        let path = match entity_type {
            "node" => format!("/node/{id}"),
            "taxonomy_term" => format!("/taxonomy/term/{id}"),
            "media" => format!("/media/{id}"),
            "user" => format!("/user/{id}"),
            _ => return fallback,
        };
        // addLanguageFallback(): the language before `und` (ASC for
        // langcodes before "und", DESC for those after it).
        let order = if langcode > "und" { "DESC" } else { "ASC" };
        // getBaseQuery(): the workspace's aliases in a workspace.
        let mut query = crate::workspaces::active_path_alias_base_query(self.conn.driver());
        query.fields("base_table", &["id", "alias", "langcode"]);
        query.condition("base_table.path", DbValue::Str(path), "=");
        query.condition(
            "base_table.langcode",
            rupal_database::CondValue::list([langcode.to_owned(), "und".to_owned()]),
            "IN",
        );
        query.order_by("base_table.langcode", order);
        query.order_by("base_table.id", "DESC");
        let Ok(rows) = self.conn.execute_select(&query).await else {
            return fallback;
        };
        let Some(row) = rows.first() else {
            return fallback;
        };
        let get = |c: &str| row.get(c).cloned().unwrap_or(DbValue::Null);
        vec![
            ("alias".to_owned(), get("alias")),
            ("pid".to_owned(), get("id")),
            ("langcode".to_owned(), get("langcode")),
        ]
    }

    /// [`Self::path_item`] of several entities (ID, langcode) with one
    /// statement per langcode: the same item for each. An entity type
    /// without a known internal path, or a lookup error, gives an empty map
    /// (the caller then asks [`Self::path_item`]).
    async fn path_items_multiple(
        &self,
        entity_type: &str,
        entities: &[(i64, String)],
    ) -> std::collections::HashMap<i64, Item> {
        let mut out = std::collections::HashMap::new();
        let prefix = match entity_type {
            "node" => "/node/",
            "taxonomy_term" => "/taxonomy/term/",
            "media" => "/media/",
            "user" => "/user/",
            _ => return out,
        };
        let mut langcodes: Vec<&str> = Vec::new();
        for (_, lc) in entities {
            if !langcodes.contains(&lc.as_str()) {
                langcodes.push(lc);
            }
        }
        for langcode in langcodes {
            let of_lc: Vec<i64> = entities
                .iter()
                .filter(|(_, lc)| lc == langcode)
                .map(|(id, _)| *id)
                .collect();
            let paths: Vec<DbValue> = of_lc
                .iter()
                .map(|id| DbValue::Str(format!("{prefix}{id}")))
                .collect();
            let order = if langcode > "und" { "DESC" } else { "ASC" };
            // getBaseQuery() of the active workspace.
            let mut query = crate::workspaces::active_path_alias_base_query(self.conn.driver());
            query.fields("base_table", &["id", "path", "alias", "langcode"]);
            query.condition(
                "base_table.path",
                rupal_database::CondValue::list(paths),
                "IN",
            );
            query.condition(
                "base_table.langcode",
                rupal_database::CondValue::list([langcode.to_owned(), "und".to_owned()]),
                "IN",
            );
            query.order_by("base_table.langcode", order);
            query.order_by("base_table.id", "DESC");
            let Ok(rows) = self.conn.execute_select(&query).await else {
                return std::collections::HashMap::new();
            };
            for id in of_lc {
                let path = format!("{prefix}{id}");
                // The first row of the path (the language first, the newest).
                let row = rows.iter().find(|r| {
                    r.get("path").and_then(DbValue::to_php_string).as_deref() == Some(&path)
                });
                let item = match row {
                    Some(row) => {
                        let get = |c: &str| row.get(c).cloned().unwrap_or(DbValue::Null);
                        vec![
                            ("alias".to_owned(), get("alias")),
                            ("pid".to_owned(), get("id")),
                            ("langcode".to_owned(), get("langcode")),
                        ]
                    }
                    None => vec![("langcode".to_owned(), DbValue::Str(langcode.to_owned()))],
                };
                out.insert(id, item);
            }
        }
        out
    }

    fn shared_items(
        &self,
        s: &FieldStorage,
        rows: &[(&str, BTreeMap<String, DbValue>)],
    ) -> Vec<Item> {
        let columns = self.mapping.column_names(&s.name);
        let Some((_, row)) = rows.iter().rev().find(|(table, _)| {
            self.mapping
                .table(table)
                .is_some_and(|t| t.fields.contains(&s.name))
        }) else {
            return Vec::new();
        };
        let item: Item = columns
            .iter()
            .map(|(p, c)| (p.clone(), row.get(c).cloned().unwrap_or(DbValue::Null)))
            .collect();
        // PHP: a single-column value of NULL makes an empty list; a
        // multi-column item is kept even when all values are NULL.
        if item.len() == 1 && item.iter().all(|(_, v)| v.is_null()) {
            return Vec::new();
        }
        vec![item]
    }

    /// The items of a revision in the dedicated revision table.
    async fn dedicated_revision_items(
        &self,
        s: &FieldStorage,
        revision_id: i64,
        langcode: &str,
    ) -> Result<Vec<Item>, SqlStorageError> {
        let table = self.mapping.dedicated_revision_table_name(s);
        if self.mapping.table(&table).is_none() {
            return self
                .dedicated_items(s, &DbValue::Int(revision_id), langcode)
                .await;
        }
        let mut args = Args::new();
        args.add(":id", revision_id);
        args.add(":langcode", langcode);
        let rows = self
            .conn
            .fetch_all(
                &format!("SELECT * FROM {{{table}}} WHERE revision_id = :id AND deleted = 0 AND langcode = :langcode ORDER BY delta"),
                &args,
            )
            .await?;
        let columns = self.mapping.column_names(&s.name);
        Ok(rows
            .iter()
            .map(|r| {
                columns
                    .iter()
                    .map(|(p, c)| (p.clone(), r.get(c).cloned().unwrap_or(DbValue::Null)))
                    .collect()
            })
            .collect())
    }

    async fn dedicated_items(
        &self,
        s: &FieldStorage,
        id: &DbValue,
        langcode: &str,
    ) -> Result<Vec<Item>, SqlStorageError> {
        let table = self.mapping.dedicated_data_table_name(s);
        let mut args = Args::new();
        args.add(":id", id.clone());
        args.add(":langcode", langcode);
        let rows = self
            .conn
            .fetch_all(
                &format!("SELECT * FROM {{{table}}} WHERE entity_id = :id AND deleted = 0 AND langcode = :langcode ORDER BY delta"),
                &args,
            )
            .await?;
        let columns = self.mapping.column_names(&s.name);
        Ok(rows
            .iter()
            .map(|r| {
                columns
                    .iter()
                    .map(|(p, c)| (p.clone(), r.get(c).cloned().unwrap_or(DbValue::Null)))
                    .collect()
            })
            .collect())
    }
}
