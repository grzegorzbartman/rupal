//! Deleted fields that hold data and their purge: `DeletedFieldsRepository` (`state` `field.field.deleted`,
//! `field.storage.deleted`), the delete steps of `FieldConfig` and
//! `FieldStorageConfig` (`preDelete()` keeps a definition with data,
//! `onFieldDefinitionDelete()`/`onFieldStorageDefinitionDelete()` mark the
//! rows `deleted = 1` and rename the tables of a storage with data to
//! `field_deleted_data_<hash>`/`field_deleted_revision_<hash>`), and
//! `FieldPurger::purgeBatch()` with `SqlContentEntityStorage::
//! readFieldItemsToPurge()`, `purgeFieldItems()` and `finalizePurge()`.
//!
//! The two `state` rows are Rupal's (Rust format, JSON,
//! `docs/guides/data-formats.md`): each entry is the config data of the
//! deleted field or storage with `deleted: true`, keyed by its UUID like
//! PHP's arrays of objects. Rows that PHP wrote (serialized `FieldConfig` and
//! `FieldStorageConfig` objects, an imported site) are read: their
//! properties are the config keys. The next write stores JSON.

use rupal_database::Connection;
use rupal_php_compat::{ClassAllowlist, UnserializeOptions};
use rupal_php_compat::{PhpArray, Value};

use crate::crud::{CrudError, Result, storage_schema_rows};
use crate::definitions::key_text;

/// `state` key of the deleted fields (`FieldConfig`).
pub const FIELDS: &str = "field.field.deleted";
/// `state` key of the deleted field storages (`FieldStorageConfig`).
pub const STORAGES: &str = "field.storage.deleted";

/// The classes of PHP's rows of the two keys.
const CLASSES: [&str; 2] = [
    "Drupal\\field\\Entity\\FieldConfig",
    "Drupal\\field\\Entity\\FieldStorageConfig",
];

fn invalid(m: impl Into<String>) -> CrudError {
    CrudError::Invalid(m.into())
}

fn s(data: &PhpArray, key: &str) -> String {
    data.get(key)
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned()
}

/// A PHP object of the repository as its config-like properties (the
/// visibility mangling removed), recursively.
fn object_to_array(v: Value) -> Value {
    match v {
        Value::Object(o) => {
            let mut out = PhpArray::new();
            for (k, x) in o.props.iter() {
                let name = key_text(k);
                let name = match name.strip_prefix('\0') {
                    Some(rest) => rest.split_once('\0').map_or(rest, |(_, n)| n).to_owned(),
                    None => name,
                };
                out.insert(name.as_str(), object_to_array(x.clone()));
            }
            Value::Array(out)
        }
        Value::Array(a) => {
            let mut out = PhpArray::new();
            for (k, x) in a.iter() {
                out.insert(k.clone(), object_to_array(x.clone()));
            }
            Value::Array(out)
        }
        other => other,
    }
}

/// `$state->get($key, [])`: the entries by UUID.
///
/// # Errors
///
/// A database error, or a row that is neither JSON nor PHP data of the
/// repository's classes.
pub async fn read(conn: &Connection, key: &str) -> Result<PhpArray> {
    let Ok(row) = conn
        .fetch_field(
            "SELECT [value] FROM {key_value} WHERE [collection] = 'state' AND [name] = :n",
            &rupal_database::args![":n" => key],
        )
        .await
    else {
        return Ok(PhpArray::new());
    };
    let bytes = match row {
        Some(rupal_database::Value::Bytes(b)) => b,
        Some(rupal_database::Value::Str(t)) => t.into_bytes(),
        _ => return Ok(PhpArray::new()),
    };
    let opts = UnserializeOptions {
        allowlist: ClassAllowlist::new(CLASSES),
        ..UnserializeOptions::default()
    };
    let value = match rupal_php_compat::unserialize_with(&bytes, &opts) {
        Ok(v) => object_to_array(v),
        Err(_) => {
            let json: serde_json::Value =
                serde_json::from_slice(&bytes).map_err(|e| invalid(format!("state {key}: {e}")))?;
            rupal_keyvalue::json_to_php(&json)
        }
    };
    Ok(match value {
        Value::Array(a) => a,
        _ => PhpArray::new(),
    })
}

/// `$state->set($key, $entries)` in Rust format (JSON).
async fn write(conn: &Connection, key: &str, entries: &PhpArray) -> Result<()> {
    let json = rupal_keyvalue::php_to_json(&Value::Array(entries.clone()))
        .ok_or_else(|| invalid(format!("state {key}: not JSON")))?;
    let bytes = serde_json::to_vec(&json).map_err(|e| invalid(e.to_string()))?;
    let mut q = conn.upsert("key_value");
    q.keys(&["collection", "name"]);
    q.fields(&["collection", "name", "value"]);
    q.values(vec![
        rupal_database::Value::from("state"),
        rupal_database::Value::from(key),
        rupal_database::Value::Bytes(bytes),
    ]);
    conn.execute_upsert(&q).await?;
    Ok(())
}

/// `addFieldDefinition()`/`addFieldStorageDefinition()`.
async fn add(conn: &Connection, key: &str, data: &PhpArray) -> Result<()> {
    let mut entries = read(conn, key).await?;
    let mut data = data.clone();
    data.insert("deleted", Value::Bool(true));
    entries.insert(s(&data, "uuid").as_str(), Value::Array(data));
    write(conn, key, &entries).await
}

/// `removeFieldDefinition()`/`removeFieldStorageDefinition()`.
async fn remove(conn: &Connection, key: &str, uuid: &str) -> Result<()> {
    let mut entries = read(conn, key).await?;
    entries.remove(uuid);
    write(conn, key, &entries).await
}

/// The dedicated data and revision table names of a storage
/// (`getDedicatedDataTableName($storage, $is_deleted)`): the live names, or
/// `field_deleted_data_` + the first 10 hex characters of the SHA-256 of the
/// storage UUID.
///
/// # Errors
///
/// An unknown entity or field type.
pub fn table_names(storage: &PhpArray, deleted: bool) -> Result<(String, Option<String>)> {
    let live = storage_schema_rows(storage)?;
    let mut names = live.into_iter().map(|(t, _)| t);
    let data = names.next().ok_or_else(|| invalid("no dedicated table"))?;
    let revision = names.next();
    if !deleted {
        return Ok((data, revision));
    }
    let hash = rupal_component::crypt::sha256_hex(s(storage, "uuid").as_bytes());
    let hash = hash.get(..10).unwrap_or(&hash);
    Ok((
        format!("field_deleted_data_{hash}"),
        revision.map(|_| format!("field_deleted_revision_{hash}")),
    ))
}

fn is_deleted(storage: &PhpArray) -> bool {
    matches!(
        storage.get("deleted"),
        Some(Value::Bool(true) | Value::Int(1))
    )
}

/// `countFieldData($storage, TRUE)`: the dedicated tables of the storage
/// (the renamed ones of a deleted storage) have a row.
///
/// # Errors
///
/// A database error, or an unknown entity or field type.
pub async fn has_field_data(conn: &Connection, storage: &PhpArray) -> Result<bool> {
    Ok(count_field_data(conn, storage).await? > 0)
}

/// `countFieldData($storage)`: the number of entities with data in the
/// revision table (revisionable types) or the data table.
///
/// # Errors
///
/// A database error, or an unknown entity or field type.
pub async fn count_field_data(conn: &Connection, storage: &PhpArray) -> Result<i64> {
    let (data, revision) = table_names(storage, is_deleted(storage))?;
    let table = revision.unwrap_or(data);
    if !conn.table_exists(&table).await? {
        return Ok(0);
    }
    Ok(conn
        .fetch_field(
            &format!("SELECT COUNT(DISTINCT [entity_id]) FROM {{{table}}}"),
            &rupal_database::Args::new(),
        )
        .await?
        .and_then(|v| v.as_i64())
        .unwrap_or(0))
}

/// `FieldConfig::preDelete()`: a field whose storage has data goes to the
/// repository (a copy with `deleted = TRUE`). Returns whether it did.
///
/// # Errors
///
/// A database error, or an unknown entity or field type.
pub async fn field_pre_delete(
    conn: &Connection,
    field: &PhpArray,
    storage: &PhpArray,
) -> Result<bool> {
    if is_deleted(field) || !has_field_data(conn, storage).await? {
        return Ok(false);
    }
    add(conn, FIELDS, field).await?;
    Ok(true)
}

/// The `onFieldDefinitionDelete()` part of `FieldConfigBase::postDelete()`:
/// the field's rows in the dedicated tables are marked `deleted = 1`.
///
/// # Errors
///
/// A database error, or an unknown entity or field type.
pub async fn field_post_delete(
    conn: &Connection,
    field: &PhpArray,
    storage: &PhpArray,
) -> Result<()> {
    if is_deleted(field) {
        return Ok(());
    }
    let (data, revision) = table_names(storage, false)?;
    for table in std::iter::once(data).chain(revision) {
        if !conn.table_exists(&table).await? {
            continue;
        }
        let mut q = conn.update(&table);
        q.fields([("deleted", rupal_database::Value::Int(1))]);
        q.condition("bundle", s(field, "bundle").as_str(), "=");
        conn.execute_update(&q).await?;
    }
    Ok(())
}

/// `FieldStorageConfig::preDelete()`: a storage with data goes to the
/// repository. Returns whether it did.
///
/// # Errors
///
/// A database error, or an unknown entity or field type.
pub async fn storage_pre_delete(conn: &Connection, storage: &PhpArray) -> Result<bool> {
    if is_deleted(storage) || !has_field_data(conn, storage).await? {
        return Ok(false);
    }
    add(conn, STORAGES, storage).await?;
    Ok(true)
}

/// `FieldStorageConfig::postDelete()`: `onFieldStorageDefinitionDelete()`
/// of `SqlContentEntityStorage` (all rows `deleted = 1`) and of the storage
/// schema: without data the tables and the `entity.storage_schema.sql` row
/// go; with data the tables get their deleted names (the schema row stays
/// until `finalizePurge()`).
///
/// # Errors
///
/// A database error, or an unknown entity or field type.
pub async fn storage_post_delete(conn: &Connection, storage: &PhpArray) -> Result<()> {
    if is_deleted(storage) {
        return Ok(());
    }
    let (data, revision) = table_names(storage, false)?;
    for table in std::iter::once(data.clone()).chain(revision.clone()) {
        if conn.table_exists(&table).await? {
            let mut q = conn.update(&table);
            q.fields([("deleted", rupal_database::Value::Int(1))]);
            conn.execute_update(&q).await?;
        }
    }
    if !has_field_data(conn, storage).await? {
        return crate::crud::drop_field_storage_tables(conn, storage).await;
    }
    let (deleted_data, deleted_revision) = table_names(storage, true)?;
    conn.rename_table(&data, &deleted_data).await?;
    if let (Some(from), Some(to)) = (revision, deleted_revision) {
        conn.rename_table(&from, &to).await?;
    }
    Ok(())
}

/// The storage of a deleted field (`FieldConfig::getFieldStorageDefinition()`
/// of a deleted field): the active storage of the field name, else the
/// deleted storage of that name (PHP matches the name only; this also
/// matches the entity type), with whether it is deleted.
async fn storage_of(
    conn: &Connection,
    field: &PhpArray,
    deleted_storages: &PhpArray,
) -> Result<PhpArray> {
    let (et, name) = (s(field, "entity_type"), s(field, "field_name"));
    if let Some(active) =
        crate::crud::read_config(conn, &format!("field.storage.{et}.{name}")).await?
    {
        return Ok(active);
    }
    deleted_storages
        .iter()
        .filter_map(|(_, v)| match v {
            Value::Array(a) if s(a, "field_name") == name && s(a, "entity_type") == et => Some(a),
            _ => None,
        })
        .last()
        .cloned()
        .ok_or_else(|| {
            invalid(format!(
                "Attempted to create, modify or delete an instance of field with name {name} on entity type {et} when the field storage does not exist."
            ))
        })
}

/// A log message of the purge (channel `field`, level warning).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PurgeWarning {
    /// The message with placeholders.
    pub message: &'static str,
    /// The placeholders and their values.
    pub args: Vec<(&'static str, String)>,
}

/// What one [`purge_batch`] did.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PurgeReport {
    /// Entity revisions whose field items were purged.
    pub purged_items: i64,
    /// UUIDs of the field definitions removed from the repository.
    pub purged_fields: Vec<String>,
    /// UUIDs of the storages removed (`finalizePurge()`: tables dropped).
    pub purged_storages: Vec<String>,
    /// `FieldPurger`'s warnings about unknown entity types.
    pub warnings: Vec<PurgeWarning>,
}

/// The batch size of cron and of `ConfigImporterFieldPurger`:
/// `field.settings:purge_batch_size` when set (deprecated config), else
/// `$settings['field_purge_batch_size']` (`setting`), else 50.
///
/// # Errors
///
/// A config error.
pub async fn batch_size(conn: &Connection, setting: Option<i64>) -> Result<i64> {
    let configured = crate::crud::read_config(conn, "field.settings")
        .await?
        .and_then(|c| c.get("purge_batch_size").cloned())
        .and_then(|v| match v {
            Value::Int(i) => Some(i),
            Value::String(b) => String::from_utf8_lossy(&b).trim().parse().ok(),
            _ => None,
        })
        .filter(|n| *n != 0);
    Ok(configured.or(setting).unwrap_or(50))
}

/// `FieldPurger::purgeBatch($batch_size, $field_storage_unique_id)`.
///
/// # Errors
///
/// A database error, a deleted field without a storage (PHP's
/// `FieldException`), or `file.settings:make_unused_managed_files_temporary`
/// with a file field (not ported).
pub async fn purge_batch(
    conn: &Connection,
    batch_size: i64,
    storage_uuid: Option<&str>,
) -> Result<PurgeReport> {
    let mut report = PurgeReport::default();
    let mut remaining = batch_size;
    let fields = read(conn, FIELDS).await?;
    let storages = read(conn, STORAGES).await?;
    for (_, field) in fields.iter() {
        let Value::Array(field) = field else { continue };
        let storage = storage_of(conn, field, &storages).await?;
        if storage_uuid.is_some_and(|u| u != s(&storage, "uuid")) {
            continue;
        }
        let et = s(field, "entity_type");
        if rupal_entity::entity_type::entity_type(&et).is_none() {
            report.warnings.push(PurgeWarning {
                message: "Cannot remove field @field_name because the entity type is unknown: %entity_type_id",
                args: vec![
                    ("@field_name", s(field, "field_name")),
                    ("%entity_type_id", et),
                ],
            });
            continue;
        }
        let count = purge_field_data(conn, field, &storage, remaining).await?;
        report.purged_items += count;
        if count < remaining || count == 0 {
            // purgeFieldDefinition(); hook_field_purge_field() has no core
            // implementation.
            remove(conn, FIELDS, &s(field, "uuid")).await?;
            report.purged_fields.push(s(field, "uuid"));
        }
        remaining -= count;
        if remaining == 0 {
            break;
        }
    }
    for (_, storage) in read(conn, STORAGES).await?.iter() {
        let Value::Array(storage) = storage else {
            continue;
        };
        let uuid = s(storage, "uuid");
        if storage_uuid.is_some_and(|u| u != uuid) {
            continue;
        }
        let et = s(storage, "entity_type");
        if rupal_entity::entity_type::entity_type(&et).is_none() {
            report.warnings.push(PurgeWarning {
                message: "Cannot remove field_storage @field_storage_name because the entity type is unknown: %storage_entity_type_id",
                args: vec![
                    ("@field_storage_name", s(storage, "field_name")),
                    ("%storage_entity_type_id", et),
                ],
            });
            continue;
        }
        let pending = read(conn, FIELDS).await?;
        let storages_now = read(conn, STORAGES).await?;
        let mut has_fields = false;
        for (_, f) in pending.iter() {
            if let Value::Array(f) = f
                && s(&storage_of(conn, f, &storages_now).await?, "uuid") == uuid
            {
                has_fields = true;
            }
        }
        if has_fields {
            continue;
        }
        // purgeFieldStorageDefinition(): the repository, then
        // finalizePurge() (deleteDedicatedTableSchema() of the deleted
        // storage: the renamed tables and the schema row).
        remove(conn, STORAGES, &uuid).await?;
        let (data, revision) = table_names(storage, true)?;
        for table in std::iter::once(data).chain(revision) {
            if conn.table_exists(&table).await? {
                conn.drop_table(&table).await?;
            }
        }
        let mut q = conn.delete("key_value");
        q.condition("collection", "entity.storage_schema.sql", "=");
        q.condition(
            "name",
            format!("{et}.field_schema_data.{}", s(storage, "field_name")).as_str(),
            "=",
        );
        conn.execute_delete(&q).await?;
        report.purged_storages.push(uuid);
    }
    Ok(report)
}

/// `ContentEntityStorageBase::purgeFieldData()`: the items of at most
/// `batch_size` entities of the field's bundle (`readFieldItemsToPurge()`,
/// grouped by revision ID), each `$items->delete()` (the file usage of file
/// and image items) and `purgeFieldItems()`. Returns the number of item
/// lists (revisions).
async fn purge_field_data(
    conn: &Connection,
    field: &PhpArray,
    storage: &PhpArray,
    batch_size: i64,
) -> Result<i64> {
    let deleted_storage = is_deleted(storage);
    let (data, revision) = table_names(storage, deleted_storage)?;
    if !conn.table_exists(&data).await? {
        return Ok(0);
    }
    let et = s(field, "entity_type");
    let field_name = s(storage, "field_name");
    let file_items = matches!(s(storage, "type").as_str(), "file" | "image");
    if file_items
        && crate::crud::read_config(conn, "file.settings")
            .await?
            .and_then(|c| c.get("make_unused_managed_files_temporary").cloned())
            .is_some_and(|v| matches!(v, Value::Bool(true) | Value::Int(1)))
    {
        return Err(invalid(
            "the purge of file items with file.settings:make_unused_managed_files_temporary is not ported",
        ));
    }
    // The entity query of readFieldItemsToPurge() (its OR group of the
    // column conditions is built but never added).
    let entity_ids = conn
        .fetch_all(
            &format!(
                "SELECT DISTINCT [entity_id] FROM {{{data}}} WHERE [bundle] = :bundle LIMIT {}",
                batch_size.max(0)
            ),
            &rupal_database::args![":bundle" => s(field, "bundle").as_str()],
        )
        .await?;
    // Revision IDs in the order of the item rows, with their entity ID and
    // the file IDs of their items.
    let mut revisions: Vec<(i64, String, Vec<i64>)> = Vec::new();
    for row in &entity_ids {
        let Some(id) = row.get("entity_id").cloned() else {
            continue;
        };
        let items = conn
            .fetch_all(
                &format!(
                    "SELECT * FROM {{{data}}} WHERE [entity_id] = :id AND [deleted] = 1 ORDER BY [delta]"
                ),
                &rupal_database::args![":id" => id],
            )
            .await?;
        for item in &items {
            let rid = item
                .get("revision_id")
                .and_then(|v| v.as_i64())
                .unwrap_or(0);
            let entity_id = item
                .get("entity_id")
                .and_then(|v| v.to_php_string())
                .unwrap_or_default();
            let fid = item
                .get(&format!("{field_name}_target_id"))
                .and_then(|v| v.as_i64());
            match revisions.iter_mut().find(|(r, _, _)| *r == rid) {
                Some((_, _, fids)) => fids.extend(fid),
                None => revisions.push((rid, entity_id, fid.into_iter().collect())),
            }
        }
    }
    for (rid, entity_id, fids) in &revisions {
        if file_items {
            // FileFieldItemList::delete() of the stub entity (the default
            // translation): every usage of the entity goes
            // (`DatabaseFileUsageBackend::delete()` with count 0).
            for fid in fids {
                let mut q = conn.delete("file_usage");
                q.condition("module", "file", "=");
                q.condition("fid", *fid, "=");
                q.condition("type", et.as_str(), "=");
                q.condition("id", entity_id.as_str(), "=");
                conn.execute_delete(&q).await?;
            }
        }
        for table in std::iter::once(&data).chain(revision.as_ref()) {
            let mut q = conn.delete(table);
            q.condition("revision_id", *rid, "=");
            q.condition("deleted", 1, "=");
            conn.execute_delete(&q).await?;
        }
    }
    Ok(i64::try_from(revisions.len()).unwrap_or(i64::MAX))
}
