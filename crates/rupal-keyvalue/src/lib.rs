//! Rupal runtime storage on the PHP Drupal tables:
//!
//! - [`keyvalue`]: `KeyValueStoreInterface` on `key_value` and
//!   `KeyValueStoreExpirableInterface` on `key_value_expire`, plus a memory store.
//! - [`state`]: the `state` service on the `key_value` collection `state`.
//! - [`lock`]: `DatabaseLockBackend` on `semaphore`.
//! - [`queue`]: `DatabaseQueue` on `queue`.
//! - [`flood`]: the flood `DatabaseBackend` on `flood`.
//! - [`tempstore`]: `tempstore.private` and `tempstore.shared` on
//!   `key_value_expire`.
//! - [`private_key`]: `private_key` (State `system.private_key`) and the
//!   CSRF token generator (`csrf_token`).
//!
//! Each table has the PHP schema ([`schema`]) and is made on first use, like
//! PHP `ensureTableExists()`. Values (`key_value.value`, `queue.data`) are
//! JSON: Rust format.
//! See `docs/guides/cache-keyvalue.md`.

pub mod flood;
pub mod keyvalue;
pub mod lock;
pub mod private_key;
pub mod queue;
pub mod schema;
pub mod services;
pub mod state;
pub mod tempstore;

pub use flood::DatabaseFlood;
pub use keyvalue::{
    DatabaseStorage, DatabaseStorageExpirable, KeyValueStore, KeyValueStoreExpirable,
    KeyValueStoreExt, MemoryStorage,
};
pub use lock::{DatabaseLockBackend, LockBackend};
pub use private_key::{CsrfTokenGenerator, CsrfTokenSeed, PrivateKey};
pub use queue::{DatabaseQueue, QueueItem};
pub use state::State;
pub use tempstore::{
    CurrentUser, DatabaseExpirableFactory, KeyValueExpirableFactory, PrivateTempStore,
    SharedTempStore, TempStoreFactory, TempStoreLock, TempStoreSession,
};

use base64::Engine;
use rupal_database::{Connection, Value};
use sha2::{Digest, Sha256};

/// An error of the runtime storage.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// A database error.
    #[error(transparent)]
    Database(#[from] rupal_database::Error),
    /// A stored value is not valid JSON (for example PHP `serialize()` data
    /// that PHP Drupal wrote).
    #[error("stored value: {0}")]
    Json(#[from] serde_json::Error),
    /// An invalid argument (`\InvalidArgumentException`).
    #[error("invalid argument: {0}")]
    InvalidArgument(String),
    /// `TempStoreException`: the lock of a temp store item was not acquired.
    #[error("{0}")]
    TempStore(String),
    /// The database did not report the ID of a new row.
    #[error("no insert ID for table {0}")]
    NoInsertId(&'static str),
}

/// A result of the runtime storage.
pub type Result<T, E = Error> = std::result::Result<T, E>;

/// `Crypt::hashBase64()` (same as `rupal_component::crypt::hash_base64`).
pub(crate) fn hash_base64(data: &[u8]) -> String {
    base64::engine::general_purpose::STANDARD
        .encode(Sha256::digest(data))
        .replace('+', "-")
        .replace('/', "_")
        .replace('=', "")
}

/// Encodes a value for a `blob` column (JSON).
pub(crate) fn encode(value: &serde_json::Value) -> Result<Value> {
    Ok(Value::Bytes(serde_json::to_vec(value)?))
}

/// Decodes a `blob` column value: JSON (Rupal format), or PHP `serialize()`
/// data of scalars and arrays that PHP Drupal wrote (read only). PHP objects are refused.
pub(crate) fn decode(value: Option<&Value>) -> Result<serde_json::Value> {
    let bytes: &[u8] = match value {
        Some(Value::Bytes(b)) => b,
        Some(Value::Str(s)) => s.as_bytes(),
        _ => return Ok(serde_json::Value::Null),
    };
    decode_stored(bytes)
}

/// Decodes the bytes of a stored value (`key_value.value`,
/// `key_value_expire.value`, `queue.data`) exactly as the stores of this
/// crate read them: JSON, or the PHP read fallback.
/// Public for the PHP site importer, which proves
/// with it that a conversion does not change what Rupal reads.
///
/// # Errors
///
/// The bytes are neither JSON nor PHP data of scalars and arrays.
pub fn decode_stored(bytes: &[u8]) -> Result<serde_json::Value> {
    match serde_json::from_slice(bytes) {
        Ok(v) => Ok(v),
        Err(e) => match rupal_php_compat::unserialize(bytes) {
            Ok(php) => php_to_json(&php).ok_or(Error::Json(e)),
            Err(_) => Err(Error::Json(e)),
        },
    }
}

/// Decodes the bytes of a stored value as a PHP value, in either format: PHP
/// `serialize()` data of scalars and arrays (rows PHP or a PHP-format writer
/// of Rupal wrote), or JSON (rows Rupal's stores wrote, and every value the
/// PHP site importer converted) as `json_decode($json,
/// TRUE)` gives it. Every reader that selects `key_value` rows itself uses
/// this, never `unserialize()` alone: after an import the row is JSON.
///
/// # Errors
///
/// The bytes are neither JSON nor PHP data of scalars and arrays.
pub fn decode_stored_php(bytes: &[u8]) -> Result<rupal_php_compat::Value> {
    match rupal_php_compat::unserialize(bytes) {
        Ok(php) => Ok(php),
        Err(_) => Ok(json_to_php(&serde_json::from_slice(bytes)?)),
    }
}

/// `\Drupal::keyValue($collection)->get($name)` of a collection that Rupal
/// writes in PHP format (`docs/guides/data-formats.md`): the PHP value of
/// the row, PHP or JSON bytes ([`decode_stored_php`]); `None` without a row
/// (or without the table).
///
/// # Errors
///
/// The stored bytes are neither PHP data nor JSON.
pub async fn get_php(
    conn: &Connection,
    collection: &str,
    name: &str,
) -> Result<Option<rupal_php_compat::Value>> {
    let Ok(row) = conn
        .fetch_field(
            "SELECT [value] FROM {key_value} WHERE [collection] = :c AND [name] = :n",
            &rupal_database::args![":c" => collection.to_owned(), ":n" => name.to_owned()],
        )
        .await
    else {
        return Ok(None);
    };
    let bytes = match row {
        Some(Value::Bytes(b)) => b,
        Some(Value::Str(s)) => s.into_bytes(),
        _ => return Ok(None),
    };
    decode_stored_php(&bytes).map(Some)
}

/// `if (!$store->has($name)) { $store->set($name, $value); }` in PHP
/// `serialize()` format (the `entity_autocomplete` selection settings).
/// Returns whether the row was written.
///
/// # Errors
///
/// A database error.
pub async fn set_php_if_missing(
    conn: &Connection,
    collection: &str,
    name: &str,
    value: &rupal_php_compat::Value,
) -> Result<bool> {
    let exists = match conn
        .fetch_field(
            "SELECT 1 FROM {key_value} WHERE [collection] = :c AND [name] = :n",
            &rupal_database::args![":c" => collection.to_owned(), ":n" => name.to_owned()],
        )
        .await
    {
        Ok(v) => v.is_some(),
        // PHP `ensureTableExists()`: the table is made on first use.
        Err(e) => {
            if !ensure_table_exists(conn, "key_value", &schema::key_value()).await {
                return Err(e.into());
            }
            false
        }
    };
    if exists {
        return Ok(false);
    }
    let mut q = conn.merge("key_value");
    q.keys([
        ("collection", Value::from(collection)),
        ("name", Value::from(name)),
    ])
    .fields([("value", Value::Bytes(rupal_php_compat::serialize(value)))]);
    conn.execute_merge(&q).await?;
    Ok(true)
}

/// A collection whose rows a Rupal component reads and writes in PHP format
/// with PHP objects of its own class allowlist (the exceptions in
/// `docs/guides/data-formats.md`: Views UI's `ViewUI` temp store items, the
/// oEmbed providers). The component registers it with
/// `inventory::submit!`; the PHP site importer asks
/// it whether Rupal reads a row instead of the generic
/// [`decode_stored`], which refuses objects.
#[derive(Debug)]
pub struct PhpFormatReader {
    /// `key_value` or `key_value_expire`.
    pub table: &'static str,
    /// The collection.
    pub collection: &'static str,
    /// True when the component reads the stored bytes.
    pub reads: fn(&[u8]) -> bool,
}

inventory::collect!(PhpFormatReader);

/// The registered [`PhpFormatReader`] of a collection, if any (only the
/// module crates linked into the binary register theirs).
#[must_use]
pub fn php_format_reader(table: &str, collection: &str) -> Option<&'static PhpFormatReader> {
    inventory::iter::<PhpFormatReader>
        .into_iter()
        .find(|r| r.table == table && r.collection == collection)
}

/// A PHP value as JSON: a list for arrays with keys 0..n-1, an object for
/// other arrays. `None` for objects, enums and references.
pub fn php_to_json(v: &rupal_php_compat::Value) -> Option<serde_json::Value> {
    use rupal_php_compat::{ArrayKey, Value as P};
    use serde_json::Value as J;
    Some(match v {
        P::Null => J::Null,
        P::Bool(b) => J::Bool(*b),
        P::Int(i) => J::from(*i),
        P::Float(f) => serde_json::Number::from_f64(*f).map_or(J::Null, J::Number),
        P::String(b) => J::String(String::from_utf8_lossy(b).into_owned()),
        P::Array(a) => {
            let is_list = a
                .iter()
                .enumerate()
                .all(|(i, (k, _))| matches!(k, ArrayKey::Int(n) if usize::try_from(*n) == Ok(i)));
            if is_list {
                J::Array(
                    a.iter()
                        .map(|(_, x)| php_to_json(x))
                        .collect::<Option<_>>()?,
                )
            } else {
                let mut m = serde_json::Map::new();
                for (k, x) in a.iter() {
                    let key = String::from_utf8_lossy(&k.to_php_string()).into_owned();
                    m.insert(key, php_to_json(x)?);
                }
                J::Object(m)
            }
        }
        _ => return None,
    })
}

/// The inverse of [`php_to_json`]: a JSON value as the PHP value that
/// `json_decode($json, TRUE)` gives (lists and objects become arrays, object
/// keys get PHP's key normalization: `"5"` is the integer key 5). For a value
/// without objects, invalid UTF-8 or non-finite floats,
/// `json_to_php(&php_to_json(v)?) == *v` (the importer's lossless check).
pub fn json_to_php(j: &serde_json::Value) -> rupal_php_compat::Value {
    use rupal_php_compat::{ArrayKey, PhpArray, Value as P};
    use serde_json::Value as J;
    match j {
        J::Null => P::Null,
        J::Bool(b) => P::Bool(*b),
        J::Number(n) => match n.as_i64() {
            Some(i) => P::Int(i),
            None => P::Float(n.as_f64().unwrap_or_default()),
        },
        J::String(s) => P::str(s),
        J::Array(a) => {
            let mut out = PhpArray::new();
            for v in a {
                out.push(json_to_php(v));
            }
            P::Array(out)
        }
        J::Object(o) => {
            let mut out = PhpArray::new();
            for (k, v) in o {
                out.insert(ArrayKey::php(k.as_bytes()), json_to_php(v));
            }
            P::Array(out)
        }
    }
}

/// `ensureTableExists()`: makes the table. `true` when the table exists
/// afterwards (also when another process made it).
pub(crate) async fn ensure_table_exists(
    conn: &Connection,
    table: &str,
    spec: &rupal_database::schema::TableSpec,
) -> bool {
    match conn.create_table(table, spec).await {
        Ok(()) => true,
        Err(_) => conn.table_exists(table).await.unwrap_or(false),
    }
}

/// `catchException()`: an error on a missing table is ignored (`Ok(())`);
/// an error on an existing table goes to the caller. The error decides
/// first: another request may make the table between the statement and the
/// check (`Connection::missing_table`).
pub(crate) async fn catch_missing_table(
    conn: &Connection,
    table: &str,
    e: rupal_database::Error,
) -> Result<()> {
    if conn.missing_table(table, &e).await? {
        return Ok(());
    }
    Err(e.into())
}

/// A float column value (`float`, `numeric` as text).
pub(crate) fn as_f64(v: Option<&Value>) -> Option<f64> {
    match v? {
        Value::Float(f) => Some(*f),
        Value::Int(i) => Some(*i as f64),
        Value::Str(s) => s.trim().parse().ok(),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn decode_reads_json_and_php_serialize() {
        let d = |b: &[u8]| decode(Some(&Value::Bytes(b.to_vec())));
        assert_eq!(d(b"{\"a\":[1,2]}").unwrap(), json!({"a": [1, 2]}));
        assert_eq!(d(b"b:1;").unwrap(), json!(true));
        assert_eq!(d(b"i:5;").unwrap(), json!(5));
        assert_eq!(d(b"N;").unwrap(), json!(null));
        assert_eq!(d(b"a:0:{}").unwrap(), json!([]));
        assert_eq!(
            d(b"a:2:{i:0;s:1:\"x\";i:1;d:1.5;}").unwrap(),
            json!(["x", 1.5])
        );
        assert_eq!(
            d(b"a:2:{s:1:\"k\";i:1;i:5;b:0;}").unwrap(),
            json!({"k": 1, "5": false})
        );
        // Objects are refused (no class allowlist for key_value).
        assert!(d(b"O:8:\"stdClass\":0:{}").is_err());
        assert!(d(b"not json").is_err());
    }

    /// a raw reader gets the same PHP value from the PHP row and from
    /// the JSON row that the PHP site importer writes for it.
    #[test]
    fn decode_stored_php_reads_both_formats() {
        use rupal_php_compat::{PhpArray, Value as P};
        assert_eq!(decode_stored_php(b"b:1;").unwrap(), P::Bool(true));
        assert_eq!(decode_stored_php(b"true").unwrap(), P::Bool(true));
        let php = decode_stored_php(b"a:2:{s:1:\"k\";i:1;i:5;s:1:\"x\";}").unwrap();
        let json = decode_stored_php(b"{\"k\":1,\"5\":\"x\"}").unwrap();
        assert_eq!(php, json);
        let mut list = PhpArray::new();
        list.push(P::str("a"));
        assert_eq!(decode_stored_php(b"[\"a\"]").unwrap(), P::Array(list));
        assert!(decode_stored_php(b"not json").is_err());
    }

    inventory::submit! {
        PhpFormatReader {
            table: "key_value",
            collection: "rupal_keyvalue_test",
            reads: |b| b == b"O:4:\"Test\":0:{}",
        }
    }

    #[test]
    fn php_format_reader_lookup() {
        let r = php_format_reader("key_value", "rupal_keyvalue_test").unwrap();
        assert!((r.reads)(b"O:4:\"Test\":0:{}"));
        assert!(!(r.reads)(b"N;"));
        assert!(php_format_reader("key_value_expire", "rupal_keyvalue_test").is_none());
    }
}
