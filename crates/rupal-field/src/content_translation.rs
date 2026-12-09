//! The storage of content_translation's metadata fields: `ContentTranslationHooks::installFieldStorageDefinitions()`
//! and the two hooks that call it, `languageContentSettingsInsert()` and
//! `languageContentSettingsUpdate()` (a `language.content_settings.*` config
//! entity saved with `third_party_settings.content_translation.enabled`,
//! when it was not enabled before).
//!
//! Every path that saves such a config entity calls [`settings_saved`]: the
//! content language settings form (content_translation), the installer's
//! and module installer's config install, the configuration importer and
//! the recipe config actions (rupal-installer, rupal-recipe). The installed
//! definitions (`entity.definitions.installed`) are not written;
//! only the columns and indexes. The columns are the installed state of a
//! Rupal-installed site: `metadata_field_definitions()` of
//! `rupal_entity::translation` reads them (revision 8), so entity saves fill
//! the metadata fields like PHP.

use rupal_database::Connection;
use rupal_entity::base_field::FieldStorage;
use rupal_entity::storage_schema::StorageSchema;
use rupal_entity::table_mapping::TableMapping;
use rupal_php_compat::{PhpArray, Value};

use crate::crud::{CrudError, Result};
use crate::schema::table_spec;

/// The config name prefix of `ContentLanguageSettings`.
pub const SETTINGS_PREFIX: &str = "language.content_settings.";

/// `getThirdPartySetting('content_translation', 'enabled', FALSE)` of stored
/// `language.content_settings.*` data.
#[must_use]
pub fn translation_enabled(settings: &PhpArray) -> bool {
    settings
        .get("third_party_settings")
        .and_then(Value::as_array)
        .and_then(|t| t.get("content_translation"))
        .and_then(Value::as_array)
        .and_then(|c| c.get("enabled"))
        .is_some_and(|v| match v {
            Value::Bool(b) => *b,
            Value::Int(i) => *i != 0,
            Value::String(s) => !s.is_empty() && s.as_slice() != b"0",
            _ => false,
        })
}

/// The entity type whose metadata fields a save of `name` installs: the
/// `target_entity_type_id` when `new` enables translation and `old` (`None`
/// for a new config entity) did not.
#[must_use]
pub fn enabled_entity_type(name: &str, old: Option<&PhpArray>, new: &PhpArray) -> Option<String> {
    let id = name.strip_prefix(SETTINGS_PREFIX)?;
    if !translation_enabled(new) || old.is_some_and(translation_enabled) {
        return None;
    }
    let entity_type = new
        .get("target_entity_type_id")
        .and_then(Value::as_str)
        .map(str::to_owned)
        .or_else(|| id.split_once('.').map(|(t, _)| t.to_owned()))?;
    Some(entity_type)
}

/// `languageContentSettingsInsert()` / `languageContentSettingsUpdate()`:
/// installs the metadata fields of the settings' entity type when the save
/// of `name` enables translation. Other config names are left alone.
///
/// # Errors
///
/// A database error (DDL).
pub async fn settings_saved(
    conn: &Connection,
    name: &str,
    old: Option<&PhpArray>,
    new: &PhpArray,
) -> Result<()> {
    if let Some(entity_type) = enabled_entity_type(name, old, new) {
        install_field_storage_definitions(conn, &entity_type).await?;
    }
    Ok(())
}

/// `ContentTranslationHooks::installFieldStorageDefinitions()`: the
/// `content_translation_*` metadata fields
/// (`rupal_entity::translation::metadata_fields()`) that the entity type's
/// shared tables lack get their columns and indexes
/// (`SqlContentEntityStorageSchema::onFieldStorageDefinitionCreate()`), in
/// field order, the data table before the revision data table. Returns the
/// added `table.column` names (empty when nothing was missing, or for an
/// entity type that is not translatable).
///
/// # Errors
///
/// A database error (DDL) or a column type without a Schema API mapping.
pub async fn install_field_storage_definitions(
    conn: &Connection,
    entity_type: &str,
) -> Result<Vec<String>> {
    let mut added_columns = Vec::new();
    let Some(et) = rupal_entity::entity_type::entity_type(entity_type) else {
        return Ok(added_columns);
    };
    if !et.translatable {
        return Ok(added_columns);
    }
    let metadata = rupal_entity::translation::metadata_fields(entity_type);
    let mut storages: Vec<FieldStorage> = et
        .base_field_definitions()
        .iter()
        .filter(|f| !f.computed)
        .map(|f| FieldStorage::from_base_field(entity_type, f))
        .collect();
    storages.extend(
        metadata
            .iter()
            .map(|f| FieldStorage::from_base_field(entity_type, f)),
    );
    let mapping = TableMapping::create(et, storages, "");
    let schema = StorageSchema::new(et, &mapping);
    let tables: Vec<&str> = [et.data_table, et.revision_data_table]
        .into_iter()
        .flatten()
        .collect();
    for f in &metadata {
        let Some(storage) = mapping.storage(&f.name).cloned() else {
            continue;
        };
        for table in &tables {
            let table_schema = schema.shared_table_field_schema(&storage, table);
            let spec = table_spec(&table_schema).map_err(CrudError::Invalid)?;
            let mut added = false;
            for (column, field_spec) in &spec.fields {
                if conn.field_exists(table, column).await? {
                    continue;
                }
                conn.add_field(table, column, field_spec, None).await?;
                added_columns.push(format!("{table}.{column}"));
                added = true;
            }
            if !added {
                continue;
            }
            for (name, columns) in &spec.indexes {
                conn.add_index(table, name, columns, &spec).await?;
            }
        }
    }
    if !added_columns.is_empty() {
        // `EntityDefinitionUpdateManager::installFieldStorageDefinition()`
        // clears the field definitions: the entity storages of this request
        // and the persistent `field_definitions:<type>` item read the
        // metadata fields from the new columns.
        crate::crud::invalidate(conn, &["entity_field_info"]).await?;
    }
    Ok(added_columns)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings(enabled: Option<Value>) -> PhpArray {
        let mut s = PhpArray::new();
        s.insert("target_entity_type_id", Value::str("media"));
        s.insert("target_bundle", Value::str("image"));
        if let Some(v) = enabled {
            let mut ct = PhpArray::new();
            ct.insert("enabled", v);
            let mut third = PhpArray::new();
            third.insert("content_translation", Value::Array(ct));
            s.insert("third_party_settings", Value::Array(third));
        }
        s
    }

    #[test]
    fn insert_and_update_hooks() {
        let name = "language.content_settings.media.image";
        let on = settings(Some(Value::Bool(true)));
        let off = settings(Some(Value::Bool(false)));
        let none = settings(None);
        // languageContentSettingsInsert().
        assert_eq!(
            enabled_entity_type(name, None, &on).as_deref(),
            Some("media")
        );
        assert_eq!(enabled_entity_type(name, None, &off), None);
        assert_eq!(enabled_entity_type(name, None, &none), None);
        // languageContentSettingsUpdate(): only a change to enabled.
        assert_eq!(
            enabled_entity_type(name, Some(&none), &on).as_deref(),
            Some("media")
        );
        assert_eq!(
            enabled_entity_type(name, Some(&off), &on).as_deref(),
            Some("media")
        );
        assert_eq!(enabled_entity_type(name, Some(&on), &on), None);
        assert_eq!(enabled_entity_type(name, Some(&on), &off), None);
        // Other config.
        assert_eq!(enabled_entity_type("node.type.article", None, &on), None);
    }
}
