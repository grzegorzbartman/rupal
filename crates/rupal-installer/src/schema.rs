//! Tables of an install: `hook_schema()` of the modules, the tables that PHP
//! services create on first use (`router`, `menu_tree`, `key_value`,
//! `config`), and the entity type tables (`SqlContentEntityStorageSchema`).
//!
//! `hook_schema_data.rs` declares the `hook_schema()` arrays of node, user (and
//! the other modules of `modules::hook_schema()`, locale: `Schema::toArray()`)
//! and the `schemaDefinition()` arrays of `MenuTreeStorage` and
//! `MatcherDumper`: the tables of PHP Drupal 12.0.0-rc1 (plain data). Schema arrays in PHP form ([`PhpArray`]) become [`TableSpec`]
//! with [`table_spec`].

use rupal_database::schema::TableSpec;
use rupal_entity::base_field::FieldStorage;
use rupal_entity::entity_type::EntityTypeDefinition;
use rupal_entity::storage_schema::StorageSchema;
use rupal_entity::table_mapping::{TableMapping, requires_dedicated_table_storage};
use rupal_php_compat::{ArrayKey, PhpArray, Value};

use crate::InstallError;

use crate::hook_schema_data::HOOK_SCHEMA;

/// A JSON value as a PHP value (objects keep their key order; integer-like
/// keys become integer keys, like PHP).
#[must_use]
pub fn php_from_json(v: &serde_json::Value) -> Value {
    match v {
        serde_json::Value::Null => Value::Null,
        serde_json::Value::Bool(b) => Value::Bool(*b),
        serde_json::Value::Number(n) => n
            .as_i64()
            .map_or_else(|| Value::Float(n.as_f64().unwrap_or_default()), Value::Int),
        serde_json::Value::String(s) => Value::str(s),
        serde_json::Value::Array(a) => {
            let mut out = PhpArray::new();
            for x in a {
                out.push(php_from_json(x));
            }
            Value::Array(out)
        }
        serde_json::Value::Object(o) => {
            let mut out = PhpArray::new();
            for (k, x) in o {
                out.insert(ArrayKey::php(k.as_bytes()), php_from_json(x));
            }
            Value::Array(out)
        }
    }
}

/// The declared `hook_schema()` (and service `schemaDefinition()`) arrays:
/// `node` and `user` (module name => tables), `menu_tree` and `router` (one
/// table).
///
/// # Errors
///
/// None today (the declaration is constant data); kept for the callers.
pub fn embedded_schema() -> Result<PhpArray, InstallError> {
    Ok(HOOK_SCHEMA.to_array())
}

/// A Schema API table array (`hook_schema()` form) as a [`TableSpec`]
/// ([`rupal_field::schema::table_spec`]).
///
/// # Errors
///
/// An unknown column type.
pub fn table_spec(schema: &PhpArray) -> Result<TableSpec, InstallError> {
    rupal_field::schema::table_spec(schema).map_err(InstallError::Data)
}

/// The storages of a content entity type: its base fields.
#[must_use]
pub fn base_field_storages(entity_type: &EntityTypeDefinition) -> Vec<FieldStorage> {
    entity_type
        .base_field_definitions()
        .iter()
        .map(|f| FieldStorage::from_base_field(entity_type.id, f))
        .collect()
}

/// All tables of a content entity type at install time (no configurable
/// fields yet): the shared tables (`getEntitySchema()`), then the dedicated
/// tables of multi-value base fields (`getDedicatedTableSchema()`).
///
/// # Errors
///
/// A dedicated field storage that `rupal-field` cannot read.
pub fn entity_type_tables(
    entity_type: &EntityTypeDefinition,
) -> Result<Vec<(String, PhpArray)>, InstallError> {
    entity_type_tables_ext(entity_type, false)
}

/// [`entity_type_tables`], with workspaces' `workspace` revision metadata
/// field when `with_workspace` and the type is supported (`EntitySchemaSubscriber::onEntityTypeCreate()`).
///
/// # Errors
///
/// A dedicated field storage that `rupal-field` cannot read.
pub fn entity_type_tables_ext(
    entity_type: &EntityTypeDefinition,
    with_workspace: bool,
) -> Result<Vec<(String, PhpArray)>, InstallError> {
    let mut storages = base_field_storages(entity_type);
    if with_workspace && rupal_entity::workspaces::is_entity_type_supported(entity_type) {
        storages.push(FieldStorage::from_base_field(
            entity_type.id,
            &rupal_entity::workspaces::revision_metadata_field(),
        ));
    }
    let mapping = TableMapping::create(entity_type, storages.clone(), "");
    let storage_schema = StorageSchema::new(entity_type, &mapping);
    let mut tables = storage_schema.entity_schema();
    tables.extend(storage_schema.extra_tables());
    for s in storages
        .iter()
        .filter(|s| !s.custom_storage && requires_dedicated_table_storage(s))
    {
        let mut data = PhpArray::new();
        data.insert("field_name", Value::str(&s.name));
        data.insert("entity_type", Value::str(entity_type.id));
        data.insert("type", Value::str(&s.field_type));
        data.insert("settings", Value::Array(s.settings.clone()));
        data.insert("cardinality", Value::Int(s.cardinality));
        let config = rupal_field::definitions::FieldStorageConfig::from_config(
            &format!("{}.{}", entity_type.id, s.name),
            &data,
        )
        .map_err(|e| InstallError::Data(format!("{}.{}: {e}", entity_type.id, s.name)))?;
        let mut dedicated = rupal_field::schema::dedicated_table_schema(entity_type, &config);
        if entity_type.id == "taxonomy_term" && s.name == "parent" {
            term_parent_index(&mut dedicated);
        }
        tables.extend(dedicated);
    }
    Ok(tables)
}

/// The dedicated tables of a new configurable field storage
/// (`FieldStorageConfig::postSave()` → `onFieldStorageDefinitionCreate()`):
/// `name` is the config name, `data` the saved config.
///
/// # Errors
///
/// An unknown entity type or a storage that `rupal-field` cannot read.
pub fn field_storage_tables(
    entity_type: &str,
    name: &str,
    data: &PhpArray,
) -> Result<Vec<(String, PhpArray)>, InstallError> {
    let t = rupal_entity::entity_type::entity_type(entity_type)
        .ok_or_else(|| InstallError::Data(format!("{name}: unknown entity type {entity_type}")))?;
    let config = rupal_field::definitions::FieldStorageConfig::from_config(name, data)
        .map_err(|e| InstallError::Data(format!("{name}: {e}")))?;
    if config.custom_storage {
        return Ok(Vec::new());
    }
    Ok(rupal_field::schema::dedicated_table_schema(t, &config))
}

/// `TermStorageSchema::getDedicatedTableSchema()`: the data table of `parent`
/// replaces the `bundle` index with `bundle_delta_target_id`.
fn term_parent_index(tables: &mut [(String, PhpArray)]) {
    let Some((_, schema)) = tables.first_mut() else {
        return;
    };
    let mut indexes = match schema.get("indexes") {
        Some(Value::Array(a)) => a.clone(),
        _ => PhpArray::new(),
    };
    indexes.remove("bundle");
    let mut cols = PhpArray::new();
    for c in ["bundle", "delta", "parent_target_id"] {
        cols.push(Value::str(c));
    }
    indexes.insert("bundle_delta_target_id", Value::Array(cols));
    schema.insert("indexes", Value::Array(indexes));
}
