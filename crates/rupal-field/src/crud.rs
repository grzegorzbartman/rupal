//! Saving and deleting field storages, fields and entity displays: `FieldStorageConfig::save()` with the dedicated table DDL of
//! `SqlContentEntityStorageSchema::onFieldStorageDefinitionCreate()`,
//! `FieldConfig::save()`, `FieldConfig::delete()` (with the orphaned storage
//! and its tables), and `EntityFormDisplay`/`EntityViewDisplay` as config
//! entities (`EntityDisplayBase::init()`, `setComponent()`,
//! `removeComponent()`, `preSave()`, `calculateDependencies()`,
//! `toArray()`).
//!
//! Config goes through the cached config storage (`config.storage`),
//! so PHP and Rupal read the new values at once; the cache tags PHP
//! invalidates are invalidated too. The `key_value` rows PHP writes for a new
//! storage (`entity.definitions.installed`, `entity.storage_schema.sql`,
//! `entity.definitions.bundle_field_map`) and the `config.entity.key_store.*`
//! rows are not written: makes Rupal's `key_value` JSON, and PHP can not
//! read JSON there ([`storage_schema_rows`] computes the array
//! rows for the parity check).

use rupal_config::entity::{ConfigEntity, ConfigEntityStorage, core_config_entity_type};
use rupal_config::{ConfigFactory, DatabaseStorage};
use rupal_database::Connection;
use rupal_entity::entity_type::entity_type;
use rupal_entity::field_type::field_type;
use rupal_php_compat::{ArrayKey, PhpArray, Value};

use crate::definitions::{FieldStorageConfig, array_union, key_text};
use crate::entity_view::{ExtraField, FieldDisplayDefault};
use crate::schema::{dedicated_table_schema, table_spec};

/// An error while saving or deleting field config.
#[derive(Debug, thiserror::Error)]
pub enum CrudError {
    /// A config error.
    #[error("config: {0}")]
    Config(#[from] rupal_config::ConfigError),
    /// A database error (DDL).
    #[error("database: {0}")]
    Database(#[from] rupal_database::Error),
    /// Invalid input (unknown type, missing entity type, ...).
    #[error("{0}")]
    Invalid(String),
}

/// The result type of this module.
pub type Result<T> = std::result::Result<T, CrudError>;

fn arr(pairs: &[(&str, Value)]) -> PhpArray {
    let mut a = PhpArray::new();
    for (k, v) in pairs {
        a.insert(*k, v.clone());
    }
    a
}

fn invalid(m: impl Into<String>) -> CrudError {
    CrudError::Invalid(m.into())
}

fn config_type(id: &str) -> Result<rupal_config::entity::ConfigEntityType> {
    core_config_entity_type(id).ok_or_else(|| invalid(format!("no config entity type {id}")))
}

/// Casts a submitted setting to the type of its default (the config schema
/// cast of `Config::save()` for the scalar settings of core field types).
#[must_use]
pub fn cast_like(default: &Value, v: &Value) -> Value {
    let text = rupal_typed_data::php::to_string(v).unwrap_or_default();
    match default {
        Value::Int(_) => text.trim().parse::<i64>().map_or(Value::Null, Value::Int),
        Value::Bool(_) => Value::Bool(!(text.is_empty() || text == "0")),
        Value::Float(_) => text.trim().parse::<f64>().map_or(Value::Null, Value::Float),
        Value::Null if text.is_empty() => Value::Null,
        Value::Null => text
            .trim()
            .parse::<i64>()
            .map_or_else(|_| Value::str(&text), Value::Int),
        _ => Value::str(&text),
    }
}

/// `$settings + $defaults` with each submitted value cast like its default;
/// unknown keys are dropped.
#[must_use]
pub fn settings_with_defaults(defaults: &PhpArray, submitted: &PhpArray) -> PhpArray {
    let mut out = PhpArray::new();
    for (k, d) in defaults.iter() {
        let v = match submitted.get(k.clone()) {
            Some(v) if !matches!(d, Value::Array(_)) => cast_like(d, v),
            Some(Value::Array(a)) => match d {
                Value::Array(da) => Value::Array(settings_with_defaults(da, a)),
                _ => Value::Array(a.clone()),
            },
            _ => d.clone(),
        };
        out.insert(k.clone(), v);
    }
    out
}

/// The field settings of a field type with the submitted values: defaults,
/// the schema cast of `Config::save()` (`min`/`max` of the number types are
/// numbers or `NULL`).
#[must_use]
pub fn field_settings(type_id: &str, submitted: &PhpArray) -> PhpArray {
    let defaults = field_type(type_id)
        .map(|t| (t.field_settings)())
        .unwrap_or_default();
    let mut out = settings_with_defaults(&defaults, submitted);
    if matches!(type_id, "integer" | "decimal" | "float") {
        for k in ["min", "max"] {
            if let Some(v) = out.get(k).cloned() {
                let t = rupal_typed_data::php::to_string(&v).unwrap_or_default();
                let t = t.trim();
                out.insert(
                    k,
                    if t.is_empty() {
                        Value::Null
                    } else {
                        t.parse::<i64>().map_or_else(
                            |_| t.parse::<f64>().map_or(Value::Null, Value::Float),
                            Value::Int,
                        )
                    },
                );
            }
        }
    }
    out
}

/// The values of a new `field.storage.*` config entity
/// (`FieldStorageConfig::create()` of `FieldStorageAddForm` and the
/// settings of `FieldStorageConfigEditForm`).
///
/// # Errors
///
/// An unknown field or entity type.
pub fn new_field_storage(
    entity_type_id: &str,
    field_name: &str,
    type_id: &str,
    settings: &PhpArray,
    cardinality: i64,
) -> Result<PhpArray> {
    let info =
        field_type(type_id).ok_or_else(|| invalid(format!("unknown field type {type_id}")))?;
    let et = entity_type(entity_type_id)
        .ok_or_else(|| invalid(format!("unknown entity type {entity_type_id}")))?;
    let settings = settings_with_defaults(&(info.storage_settings)(), settings);
    let deps = field_storage_dependencies(type_id, et.provider, &settings);
    Ok(arr(&[
        ("dependencies", Value::Array(deps)),
        ("id", Value::str(&format!("{entity_type_id}.{field_name}"))),
        ("field_name", Value::str(field_name)),
        ("entity_type", Value::str(entity_type_id)),
        ("type", Value::str(type_id)),
        ("settings", Value::Array(settings)),
        ("module", Value::str(info.provider)),
        ("locked", Value::Bool(false)),
        ("cardinality", Value::Int(cardinality)),
        ("translatable", Value::Bool(true)),
        ("indexes", Value::Array(PhpArray::new())),
        ("persist_with_no_fields", Value::Bool(false)),
        ("custom_storage", Value::Bool(false)),
    ]))
}

/// `FieldStorageConfig::calculateDependencies()`: the module of the field
/// type, the provider of the entity type and, for the reference field
/// types (`entity_reference`, `file`, `image`), the provider of the target
/// entity type (`EntityReferenceItem::calculateStorageDependencies()`).
#[must_use]
pub fn field_storage_dependencies(
    type_id: &str,
    entity_type_provider: &str,
    settings: &PhpArray,
) -> PhpArray {
    let mut modules: Vec<String> = Vec::new();
    let mut add = |m: &str| {
        if !m.is_empty() && m != "core" && !modules.iter().any(|x| x == m) {
            modules.push(m.to_owned());
        }
    };
    add(field_type(type_id).map_or("", |i| i.provider));
    add(entity_type_provider);
    if matches!(type_id, "entity_reference" | "file" | "image") {
        let target = settings
            .get("target_type")
            .and_then(Value::as_str)
            .unwrap_or_default();
        add(entity_type(target).map_or("", |t| t.provider));
    }
    modules.sort();
    let mut deps = PhpArray::new();
    if !modules.is_empty() {
        let mut list = PhpArray::new();
        for m in modules {
            list.push(Value::str(&m));
        }
        deps.insert("module", Value::Array(list));
    }
    deps
}

/// The bundle config entity of a reference target (`node.type.article`),
/// `None` for an entity type without bundle entities.
#[must_use]
pub fn target_bundle_config(target_type: &str, bundle: &str) -> Option<String> {
    let prefix = match target_type {
        "node" => "node.type.",
        "taxonomy_term" => "taxonomy.vocabulary.",
        "block_content" => "block_content.type.",
        "media" => "media.type.",
        "comment" => "comment.type.",
        _ => return None,
    };
    Some(format!("{prefix}{bundle}"))
}

/// `FieldConfig::calculateDependencies()`: the field storage, the bundle,
/// the module of the field type and, for a reference field, the bundle
/// config of its target bundles (`EntityReferenceItem::
/// calculateDependencies()`; `target_type` is the storage setting).
#[must_use]
pub fn field_dependencies(
    entity_type_id: &str,
    field_name: &str,
    type_id: &str,
    bundle_config: &BundleDependency,
    target_type: &str,
    settings: &PhpArray,
) -> PhpArray {
    // `ConfigEntityBase::addDependency()` keeps each list sorted.
    let mut names = vec![format!("field.storage.{entity_type_id}.{field_name}")];
    let mut module_names: Vec<String> = Vec::new();
    let provider = field_type(type_id).map_or("core", |i| i.provider);
    if provider != "core" {
        module_names.push(provider.to_owned());
    }
    match bundle_config {
        BundleDependency::Config(n) => names.push(n.clone()),
        BundleDependency::Module(m) => {
            if m != "core" && !module_names.contains(m) {
                module_names.push(m.clone());
            }
        }
    }
    if matches!(type_id, "entity_reference" | "file" | "image")
        && let Some(Value::Array(handler)) = settings.get("handler_settings")
        && let Some(Value::Array(bundles)) = handler.get("target_bundles")
    {
        for (_, b) in bundles.iter() {
            let b = rupal_typed_data::php::to_string(b).unwrap_or_default();
            if let Some(n) = target_bundle_config(target_type, &b)
                && !names.contains(&n)
            {
                names.push(n);
            }
        }
    }
    names.sort();
    module_names.sort();
    let mut config = PhpArray::new();
    for n in &names {
        config.push(Value::str(n));
    }
    let mut deps = arr(&[("config", Value::Array(config))]);
    if !module_names.is_empty() {
        let mut modules = PhpArray::new();
        for m in module_names {
            modules.push(Value::str(&m));
        }
        deps.insert("module", Value::Array(modules));
    }
    deps
}

/// The distinct stored values of a list field storage (`OptionsHooks::
/// hasValuesInUse()` and `ListItemBase::storageSettingsForm()`'s entity
/// query of each key): the `<field>_value` column of its data table.
///
/// # Errors
///
/// A database error.
pub async fn list_values_in_use(conn: &Connection, storage: &PhpArray) -> Result<Vec<String>> {
    let name = storage
        .get("field_name")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned();
    let tables = storage_schema_rows(storage)?;
    let Some((table, _)) = tables.first() else {
        return Ok(Vec::new());
    };
    if name.is_empty() || !conn.table_exists(table).await? {
        return Ok(Vec::new());
    }
    let column = format!("{name}_value");
    let rows = conn
        .fetch_all(
            &format!("SELECT DISTINCT [{column}] FROM {{{table}}}"),
            &rupal_database::Args::new(),
        )
        .await?;
    Ok(rows
        .iter()
        .filter_map(|r| r.get(column.as_str()).and_then(|v| v.to_php_string()))
        .collect())
}

/// Whether a field storage has data (`FieldStorageConfig::hasData()`): a
/// row in one of its dedicated tables.
///
/// # Errors
///
/// A database error.
pub async fn has_data(conn: &Connection, storage: &PhpArray) -> Result<bool> {
    for (table, _) in &storage_schema_rows(storage)? {
        if conn.table_exists(table).await? && table_rows(conn, table).await? > 0 {
            return Ok(true);
        }
    }
    Ok(false)
}

/// The dependency on its bundle of a field or display
/// (`EntityTypeInterface::getBundleConfigDependency()`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BundleDependency {
    /// The bundle config entity (`node.type.article`).
    Config(String),
    /// The provider module of an entity type without bundle entities
    /// (`user`).
    Module(String),
}

impl From<String> for BundleDependency {
    fn from(name: String) -> Self {
        Self::Config(name)
    }
}

impl From<&str> for BundleDependency {
    fn from(name: &str) -> Self {
        Self::Config(name.to_owned())
    }
}

/// The values of a new `field.field.*` config entity.
///
/// # Errors
///
/// An unknown field type.
pub fn new_field(
    entity_type_id: &str,
    bundle: &str,
    field_name: &str,
    type_id: &str,
    label: &str,
    bundle_config: &BundleDependency,
) -> Result<PhpArray> {
    field_type(type_id).ok_or_else(|| invalid(format!("unknown field type {type_id}")))?;
    let deps = field_dependencies(
        entity_type_id,
        field_name,
        type_id,
        bundle_config,
        "",
        &PhpArray::new(),
    );
    Ok(arr(&[
        ("dependencies", Value::Array(deps)),
        (
            "id",
            Value::str(&format!("{entity_type_id}.{bundle}.{field_name}")),
        ),
        ("field_name", Value::str(field_name)),
        ("entity_type", Value::str(entity_type_id)),
        ("bundle", Value::str(bundle)),
        ("label", Value::str(label)),
        ("description", Value::str("")),
        ("required", Value::Bool(false)),
        ("translatable", Value::Bool(false)),
        ("default_value", Value::Array(PhpArray::new())),
        ("default_value_callback", Value::str("")),
        (
            "settings",
            Value::Array(field_settings(type_id, &PhpArray::new())),
        ),
        ("field_type", Value::str(type_id)),
    ]))
}

/// The config schema of every linked crate (the plugins' settings schema
/// of the field types, widgets and formatters).
fn schema() -> &'static rupal_config::schema::SchemaRegistry {
    static SCHEMA: std::sync::OnceLock<rupal_config::schema::SchemaRegistry> =
        std::sync::OnceLock::new();
    SCHEMA.get_or_init(|| rupal_config::schema::SchemaRegistry::declared_all(&[]))
}

/// The config factory of a write: `config.storage` (cached).
async fn save_entity(
    conn: &Connection,
    type_id: &str,
    values: PhpArray,
    langcode: &str,
    is_new: bool,
) -> Result<PhpArray> {
    let t = config_type(type_id)?;
    let storage = DatabaseStorage::cached(conn);
    // `Config::save()` of untrusted data (a form's entity): the schema cast
    // (types, mapping keys in schema order).
    let factory = ConfigFactory::new(&storage).with_schema(schema());
    let entities = ConfigEntityStorage::new(t.clone(), &factory);
    let mut entity = if is_new {
        ConfigEntity::create(&t, values, langcode)
    } else {
        ConfigEntity::from_values(&t, values)
    };
    entities.save(&mut entity).await?;
    Ok(entity.values().clone())
}

/// Reads a config object (cached storage).
///
/// # Errors
///
/// A database error.
pub async fn read_config(conn: &Connection, name: &str) -> Result<Option<PhpArray>> {
    let storage = DatabaseStorage::cached(conn);
    let factory = ConfigFactory::new(&storage);
    let c = factory.get(name).await?;
    Ok(if c.is_new() {
        None
    } else {
        Some(c.raw_data().clone())
    })
}

/// The names of the config objects with a prefix.
///
/// # Errors
///
/// A database error.
pub async fn list_config(conn: &Connection, prefix: &str) -> Result<Vec<String>> {
    let storage = DatabaseStorage::cached(conn);
    let factory = ConfigFactory::new(&storage);
    Ok(factory.list_all(prefix).await?)
}

/// Saves a config entity of a core type (`field_config`, `node_type`,
/// `base_field_override`, ...) through `ConfigEntityStorage::save()`. A new
/// entity gets a UUID and the `ConfigEntityBase` defaults.
///
/// # Errors
///
/// A config or database error.
pub async fn save_config_entity(
    conn: &Connection,
    type_id: &str,
    values: PhpArray,
    langcode: &str,
    is_new: bool,
) -> Result<PhpArray> {
    save_entity(conn, type_id, values, langcode, is_new).await
}

/// Deletes a config object by name (its `config:<name>` tag is invalidated).
///
/// # Errors
///
/// A config or database error.
pub async fn delete_config(conn: &Connection, name: &str) -> Result<()> {
    let storage = DatabaseStorage::cached(conn);
    let factory = ConfigFactory::new(&storage);
    let mut c = factory.get_editable(name).await?;
    if !c.is_new() {
        c.delete().await?;
    }
    Ok(())
}

/// `Cache::invalidateTags()`.
///
/// # Errors
///
/// A database error.
pub async fn invalidate(conn: &Connection, tags: &[&str]) -> Result<()> {
    if tags.contains(&"entity_field_info") {
        // The request's cached field storages and bundle fields follow the field definitions.
        rupal_entity::memory_cache::reset_field_definitions();
    }
    let tags: Vec<String> = tags.iter().map(|t| (*t).to_owned()).collect();
    rupal_cache::invalidate_tags_now(conn, &tags)
        .await
        .map_err(|e| invalid(format!("cache tags: {e}")))
}

/// The dedicated tables of a field storage (`(name, Schema API array)`).
///
/// # Errors
///
/// An unknown entity or field type.
pub fn storage_schema_rows(storage: &PhpArray) -> Result<Vec<(String, PhpArray)>> {
    let et_id = storage
        .get("entity_type")
        .and_then(Value::as_str)
        .ok_or_else(|| invalid("no entity_type"))?;
    let et = entity_type(et_id).ok_or_else(|| invalid(format!("unknown entity type {et_id}")))?;
    let config = FieldStorageConfig::from_config("field storage", storage)
        .map_err(|e| invalid(e.to_string()))?;
    Ok(dedicated_table_schema(et, &config))
}

/// `FieldStorageConfig::save()` of a new storage: the config entity, then
/// `onFieldStorageDefinitionCreate()` (the dedicated tables). Returns the
/// saved values (with the UUID).
///
/// # Errors
///
/// A config or database error, or a table that exists already.
pub async fn create_field_storage(
    conn: &Connection,
    values: PhpArray,
    langcode: &str,
) -> Result<PhpArray> {
    let saved = save_entity(conn, "field_storage_config", values, langcode, true).await?;
    for (table, schema) in storage_schema_rows(&saved)? {
        let spec = table_spec(&schema).map_err(invalid)?;
        conn.create_table(&table, &spec).await?;
    }
    // The list cache tag of field storages and the views data.
    invalidate(conn, &["entity_field_info", "views_data"]).await?;
    Ok(saved)
}

/// `FieldStorageConfig::save()` of an existing storage: the config entity,
/// then `onFieldStorageDefinitionUpdate()`: when the dedicated table schema
/// changes (`max_length`, ...), the tables without data are dropped and
/// created again (`updateDedicatedTableSchema()`). Returns the saved values.
///
/// # Errors
///
/// A config or database error, or a schema change of tables with data
/// (`FieldStorageDefinitionUpdateForbiddenException`).
pub async fn update_field_storage(
    conn: &Connection,
    original: &PhpArray,
    values: PhpArray,
    langcode: &str,
) -> Result<PhpArray> {
    let old_tables = storage_schema_rows(original)?;
    let new_tables = storage_schema_rows(&values)?;
    let changed = old_tables != new_tables;
    if changed {
        for (table, _) in &old_tables {
            if conn.table_exists(table).await? && table_rows(conn, table).await? > 0 {
                return Err(invalid(format!(
                    "{table} has data: changing the schema of a field storage with data is not ported"
                )));
            }
        }
    }
    let saved = save_entity(conn, "field_storage_config", values, langcode, false).await?;
    if changed {
        for (table, _) in &old_tables {
            if conn.table_exists(table).await? {
                conn.drop_table(table).await?;
            }
        }
        for (table, schema) in &new_tables {
            let spec = table_spec(schema).map_err(invalid)?;
            conn.create_table(table, &spec).await?;
        }
    }
    invalidate(conn, &["entity_field_info", "views_data"]).await?;
    Ok(saved)
}

async fn table_rows(conn: &Connection, table: &str) -> Result<i64> {
    Ok(conn
        .fetch_field(
            &format!("SELECT COUNT(*) FROM {{{table}}}"),
            &rupal_database::Args::new(),
        )
        .await?
        .and_then(|v| v.as_i64())
        .unwrap_or(0))
}

/// `FieldConfig::save()` of a new field.
///
/// # Errors
///
/// A config or database error.
pub async fn create_field(conn: &Connection, values: PhpArray, langcode: &str) -> Result<PhpArray> {
    let saved = save_entity(conn, "field_config", values, langcode, true).await?;
    invalidate(conn, &["entity_field_info", "views_data"]).await?;
    Ok(saved)
}

/// `FieldStorageConfig::delete()` without data: the config and the
/// dedicated tables (`onFieldStorageDefinitionDelete()` drops them when
/// `countFieldData()` is 0).
///
/// # Errors
///
/// A config or database error.
pub async fn delete_field_storage(
    conn: &Connection,
    entity_type_id: &str,
    field_name: &str,
) -> Result<()> {
    let name = format!("field.storage.{entity_type_id}.{field_name}");
    let Some(data) = read_config(conn, &name).await? else {
        return Ok(());
    };
    // FieldStorageConfig::preDelete(): a storage with data is kept in the
    // deleted fields repository.
    crate::purge::storage_pre_delete(conn, &data).await?;
    delete_config(conn, &name).await?;
    // postDelete(): onFieldStorageDefinitionDelete() (tables dropped, or
    // renamed to their deleted names while data waits for the purge).
    crate::purge::storage_post_delete(conn, &data).await
}

/// `SqlContentEntityStorageSchema::onFieldStorageDefinitionDelete()` of a
/// storage without data: the dedicated tables are dropped
/// (`performFieldSchemaOperation('delete')`) and the storage's
/// `entity.storage_schema.sql` row (`deleteFieldSchemaData()`) is deleted
/// (a PHP-installed site has it; Rupal does not write it).
///
/// # Errors
///
/// An unknown entity or field type, or a database error.
pub async fn drop_field_storage_tables(conn: &Connection, storage: &PhpArray) -> Result<()> {
    for (table, _) in storage_schema_rows(storage)? {
        if conn.table_exists(&table).await? {
            conn.drop_table(&table).await?;
        }
    }
    let mut q = conn.delete("key_value");
    q.condition("collection", "entity.storage_schema.sql", "=");
    q.condition("name", field_schema_data_name(storage).as_str(), "=");
    conn.execute_delete(&q).await?;
    Ok(())
}

/// The `entity.storage_schema.sql` name of a storage's schema data
/// (`<entity type>.field_schema_data.<field>`).
fn field_schema_data_name(storage: &PhpArray) -> String {
    let s = |k: &str| {
        storage
            .get(k)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned()
    };
    format!("{}.field_schema_data.{}", s("entity_type"), s("field_name"))
}

/// What `onFieldStorageDefinitionUpdate()` does with the dedicated tables
/// of a storage update (`updateDedicatedTableSchema()`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StorageUpdate {
    /// The table schema is the same.
    Unchanged,
    /// No data: the tables are dropped and created again.
    Recreate,
    /// Data and other columns: PHP's
    /// `FieldStorageDefinitionUpdateForbiddenException` message.
    Forbidden(String),
    /// Data and the same columns, other indexes (PHP changes the indexes in
    /// place; not ported).
    IndexesWithData,
}

/// The [`StorageUpdate`] of a storage update from `original` to `values`.
///
/// # Errors
///
/// An unknown entity or field type, or a database error.
pub async fn storage_update(
    conn: &Connection,
    original: &PhpArray,
    values: &PhpArray,
) -> Result<StorageUpdate> {
    let old_tables = storage_schema_rows(original)?;
    let new_tables = storage_schema_rows(values)?;
    if old_tables == new_tables {
        return Ok(StorageUpdate::Unchanged);
    }
    if !has_data(conn, original).await? {
        return Ok(StorageUpdate::Recreate);
    }
    let columns = |t: &[(String, PhpArray)]| -> Vec<Option<Value>> {
        t.iter().map(|(_, s)| s.get("fields").cloned()).collect()
    };
    if columns(&old_tables) != columns(&new_tables) {
        let s = |k: &str| {
            values
                .get(k)
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned()
        };
        return Ok(StorageUpdate::Forbidden(format!(
            "The SQL storage cannot change the schema for an existing field ({} in {} entity) with data.",
            s("field_name"),
            s("entity_type")
        )));
    }
    Ok(StorageUpdate::IndexesWithData)
}

/// `updateDedicatedTableSchema()` without data: the tables of `original`
/// are dropped, those of `values` created, and a stored
/// `entity.storage_schema.sql` row (PHP format, a PHP-installed site)
/// replaced by the new schema (`saveFieldSchemaData()`).
///
/// # Errors
///
/// An unknown entity or field type, or a database error.
pub async fn recreate_field_storage_tables(
    conn: &Connection,
    original: &PhpArray,
    values: &PhpArray,
) -> Result<()> {
    for (table, _) in storage_schema_rows(original)? {
        if conn.table_exists(&table).await? {
            conn.drop_table(&table).await?;
        }
    }
    let mut schema_data = PhpArray::new();
    for (table, schema) in storage_schema_rows(values)? {
        let spec = table_spec(&schema).map_err(invalid)?;
        conn.create_table(&table, &spec).await?;
        schema_data.insert(table.as_str(), Value::Array(schema));
    }
    let name = field_schema_data_name(values);
    let exists = conn
        .fetch_field(
            "SELECT 1 FROM {key_value} WHERE [collection] = 'entity.storage_schema.sql' AND [name] = :name",
            &rupal_database::args![":name" => name.as_str()],
        )
        .await?
        .is_some();
    if exists {
        let mut q = conn.update("key_value");
        q.fields([(
            "value",
            rupal_database::Value::Bytes(rupal_php_compat::serialize(&Value::Array(schema_data))),
        )]);
        q.condition("collection", "entity.storage_schema.sql", "=");
        q.condition("name", name.as_str(), "=");
        conn.execute_update(&q).await?;
    }
    Ok(())
}

/// The plugin settings defaults of a widget that `widget.rs` does not port.
fn widget_defaults(id: &str) -> PhpArray {
    match crate::widget::widget_behavior(id) {
        Some(b) => b.default_settings(),
        None => match id {
            "number" => arr(&[("placeholder", Value::str(""))]),
            "email_default" => arr(&[("size", Value::Int(60)), ("placeholder", Value::str(""))]),
            // TextfieldWidget (taxonomy's `description` asks for it).
            "text_textfield" => arr(&[("size", Value::Int(60)), ("placeholder", Value::str(""))]),
            // FileWidget / ImageWidget (`rupal_entity_form::image_widget`).
            "file_generic" => arr(&[("progress_indicator", Value::str("throbber"))]),
            // media's OEmbedWidget (a StringTextfieldWidget).
            "oembed_textfield" => arr(&[("size", Value::Int(60)), ("placeholder", Value::str(""))]),
            "image_image" => arr(&[
                ("progress_indicator", Value::str("throbber")),
                ("preview_image_style", Value::str("thumbnail")),
            ]),
            // LinkWidget, DateTimeDatelistWidget (the widgets of the Field UI field types).
            "link_default" => arr(&[
                ("placeholder_url", Value::str("")),
                ("placeholder_title", Value::str("")),
            ]),
            // TextareaWithSummaryWidget of the contributed `text_with_summary`
            // module (sites imported from Drupal 11).
            "text_textarea_with_summary" => arr(&[
                ("rows", Value::str("9")),
                ("summary_rows", Value::str("3")),
                ("placeholder", Value::str("")),
                ("show_summary", Value::Bool(false)),
            ]),
            "datetime_datelist" | "daterange_datelist" => arr(&[
                ("increment", Value::str("15")),
                ("date_order", Value::str("YMD")),
                ("time_type", Value::str("24")),
            ]),
            _ => PhpArray::new(),
        },
    }
}

/// `defaultSettings()` of the formatters that Rupal offers on the display
/// forms but does not render: the
/// display config needs them (`prepareConfiguration()`).
fn display_only_formatter_defaults(id: &str) -> PhpArray {
    let s = Value::str;
    let ago = || {
        arr(&[
            ("future_format", s("@interval hence")),
            ("past_format", s("@interval ago")),
            ("granularity", Value::Int(2)),
        ])
    };
    match id {
        "timestamp_ago" | "datetime_time_ago" => ago(),
        "link_separate" => arr(&[
            ("trim_length", Value::Int(80)),
            ("rel", s("")),
            ("target", s("")),
            ("url_only", s("")),
            ("url_plain", s("")),
        ]),
        "file_table" => arr(&[("use_description_as_link_text", Value::Bool(true))]),
        "image_url" => arr(&[("image_style", s(""))]),
        // FileAudioFormatter / FileVideoFormatter (FileMediaFormatterBase)
        // and media's OEmbedFormatter: the view displays of new media types.
        "file_audio" => arr(&[
            ("controls", Value::Bool(true)),
            ("autoplay", Value::Bool(false)),
            ("loop", Value::Bool(false)),
            ("multiple_file_display_type", s("tags")),
        ]),
        "file_video" => arr(&[
            ("controls", Value::Bool(true)),
            ("autoplay", Value::Bool(false)),
            ("loop", Value::Bool(false)),
            ("multiple_file_display_type", s("tags")),
            ("muted", Value::Bool(false)),
            ("playsinline", Value::Bool(false)),
            ("width", Value::Int(640)),
            ("height", Value::Int(480)),
            ("poster", s("")),
            ("poster_image_style", s("")),
        ]),
        "oembed" => arr(&[
            ("max_width", Value::Int(0)),
            ("max_height", Value::Int(0)),
            ("loading", Value::Array(arr(&[("attribute", s("lazy"))]))),
        ]),
        // CommentDefaultFormatter (rendered by the comment module's lazy
        // builder, not by `formatter`).
        "comment_default" => arr(&[("view_mode", s("default")), ("pager_id", Value::Int(0))]),
        _ => PhpArray::new(),
    }
}

/// `getDefaultSettings()` of a widget (form) or formatter (view) plugin.
#[must_use]
pub fn plugin_default_settings(context: DisplayContext, id: &str) -> PhpArray {
    match context {
        DisplayContext::Form => widget_defaults(id),
        DisplayContext::View => crate::formatter::default_settings(id)
            .unwrap_or_else(|| display_only_formatter_defaults(id)),
    }
}

/// The config dependencies of a widget or formatter
/// (`calculateDependencies()` of the plugin): the image styles of the
/// image widget and formatters.
fn plugin_config_dependencies(context: DisplayContext, plugin: &str, c: &PhpArray) -> Vec<String> {
    let (key, prefix) = match (context, plugin) {
        (DisplayContext::Form, "image_image") => ("preview_image_style", "image.style."),
        // ResponsiveImageFormatter::calculateDependencies(): the responsive
        // image style (the settings form
        // requires a style, so a stored one is taken to exist).
        (DisplayContext::View, "responsive_image") => {
            ("responsive_image_style", "responsive_image.styles.")
        }
        // ImageUrlFormatter extends ImageFormatterBase, not ImageFormatter:
        // it has no calculateDependencies() (no image style dependency).
        (DisplayContext::View, "image") => ("image_style", "image.style."),
        _ => return Vec::new(),
    };
    match c.get("settings") {
        Some(Value::Array(s)) => match s.get(key).and_then(Value::as_str) {
            Some(style) if !style.is_empty() => vec![format!("{prefix}{style}")],
            _ => Vec::new(),
        },
        _ => Vec::new(),
    }
}

/// The module of a widget or formatter plugin.
fn plugin_provider(context: DisplayContext, id: &str) -> &'static str {
    match (context, id) {
        (_, "path") => "path",
        (DisplayContext::View, "author" | "user_name") => "user",
        (DisplayContext::View, "entity_reference_rss_category") => "taxonomy",
        (DisplayContext::View, "file_size") => "file",
        (_, "comment_default") => "comment",
        (DisplayContext::Form, "oembed_textfield") | (DisplayContext::View, "oembed") => "media",
        (DisplayContext::View, "responsive_image") => "responsive_image",
        // The contributed `text_with_summary` module's widget and formatter.
        (DisplayContext::Form, "text_textarea_with_summary")
        | (DisplayContext::View, "text_summary_or_trimmed") => "text_with_summary",
        (_, x) if x.starts_with("text_") => "text",
        (_, x) if x.starts_with("image") => "image",
        (_, x) if x.starts_with("link") => "link",
        // OptionsButtonsWidget / OptionsSelectWidget are core plugins; the
        // list formatters are options'.
        (DisplayContext::Form, x) if x.starts_with("options_") => "core",
        (_, x) if x.starts_with("options_") || x.starts_with("list_") => "options",
        (_, x) if x.starts_with("datetime_") && x != "datetime_timestamp" => "datetime",
        (_, x) if x.starts_with("daterange_") => "datetime_range",
        (_, x) if x.starts_with("file_") => "file",
        _ => "core",
    }
}

/// Form or view display.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DisplayContext {
    /// `entity_form_display`.
    Form,
    /// `entity_view_display`.
    View,
}

impl DisplayContext {
    fn type_id(self) -> &'static str {
        match self {
            Self::Form => "entity_form_display",
            Self::View => "entity_view_display",
        }
    }

    /// `core.entity_(form|view)_display.`.
    #[must_use]
    pub fn prefix(self) -> &'static str {
        match self {
            Self::Form => "core.entity_form_display.",
            Self::View => "core.entity_view_display.",
        }
    }

    fn list_tag(self) -> &'static str {
        match self {
            Self::Form => "config:entity_form_display_list",
            Self::View => "config:entity_view_display_list",
        }
    }
}

/// What `init()` and `calculateDependencies()` need to know about a bundle.
#[derive(Debug, Clone)]
pub struct DisplaySpec {
    /// Form or view.
    pub context: DisplayContext,
    /// The entity type.
    pub entity_type: String,
    /// The bundle.
    pub bundle: String,
    /// The form or view mode.
    pub mode: String,
    /// Base fields with display options in this context, in definition
    /// order (`configurable`: `isDisplayConfigurable()`).
    pub base_fields: Vec<FieldDisplayDefault>,
    /// Extra fields of the context.
    pub extra: Vec<ExtraField>,
    /// The configurable fields of the bundle: `(name, field type)`.
    pub config_fields: Vec<(String, String)>,
    /// The bundle's dependency (`node.type.article`; the module `user`).
    pub bundle_config: BundleDependency,
    /// The site language.
    pub langcode: String,
    /// The form or view mode config of a mode other than `default` when it
    /// exists (`core.entity_view_mode.node.rss`): a dependency of the
    /// display (`EntityDisplayBase::calculateDependencies()`).
    pub mode_config: Option<String>,
}

/// An entity form or view display being edited.
#[derive(Debug, Clone)]
pub struct EntityDisplay {
    spec: DisplaySpec,
    values: PhpArray,
    content: PhpArray,
    hidden: PhpArray,
    is_new: bool,
    /// Dependencies that a module's display class adds in
    /// `calculateDependencies()` (Layout Builder: the plugins of the
    /// sections): `(type, name)`.
    extra_dependencies: Vec<(String, String)>,
}

/// `LanguageHooks::entityBaseFieldInfoAlter()` (the language module is
/// enabled): the `language` base field (`langcode`) with display options in
/// the spec's context is display-configurable, so a display stores it (the
/// form display's `language_select` widget, the view display's `hidden`
/// entry).
pub fn language_base_field_alter(spec: &mut DisplaySpec) {
    for field in &mut spec.base_fields {
        if field.name == "langcode" && !field.options.is_empty() {
            field.configurable = true;
        }
    }
}

impl EntityDisplay {
    /// `setThirdPartySetting($module, $key, $value)`.
    pub fn set_third_party_setting(&mut self, module: &str, key: &str, value: Value) {
        let mut all = self.third_party_settings();
        let mut settings = match all.get(module) {
            Some(Value::Array(a)) => a.clone(),
            _ => PhpArray::new(),
        };
        settings.insert(key, value);
        all.insert(module, Value::Array(settings));
        self.values
            .insert("third_party_settings", Value::Array(all));
    }

    /// `unsetThirdPartySetting($module, $key)` (the module's entry goes
    /// when it is empty).
    pub fn unset_third_party_setting(&mut self, module: &str, key: &str) {
        let mut all = self.third_party_settings();
        if let Some(Value::Array(settings)) = all.get_mut(module) {
            settings.remove(key);
            if settings.is_empty() {
                all.remove(module);
            }
        }
        self.values
            .insert("third_party_settings", Value::Array(all));
    }

    /// Dependencies of a display class's `calculateDependencies()` beyond
    /// `EntityDisplayBase` (Layout Builder's section plugins): `type` is
    /// `module` or `config`; `core` modules are skipped like PHP's
    /// `addDependency()`.
    pub fn add_dependency(&mut self, kind: &str, name: &str) {
        if kind == "module" && name == "core" {
            return;
        }
        let entry = (kind.to_owned(), name.to_owned());
        if !self.extra_dependencies.contains(&entry) {
            self.extra_dependencies.push(entry);
        }
    }

    /// `getThirdPartySettings()` of all modules (empty when none are stored).
    #[must_use]
    pub fn third_party_settings(&self) -> PhpArray {
        match self.values.get("third_party_settings") {
            Some(Value::Array(a)) => a.clone(),
            _ => PhpArray::new(),
        }
    }

    /// The config name.
    #[must_use]
    pub fn name(&self) -> String {
        format!(
            "{}{}.{}.{}",
            self.spec.context.prefix(),
            self.spec.entity_type,
            self.spec.bundle,
            self.spec.mode
        )
    }

    /// `EntityDisplayRepository::getFormDisplay()`/`getViewDisplay()`: the
    /// stored display or a new one (`status` TRUE), with `init()`.
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn load(conn: &Connection, spec: DisplaySpec) -> Result<Self> {
        let name = format!(
            "{}{}.{}.{}",
            spec.context.prefix(),
            spec.entity_type,
            spec.bundle,
            spec.mode
        );
        let stored = read_config(conn, &name).await?;
        let mut spec = spec;
        let language = read_config(conn, "core.extension")
            .await?
            .and_then(|e| match e.get("module") {
                Some(Value::Array(m)) => Some(m.contains_key("language")),
                _ => None,
            })
            .unwrap_or(false);
        if language {
            language_base_field_alter(&mut spec);
        }
        Ok(Self::from_values(spec, stored))
    }

    /// A display from stored values (`None`: new), with `init()`.
    #[must_use]
    pub fn from_values(spec: DisplaySpec, stored: Option<PhpArray>) -> Self {
        let is_new = stored.is_none();
        let values = stored.unwrap_or_else(|| {
            arr(&[
                (
                    "id",
                    Value::str(&format!(
                        "{}.{}.{}",
                        spec.entity_type, spec.bundle, spec.mode
                    )),
                ),
                ("targetEntityType", Value::str(&spec.entity_type)),
                ("bundle", Value::str(&spec.bundle)),
                ("mode", Value::str(&spec.mode)),
                ("status", Value::Bool(true)),
            ])
        });
        let get = |k: &str| match values.get(k) {
            Some(Value::Array(a)) => a.clone(),
            _ => PhpArray::new(),
        };
        let mut d = Self {
            content: get("content"),
            hidden: get("hidden"),
            values,
            spec,
            is_new,
            extra_dependencies: Vec::new(),
        };
        d.init();
        d
    }

    /// `EntityDisplayBase::createCopy($mode)`: a new display of the mode of
    /// `spec` with this display's values and components (`createDuplicate()`:
    /// a new UUID on save, the other values kept).
    #[must_use]
    pub fn create_copy(&self, spec: DisplaySpec) -> Self {
        let mut values = self.values.clone();
        values.remove("uuid");
        values.insert(
            "id",
            Value::str(&format!(
                "{}.{}.{}",
                spec.entity_type, spec.bundle, spec.mode
            )),
        );
        values.insert("mode", Value::str(&spec.mode));
        Self {
            spec,
            values,
            content: self.content.clone(),
            hidden: self.hidden.clone(),
            is_new: true,
            extra_dependencies: self.extra_dependencies.clone(),
        }
    }

    /// `isNew()`.
    #[must_use]
    pub fn is_new(&self) -> bool {
        self.is_new
    }

    /// `status()` (`None`: not stored as a boolean; a new display is
    /// enabled).
    #[must_use]
    pub fn status(&self) -> Option<bool> {
        match self.values.get("status") {
            Some(Value::Bool(b)) => Some(*b),
            Some(Value::Int(i)) => Some(*i != 0),
            _ => None,
        }
    }

    /// `setStatus()`.
    pub fn set_status(&mut self, status: bool) {
        self.values.insert("status", Value::Bool(status));
    }

    /// The spec.
    #[must_use]
    pub fn spec(&self) -> &DisplaySpec {
        &self.spec
    }

    /// `getComponents()` (in `content` order).
    #[must_use]
    pub fn content(&self) -> &PhpArray {
        &self.content
    }

    /// `hidden`.
    #[must_use]
    pub fn hidden(&self) -> &PhpArray {
        &self.hidden
    }

    /// `getComponent($name)`.
    #[must_use]
    pub fn component(&self, name: &str) -> Option<&PhpArray> {
        match self.content.get(name) {
            Some(Value::Array(a)) => Some(a),
            _ => None,
        }
    }

    fn field_type_of(&self, name: &str) -> Option<String> {
        self.spec
            .config_fields
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, t)| t.clone())
            .or_else(|| {
                self.spec
                    .base_fields
                    .iter()
                    .any(|b| b.name == name)
                    .then(String::new)
            })
    }

    fn get_default_region(&self) -> &'static str {
        "content"
    }

    /// `EntityDisplayBase::init()`.
    fn init(&mut self) {
        let region = self.get_default_region();
        for extra in self.spec.extra.clone() {
            if !self.content.contains_key(extra.name.as_str())
                && !self.hidden.contains_key(extra.name.as_str())
            {
                if extra.visible {
                    self.set_component(&extra.name, arr(&[("weight", Value::Int(extra.weight))]));
                } else {
                    self.remove_component(&extra.name);
                }
            }
            if let Some(Value::Array(c)) = self.content.get_mut(extra.name.as_str())
                && !c.contains_key("region")
            {
                c.insert("region", Value::str(region));
            }
        }
        for field in self.spec.base_fields.clone() {
            if field.options.is_empty() {
                continue;
            }
            let name = field.name.as_str();
            if !field.configurable
                || (!self.content.contains_key(name) && !self.hidden.contains_key(name))
            {
                if field.options.get("region").and_then(Value::as_str) == Some("hidden") {
                    self.remove_component(name);
                } else {
                    let mut options = field.options.clone();
                    if !options.contains_key("region") {
                        options.insert("region", Value::str(region));
                    }
                    self.set_component(name, options);
                }
            }
        }
        // Configurable fields: `FieldConfig::getDisplayOptions()` is
        // `['region' => 'hidden']`, so a field that the display does not
        // know yet is hidden.
        for (name, _) in self.spec.config_fields.clone() {
            if !self.content.contains_key(name.as_str()) && !self.hidden.contains_key(name.as_str())
            {
                self.remove_component(&name);
            }
        }
    }

    /// `getHighestWeight()`.
    fn highest_weight(&self) -> Option<i64> {
        self.content
            .iter()
            .filter_map(|(_, c)| match c {
                Value::Array(a) => a.get("weight").and_then(Value::as_int),
                _ => None,
            })
            .max()
    }

    /// `setComponent($name, $options)` with the plugin manager's
    /// `prepareConfiguration()` for fields.
    pub fn set_component(&mut self, name: &str, mut options: PhpArray) {
        if !options.contains_key("weight") {
            let w = self.highest_weight().map_or(0, |m| m + 1);
            options.insert("weight", Value::Int(w));
        }
        if let Some(field_type_id) = self.field_type_of(name) {
            options = self.prepare_configuration(&field_type_id, options);
        }
        if !options.contains_key("settings") {
            options.insert("settings", Value::Array(PhpArray::new()));
        }
        if !options.contains_key("third_party_settings") {
            options.insert("third_party_settings", Value::Array(PhpArray::new()));
        }
        self.content.insert(name, Value::Array(options));
        self.hidden.remove(name);
    }

    fn prepare_configuration(&self, field_type_id: &str, mut c: PhpArray) -> PhpArray {
        let ctx = self.spec.context;
        if ctx == DisplayContext::View && !c.contains_key("label") {
            c.insert("label", Value::str("above"));
        }
        if !c.contains_key("settings") {
            c.insert("settings", Value::Array(PhpArray::new()));
        }
        if !c.contains_key("third_party_settings") {
            c.insert("third_party_settings", Value::Array(PhpArray::new()));
        }
        if !c.contains_key("type")
            && let Some(info) = field_type(field_type_id)
        {
            let default = match ctx {
                DisplayContext::Form => info.default_widget,
                DisplayContext::View => info.default_formatter,
            };
            c.insert("type", default.map_or(Value::Null, Value::str));
        }
        let plugin = c
            .get("type")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned();
        let defaults = plugin_default_settings(ctx, &plugin);
        let current = match c.get("settings") {
            Some(Value::Array(a)) => a.clone(),
            _ => PhpArray::new(),
        };
        // array_intersect_key($settings, $defaults) + $defaults, with the
        // schema cast of the stored values.
        let mut kept = PhpArray::new();
        for (k, v) in current.iter() {
            if let Some(d) = defaults.get(k.clone()) {
                let v = if matches!(d, Value::Array(_)) {
                    v.clone()
                } else {
                    cast_like(d, v)
                };
                kept.insert(k.clone(), v);
            }
        }
        c.insert("settings", Value::Array(array_union(&kept, &defaults)));
        c
    }

    /// Replaces `content` and `hidden` (a display being edited whose
    /// components a multistep form keeps in its state).
    pub fn replace_components(&mut self, content: PhpArray, hidden: PhpArray) {
        self.content = content;
        self.hidden = hidden;
    }

    /// `removeComponent($name)`.
    pub fn remove_component(&mut self, name: &str) {
        self.content.remove(name);
        self.hidden.insert(name, Value::Bool(true));
    }

    /// Removes a field from `content` and `hidden` (a deleted field:
    /// `onDependencyRemoval()`).
    pub fn forget(&mut self, name: &str) {
        self.content.remove(name);
        self.hidden.remove(name);
    }

    fn configurable(&self, name: &str) -> bool {
        self.spec
            .base_fields
            .iter()
            .find(|b| b.name == name)
            .is_none_or(|b| b.configurable)
    }

    /// `preSave()` + `calculateDependencies()` + `toArray()` + save.
    ///
    /// # Errors
    ///
    /// A config or database error.
    pub async fn save(&mut self, conn: &Connection) -> Result<()> {
        let values = self.to_config();
        let was_new = self.is_new;
        let saved = save_entity(
            conn,
            self.spec.context.type_id(),
            values,
            &self.spec.langcode,
            was_new,
        )
        .await?;
        self.values = saved;
        self.is_new = false;
        let mut tags = vec![self.spec.context.list_tag()];
        let view_tag = format!("{}_view", self.spec.entity_type);
        if self.spec.context == DisplayContext::View {
            tags.push(&view_tag);
        }
        invalidate(conn, &tags).await
    }

    /// `preSave()` + `calculateDependencies()` + `toArray()`: the values
    /// that [`EntityDisplay::save`] stores (without the `ConfigEntityBase`
    /// defaults of a new entity: `uuid`, `langcode`, `status`).
    pub fn to_config(&mut self) -> PhpArray {
        let region = self.get_default_region();
        // `Config::save()` of untrusted data sorts a mapping by its schema
        // (`entity_form_display.field.*`, `entity_view_display.field.*`);
        // keys the schema does not name keep their order after these.
        let schema_order: &[&str] = match self.spec.context {
            DisplayContext::Form => &[
                "type",
                "weight",
                "region",
                "settings",
                "third_party_settings",
            ],
            DisplayContext::View => &[
                "type",
                "label",
                "settings",
                "third_party_settings",
                "weight",
                "region",
            ],
        };
        for (_, c) in self.content.iter_mut() {
            if let Value::Array(a) = c {
                if !a.contains_key("region") {
                    a.insert("region", Value::str(region));
                }
                let mut sorted = PhpArray::new();
                for k in schema_order {
                    if let Some(v) = a.get(*k) {
                        sorted.insert(*k, v.clone());
                    }
                }
                for (k, v) in a.iter() {
                    if !sorted.contains_key(k.clone()) {
                        sorted.insert(k.clone(), v.clone());
                    }
                }
                *a = sorted;
            }
        }
        self.content = ksort(&self.content);
        self.hidden = ksort(&self.hidden);
        // calculateDependencies(): plugins of the components, the bundle,
        // the field configs of content + hidden.
        let mut modules: Vec<String> = Vec::new();
        for (k, c) in self.content.iter() {
            let name = key_text(k);
            if self.field_type_of(&name).is_none() {
                continue;
            }
            if let Value::Array(a) = c
                && let Some(plugin) = a.get("type").and_then(Value::as_str)
            {
                let p = plugin_provider(self.spec.context, plugin);
                if p != "core" && !modules.iter().any(|m| m == p) {
                    modules.push(p.to_owned());
                }
            }
        }
        for (kind, name) in &self.extra_dependencies {
            if kind == "module" && !modules.iter().any(|m| m == name) {
                modules.push(name.clone());
            }
        }
        let mut config: Vec<String> = Vec::new();
        match &self.spec.bundle_config {
            BundleDependency::Config(n) => config.push(n.clone()),
            BundleDependency::Module(m) => {
                if m != "core" && !modules.iter().any(|x| x == m) {
                    modules.push(m.clone());
                }
            }
        }
        modules.sort();
        for (name, _) in &self.spec.config_fields {
            if self.content.contains_key(name.as_str()) || self.hidden.contains_key(name.as_str()) {
                config.push(format!(
                    "field.field.{}.{}.{name}",
                    self.spec.entity_type, self.spec.bundle
                ));
            }
        }
        if let Some(mode) = &self.spec.mode_config {
            config.push(mode.clone());
        }
        config.sort();
        let mut deps = PhpArray::new();
        let list = |items: &[String]| {
            let mut a = PhpArray::new();
            for i in items {
                a.push(Value::str(i));
            }
            Value::Array(a)
        };
        for (k, c) in self.content.iter() {
            if self.field_type_of(&key_text(k)).is_none() {
                continue;
            }
            if let Value::Array(a) = c
                && let Some(plugin) = a.get("type").and_then(Value::as_str)
            {
                for name in plugin_config_dependencies(self.spec.context, plugin, a) {
                    if !config.contains(&name) {
                        config.push(name);
                    }
                }
            }
        }
        for (kind, name) in &self.extra_dependencies {
            if kind == "config" && !config.iter().any(|c| c == name) {
                config.push(name.clone());
            }
        }
        config.sort();
        deps.insert("config", list(&config));
        if !modules.is_empty() {
            deps.insert("module", list(&modules));
        }
        // toArray(): no options of fields whose display is not configurable.
        let mut content = PhpArray::new();
        for (k, v) in self.content.iter() {
            if self.configurable(&key_text(k)) {
                content.insert(k.clone(), v.clone());
            }
        }
        let mut hidden = PhpArray::new();
        for (k, v) in self.hidden.iter() {
            if self.configurable(&key_text(k)) {
                hidden.insert(k.clone(), v.clone());
            }
        }
        let mut values = self.values.clone();
        values.insert("dependencies", Value::Array(deps));
        values.insert("content", Value::Array(content));
        values.insert("hidden", Value::Array(hidden));
        values
    }

    /// Deletes the display.
    ///
    /// # Errors
    ///
    /// A config or database error.
    pub async fn delete(&self, conn: &Connection) -> Result<()> {
        delete_config(conn, &self.name()).await?;
        let mut tags = vec![self.spec.context.list_tag()];
        let view_tag = format!("{}_view", self.spec.entity_type);
        if self.spec.context == DisplayContext::View {
            tags.push(&view_tag);
        }
        invalidate(conn, &tags).await
    }
}

fn ksort(a: &PhpArray) -> PhpArray {
    let mut items: Vec<(ArrayKey, Value)> = a.iter().cloned().collect();
    items.sort_by_key(|(k, _)| k.to_php_string());
    items.into_iter().collect()
}

/// `FieldDefinitionListener::onFieldDefinitionDelete()`: the bundle leaves
/// the field's entry of `entity.definitions.bundle_field_map` (the entry
/// goes when no bundle is left). Only a row in PHP's format (the installer
/// writes it) is changed.
///
/// # Errors
///
/// A database error.
pub async fn remove_from_bundle_field_map(
    conn: &Connection,
    entity_type_id: &str,
    bundle: &str,
    field_name: &str,
) -> Result<()> {
    let rows = conn
        .fetch_all(
            "SELECT [value] FROM {key_value} WHERE [collection] = 'entity.definitions.bundle_field_map' AND [name] = :name",
            &rupal_database::args![":name" => entity_type_id],
        )
        .await?;
    let Some(bytes) = rows
        .first()
        .and_then(|r| r.get("value"))
        .and_then(|v| match v {
            rupal_database::Value::Bytes(b) => Some(b.clone()),
            other => other.to_php_string().map(String::into_bytes),
        })
    else {
        return Ok(());
    };
    let Ok(Value::Array(mut map)) = rupal_php_compat::unserialize(&bytes) else {
        return Ok(());
    };
    let Some(Value::Array(mut field)) = map.get(field_name).cloned() else {
        return Ok(());
    };
    let mut bundles = match field.get("bundles") {
        Some(Value::Array(b)) => b.clone(),
        _ => PhpArray::new(),
    };
    if !bundles.contains_key(bundle) {
        return Ok(());
    }
    bundles.remove(bundle);
    if bundles.is_empty() {
        map.remove(field_name);
    } else {
        field.insert("bundles", Value::Array(bundles));
        map.insert(field_name, Value::Array(field));
    }
    let mut q = conn.update("key_value");
    q.fields([(
        "value",
        rupal_database::Value::Bytes(rupal_php_compat::serialize(&Value::Array(map))),
    )]);
    q.condition("collection", "entity.definitions.bundle_field_map", "=");
    q.condition("name", entity_type_id, "=");
    conn.execute_update(&q).await?;
    Ok(())
}

/// `FieldConfig::delete()` (no data): the field, the displays that use it
/// (`onDependencyRemoval()`: the component is removed), and the storage
/// when no other bundle uses it (`FieldStorageConfig::isDeletable()`), with
/// its tables.
///
/// # Errors
///
/// A config or database error.
pub async fn delete_field(
    conn: &Connection,
    displays: Vec<EntityDisplay>,
    entity_type_id: &str,
    bundle: &str,
    field_name: &str,
) -> Result<()> {
    for mut d in displays {
        if d.is_new() {
            continue;
        }
        d.forget(field_name);
        d.spec.config_fields.retain(|(n, _)| n != field_name);
        d.save(conn).await?;
    }
    let field_config = format!("field.field.{entity_type_id}.{bundle}.{field_name}");
    let field = read_config(conn, &field_config).await?;
    let storage = read_config(
        conn,
        &format!("field.storage.{entity_type_id}.{field_name}"),
    )
    .await?;
    // FieldConfig::preDelete(): a field whose storage has data is kept in the
    // deleted fields repository.
    if let (Some(f), Some(st)) = (&field, &storage) {
        crate::purge::field_pre_delete(conn, f, st).await?;
    }
    delete_config(conn, &field_config).await?;
    // FieldConfigBase::postDelete(): onFieldDefinitionDelete() (the bundle
    // map, the field's rows marked deleted).
    remove_from_bundle_field_map(conn, entity_type_id, bundle, field_name).await?;
    if let (Some(f), Some(st)) = (&field, &storage) {
        crate::purge::field_post_delete(conn, f, st).await?;
    }
    let others = list_config(conn, &format!("field.field.{entity_type_id}."))
        .await?
        .into_iter()
        .filter(|n| n.ends_with(&format!(".{field_name}")))
        .count();
    // `field_field_config_delete()`: a storage without fields is deleted
    // unless it persists (`persist_with_no_fields`, comment_body).
    let persists = storage.as_ref().is_some_and(|s| {
        matches!(
            s.get("persist_with_no_fields"),
            Some(Value::Bool(true) | Value::Int(1))
        )
    });
    if others == 0 && !persists {
        delete_field_storage(conn, entity_type_id, field_name).await?;
    }
    // `<entity type>_view` comes from the display saves above (PHP: the
    // bundle delete of a type removes no component and bumps no view tag).
    invalidate(conn, &["entity_field_info", "views_data"]).await
}

#[cfg(test)]
mod language_tests {
    use super::*;

    fn spec(context: DisplayContext, langcode: PhpArray) -> DisplaySpec {
        DisplaySpec {
            context,
            entity_type: "node".into(),
            bundle: "rjourney".into(),
            mode: "default".into(),
            base_fields: vec![FieldDisplayDefault {
                name: "langcode".into(),
                configurable: false,
                options: langcode,
            }],
            extra: Vec::new(),
            config_fields: Vec::new(),
            bundle_config: BundleDependency::Config("node.type.rjourney".into()),
            langcode: "en".into(),
            mode_config: None,
        }
    }

    fn part(c: &PhpArray, k: &str) -> PhpArray {
        match c.get(k) {
            Some(Value::Array(a)) => a.clone(),
            _ => PhpArray::new(),
        }
    }

    /// The displays of a new bundle store `langcode` only with the language
    /// module (two-language journey, parity/multilingual: PHP's form display
    /// has the `language_select` component, its view display hides it).
    #[test]
    fn langcode_is_stored_only_with_the_language_module() {
        let form = arr(&[
            ("type", Value::str("language_select")),
            ("weight", Value::Int(2)),
        ]);
        let view = arr(&[("region", Value::str("hidden"))]);
        for language in [false, true] {
            let mut f = spec(DisplayContext::Form, form.clone());
            let mut v = spec(DisplayContext::View, view.clone());
            if language {
                language_base_field_alter(&mut f);
                language_base_field_alter(&mut v);
            }
            let fc = EntityDisplay::from_values(f, None).to_config();
            let vc = EntityDisplay::from_values(v, None).to_config();
            assert_eq!(part(&fc, "content").contains_key("langcode"), language);
            assert_eq!(part(&vc, "hidden").contains_key("langcode"), language);
            assert!(!part(&vc, "content").contains_key("langcode"));
        }
    }
}
