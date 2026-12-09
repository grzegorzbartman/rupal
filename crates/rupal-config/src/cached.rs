//! `Drupal\Core\Config\CachedStorage` over the `cache_config` bin.
//!
//! PHP reads config through `config.storage`, a `CachedStorage` of the
//! database storage with the `cache.config` bin (`ChainedFastBackend`: APCu in
//! front of the `cache_config` table). `readMultiple()` reads all names of a
//! request in one cache query. Writes go to the storage, then set the cache
//! item (deletes delete it), and mark the chained fast bin as outdated
//! (`last_write_timestamp_cache_config`), so APCu copies of other PHP
//! processes are not used any more.
//!
//! Row format: config data are arrays and scalars, and the `cache_config` row
//! of a config object holds the same PHP `serialize()` bytes as its `config`
//! row (`serialized = 1`, `expire = -1`, no tags, checksum `0`), like PHP
//! writes it. This bin is the one exception (JSON with
//! `serialized = 2`): PHP reads a JSON row of this bin as "config does not
//! exist" (probe), and the bytes are already PHP's format.

use std::collections::HashMap;

use rupal_database::{CondValue, Connection, Value as DbValue};
use rupal_php_compat::{UnserializeOptions, Value, serialize, unserialize_with};

use crate::Result;

/// The cache table of `cache.config`.
pub const CACHE_CONFIG_TABLE: &str = "cache_config";

/// `ChainedFastBackend::LAST_WRITE_TIMESTAMP_PREFIX . $bin`.
pub const LAST_WRITE_TIMESTAMP_CID: &str = "last_write_timestamp_cache_config";

/// `CacheBackendInterface::CACHE_PERMANENT`.
const PERMANENT: i64 = -1;

/// A cache item of one config object.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Cached {
    /// The config exists with this data.
    Data(Value),
    /// PHP cached `FALSE`: the config does not exist.
    Missing,
}

/// `getCollectionPrefix() . $name`, normalized like `DatabaseBackend`.
pub(crate) fn cache_key(collection: &str, name: &str) -> String {
    if collection.is_empty() {
        rupal_cache::storage::normalize_cid(name)
    } else {
        rupal_cache::storage::normalize_cid(&format!("{collection}:{name}"))
    }
}

/// `round(microtime(TRUE), 3)`.
fn micro_time(offset: f64) -> f64 {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs_f64())
        .unwrap_or(0.0);
    ((now + offset) * 1000.0).round() / 1000.0
}

fn bytes(v: &DbValue) -> Option<Vec<u8>> {
    match v {
        DbValue::Bytes(b) => Some(b.clone()),
        DbValue::Str(s) => Some(s.clone().into_bytes()),
        _ => None,
    }
}

/// PHP truthiness of a cached config value (`array_filter()`).
pub(crate) fn php_truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Int(i) => *i != 0,
        Value::Float(f) => *f != 0.0,
        Value::String(s) => !(s.is_empty() || s.as_slice() == b"0"),
        Value::Array(a) => !a.is_empty(),
        _ => true,
    }
}

/// `getMultiple($cids)` on `cache_config`: the valid items by cache key.
///
/// A row is used when PHP would use it and Rupal can decode it: PHP
/// `serialize()` data (`serialized = 1`), permanent or not expired, no tags
/// and checksum `0` (`DatabaseCacheTagsChecksum::isValid($checksum, [])`).
/// Any other row is a miss. A missing table is a miss (PHP:
/// `catchException()`).
pub(crate) async fn get_multiple(
    conn: &Connection,
    keys: &[String],
) -> Result<HashMap<String, Cached>> {
    let mut out = HashMap::new();
    if keys.is_empty() {
        return Ok(out);
    }
    let mut q = conn.select(CACHE_CONFIG_TABLE, Some("c"));
    q.fields(
        "c",
        &["cid", "data", "expire", "serialized", "tags", "checksum"],
    )
    .condition(
        "c.cid",
        CondValue::list(keys.iter().map(String::as_str)),
        "IN",
    );
    let rows = match conn.execute_select(&q).await {
        Ok(rows) => rows,
        // The error decides first: another request may make the bin between
        // the read and the check (`Connection::missing_table`).
        Err(e) => {
            if !conn.missing_table(CACHE_CONFIG_TABLE, &e).await? {
                return Err(e.into());
            }
            return Ok(out);
        }
    };
    let now = micro_time(0.0) as i64;
    for row in rows {
        let Some(cid) = row.get("cid").and_then(bytes) else {
            continue;
        };
        let cid = String::from_utf8_lossy(&cid).into_owned();
        let expire = row.get_i64("expire").unwrap_or(0);
        let valid = row.get_i64("serialized") == Some(1)
            && (expire == PERMANENT || expire >= now)
            && row.get("tags").and_then(DbValue::to_php_string).as_deref() == Some("")
            && row
                .get("checksum")
                .and_then(DbValue::to_php_string)
                .as_deref()
                == Some("0");
        if !valid {
            continue;
        }
        let Some(raw) = row.get("data").and_then(bytes) else {
            continue;
        };
        // Config holds arrays and scalars only: no class allowlist.
        let Ok(value) = unserialize_with(&raw, &UnserializeOptions::default()) else {
            continue;
        };
        let item = if value == Value::Bool(false) {
            Cached::Missing
        } else {
            Cached::Data(value)
        };
        out.insert(cid, item);
    }
    Ok(out)
}

/// Creates `cache_config` when it does not exist (PHP: `ensureBinExists()`).
async fn ensure_table(conn: &Connection) -> Result<()> {
    if !conn.table_exists(CACHE_CONFIG_TABLE).await? {
        // A concurrent create fails; the table exists then.
        let _ = conn
            .create_table(
                CACHE_CONFIG_TABLE,
                &rupal_cache::storage::DatabaseBackend::schema_definition(),
            )
            .await;
    }
    Ok(())
}

/// `setMultiple()`: permanent items without tags; `None` caches PHP `FALSE`
/// (a config that does not exist).
pub(crate) async fn set_multiple(
    conn: &Connection,
    items: &[(String, Option<&Value>)],
) -> Result<()> {
    if items.is_empty() {
        return Ok(());
    }
    ensure_table(conn).await?;
    upsert(
        conn,
        items
            .iter()
            .map(|(cid, data)| {
                let raw = match data {
                    Some(v) => serialize(v),
                    None => serialize(&Value::Bool(false)),
                };
                (cid.clone(), raw)
            })
            .collect(),
    )
    .await
}

async fn upsert(conn: &Connection, items: Vec<(String, Vec<u8>)>) -> Result<()> {
    for chunk in items.chunks(rupal_cache::storage::MAX_ITEMS_PER_CACHE_SET) {
        let mut q = conn.upsert(CACHE_CONFIG_TABLE);
        q.key("cid").fields(&[
            "cid",
            "expire",
            "created",
            "tags",
            "checksum",
            "data",
            "serialized",
        ]);
        for (cid, raw) in chunk {
            q.values(vec![
                DbValue::from(cid.as_str()),
                DbValue::Int(PERMANENT),
                DbValue::Float(micro_time(0.0)),
                DbValue::from(""),
                DbValue::from("0"),
                DbValue::Bytes(raw.clone()),
                DbValue::Int(1),
            ]);
        }
        conn.execute_upsert(&q).await?;
    }
    Ok(())
}

/// `deleteMultiple()`.
pub(crate) async fn delete_multiple(conn: &Connection, keys: &[String]) -> Result<()> {
    if keys.is_empty() || !conn.table_exists(CACHE_CONFIG_TABLE).await? {
        return Ok(());
    }
    let mut q = conn.delete(CACHE_CONFIG_TABLE);
    q.condition(
        "cid",
        CondValue::list(keys.iter().map(String::as_str)),
        "IN",
    );
    conn.execute_delete(&q).await?;
    Ok(())
}

/// `ChainedFastBackend::markAsOutdated()`: the bin's last write time is one
/// second in the future, so PHP processes stop using their APCu copies.
pub(crate) async fn mark_as_outdated(conn: &Connection) -> Result<()> {
    ensure_table(conn).await?;
    upsert(
        conn,
        vec![(
            LAST_WRITE_TIMESTAMP_CID.to_owned(),
            serialize(&Value::Float(micro_time(1.0))),
        )],
    )
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_have_the_collection_prefix() {
        assert_eq!(cache_key("", "system.site"), "system.site");
        assert_eq!(
            cache_key("language.fr", "system.site"),
            "language.fr:system.site"
        );
    }

    #[test]
    fn truthiness_follows_array_filter() {
        assert!(!php_truthy(
            &Value::Array(rupal_php_compat::PhpArray::new())
        ));
        assert!(!php_truthy(&Value::Bool(false)));
        assert!(!php_truthy(&Value::String(b"0".to_vec())));
        assert!(php_truthy(&Value::Int(1)));
    }
}
