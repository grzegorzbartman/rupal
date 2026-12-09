//! `key_value` rows of the update system in PHP `serialize()` format: `system.schema` (`UpdateHookRegistry`), `post_update`
//! (`UpdateRegistry`), `core.equivalent_updates`, and the state key
//! `system.maintenance_mode`. PHP Drupal reads these rows when it boots, lists
//! updates or serves a request, so Rupal writes them as PHP does. Reads accept
//! PHP data and Rupal's JSON.

use indexmap::IndexMap;
use rupal_database::{Args, Connection, Value as DbValue};
use rupal_php_compat::{ArrayKey, PhpArray, Value, serialize, unserialize};

use crate::UpdateError;

/// `UpdateHookRegistry::SCHEMA_UNINSTALLED`.
pub const SCHEMA_UNINSTALLED: i64 = -1;

/// `\Drupal::CORE_MINIMUM_SCHEMA_VERSION`.
pub const CORE_MINIMUM_SCHEMA_VERSION: i64 = 8000;

/// One `key_value` collection, PHP format.
#[derive(Debug, Clone, Copy)]
pub struct PhpKeyValue<'c> {
    conn: &'c Connection,
    collection: &'c str,
}

fn decode(bytes: &[u8]) -> Option<Value> {
    if let Ok(v) = unserialize(bytes) {
        return Some(v);
    }
    // A Rupal JSON row.
    serde_json::from_slice::<serde_json::Value>(bytes)
        .ok()
        .map(|j| json_to_php(&j))
}

/// `Json::decode()` (associative arrays) of a decoded JSON value.
#[must_use]
pub fn json_to_php(j: &serde_json::Value) -> Value {
    use serde_json::Value as J;
    match j {
        J::Null => Value::Null,
        J::Bool(b) => Value::Bool(*b),
        J::Number(n) => n
            .as_i64()
            .map_or_else(|| Value::Float(n.as_f64().unwrap_or_default()), Value::Int),
        J::String(s) => Value::str(s),
        J::Array(a) => {
            let mut out = PhpArray::new();
            for v in a {
                out.push(json_to_php(v));
            }
            Value::Array(out)
        }
        J::Object(o) => {
            let mut out = PhpArray::new();
            for (k, v) in o {
                out.insert(ArrayKey::php(k.as_bytes()), json_to_php(v));
            }
            Value::Array(out)
        }
    }
}

fn bytes_of(v: DbValue) -> Option<Vec<u8>> {
    match v {
        DbValue::Bytes(b) => Some(b),
        DbValue::Str(s) => Some(s.into_bytes()),
        _ => None,
    }
}

impl<'c> PhpKeyValue<'c> {
    /// The collection `collection` on `conn`.
    #[must_use]
    pub fn new(conn: &'c Connection, collection: &'c str) -> Self {
        Self { conn, collection }
    }

    /// `get($key)`.
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn get(&self, name: &str) -> Result<Option<Value>, UpdateError> {
        let mut args = Args::new();
        args.add(":c", self.collection);
        args.add(":n", name);
        let v = self
            .conn
            .fetch_field(
                "SELECT [value] FROM {key_value} WHERE [collection] = :c AND [name] = :n",
                &args,
            )
            .await?;
        Ok(v.and_then(bytes_of).and_then(|b| decode(&b)))
    }

    /// `getAll()`, ordered by name (the primary key order MySQL returns).
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn get_all(&self) -> Result<IndexMap<String, Value>, UpdateError> {
        let mut args = Args::new();
        args.add(":c", self.collection);
        let rows = self
            .conn
            .fetch_all(
                "SELECT [name], [value] FROM {key_value} WHERE [collection] = :c ORDER BY [name]",
                &args,
            )
            .await?;
        let mut out = IndexMap::new();
        for row in rows {
            let mut cells = row.to_strings().into_iter();
            let name = cells.next().and_then(|(_, v)| v).unwrap_or_default();
            let value = cells
                .next()
                .and_then(|(_, v)| v)
                .and_then(|v| decode(v.as_bytes()))
                .unwrap_or(Value::Null);
            out.insert(name, value);
        }
        Ok(out)
    }

    /// `set($key, $value)` as PHP `serialize()` data.
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn set(&self, name: &str, value: &Value) -> Result<(), UpdateError> {
        let mut q = self.conn.merge("key_value");
        q.keys([
            ("collection", DbValue::from(self.collection)),
            ("name", DbValue::from(name)),
        ])
        .fields([("value", DbValue::Bytes(serialize(value)))]);
        self.conn.execute_merge(&q).await?;
        Ok(())
    }

    /// `delete($key)`.
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn delete(&self, name: &str) -> Result<(), UpdateError> {
        let mut args = Args::new();
        args.add(":c", self.collection);
        args.add(":n", name);
        self.conn
            .query(
                "DELETE FROM {key_value} WHERE [collection] = :c AND [name] = :n",
                &args,
            )
            .await?;
        Ok(())
    }
}

/// One `key_value_expire` collection in PHP format
/// (`DatabaseStorageExpirable`): the rows that PHP reads back (the cron and
/// update module data of `update`,
/// `update_available_releases`, `system` `advisories_response`). Reads
/// accept PHP data and Rupal's JSON and skip expired rows like PHP.
#[derive(Debug, Clone, Copy)]
pub struct PhpKeyValueExpirable<'c> {
    conn: &'c Connection,
    collection: &'c str,
    now: i64,
}

impl<'c> PhpKeyValueExpirable<'c> {
    /// The collection `collection` on `conn`; `now` is the request time
    /// (`time->getRequestTime()`).
    #[must_use]
    pub fn new(conn: &'c Connection, collection: &'c str, now: i64) -> Self {
        Self {
            conn,
            collection,
            now,
        }
    }

    /// `get($key)`: `None` for a missing or expired row.
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn get(&self, name: &str) -> Result<Option<Value>, UpdateError> {
        let mut args = Args::new();
        args.add(":c", self.collection);
        args.add(":n", name);
        args.add(":now", self.now);
        let v = match self
            .conn
            .fetch_field(
                "SELECT [value] FROM {key_value_expire} WHERE [expire] > :now AND [name] = :n AND [collection] = :c",
                &args,
            )
            .await
        {
            Ok(v) => v,
            Err(e) => {
                self.catch_missing_table(e).await?;
                None
            }
        };
        Ok(v.and_then(bytes_of).and_then(|b| decode(&b)))
    }

    /// `getAll()`: the rows that have not expired, ordered by name.
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn get_all(&self) -> Result<IndexMap<String, Value>, UpdateError> {
        let mut args = Args::new();
        args.add(":c", self.collection);
        args.add(":now", self.now);
        let rows = match self
            .conn
            .fetch_all(
                "SELECT [name], [value] FROM {key_value_expire} WHERE [collection] = :c AND [expire] > :now ORDER BY [name]",
                &args,
            )
            .await
        {
            Ok(rows) => rows,
            Err(e) => {
                self.catch_missing_table(e).await?;
                Vec::new()
            }
        };
        let mut out = IndexMap::new();
        for row in rows {
            let name = row.get("name").cloned().and_then(bytes_of);
            let value = row.get("value").cloned().and_then(bytes_of);
            if let Some(name) = name {
                out.insert(
                    String::from_utf8_lossy(&name).into_owned(),
                    value.and_then(|v| decode(&v)).unwrap_or(Value::Null),
                );
            }
        }
        Ok(out)
    }

    /// `catchException()`: an error on a missing table (PHP makes
    /// `key_value_expire` on the first write; a new site has none) reads as
    /// no rows; an error on an existing table goes to the caller.
    /// The error decides first: cron may make the table between the read
    /// and the check (`Connection::missing_table`).
    async fn catch_missing_table(&self, e: rupal_database::Error) -> Result<(), UpdateError> {
        if self.conn.missing_table("key_value_expire", &e).await? {
            return Ok(());
        }
        Err(e.into())
    }

    /// `setWithExpire($key, $value, $expire)`: the row expires at the
    /// request time plus `expire` seconds.
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn set_with_expire(
        &self,
        name: &str,
        value: &Value,
        expire: i64,
    ) -> Result<(), UpdateError> {
        // ensureTableExists(): PHP makes the table on the first write.
        if !self.conn.table_exists("key_value_expire").await? {
            let spec = rupal_keyvalue::schema::key_value_expire();
            if let Err(e) = self.conn.create_table("key_value_expire", &spec).await
                && !self.conn.table_exists("key_value_expire").await?
            {
                return Err(e.into());
            }
        }
        let mut q = self.conn.merge("key_value_expire");
        q.keys([
            ("name", DbValue::from(name)),
            ("collection", DbValue::from(self.collection)),
        ])
        .fields([
            ("value", DbValue::Bytes(serialize(value))),
            ("expire", DbValue::Int(self.now + expire)),
        ]);
        self.conn.execute_merge(&q).await?;
        Ok(())
    }

    /// `delete($key)`.
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn delete(&self, name: &str) -> Result<(), UpdateError> {
        let mut args = Args::new();
        args.add(":c", self.collection);
        args.add(":n", name);
        if let Err(e) = self
            .conn
            .query(
                "DELETE FROM {key_value_expire} WHERE [collection] = :c AND [name] = :n",
                &args,
            )
            .await
        {
            self.catch_missing_table(e).await?;
        }
        Ok(())
    }

    /// `deleteAll()`.
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn delete_all(&self) -> Result<(), UpdateError> {
        let mut args = Args::new();
        args.add(":c", self.collection);
        if let Err(e) = self
            .conn
            .query(
                "DELETE FROM {key_value_expire} WHERE [collection] = :c",
                &args,
            )
            .await
        {
            self.catch_missing_table(e).await?;
        }
        Ok(())
    }
}

/// `UpdateHookRegistry`: installed schema versions and equivalent updates.
#[derive(Debug, Clone, Copy)]
pub struct SchemaStore<'c> {
    schema: PhpKeyValue<'c>,
    equivalent: PhpKeyValue<'c>,
}

/// `EquivalentUpdate`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EquivalentUpdate {
    /// The module.
    pub module: String,
    /// The future update that is skipped.
    pub future_update: i64,
    /// The update that ran and made it unnecessary.
    pub ran_update: i64,
    /// `future_version_string`.
    pub future_version: String,
}

impl EquivalentUpdate {
    /// `toSkipMessage()`.
    #[must_use]
    pub fn to_skip_message(&self) -> String {
        format!(
            "Update {} for the {} module has been skipped because the equivalent change was already made in update {}.",
            self.future_update, self.module, self.ran_update
        )
    }
}

impl<'c> SchemaStore<'c> {
    /// The store on `conn`.
    #[must_use]
    pub fn new(conn: &'c Connection) -> Self {
        Self {
            schema: PhpKeyValue::new(conn, "system.schema"),
            equivalent: PhpKeyValue::new(conn, "core.equivalent_updates"),
        }
    }

    /// `getInstalledVersion($module)`.
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn installed_version(&self, module: &str) -> Result<i64, UpdateError> {
        Ok(self
            .schema
            .get(module)
            .await?
            .and_then(|v| php_int(&v))
            .unwrap_or(SCHEMA_UNINSTALLED))
    }

    /// `getAllInstalledVersions()`.
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn all_installed_versions(&self) -> Result<IndexMap<String, i64>, UpdateError> {
        Ok(self
            .schema
            .get_all()
            .await?
            .into_iter()
            .map(|(k, v)| (k, php_int(&v).unwrap_or(SCHEMA_UNINSTALLED)))
            .collect())
    }

    /// `setInstalledVersion($module, $version)`: also forgets an equivalent
    /// update recorded for that version.
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn set_installed_version(
        &self,
        module: &str,
        version: i64,
    ) -> Result<(), UpdateError> {
        self.schema.set(module, &Value::Int(version)).await?;
        let Some(Value::Array(mut data)) = self.equivalent.get(module).await? else {
            return Ok(());
        };
        if data.remove(version).is_some() {
            if data.is_empty() {
                self.equivalent.delete(module).await?;
            } else {
                self.equivalent.set(module, &Value::Array(data)).await?;
            }
        }
        Ok(())
    }

    /// `getEquivalentUpdate($module, $version)`.
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn equivalent_update(
        &self,
        module: &str,
        version: i64,
    ) -> Result<Option<EquivalentUpdate>, UpdateError> {
        let Some(Value::Array(data)) = self.equivalent.get(module).await? else {
            return Ok(None);
        };
        let Some(entry) = data.get(version) else {
            return Ok(None);
        };
        let Some(ran) = entry.get("ran_update").and_then(php_int) else {
            return Ok(None);
        };
        Ok(Some(EquivalentUpdate {
            module: module.to_owned(),
            future_update: version,
            ran_update: ran,
            future_version: entry
                .get("future_version_string")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned(),
        }))
    }

    /// `getAllEquivalentUpdates()`: module => (future update, ran update,
    /// future version string).
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn all_equivalent_updates(
        &self,
    ) -> Result<IndexMap<String, Vec<(i64, i64, String)>>, UpdateError> {
        let mut out = IndexMap::new();
        for (module, v) in self.equivalent.get_all().await? {
            let mut list = Vec::new();
            if let Value::Array(a) = v {
                for (k, e) in a.iter() {
                    if let (ArrayKey::Int(future), Some(ran)) =
                        (k, e.get("ran_update").and_then(php_int))
                    {
                        let version = e
                            .get("future_version_string")
                            .and_then(Value::as_str)
                            .unwrap_or_default()
                            .to_owned();
                        list.push((*future, ran, version));
                    }
                }
            }
            out.insert(module, list);
        }
        Ok(out)
    }
}

/// `post_update.existing_updates` (`UpdateRegistry`).
#[derive(Debug, Clone, Copy)]
pub struct PostUpdateStore<'c> {
    kv: PhpKeyValue<'c>,
}

impl<'c> PostUpdateStore<'c> {
    /// The store on `conn`.
    #[must_use]
    pub fn new(conn: &'c Connection) -> Self {
        Self {
            kv: PhpKeyValue::new(conn, "post_update"),
        }
    }

    /// `get('existing_updates', [])`.
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn existing_updates(&self) -> Result<Vec<String>, UpdateError> {
        Ok(match self.kv.get("existing_updates").await? {
            Some(Value::Array(a)) => a
                .iter()
                .filter_map(|(_, v)| v.as_str().map(str::to_owned))
                .collect(),
            _ => Vec::new(),
        })
    }

    /// `registerInvokedUpdates($function_names)`: appends (`array_merge()`).
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn register_invoked_updates(&self, functions: &[String]) -> Result<(), UpdateError> {
        let mut list = self.existing_updates().await?;
        list.extend(functions.iter().cloned());
        let mut a = PhpArray::new();
        for f in list {
            a.push(Value::str(&f));
        }
        self.kv.set("existing_updates", &Value::Array(a)).await
    }
}

/// A PHP integer of a `key_value` value (PHP stores `i:N;`; a numeric string
/// is an integer too for `getInstalledVersion()`'s `int` return type).
#[must_use]
pub fn php_int(v: &Value) -> Option<i64> {
    match v {
        Value::Int(n) => Some(*n),
        Value::String(s) => std::str::from_utf8(s).ok()?.trim().parse().ok(),
        Value::Float(f) => Some(*f as i64),
        Value::Bool(b) => Some(i64::from(*b)),
        _ => None,
    }
}
