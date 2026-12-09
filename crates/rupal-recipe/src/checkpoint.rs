//! The config checkpoint of `drush recipe` (`CheckpointStorage::checkpoint()`,
//! `LinearHistory`), kept in PHP's format: the state `config.checkpoints`
//! (an array of `Checkpoint` objects) and one key/value collection
//! `config.checkpoint.<id>` with the original data of each config object that
//! the run changed (`FALSE` for a new one).
//!
//! PHP records the original data from the config save and delete events.
//! Rupal compares a snapshot of the config table taken when the checkpoint
//! is made with the table after the run ([`record`]): the same entries,
//! except for an object changed and changed back, or created and deleted,
//! within one run (PHP records those, Rupal does not).

use indexmap::IndexMap;
use rupal_config::DatabaseStorage;
use rupal_database::{Connection, Value as DbValue};
use rupal_installer::keyvalue::KeyValueWriter;
use rupal_php_compat::{ArrayKey, ClassName, PhpArray, PhpObject, Value};
use rupal_php_compat::{ClassAllowlist, UnserializeOptions};

use crate::{RecipeError, Result};

const CHECKPOINT_CLASS: &str = "Drupal\\Core\\Config\\Checkpoint\\Checkpoint";
const STATE_KEY: &str = "config.checkpoints";
const PREFIX: &str = "config.checkpoint.";
const COLLECTIONS_KEY: &str = "collections";

/// The raw config rows: collection → name → serialized data.
pub type Snapshot = IndexMap<String, IndexMap<String, Vec<u8>>>;

/// Reads every config row.
///
/// # Errors
///
/// A database error.
pub async fn snapshot(conn: &Connection) -> Result<Snapshot> {
    let storage = DatabaseStorage::without_caches(conn);
    let mut out = Snapshot::new();
    let mut collections = vec![String::new()];
    collections.extend(storage.all_collection_names().await?);
    for c in collections {
        let mut rows = IndexMap::new();
        for name in storage.list_all(&c, "").await? {
            if let Some(raw) = storage.read_raw(&c, &name).await? {
                rows.insert(name, raw);
            }
        }
        out.insert(c, rows);
    }
    Ok(out)
}

async fn read_checkpoints(conn: &Connection) -> Result<PhpArray> {
    let mut args = rupal_database::Args::new();
    args.add(":c", "state");
    args.add(":n", STATE_KEY);
    let v = conn
        .fetch_field(
            "SELECT value FROM {key_value} WHERE collection = :c AND name = :n",
            &args,
        )
        .await?;
    let bytes = match v {
        Some(DbValue::Bytes(b)) => b,
        Some(DbValue::Str(s)) => s.into_bytes(),
        _ => return Ok(PhpArray::new()),
    };
    let opts = UnserializeOptions {
        allowlist: ClassAllowlist::new([CHECKPOINT_CLASS]),
        ..UnserializeOptions::default()
    };
    match rupal_php_compat::unserialize_with(&bytes, &opts) {
        Ok(Value::Array(a)) => Ok(a),
        Ok(_) => Ok(PhpArray::new()),
        Err(e) => Err(RecipeError::Data(format!("state {STATE_KEY}: {e}"))),
    }
}

fn key_value_collection(id: &str, collection: &str) -> String {
    if collection.is_empty() {
        format!("{PREFIX}{id}")
    } else {
        format!("{PREFIX}{collection}.{id}")
    }
}

/// `CheckpointStorage::checkpoint($label)`: a new checkpoint, unless the
/// active one has no data (then the active one stays). Returns the ID of the
/// active checkpoint.
///
/// # Errors
///
/// A database error, a state value that does not unserialize.
pub async fn checkpoint(conn: &Connection, label: &str, now: i64) -> Result<String> {
    let mut checkpoints = read_checkpoints(conn).await?;
    let kv = KeyValueWriter::new(conn);
    let active = checkpoints.iter().last().and_then(|(_, v)| match v {
        Value::Object(o) => Some((
            o.prop("id")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned(),
            o.prop("parent").and_then(Value::as_str).map(str::to_owned),
        )),
        _ => None,
    });
    let id = match &active {
        None => {
            let seed = format!("{now}{}", rupal_component::crypt::random_bytes_base64(32));
            sha_hex(&seed)
        }
        Some((active_id, parent)) => {
            // getAllCollectionNames() + the default collection.
            let mut collections: Vec<String> = match kv
                .get(&key_value_collection(active_id, ""), COLLECTIONS_KEY)
                .await?
            {
                Some(Value::Array(a)) => a
                    .iter()
                    .filter_map(|(_, v)| v.as_str().map(str::to_owned))
                    .collect(),
                _ => Vec::new(),
            };
            collections.push(String::new());
            let mut data = String::new();
            for c in &collections {
                let names = kv.names(&key_value_collection(active_id, c)).await?;
                for n in names.iter().filter(|n| *n != COLLECTIONS_KEY) {
                    data.push_str(c);
                    data.push('\0');
                    data.push_str(n);
                    data.push('\0');
                }
            }
            if data.is_empty() {
                return Ok(active_id.clone());
            }
            sha_hex(&format!("{}{data}", parent.clone().unwrap_or_default()))
        }
    };
    let mut props = PhpArray::new();
    props.insert("id", Value::str(&id));
    props.insert("label", Value::str(label));
    props.insert("timestamp", Value::Int(now));
    props.insert(
        "parent",
        active.map_or(Value::Null, |(a, _)| Value::str(&a)),
    );
    checkpoints.insert(
        ArrayKey::php(id.as_bytes()),
        Value::Object(PhpObject {
            class: ClassName::new(CHECKPOINT_CLASS),
            props,
        }),
    );
    kv.set("state", STATE_KEY, &Value::Array(checkpoints))
        .await?;
    Ok(id)
}

/// A 40 hex digit ID (PHP: `sha1()`; the ID is not PHP's, which is random
/// for the first checkpoint and hashes the previous one's data after that).
fn sha_hex(seed: &str) -> String {
    rupal_component::crypt::sha256_hex(seed.as_bytes())
        .chars()
        .take(40)
        .collect()
}

/// `CheckpointStorage::onConfigSaveAndDelete()` for every config object that
/// differs between `before` and the current table: its original data (or
/// `FALSE` when it is new), unless the checkpoint has an entry already.
///
/// # Errors
///
/// A database error, a config row that does not unserialize.
pub async fn record(conn: &Connection, id: &str, before: &Snapshot) -> Result<()> {
    let after = snapshot(conn).await?;
    let kv = KeyValueWriter::new(conn);
    let empty = IndexMap::new();
    let mut collections: Vec<&String> = before.keys().collect();
    for c in after.keys() {
        if !collections.contains(&c) {
            collections.push(c);
        }
    }
    for c in collections {
        let old = before.get(c).unwrap_or(&empty);
        let new = after.get(c).unwrap_or(&empty);
        let mut changed: Vec<(&String, Option<&Vec<u8>>)> = Vec::new();
        for (name, data) in new {
            if old.get(name) != Some(data) {
                changed.push((name, old.get(name)));
            }
        }
        for (name, data) in old {
            if !new.contains_key(name) {
                changed.push((name, Some(data)));
            }
        }
        if changed.is_empty() {
            continue;
        }
        if !c.is_empty() {
            let root = key_value_collection(id, "");
            let mut list = match kv.get(&root, COLLECTIONS_KEY).await? {
                Some(Value::Array(a)) => a,
                _ => PhpArray::new(),
            };
            if !list.iter().any(|(_, v)| v.as_str() == Some(c.as_str())) {
                list.push(Value::str(c));
                kv.set(&root, COLLECTIONS_KEY, &Value::Array(list)).await?;
            }
        }
        let collection = key_value_collection(id, c);
        let recorded = kv.names(&collection).await?;
        for (name, original) in changed {
            if recorded.contains(name) {
                continue;
            }
            let value = match original {
                None => Value::Bool(false),
                Some(raw) => match rupal_php_compat::unserialize(raw) {
                    Ok(Value::Array(a)) if a.is_empty() => Value::Bool(false),
                    Ok(v) => v,
                    Err(e) => return Err(RecipeError::Data(format!("config {name}: {e}"))),
                },
            };
            kv.set(&collection, name, &value).await?;
        }
    }
    Ok(())
}
