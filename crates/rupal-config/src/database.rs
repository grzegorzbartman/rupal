//! `Drupal\Core\Config\DatabaseStorage`, and `CachedStorage` over it
//! ([`DatabaseStorage::cached`]).

use crate::cached::{self, Cached};
use crate::{ConfigError, Result};
use rupal_database::{Args, CondValue, Connection};
use rupal_php_compat::{UnserializeOptions, Value, serialize, unserialize_with};

/// Config writes of this process ([`write_generation`]).
static WRITES: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// A number that changes with every config write or delete of this process
/// (any storage table, any collection). Per-request memos of values derived
/// from config (the calculated permissions of `rupal-http`) compare it to
/// forget what a write in the same request made stale.
#[must_use]
pub fn write_generation() -> u64 {
    WRITES.load(std::sync::atomic::Ordering::SeqCst)
}

fn wrote() {
    WRITES.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
}

#[cfg(test)]
pub(crate) fn wrote_for_tests() {
    wrote();
}

/// Config storage in the `config` table.
///
/// - [`DatabaseStorage::new`]: `config.storage.active` (reads the table).
/// - [`DatabaseStorage::cached`]: `config.storage` (`CachedStorage`): reads
///   go through the `cache_config` bin; `read_multiple()` reads all names in
///   one cache query and fills the misses in one storage query.
///
/// Writes and deletes of both keep `cache_config` in step like PHP's
/// `CachedStorage` (set or delete the item, mark the chained fast bin as
/// outdated), so a cached reader in Rupal or PHP never sees old data.
#[derive(Debug)]
pub struct DatabaseStorage<'c> {
    conn: &'c Connection,
    table: String,
    cached: bool,
    /// Writes update `cache_config` and invalidate cache tags (off for the
    /// installer, [`DatabaseStorage::without_caches`]).
    cache_writes: bool,
}

fn bytes(v: rupal_database::Value) -> Vec<u8> {
    match v {
        rupal_database::Value::Bytes(b) => b,
        rupal_database::Value::Str(s) => s.into_bytes(),
        other => other.to_php_string().unwrap_or_default().into_bytes(),
    }
}

impl<'c> DatabaseStorage<'c> {
    /// Storage on the `config` table of a connection.
    pub fn new(conn: &'c Connection) -> Self {
        Self {
            conn,
            table: "config".to_string(),
            cached: false,
            cache_writes: true,
        }
    }

    /// Storage on another table with the `config` schema, without cache
    /// side effects (`config.storage.snapshot` on `config_snapshot`).
    pub fn with_table(conn: &'c Connection, table: &str) -> Self {
        Self {
            table: table.to_string(),
            cache_writes: false,
            ..Self::new(conn)
        }
    }

    /// Storage without cache side effects: writes do not touch
    /// `cache_config`, and config saves invalidate no cache tags. For the
    /// installer: PHP's installer kernel uses memory cache backends, so
    /// `drush site:install` leaves no `cache_*` or `cachetags` table.
    pub fn without_caches(conn: &'c Connection) -> Self {
        Self {
            cache_writes: false,
            ..Self::new(conn)
        }
    }

    /// False for [`DatabaseStorage::without_caches`].
    pub fn writes_caches(&self) -> bool {
        self.cache_writes
    }

    /// Storage that reads through the `cache_config` bin (PHP
    /// `config.storage`, `CachedStorage`). Use it for runtime reads.
    pub fn cached(conn: &'c Connection) -> Self {
        Self {
            cached: true,
            ..Self::new(conn)
        }
    }

    /// True for [`DatabaseStorage::cached`].
    pub fn is_cached(&self) -> bool {
        self.cached
    }

    /// Reads go through the cache: a cached storage outside a transaction
    /// (inside one, PostgreSQL aborts the transaction when the cache table
    /// is missing; the table is the truth anyway).
    async fn use_cache(&self) -> bool {
        self.cached && !self.conn.in_transaction().await
    }

    /// The connection.
    pub fn connection(&self) -> &'c Connection {
        self.conn
    }

    /// Creates the `config` table if it does not exist, with the same schema as
    /// PHP (`DatabaseStorage::schemaDefinition()`).
    pub async fn ensure_table(&self) -> Result<()> {
        use rupal_database::schema::{
            ColumnSize, ColumnType, DefaultValue, FieldSpec, KeyColumn, TableSpec,
        };
        if self.conn.table_exists(&self.table).await? {
            return Ok(());
        }
        let described = |mut f: FieldSpec, d: &str| {
            f.description = Some(d.to_string());
            f
        };
        let key = |name: &str| {
            described(
                FieldSpec::of(ColumnType::VarcharAscii)
                    .length(255)
                    .not_null(true)
                    .default_value(DefaultValue::Str(String::new())),
                &format!("Primary Key: Config object {name}."),
            )
        };
        let spec = TableSpec {
            description: Some("The base table for configuration data.".to_string()),
            fields: vec![
                ("collection".to_string(), key("collection")),
                ("name".to_string(), key("name")),
                (
                    "data".to_string(),
                    described(
                        FieldSpec::of(ColumnType::Blob)
                            .size(ColumnSize::Big)
                            .not_null(false),
                        "A serialized configuration object data.",
                    ),
                ),
            ],
            primary_key: vec![KeyColumn::new("collection"), KeyColumn::new("name")],
            ..TableSpec::default()
        };
        self.conn.create_table(&self.table, &spec).await?;
        Ok(())
    }

    /// True if the config object exists.
    pub async fn exists(&self, collection: &str, name: &str) -> Result<bool> {
        Ok(self.read_raw(collection, name).await?.is_some())
    }

    /// The stored bytes of a config object (PHP `serialize()`).
    pub async fn read_raw(&self, collection: &str, name: &str) -> Result<Option<Vec<u8>>> {
        let mut q = self.conn.select(&self.table, Some("c"));
        q.fields("c", &["data"])
            .condition("collection", collection, "=")
            .condition("name", name, "=");
        let rows = self.conn.execute_select(&q).await?;
        Ok(rows
            .into_iter()
            .next()
            .and_then(|r| r.into_values().into_iter().next())
            .map(bytes))
    }

    /// The stored value of `name` before a write or delete that the
    /// request's [`crate::ConfigChanges`] records (the active `config`
    /// table, default collection): `Some(old)`; `None` when the write is
    /// not recorded.
    async fn watched_old(&self, collection: &str, name: &str) -> Result<Option<Option<Value>>> {
        if self.table != "config" || !collection.is_empty() || !crate::changes::watched(name) {
            return Ok(None);
        }
        self.read_storage(collection, name).await.map(Some)
    }

    /// Reads a config object. `None` if it does not exist.
    pub async fn read(&self, collection: &str, name: &str) -> Result<Option<Value>> {
        if self.use_cache().await {
            let names = [name.to_owned()];
            let found = self.read_multiple_cached(collection, &names).await?;
            return Ok(found.into_iter().next().map(|(_, v)| v));
        }
        self.read_storage(collection, name).await
    }

    async fn read_storage(&self, collection: &str, name: &str) -> Result<Option<Value>> {
        let Some(raw) = self.read_raw(collection, name).await? else {
            return Ok(None);
        };
        // Config holds arrays and scalars only: no class allowlist.
        unserialize_with(&raw, &UnserializeOptions::default())
            .map(Some)
            .map_err(|e| ConfigError::Decode {
                name: name.to_string(),
                reason: e.to_string(),
            })
    }

    /// `readMultiple($names)`: the existing objects, in name order.
    ///
    /// Cached storage (`CachedStorage::readMultiple()`): one cache query for
    /// all names, one storage query for the misses, which are then cached
    /// (missing objects as PHP `FALSE`). Like PHP, values that are empty
    /// (`array_filter()`) are left out.
    pub async fn read_multiple(
        &self,
        collection: &str,
        names: &[String],
    ) -> Result<Vec<(String, Value)>> {
        if self.use_cache().await {
            return self.read_multiple_cached(collection, names).await;
        }
        self.read_multiple_storage(collection, names).await
    }

    async fn read_multiple_cached(
        &self,
        collection: &str,
        names: &[String],
    ) -> Result<Vec<(String, Value)>> {
        // The objects that this request already read ([`crate::ConfigMemo`]).
        let memo = self.table == "config";
        let mut out: Vec<(String, Value)> = Vec::with_capacity(names.len());
        let mut unread: Vec<String> = Vec::with_capacity(names.len());
        for name in names {
            match memo
                .then(|| crate::memo::object(collection, name))
                .flatten()
            {
                Some(Some(v)) => out.push((name.clone(), v)),
                Some(None) => {}
                None => unread.push(name.clone()),
            }
        }
        if unread.is_empty() {
            out.sort_by(|a, b| a.0.cmp(&b.0));
            out.dedup_by(|a, b| a.0 == b.0);
            return Ok(out);
        }
        let names = unread.as_slice();
        let keys: Vec<String> = names
            .iter()
            .map(|n| cached::cache_key(collection, n))
            .collect();
        let mut hits = cached::get_multiple(self.conn, &keys).await?;
        let mut read: Vec<(String, Value)> = Vec::with_capacity(names.len());
        let mut misses: Vec<String> = Vec::new();
        for (name, key) in names.iter().zip(&keys) {
            match hits.remove(key) {
                Some(Cached::Data(v)) => read.push((name.clone(), v)),
                Some(Cached::Missing) => {}
                None => misses.push(name.clone()),
            }
        }
        if !misses.is_empty() {
            let found = self.read_multiple_storage(collection, &misses).await?;
            let mut by_name: std::collections::HashMap<&str, &Value> =
                found.iter().map(|(n, v)| (n.as_str(), v)).collect();
            let items: Vec<(String, Option<&Value>)> = misses
                .iter()
                .map(|n| (cached::cache_key(collection, n), by_name.remove(n.as_str())))
                .collect();
            cached::set_multiple(self.conn, &items).await?;
            read.extend(found);
        }
        read.retain(|(_, v)| cached::php_truthy(v));
        if memo {
            let known: Vec<(String, Option<Value>)> = names
                .iter()
                .map(|n| {
                    let v = read.iter().find(|(r, _)| r == n).map(|(_, v)| v.clone());
                    (n.clone(), v)
                })
                .collect();
            crate::memo::set_objects(collection, &known);
        }
        out.extend(read);
        out.sort_by(|a, b| a.0.cmp(&b.0));
        out.dedup_by(|a, b| a.0 == b.0);
        Ok(out)
    }

    async fn read_multiple_storage(
        &self,
        collection: &str,
        names: &[String],
    ) -> Result<Vec<(String, Value)>> {
        let mut out = Vec::new();
        if names.is_empty() {
            return Ok(out);
        }
        let mut q = self.conn.select(&self.table, Some("c"));
        let list: Vec<rupal_database::Value> = names.iter().map(|n| n.as_str().into()).collect();
        q.fields("c", &["name", "data"])
            .condition("collection", collection, "=")
            .condition("name", CondValue::List(list), "IN")
            .order_by("name", "ASC");
        for row in self.conn.execute_select(&q).await? {
            let mut values = row.into_values().into_iter();
            let (Some(name), Some(data)) = (values.next(), values.next()) else {
                continue;
            };
            let name = String::from_utf8_lossy(&bytes(name)).into_owned();
            let value =
                unserialize_with(&bytes(data), &UnserializeOptions::default()).map_err(|e| {
                    ConfigError::Decode {
                        name: name.clone(),
                        reason: e.to_string(),
                    }
                })?;
            out.push((name, value));
        }
        Ok(out)
    }

    /// Writes a config object (upsert on collection + name).
    pub async fn write(&self, collection: &str, name: &str, data: &Value) -> Result<()> {
        let old = self.watched_old(collection, name).await?;
        let mut q = self.conn.upsert(&self.table);
        q.keys(&["collection", "name"])
            .fields(&["collection", "name", "data"])
            .values(vec![
                collection.into(),
                name.into(),
                rupal_database::Value::Bytes(serialize(data)),
            ]);
        self.conn.execute_upsert(&q).await?;
        wrote();
        if let Some(old) = old {
            crate::changes::record(name, old, Some(data.clone()));
        }
        if !self.cache_writes {
            return Ok(());
        }
        // CachedStorage::write(): set the cache item (avoids rebuild
        // stampedes), then ChainedFastBackend::markAsOutdated().
        let key = cached::cache_key(collection, name);
        cached::set_multiple(self.conn, &[(key, Some(data))]).await?;
        cached::mark_as_outdated(self.conn).await
    }

    /// Writes the serialized data of a config object as it is (a restore of
    /// rows read with [`DatabaseStorage::read_raw`]).
    pub async fn write_raw(&self, collection: &str, name: &str, raw: &[u8]) -> Result<()> {
        let data = rupal_php_compat::unserialize(raw).map_err(|e| crate::ConfigError::Decode {
            name: name.to_string(),
            reason: e.to_string(),
        })?;
        let old = self.watched_old(collection, name).await?;
        let mut q = self.conn.upsert(&self.table);
        q.keys(&["collection", "name"])
            .fields(&["collection", "name", "data"])
            .values(vec![
                collection.into(),
                name.into(),
                rupal_database::Value::Bytes(raw.to_vec()),
            ]);
        self.conn.execute_upsert(&q).await?;
        wrote();
        if let Some(old) = old {
            crate::changes::record(name, old, Some(data.clone()));
        }
        if !self.cache_writes {
            return Ok(());
        }
        let key = cached::cache_key(collection, name);
        cached::set_multiple(self.conn, &[(key, Some(&data))]).await?;
        cached::mark_as_outdated(self.conn).await
    }

    /// Deletes a config object.
    pub async fn delete(&self, collection: &str, name: &str) -> Result<bool> {
        let old = self.watched_old(collection, name).await?;
        let mut q = self.conn.delete(&self.table);
        q.condition("collection", collection, "=")
            .condition("name", name, "=");
        let deleted = self.conn.execute_delete(&q).await? > 0;
        wrote();
        if deleted && let Some(old) = old {
            crate::changes::record(name, old, None);
        }
        if deleted && self.cache_writes {
            // CachedStorage::delete(): the storage first, then the cache.
            cached::delete_multiple(self.conn, &[cached::cache_key(collection, name)]).await?;
            cached::mark_as_outdated(self.conn).await?;
        }
        Ok(deleted)
    }

    /// Names that start with `prefix`, ordered by name (PHP `listAll()`).
    pub async fn list_all(&self, collection: &str, prefix: &str) -> Result<Vec<String>> {
        if self.table == "config"
            && let Some(names) = crate::memo::list(collection, prefix)
        {
            return Ok(names);
        }
        let names = self.list_all_storage(collection, prefix).await?;
        if self.table == "config" {
            crate::memo::set_lists(collection, &[prefix], &names);
        }
        Ok(names)
    }

    async fn list_all_storage(&self, collection: &str, prefix: &str) -> Result<Vec<String>> {
        let mut q = self.conn.select(&self.table, Some("c"));
        let like = format!("{}%", rupal_database::escape_like(prefix));
        q.fields("c", &["name"])
            .condition("collection", collection, "=")
            .condition("name", CondValue::from(like.as_str()), "LIKE")
            .order_by("collection", "ASC")
            .order_by("name", "ASC");
        let rows = self.conn.execute_select(&q).await?;
        Ok(rows
            .into_iter()
            .filter_map(|r| r.into_values().into_iter().next())
            .map(|v| String::from_utf8_lossy(&bytes(v)).into_owned())
            .collect())
    }

    /// `listAll($prefix)` for several prefixes in one query: the names that
    /// start with any of them, ordered by name, each once.
    pub async fn list_all_prefixes(
        &self,
        collection: &str,
        prefixes: &[&str],
    ) -> Result<Vec<String>> {
        if prefixes.is_empty() {
            return Ok(Vec::new());
        }
        let names = self.list_all_prefixes_storage(collection, prefixes).await?;
        if self.table == "config" {
            crate::memo::set_lists(collection, prefixes, &names);
        }
        Ok(names)
    }

    async fn list_all_prefixes_storage(
        &self,
        collection: &str,
        prefixes: &[&str],
    ) -> Result<Vec<String>> {
        let mut q = self.conn.select(&self.table, Some("c"));
        let mut any = rupal_database::Condition::or();
        for prefix in prefixes {
            let like = format!("{}%", rupal_database::escape_like(prefix));
            any.condition("name", CondValue::from(like.as_str()), "LIKE");
        }
        q.fields("c", &["name"])
            .condition("collection", collection, "=")
            .condition_group(any)
            .order_by("collection", "ASC")
            .order_by("name", "ASC");
        let rows = self.conn.execute_select(&q).await?;
        Ok(rows
            .into_iter()
            .filter_map(|r| r.into_values().into_iter().next())
            .map(|v| String::from_utf8_lossy(&bytes(v)).into_owned())
            .collect())
    }

    /// All collection names except the default collection, ordered.
    pub async fn all_collection_names(&self) -> Result<Vec<String>> {
        let rows = self
            .conn
            .fetch_all(
                "SELECT DISTINCT collection FROM {config} WHERE collection <> :collection ORDER BY collection",
                &[(":collection", "")].into_iter().collect::<Args>(),
            )
            .await?;
        Ok(rows
            .into_iter()
            .filter_map(|r| r.into_values().into_iter().next())
            .map(|v| String::from_utf8_lossy(&bytes(v)).into_owned())
            .collect())
    }
}
