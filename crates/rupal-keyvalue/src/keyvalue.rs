//! Key/value stores (`Drupal\Core\KeyValueStore`).
//!
//! Values are `serde_json::Value` at the trait level (the trait is used as
//! `dyn KeyValueStore`); [`KeyValueStoreExt`] adds typed `get_as`/`set_as`.
//! The database stores write JSON into the `value` blob column.

use crate::{Result, catch_missing_table, decode, encode, ensure_table_exists, schema};
use rupal_database::{CondValue, Connection, Value, args};
use rupal_kernel::TimeInterface;
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value as Json;
use std::sync::{Arc, Mutex, MutexGuard};

/// `KeyValueStoreInterface`.
#[async_trait::async_trait]
pub trait KeyValueStore: Send + Sync + std::fmt::Debug {
    /// `getCollectionName()`.
    fn collection(&self) -> &str;

    /// `has($key)`.
    async fn has(&self, key: &str) -> Result<bool>;

    /// `get($key)`: `None` when the key does not exist. (A stored JSON `null`
    /// is `Some(Null)`; PHP `?? $default` cannot tell them apart.)
    async fn get(&self, key: &str) -> Result<Option<Json>> {
        Ok(self
            .get_multiple(&[key.to_owned()])
            .await?
            .into_iter()
            .next()
            .map(|(_, v)| v))
    }

    /// `getMultiple($keys)`: the found pairs, in the order of `keys`.
    async fn get_multiple(&self, keys: &[String]) -> Result<Vec<(String, Json)>>;

    /// `getAll()`.
    async fn get_all(&self) -> Result<Vec<(String, Json)>>;

    /// `getAllKeys()`.
    async fn get_all_keys(&self) -> Result<Vec<String>> {
        Ok(self.get_all().await?.into_iter().map(|(k, _)| k).collect())
    }

    /// `set($key, $value)`.
    async fn set(&self, key: &str, value: &Json) -> Result<()>;

    /// `setMultiple($data)`.
    async fn set_multiple(&self, data: &[(String, Json)]) -> Result<()> {
        for (k, v) in data {
            self.set(k, v).await?;
        }
        Ok(())
    }

    /// `setIfNotExists($key, $value)`: `true` when the value was set.
    async fn set_if_not_exists(&self, key: &str, value: &Json) -> Result<bool>;

    /// `rename($key, $new_key)`.
    async fn rename(&self, key: &str, new_key: &str) -> Result<()>;

    /// `delete($key)`.
    async fn delete(&self, key: &str) -> Result<()> {
        self.delete_multiple(&[key.to_owned()]).await
    }

    /// `deleteMultiple($keys)`.
    async fn delete_multiple(&self, keys: &[String]) -> Result<()>;

    /// `deleteAll()`: all keys of this collection.
    async fn delete_all(&self) -> Result<()>;
}

/// `KeyValueStoreExpirableInterface`.
#[async_trait::async_trait]
pub trait KeyValueStoreExpirable: KeyValueStore {
    /// `setWithExpire($key, $value, $expire)`: expires `expire` seconds
    /// after the request time.
    async fn set_with_expire(&self, key: &str, value: &Json, expire: i64) -> Result<()>;

    /// `setWithExpireIfNotExists($key, $value, $expire)`.
    async fn set_with_expire_if_not_exists(
        &self,
        key: &str,
        value: &Json,
        expire: i64,
    ) -> Result<bool>;

    /// `setMultipleWithExpire($data, $expire)`.
    async fn set_multiple_with_expire(&self, data: &[(String, Json)], expire: i64) -> Result<()> {
        for (k, v) in data {
            self.set_with_expire(k, v, expire).await?;
        }
        Ok(())
    }
}

/// Typed access on any [`KeyValueStore`].
#[async_trait::async_trait]
pub trait KeyValueStoreExt: KeyValueStore {
    /// `get()` decoded into `T`.
    async fn get_as<T: DeserializeOwned>(&self, key: &str) -> Result<Option<T>> {
        match self.get(key).await? {
            Some(v) => Ok(Some(serde_json::from_value(v)?)),
            None => Ok(None),
        }
    }

    /// `set()` of any serializable value.
    async fn set_as<T: Serialize + Sync>(&self, key: &str, value: &T) -> Result<()> {
        self.set(key, &serde_json::to_value(value)?).await
    }
}

impl<S: KeyValueStore + ?Sized> KeyValueStoreExt for S {}

/// `DatabaseStorage` (`keyvalue.database`): one collection of `key_value`.
#[derive(Debug, Clone)]
pub struct DatabaseStorage {
    conn: Arc<Connection>,
    collection: String,
    table: String,
    /// Set for `key_value_expire`: reads skip expired rows.
    time: Option<Arc<dyn TimeInterface>>,
}

impl DatabaseStorage {
    /// The collection `collection` of the `key_value` table.
    pub fn new(conn: Arc<Connection>, collection: &str) -> Self {
        Self {
            conn,
            collection: collection.to_owned(),
            table: "key_value".into(),
            time: None,
        }
    }

    fn spec(&self) -> rupal_database::schema::TableSpec {
        if self.time.is_some() {
            schema::key_value_expire()
        } else {
            schema::key_value()
        }
    }

    /// `AND [expire] > :now` for the expirable table.
    fn expire_clause(&self, args: &mut rupal_database::Args) -> &'static str {
        match &self.time {
            Some(t) => {
                args.add(":now", t.request_time());
                " AND [expire] > :now"
            }
            None => "",
        }
    }

    async fn ensure(&self) -> bool {
        ensure_table_exists(&self.conn, &self.table, &self.spec()).await
    }

    async fn upsert(&self, rows: &[(String, Json)], expire: Option<i64>) -> Result<()> {
        let mut q = self.conn.upsert(&self.table);
        q.keys(&["collection", "name"]);
        if expire.is_some() {
            q.fields(&["collection", "name", "value", "expire"]);
        } else {
            q.fields(&["collection", "name", "value"]);
        }
        for (k, v) in rows {
            let mut row = vec![
                Value::from(self.collection.as_str()),
                Value::from(k.as_str()),
                encode(v)?,
            ];
            if let Some(e) = expire {
                row.push(Value::Int(e));
            }
            q.values(row);
        }
        self.conn.execute_upsert(&q).await?;
        Ok(())
    }

    /// Upsert; on error make the table and try again (PHP `set()`).
    async fn upsert_or_create(&self, rows: &[(String, Json)], expire: Option<i64>) -> Result<()> {
        if let Err(e) = self.upsert(rows, expire).await {
            if !self.ensure().await {
                return Err(e);
            }
            self.upsert(rows, expire).await?;
        }
        Ok(())
    }

    async fn rows(&self, sql: &str, args: &rupal_database::Args) -> Result<Vec<(String, Json)>> {
        match self.conn.fetch_all(sql, args).await {
            Ok(rows) => rows
                .iter()
                .map(|r| {
                    Ok((
                        r.get_str("name").unwrap_or_default().to_owned(),
                        decode(r.get("value"))?,
                    ))
                })
                .collect(),
            Err(e) => {
                catch_missing_table(&self.conn, &self.table, e).await?;
                Ok(Vec::new())
            }
        }
    }

    async fn do_set_if_not_exists(&self, key: &str, value: &Json) -> Result<bool> {
        let mut q = self.conn.merge(&self.table);
        // insertFields() replaces the insert values: set it before the keys.
        q.insert_fields([("value", encode(value)?)]).keys([
            ("collection", Value::from(self.collection.as_str())),
            ("name", Value::from(key)),
        ]);
        let status = self.conn.execute_merge(&q).await?;
        Ok(status == Some(rupal_database::MergeStatus::Insert))
    }
}

#[async_trait::async_trait]
impl KeyValueStore for DatabaseStorage {
    fn collection(&self) -> &str {
        &self.collection
    }

    async fn has(&self, key: &str) -> Result<bool> {
        let mut args = args![":collection" => self.collection.as_str(), ":key" => key];
        let clause = self.expire_clause(&mut args);
        let sql = format!(
            "SELECT 1 FROM {{{}}} WHERE [collection] = :collection AND [name] = :key{clause}",
            self.table
        );
        match self.conn.fetch_field(&sql, &args).await {
            Ok(v) => Ok(v.is_some_and(|v| !v.is_null())),
            Err(e) => {
                catch_missing_table(&self.conn, &self.table, e).await?;
                Ok(false)
            }
        }
    }

    async fn get_multiple(&self, keys: &[String]) -> Result<Vec<(String, Json)>> {
        if keys.is_empty() {
            return Ok(Vec::new());
        }
        let mut q = self.conn.select(&self.table, Some("kv"));
        q.fields("kv", &["name", "value"])
            .condition(
                "kv.name",
                CondValue::list(keys.iter().map(String::as_str)),
                "IN",
            )
            .condition("kv.collection", self.collection.as_str(), "=");
        if let Some(t) = &self.time {
            q.condition("kv.expire", t.request_time(), ">");
        }
        let rows = match self.conn.execute_select(&q).await {
            Ok(rows) => rows,
            Err(e) => {
                catch_missing_table(&self.conn, &self.table, e).await?;
                return Ok(Vec::new());
            }
        };
        let mut out = Vec::new();
        for key in keys {
            if out.iter().any(|(k, _): &(String, Json)| k == key) {
                continue;
            }
            if let Some(r) = rows
                .iter()
                .find(|r| r.get_str("name") == Some(key.as_str()))
            {
                out.push((key.clone(), decode(r.get("value"))?));
            }
        }
        Ok(out)
    }

    async fn get_all(&self) -> Result<Vec<(String, Json)>> {
        let mut args = args![":collection" => self.collection.as_str()];
        let clause = self.expire_clause(&mut args);
        let sql = format!(
            "SELECT [name], [value] FROM {{{}}} WHERE [collection] = :collection{clause}",
            self.table
        );
        self.rows(&sql, &args).await
    }

    async fn get_all_keys(&self) -> Result<Vec<String>> {
        let mut args = args![":collection" => self.collection.as_str()];
        let clause = self.expire_clause(&mut args);
        let sql = format!(
            "SELECT [name] FROM {{{}}} WHERE [collection] = :collection{clause}",
            self.table
        );
        match self.conn.fetch_all(&sql, &args).await {
            Ok(rows) => Ok(rows
                .iter()
                .filter_map(|r| r.get_str("name").map(str::to_owned))
                .collect()),
            Err(e) => {
                catch_missing_table(&self.conn, &self.table, e).await?;
                Ok(Vec::new())
            }
        }
    }

    async fn set(&self, key: &str, value: &Json) -> Result<()> {
        self.upsert_or_create(&[(key.to_owned(), value.clone())], None)
            .await
    }

    async fn set_multiple(&self, data: &[(String, Json)]) -> Result<()> {
        if data.is_empty() {
            return Ok(());
        }
        self.upsert_or_create(data, None).await
    }

    async fn set_if_not_exists(&self, key: &str, value: &Json) -> Result<bool> {
        match self.do_set_if_not_exists(key, value).await {
            Ok(r) => Ok(r),
            Err(e) => {
                if !self.ensure().await {
                    return Err(e);
                }
                self.do_set_if_not_exists(key, value).await
            }
        }
    }

    async fn rename(&self, key: &str, new_key: &str) -> Result<()> {
        let mut q = self.conn.update(&self.table);
        q.fields([("name", new_key)])
            .condition("collection", self.collection.as_str(), "=")
            .condition("name", key, "=");
        if let Err(e) = self.conn.execute_update(&q).await {
            catch_missing_table(&self.conn, &self.table, e).await?;
        }
        Ok(())
    }

    async fn delete_multiple(&self, keys: &[String]) -> Result<()> {
        for chunk in keys.chunks(1000) {
            let mut q = self.conn.delete(&self.table);
            q.condition(
                "name",
                CondValue::list(chunk.iter().map(String::as_str)),
                "IN",
            )
            .condition("collection", self.collection.as_str(), "=");
            if let Err(e) = self.conn.execute_delete(&q).await {
                catch_missing_table(&self.conn, &self.table, e).await?;
            }
        }
        Ok(())
    }

    async fn delete_all(&self) -> Result<()> {
        let mut q = self.conn.delete(&self.table);
        q.condition("collection", self.collection.as_str(), "=");
        if let Err(e) = self.conn.execute_delete(&q).await {
            catch_missing_table(&self.conn, &self.table, e).await?;
        }
        Ok(())
    }
}

/// `DatabaseStorageExpirable` (`keyvalue.expirable.database`): one
/// collection of `key_value_expire`.
#[derive(Debug, Clone)]
pub struct DatabaseStorageExpirable(DatabaseStorage);

impl DatabaseStorageExpirable {
    /// The collection `collection` of the `key_value_expire` table.
    pub fn new(conn: Arc<Connection>, collection: &str, time: Arc<dyn TimeInterface>) -> Self {
        Self(DatabaseStorage {
            conn,
            collection: collection.to_owned(),
            table: "key_value_expire".into(),
            time: Some(time),
        })
    }

    fn time(&self) -> i64 {
        self.0.time.as_ref().map_or(0, |t| t.request_time())
    }

    /// `KeyValueDatabaseExpirableFactory::garbageCollection()`: deletes the
    /// expired rows of all collections.
    pub async fn garbage_collection(conn: &Connection, time: &dyn TimeInterface) -> Result<()> {
        let mut q = conn.delete("key_value_expire");
        q.condition("expire", time.request_time(), "<");
        if let Err(e) = conn.execute_delete(&q).await {
            catch_missing_table(conn, "key_value_expire", e).await?;
        }
        Ok(())
    }
}

#[async_trait::async_trait]
impl KeyValueStore for DatabaseStorageExpirable {
    fn collection(&self) -> &str {
        self.0.collection()
    }
    async fn has(&self, key: &str) -> Result<bool> {
        self.0.has(key).await
    }
    async fn get_multiple(&self, keys: &[String]) -> Result<Vec<(String, Json)>> {
        self.0.get_multiple(keys).await
    }
    async fn get_all(&self) -> Result<Vec<(String, Json)>> {
        self.0.get_all().await
    }
    async fn get_all_keys(&self) -> Result<Vec<String>> {
        self.0.get_all_keys().await
    }
    async fn set(&self, key: &str, value: &Json) -> Result<()> {
        self.0.set(key, value).await
    }
    async fn set_multiple(&self, data: &[(String, Json)]) -> Result<()> {
        self.0.set_multiple(data).await
    }
    async fn set_if_not_exists(&self, key: &str, value: &Json) -> Result<bool> {
        self.0.set_if_not_exists(key, value).await
    }
    async fn rename(&self, key: &str, new_key: &str) -> Result<()> {
        self.0.rename(key, new_key).await
    }
    async fn delete_multiple(&self, keys: &[String]) -> Result<()> {
        self.0.delete_multiple(keys).await
    }
    async fn delete_all(&self) -> Result<()> {
        self.0.delete_all().await
    }
}

#[async_trait::async_trait]
impl KeyValueStoreExpirable for DatabaseStorageExpirable {
    async fn set_with_expire(&self, key: &str, value: &Json, expire: i64) -> Result<()> {
        let at = self.time() + expire;
        self.0
            .upsert_or_create(&[(key.to_owned(), value.clone())], Some(at))
            .await
    }

    async fn set_with_expire_if_not_exists(
        &self,
        key: &str,
        value: &Json,
        expire: i64,
    ) -> Result<bool> {
        if self.has(key).await? {
            return Ok(false);
        }
        self.set_with_expire(key, value, expire).await?;
        Ok(true)
    }
}

/// `MemoryStorage` (`keyvalue.memory`): one collection in process memory,
/// in insertion order.
#[derive(Debug)]
pub struct MemoryStorage {
    collection: String,
    data: Mutex<Vec<(String, Json)>>,
}

impl MemoryStorage {
    /// An empty collection.
    pub fn new(collection: &str) -> Self {
        Self {
            collection: collection.to_owned(),
            data: Mutex::new(Vec::new()),
        }
    }

    fn lock(&self) -> MutexGuard<'_, Vec<(String, Json)>> {
        self.data.lock().unwrap_or_else(|e| e.into_inner())
    }
}

#[async_trait::async_trait]
impl KeyValueStore for MemoryStorage {
    fn collection(&self) -> &str {
        &self.collection
    }

    async fn has(&self, key: &str) -> Result<bool> {
        Ok(self.lock().iter().any(|(k, _)| k == key))
    }

    async fn get_multiple(&self, keys: &[String]) -> Result<Vec<(String, Json)>> {
        let data = self.lock();
        Ok(keys
            .iter()
            .filter_map(|k| data.iter().find(|(x, _)| x == k).cloned())
            .collect())
    }

    async fn get_all(&self) -> Result<Vec<(String, Json)>> {
        Ok(self.lock().clone())
    }

    async fn set(&self, key: &str, value: &Json) -> Result<()> {
        let mut data = self.lock();
        match data.iter_mut().find(|(k, _)| k == key) {
            Some(slot) => slot.1 = value.clone(),
            None => data.push((key.to_owned(), value.clone())),
        }
        Ok(())
    }

    async fn set_if_not_exists(&self, key: &str, value: &Json) -> Result<bool> {
        let mut data = self.lock();
        if data.iter().any(|(k, _)| k == key) {
            return Ok(false);
        }
        data.push((key.to_owned(), value.clone()));
        Ok(true)
    }

    async fn rename(&self, key: &str, new_key: &str) -> Result<()> {
        let mut data = self.lock();
        let Some(pos) = data.iter().position(|(k, _)| k == key) else {
            return Ok(());
        };
        let (_, v) = data.remove(pos);
        data.retain(|(k, _)| k != new_key);
        data.push((new_key.to_owned(), v));
        Ok(())
    }

    async fn delete_multiple(&self, keys: &[String]) -> Result<()> {
        self.lock().retain(|(k, _)| !keys.contains(k));
        Ok(())
    }

    async fn delete_all(&self) -> Result<()> {
        self.lock().clear();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[tokio::test]
    async fn memory_storage() {
        let kv = MemoryStorage::new("c");
        kv.set("a", &json!(1)).await.unwrap();
        assert!(!kv.set_if_not_exists("a", &json!(2)).await.unwrap());
        assert!(kv.set_if_not_exists("b", &json!({"x": [1]})).await.unwrap());
        kv.rename("a", "a2").await.unwrap();
        assert_eq!(kv.get("a2").await.unwrap(), Some(json!(1)));
        assert_eq!(kv.get("a").await.unwrap(), None);
        assert_eq!(kv.get_all_keys().await.unwrap(), ["b", "a2"]);
        kv.set_as("t", &vec![1u8, 2]).await.unwrap();
        assert_eq!(kv.get_as::<Vec<u8>>("t").await.unwrap(), Some(vec![1, 2]));
        kv.delete("b").await.unwrap();
        assert!(!kv.has("b").await.unwrap());
        kv.delete_all().await.unwrap();
        assert!(kv.get_all().await.unwrap().is_empty());
    }
}
