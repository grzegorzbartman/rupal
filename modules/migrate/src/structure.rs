//! The config entity destinations of a site structure: `entity:node_type` (`EntityNodeType`),
//! `entity:field_storage_config` (`EntityFieldStorageConfig`) and
//! `entity:field_config` (`EntityFieldInstance`), all three on
//! `EntityConfigBase`. This module holds what the entity classes add to
//! the generic config entity save of [`crate::destination`]:
//! `FieldStorageConfig::__construct()`, `postCreate()`, `preSave()`
//! (`preSaveNew()` with the dedicated tables of
//! `onFieldStorageDefinitionCreate()`, `preSaveUpdated()` with
//! `onFieldStorageDefinitionUpdate()`) and `calculateDependencies()`;
//! `FieldConfig::postDelete()` (the storage without fields is deleted) and
//! `FieldStorageConfig::postDelete()` (its tables); the bundle listener's
//! cache tags of a node type. `FieldConfig::preSave()` is
//! `rupal_recipe::entity::save()`.

use rupal_config::entity::ConfigEntity;
use rupal_field::crud::{self, StorageUpdate};
use rupal_php_compat::{PhpArray, Value};

use crate::error::{MigrateError, Result};
use crate::php;
use crate::site::MigrateSite;

/// `FieldStorageConfig::NAME_MAX_LENGTH`.
const NAME_MAX_LENGTH: usize = 32;

fn crud_err(e: crud::CrudError) -> MigrateError {
    match e {
        crud::CrudError::Invalid(m) => MigrateError::Other(m),
        other => MigrateError::Other(other.to_string()),
    }
}

fn text(v: Option<&Value>) -> String {
    v.map(php::strval).unwrap_or_default()
}

fn array(v: Option<&Value>) -> PhpArray {
    match v {
        Some(Value::Array(a)) => a.clone(),
        _ => PhpArray::new(),
    }
}

/// The class property defaults of `NodeType`, `FieldStorageConfig` and
/// `FieldConfig` (the `FieldConfigBase` defaults are set by
/// `rupal_recipe::entity::save()`).
pub fn class_defaults(entity_type: &str, a: &mut PhpArray) {
    match entity_type {
        "node_type" => {
            a.insert("new_revision", Value::Bool(true));
            // DRUPAL_OPTIONAL.
            a.insert("preview_mode", Value::Int(1));
            a.insert("display_submitted", Value::Bool(true));
        }
        "field_storage_config" => {
            a.insert("settings", Value::Array(PhpArray::new()));
            a.insert("locked", Value::Bool(false));
            a.insert("cardinality", Value::Int(1));
            a.insert("translatable", Value::Bool(true));
            a.insert("indexes", Value::Array(PhpArray::new()));
            a.insert("persist_with_no_fields", Value::Bool(false));
            a.insert("custom_storage", Value::Bool(false));
        }
        "field_config" => {
            a.insert("settings", Value::Array(PhpArray::new()));
        }
        _ => {}
    }
}

/// `FieldStorageConfig::__construct()` and `postCreate()` of a new storage:
/// the required values (PHP's `FieldException` messages), the module of
/// the field type and the supported settings plus the defaults.
///
/// # Errors
///
/// PHP's `FieldException` messages.
pub fn field_storage_post_create(values: &mut PhpArray) -> Result<()> {
    let name = text(values.get("field_name"));
    if php::empty(values.get("field_name")) {
        return Err(MigrateError::Other(
            "Attempt to create a field storage without a field name.".into(),
        ));
    }
    let valid = {
        let mut chars = name.chars();
        chars
            .next()
            .is_some_and(|c| c == '_' || c.is_ascii_lowercase())
            && chars.all(|c| c == '_' || c.is_ascii_lowercase() || c.is_ascii_digit())
    };
    if !valid {
        return Err(MigrateError::Other(format!(
            "Attempt to create a field storage {name} with invalid characters. Only lowercase alphanumeric characters and underscores are allowed, and only lowercase letters and underscore are allowed as the first character"
        )));
    }
    if php::empty(values.get("type")) {
        return Err(MigrateError::Other(format!(
            "Attempt to create a field storage {name} with no type."
        )));
    }
    if php::empty(values.get("entity_type")) {
        return Err(MigrateError::Other(format!(
            "Attempt to create a field storage {name} with no entity_type."
        )));
    }
    let type_id = text(values.get("type"));
    let Some(info) = rupal_entity::field_type::field_type(&type_id) else {
        return Err(MigrateError::Other(format!(
            "Attempt to create a field storage of unknown type {type_id}."
        )));
    };
    values.insert("module", Value::str(info.provider));
    values.insert(
        "settings",
        Value::Array(supported_settings(
            &array(values.get("settings")),
            &(info.storage_settings)(),
        )),
    );
    Ok(())
}

/// `FieldConfig::__construct()` and `postCreate()` of a new field: the
/// required values and `getFieldStorageDefinition()` (PHP's
/// `FieldException` messages).
///
/// # Errors
///
/// PHP's `FieldException` messages; a database error.
pub async fn field_post_create(site: &MigrateSite<'_>, values: &PhpArray) -> Result<()> {
    let name = text(values.get("field_name"));
    let entity_type = text(values.get("entity_type"));
    if php::empty(values.get("field_name")) {
        return Err(MigrateError::Other(
            "Attempt to create a field without a field_name.".into(),
        ));
    }
    if php::empty(values.get("entity_type")) {
        return Err(MigrateError::Other(format!(
            "Attempt to create a field '{name}' without an entity_type."
        )));
    }
    if php::empty(values.get("bundle")) {
        return Err(MigrateError::Other(format!(
            "Attempt to create a field '{name}' without a bundle."
        )));
    }
    if storage_of(site, values).await?.is_some() {
        return Ok(());
    }
    let base = rupal_entity::entity_type::entity_type(&entity_type)
        .is_some_and(|t| t.base_field(&name).is_some());
    Err(MigrateError::Other(if base {
        format!(
            "Attempted to create, modify or delete a configurable field of non-configurable field storage {name}."
        )
    } else {
        format!(
            "Attempted to create, modify or delete an instance of field with name {name} on entity type {entity_type} when the field storage does not exist."
        )
    }))
}

/// `array_intersect_key($settings, $defaults) + $defaults`.
fn supported_settings(settings: &PhpArray, defaults: &PhpArray) -> PhpArray {
    let mut out: PhpArray = settings
        .iter()
        .filter(|(k, _)| defaults.contains_key(k.clone()))
        .cloned()
        .collect();
    for (k, v) in defaults.iter() {
        if !out.contains_key(k.clone()) {
            out.insert(k.clone(), v.clone());
        }
    }
    out
}

/// What `FieldStorageConfig::preSave()` decided for the dedicated tables.
#[derive(Debug, Clone)]
pub enum StoragePlan {
    /// A new storage: its tables are created.
    Create,
    /// An update: the tables are recreated (no data) or stay.
    Update {
        /// The stored values before the save.
        original: PhpArray,
        /// Whether the empty tables are recreated.
        recreate: bool,
    },
}

/// `FieldStorageConfig::preSave()` (before the config write): the settings
/// of the field type, `preSaveNew()` (the ID, the name length, the
/// reserved base field names, the dedicated tables of
/// `onFieldStorageDefinitionCreate()`) or `preSaveUpdated()` (no change of
/// type or entity type, `onFieldStorageDefinitionUpdate()`), then
/// `calculateDependencies()`.
///
/// # Errors
///
/// PHP's `FieldException` messages, a table that exists, a schema change of
/// a storage with data.
pub async fn field_storage_pre_save(
    site: &MigrateSite<'_>,
    entity: &mut ConfigEntity,
    original: Option<&PhpArray>,
) -> Result<StoragePlan> {
    let type_id = text(entity.get("type"));
    let entity_type = text(entity.get("entity_type"));
    let name = text(entity.get("field_name"));
    let defaults = rupal_entity::field_type::field_type(&type_id)
        .map(|i| (i.storage_settings)())
        .unwrap_or_default();
    entity.set(
        "settings",
        Value::Array(supported_settings(
            &array(entity.get("settings")),
            &defaults,
        )),
    );
    let plan = match original {
        None => {
            entity.set("id", Value::str(&format!("{entity_type}.{name}")));
            if name.chars().count() > NAME_MAX_LENGTH {
                return Err(MigrateError::Other(format!(
                    "Attempt to create a field storage with an name longer than {NAME_MAX_LENGTH} characters: {name}"
                )));
            }
            let Some(t) = rupal_entity::entity_type::entity_type(&entity_type) else {
                return Err(MigrateError::Other(format!(
                    "The \"{entity_type}\" entity type does not exist."
                )));
            };
            if t.base_field(&name).is_some() {
                return Err(MigrateError::Other(format!(
                    "Attempt to create field storage {name} which is reserved by entity type {entity_type}."
                )));
            }
            // onFieldStorageDefinitionCreate(): the dedicated tables.
            for (table, _) in crud::storage_schema_rows(entity.values()).map_err(crud_err)? {
                if site.conn.table_exists(&table).await? {
                    return Err(MigrateError::Other(format!(
                        "Table '{table}' already exists."
                    )));
                }
            }
            StoragePlan::Create
        }
        Some(original) => {
            let id = entity.get("id").map(php::strval).unwrap_or_default();
            if type_id != text(original.get("type")) {
                return Err(MigrateError::Other(format!(
                    "Cannot change the field type for an existing field storage. The field storage {id} has the type {}.",
                    text(original.get("type"))
                )));
            }
            if entity_type != text(original.get("entity_type")) {
                return Err(MigrateError::Other(format!(
                    "Cannot change the entity type for an existing field storage. The field storage {id} has the type {}.",
                    text(original.get("entity_type"))
                )));
            }
            if type_id.starts_with("list_") {
                // OptionsHooks::fieldStorageConfigUpdateForbid().
                return Err(MigrateError::not_ported(
                    "The update of a list field storage (hook_field_storage_config_update_forbid())",
                ));
            }
            match crud::storage_update(site.conn, original, entity.values())
                .await
                .map_err(crud_err)?
            {
                StorageUpdate::Unchanged => StoragePlan::Update {
                    original: original.clone(),
                    recreate: false,
                },
                StorageUpdate::Recreate => StoragePlan::Update {
                    original: original.clone(),
                    recreate: true,
                },
                StorageUpdate::Forbidden(m) => return Err(MigrateError::Other(m)),
                StorageUpdate::IndexesWithData => {
                    return Err(MigrateError::not_ported(
                        "An index change of a field storage with data",
                    ));
                }
            }
        }
    };
    // calculateDependencies(): the stored dependencies are recalculated
    // (the third party providers are added by the save).
    let provider = rupal_entity::entity_type::entity_type(&entity_type).map_or("", |t| t.provider);
    entity.set(
        "dependencies",
        Value::Array(crud::field_storage_dependencies(
            &type_id,
            provider,
            &array(entity.get("settings")),
        )),
    );
    Ok(plan)
}

/// The table work of a storage save that PHP does in `preSave()`, after
/// the config write here (the config save can still fail on a schema
/// error, and a created table would stay).
///
/// # Errors
///
/// A database error.
pub async fn field_storage_post_save(
    site: &MigrateSite<'_>,
    values: &PhpArray,
    plan: &StoragePlan,
) -> Result<()> {
    match plan {
        StoragePlan::Create => {
            for (table, schema) in crud::storage_schema_rows(values).map_err(crud_err)? {
                let spec = rupal_field::schema::table_spec(&schema).map_err(MigrateError::Other)?;
                site.conn.create_table(&table, &spec).await?;
            }
        }
        StoragePlan::Update { original, recreate } => {
            if *recreate {
                crud::recreate_field_storage_tables(site.conn, original, values)
                    .await
                    .map_err(crud_err)?;
            }
        }
    }
    crud::invalidate(site.conn, &["entity_field_info", "views_data"])
        .await
        .map_err(crud_err)
}

/// The cache tags of a saved node type or field (`onBundleCreate()`,
/// `clearCachedFieldDefinitions()`, `clearCachedBundles()`).
///
/// # Errors
///
/// A database error.
pub async fn post_save_tags(site: &MigrateSite<'_>, entity_type: &str, is_new: bool) -> Result<()> {
    let tags: &[&str] = match (entity_type, is_new) {
        ("node_type", true) => &[
            "entity_bundles",
            "entity_field_info",
            "views_data",
            "node_view",
        ],
        ("node_type", false) => &["entity_bundles", "entity_field_info", "node_view"],
        ("field_config", _) => &["entity_field_info", "views_data"],
        _ => return Ok(()),
    };
    crud::invalidate(site.conn, tags).await.map_err(crud_err)
}

/// `FieldConfig::preDelete()` and `FieldStorageConfig::preDelete()`: field
/// data goes to the deleted fields repository and is purged later; Rupal
/// has no purge.
///
/// # Errors
///
/// [`MigrateError::NotPorted`] when the storage has data.
pub async fn check_no_field_data(site: &MigrateSite<'_>, storage: &PhpArray) -> Result<()> {
    if crud::has_data(site.conn, storage).await.map_err(crud_err)? {
        return Err(MigrateError::not_ported(format!(
            "Deleting the field storage {} with data (the deleted fields repository and field purge)",
            text(storage.get("id"))
        )));
    }
    Ok(())
}

/// The stored field storage of a field (`field.storage.<type>.<name>`).
///
/// # Errors
///
/// A database error.
pub async fn storage_of(site: &MigrateSite<'_>, field: &PhpArray) -> Result<Option<PhpArray>> {
    let name = format!(
        "field.storage.{}.{}",
        text(field.get("entity_type")),
        text(field.get("field_name"))
    );
    let storage = rupal_config::DatabaseStorage::new(site.conn);
    Ok(match storage.read("", &name).await? {
        Some(Value::Array(a)) => Some(a),
        _ => None,
    })
}

/// `FieldConfig::postDelete()` (not syncing): the bundle leaves the field
/// map (`onFieldDefinitionDelete()`), and the storage without other
/// fields is deleted unless it persists (`isDeletable()`).
///
/// Returns the storage to delete.
///
/// # Errors
///
/// A database error.
pub async fn field_post_delete(
    site: &MigrateSite<'_>,
    field: &PhpArray,
) -> Result<Option<PhpArray>> {
    let (et, bundle, name) = (
        text(field.get("entity_type")),
        text(field.get("bundle")),
        text(field.get("field_name")),
    );
    crud::remove_from_bundle_field_map(site.conn, &et, &bundle, &name)
        .await
        .map_err(crud_err)?;
    crud::invalidate(site.conn, &["entity_field_info", "views_data"])
        .await
        .map_err(crud_err)?;
    let Some(storage) = storage_of(site, field).await? else {
        return Ok(None);
    };
    if php::truthy(
        storage
            .get("persist_with_no_fields")
            .unwrap_or(&Value::Null),
    ) {
        return Ok(None);
    }
    let others = rupal_config::DatabaseStorage::new(site.conn);
    let used = others
        .list_all("", &format!("field.field.{et}."))
        .await?
        .iter()
        .any(|n| n.ends_with(&format!(".{name}")) && n.split('.').count() == 5);
    Ok((!used).then_some(storage))
}

/// `FieldStorageConfig::postDelete()`: `onFieldStorageDefinitionDelete()`
/// of a storage without data (the tables and the stored schema data).
///
/// # Errors
///
/// A database error.
pub async fn field_storage_post_delete(site: &MigrateSite<'_>, storage: &PhpArray) -> Result<()> {
    crud::drop_field_storage_tables(site.conn, storage)
        .await
        .map_err(crud_err)?;
    crud::invalidate(site.conn, &["entity_field_info", "views_data"])
        .await
        .map_err(crud_err)
}

/// `ConfigEntityBundleBase::postDelete()` of a node type:
/// `deleteDisplays()` is refused by the dependents check before; the
/// bundle listener's cache tags.
///
/// # Errors
///
/// A database error.
pub async fn node_type_post_delete(site: &MigrateSite<'_>) -> Result<()> {
    crud::invalidate(
        site.conn,
        &["entity_bundles", "entity_field_info", "views_data"],
    )
    .await
    .map_err(crud_err)
}
