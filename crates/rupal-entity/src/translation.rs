//! Content translation metadata fields:
//! the base fields that `content_translation` adds to a translatable entity
//! type (`ContentTranslationHooks::entityBaseFieldInfo()`,
//! `ContentTranslationHandler::getFieldDefinitions()`).
//!
//! PHP returns them while translation is enabled for a bundle of the entity
//! type or while they are installed; enabling translation installs them
//! (`installFieldStorageDefinitions()`), so this reads the installed field
//! storage definitions (`entity.definitions.installed` key/value rows) of a
//! PHP site, and on a site without those rows (a Rupal-installed site
//! gap 1) the columns that `installFieldStorageDefinitions()` added to the
//! data table.

use rupal_database::{Args, Connection, Value as DbValue};
use rupal_php_compat::{PhpArray, Value};

use crate::base_field::BaseFieldDefinition;
use crate::entity_type::EntityTypeDefinition;
use crate::sql::SqlStorageError;

/// The metadata fields that an entity type gets besides `source` and
/// `outdated`: `uid` (no translatable `uid` field of an `EntityOwnerInterface`
/// class), `status`, `created`, `changed` (no translatable field of that
/// name). From the base field definitions of Drupal 12.0.0-rc1 (checked on
/// PHP for node only).
fn extra_metadata_fields(entity_type: &str) -> &'static [&'static str] {
    match entity_type {
        "node" | "media" | "comment" => &[],
        "taxonomy_term" | "block_content" => &["uid", "created"],
        "menu_link_content" => &["uid", "status", "created"],
        "user" => &["uid", "status"],
        _ => &["uid", "status", "created", "changed"],
    }
}

/// `ContentTranslationHandler::getFieldDefinitions()` of an entity type, in
/// PHP order.
#[must_use]
pub fn metadata_fields(entity_type: &str) -> Vec<BaseFieldDefinition> {
    let item = |v: Value| {
        let mut i = PhpArray::new();
        i.insert("value", v);
        let mut l = PhpArray::new();
        l.push(Value::Array(i));
        l
    };
    let mut out = vec![
        BaseFieldDefinition::create("language")
            .name("content_translation_source")
            .label("Translation source")
            .description("The source language from which this translation was created.")
            .provider("content_translation")
            .default_value(item(Value::str("und")))
            .revisionable(true)
            .translatable(true),
        BaseFieldDefinition::create("boolean")
            .name("content_translation_outdated")
            .label("Translation outdated")
            .description("A boolean indicating whether this translation needs to be updated.")
            .provider("content_translation")
            .default_value(item(Value::Bool(false)))
            .revisionable(true)
            .translatable(true),
    ];
    for extra in extra_metadata_fields(entity_type) {
        out.push(match *extra {
            "uid" => BaseFieldDefinition::create("entity_reference")
                .name("content_translation_uid")
                .label("Translation author")
                .description("The author of this translation.")
                .provider("content_translation")
                .setting("target_type", Value::str("user"))
                .setting("handler", Value::str("default"))
                .default_value_callback(
                    "Drupal\\content_translation\\ContentTranslationHandler::getDefaultOwnerId",
                )
                .revisionable(true)
                .translatable(true),
            "status" => BaseFieldDefinition::create("boolean")
                .name("content_translation_status")
                .label("Translation status")
                .description(
                    "A boolean indicating whether the translation is visible to non-translators.",
                )
                .provider("content_translation")
                .default_value(item(Value::Bool(true)))
                .revisionable(true)
                .translatable(true),
            "created" => BaseFieldDefinition::create("created")
                .name("content_translation_created")
                .label("Translation created time")
                .description("The Unix timestamp when the translation was created.")
                .provider("content_translation")
                .revisionable(true)
                .translatable(true),
            _ => BaseFieldDefinition::create("changed")
                .name("content_translation_changed")
                .label("Translation changed time")
                .description("The Unix timestamp when the translation was most recently saved.")
                .provider("content_translation")
                .revisionable(true)
                .translatable(true),
        });
    }
    out
}

/// The metadata fields of `entity_type` on the site of `conn`: those of
/// [`metadata_fields`] whose storage is installed (empty for an entity type
/// that is not translatable or where translation was never enabled).
///
/// The installed storage definitions are the `entity.definitions.installed`
/// row `<type>.field_storage_definitions` (PHP's serialized row, or the
/// importer's JSON row). A Rupal-installed site has no such row (gap
/// 1); there the installed state is the data table's columns, which
/// `rupal_field::content_translation::install_field_storage_definitions()`
/// adds exactly when PHP installs the definitions.
///
/// # Errors
///
/// A database error.
pub async fn metadata_field_definitions(
    conn: &Connection,
    entity_type: &EntityTypeDefinition,
) -> Result<Vec<BaseFieldDefinition>, SqlStorageError> {
    if !entity_type.translatable {
        return Ok(Vec::new());
    }
    let mut args = Args::new();
    args.add(
        ":name",
        format!("{}.field_storage_definitions", entity_type.id),
    );
    let rows = conn
        .fetch_all(
            "SELECT value FROM {key_value} WHERE collection = 'entity.definitions.installed' AND name = :name",
            &args,
        )
        .await?;
    let Some(installed) = rows.first().and_then(|r| r.get("value")).map(|v| match v {
        DbValue::Bytes(b) => String::from_utf8_lossy(b).into_owned(),
        v => v.to_php_string().unwrap_or_default(),
    }) else {
        return installed_columns(conn, entity_type).await;
    };
    let json = installed_json_field_names(installed.as_bytes());
    Ok(metadata_fields(entity_type.id)
        .into_iter()
        .filter(|f| match &json {
            Some(names) => names.contains(&f.name),
            None => installed.contains(&format!("s:{}:\"{}\";", f.name.len(), f.name)),
        })
        .collect())
}

/// The metadata fields of a site without `entity.definitions.installed`
/// rows: all of [`metadata_fields`] when the data table of `entity_type`
/// has the `content_translation_source` column, else none (one statement).
/// `entityBaseFieldInfo()` returns all definitions when any is installed,
/// and `installFieldStorageDefinitions()` installs them together.
async fn installed_columns(
    conn: &Connection,
    entity_type: &EntityTypeDefinition,
) -> Result<Vec<BaseFieldDefinition>, SqlStorageError> {
    let Some(table) = entity_type.data_table else {
        return Ok(Vec::new());
    };
    if conn
        .field_exists(table, "content_translation_source")
        .await?
    {
        Ok(metadata_fields(entity_type.id))
    } else {
        Ok(Vec::new())
    }
}

/// The field names of an `entity.definitions.installed`
/// `<type>.field_storage_definitions` row that the PHP site importer stored
/// as JSON (`{"rupal_installed_definition": 1, "field_storage_definitions":
/// [{"field_name": ...}]}`). `None`
/// for PHP's serialized row.
fn installed_json_field_names(bytes: &[u8]) -> Option<Vec<String>> {
    let serde_json::Value::Object(o) = serde_json::from_slice::<serde_json::Value>(bytes).ok()?
    else {
        return None;
    };
    Some(
        o.get("field_storage_definitions")
            .and_then(serde_json::Value::as_array)
            .map(|list| {
                list.iter()
                    .filter_map(|f| f.get("field_name").and_then(serde_json::Value::as_str))
                    .map(str::to_owned)
                    .collect()
            })
            .unwrap_or_default(),
    )
}

/// What the content translation access checks, the overview and the page
/// attachments need to know about one stored entity.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TranslationInfo {
    /// `bundle()`.
    pub bundle: String,
    /// The langcode of the default translation.
    pub default_langcode: String,
    /// `getTranslationLanguages()`: the default translation first, then the
    /// others in langcode order.
    pub langcodes: Vec<String>,
    /// Translation is enabled for the bundle (`language.content_settings.*`
    /// third party setting `content_translation.enabled`).
    pub enabled: bool,
    /// The configurable languages of the site (not locked), in
    /// `language.entity.*` weight order.
    pub languages: Vec<String>,
}

impl TranslationInfo {
    /// `ContentEntityBase::isTranslatable()`: the bundle is translatable,
    /// the default translation's language is not locked and the site is
    /// multilingual.
    #[must_use]
    pub fn is_translatable(&self) -> bool {
        self.enabled
            && !matches!(self.default_langcode.as_str(), "und" | "zxx")
            && self.languages.len() > 1
    }
}

fn row_bytes(v: Option<&DbValue>) -> Vec<u8> {
    match v {
        Some(DbValue::Bytes(b)) => b.clone(),
        Some(v) => v.to_php_string().unwrap_or_default().into_bytes(),
        None => Vec::new(),
    }
}

async fn config_data(conn: &Connection, name: &str) -> Result<Option<Value>, SqlStorageError> {
    let mut args = Args::new();
    args.add(":name", name);
    let rows = conn
        .fetch_all(
            "SELECT data FROM {config} WHERE collection = '' AND name = :name",
            &args,
        )
        .await?;
    Ok(rows
        .first()
        .and_then(|r| rupal_php_compat::unserialize(&row_bytes(r.get("data"))).ok()))
}

/// `ContentTranslationManager::isEnabled($entity_type, $bundle)`.
///
/// # Errors
///
/// A database error.
pub async fn is_enabled(
    conn: &Connection,
    entity_type: &str,
    bundle: &str,
) -> Result<bool, SqlStorageError> {
    let data = config_data(
        conn,
        &format!("language.content_settings.{entity_type}.{bundle}"),
    )
    .await?;
    Ok(data
        .as_ref()
        .and_then(|d| d.get("third_party_settings"))
        .and_then(|t| t.get("content_translation"))
        .and_then(|c| c.get("enabled"))
        .is_some_and(|v| matches!(v, Value::Bool(true) | Value::Int(1))))
}

/// The configurable languages of the site (`getLanguages()` without the
/// locked ones), in weight, then name order: (langcode, name).
///
/// # Errors
///
/// A database error.
pub async fn configurable_languages(
    conn: &Connection,
) -> Result<Vec<(String, String)>, SqlStorageError> {
    let rows = conn
        .fetch_all(
            "SELECT data FROM {config} WHERE collection = '' AND name LIKE 'language.entity.%'",
            &Args::new(),
        )
        .await?;
    let mut out: Vec<(i64, String, String)> = Vec::new();
    for row in rows {
        let Ok(d) = rupal_php_compat::unserialize(&row_bytes(row.get("data"))) else {
            continue;
        };
        if d.get("locked")
            .is_some_and(|v| matches!(v, Value::Bool(true) | Value::Int(1)))
        {
            continue;
        }
        let id = d
            .get("id")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned();
        let label = d
            .get("label")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned();
        let weight = d.get("weight").and_then(Value::as_int).unwrap_or(0);
        out.push((weight, label, id));
    }
    out.sort();
    Ok(out.into_iter().map(|(_, label, id)| (id, label)).collect())
}

/// The [`TranslationInfo`] of a stored entity of a translatable entity type
/// with a data table; `None` when it does not exist.
///
/// # Errors
///
/// A database error.
pub async fn translation_info(
    conn: &Connection,
    entity_type: &EntityTypeDefinition,
    id: i64,
) -> Result<Option<TranslationInfo>, SqlStorageError> {
    let (Some(table), Some(id_key), Some(lc_key), Some(default_key)) = (
        entity_type.data_table,
        entity_type.key("id"),
        entity_type.key("langcode"),
        entity_type.key("default_langcode"),
    ) else {
        return Ok(None);
    };
    let bundle_key = entity_type.key("bundle");
    let mut args = Args::new();
    args.add(":id", id);
    let bundle_column = bundle_key
        .map(|b| format!(", \"{b}\" AS b"))
        .unwrap_or_default();
    let rows = conn
        .fetch_all(
            &format!(
                "SELECT \"{lc_key}\" AS lc, \"{default_key}\" AS d{bundle_column} FROM {{{table}}} WHERE \"{id_key}\" = :id"
            ),
            &args,
        )
        .await?;
    if rows.is_empty() {
        return Ok(None);
    }
    let mut default_langcode = String::new();
    let mut others = Vec::new();
    let mut bundle = entity_type.id.to_owned();
    for r in &rows {
        let text = |k: &str| {
            r.get(k)
                .and_then(DbValue::to_php_string)
                .unwrap_or_default()
        };
        if bundle_key.is_some() {
            bundle = text("b");
        }
        if text("d") == "1" {
            default_langcode = text("lc");
        } else {
            others.push(text("lc"));
        }
    }
    others.sort();
    let mut langcodes = vec![default_langcode.clone()];
    langcodes.extend(others);
    let enabled = is_enabled(conn, entity_type.id, &bundle).await?;
    let languages = configurable_languages(conn)
        .await?
        .into_iter()
        .map(|(id, _)| id)
        .collect();
    Ok(Some(TranslationInfo {
        bundle,
        default_langcode,
        langcodes,
        enabled,
        languages,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// the importer's JSON row gives the field names; PHP's
    /// serialized row falls back to the substring search.
    #[test]
    fn installed_field_names_of_the_imported_json_row() {
        let json = br#"{"rupal_installed_definition":1,"field_storage_definitions":[{"kind":"base","field_name":"nid"},{"field_name":"content_translation_source"}]}"#;
        assert_eq!(
            installed_json_field_names(json),
            Some(vec!["nid".into(), "content_translation_source".into()])
        );
        assert_eq!(
            installed_json_field_names(b"a:1:{s:3:\"nid\";O:8:\"stdClass\":0:{}}"),
            None
        );
    }

    #[test]
    fn node_has_source_and_outdated_only() {
        let names: Vec<String> = metadata_fields("node")
            .into_iter()
            .map(|f| f.name)
            .collect();
        assert_eq!(
            names,
            ["content_translation_source", "content_translation_outdated"]
        );
        let term: Vec<String> = metadata_fields("taxonomy_term")
            .into_iter()
            .map(|f| f.name)
            .collect();
        assert_eq!(term.len(), 4);
    }
}
