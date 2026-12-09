//! Install-time `key_value` rows in PHP `serialize()` format.
//!
//! The installer writes the collections that PHP Drupal reads while it boots
//! and rebuilds (`system.schema`, `post_update`, `state`,
//! `config.entity.key_store.*`, `entity.storage_schema.sql`) as PHP
//! `serialize()` data of scalars and arrays. `rupal-keyvalue` reads these
//! rows through its PHP read fallback, so Rupal and PHP Drupal can both
//! boot on an installed database. Values are never PHP objects.

use rupal_database::{Connection, Value as DbValue};
use rupal_php_compat::{PhpArray, Value, serialize};

use crate::InstallError;

/// Writes `key_value` rows; creates the table on first use.
#[derive(Debug, Clone, Copy)]
pub struct KeyValueWriter<'c> {
    conn: &'c Connection,
}

impl<'c> KeyValueWriter<'c> {
    /// A writer on `conn`.
    #[must_use]
    pub fn new(conn: &'c Connection) -> Self {
        Self { conn }
    }

    /// Creates the `key_value` table (PHP `ensureTableExists()`).
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn ensure_table(&self) -> Result<(), InstallError> {
        if !self.conn.table_exists("key_value").await? {
            self.conn
                .create_table("key_value", &rupal_keyvalue::schema::key_value())
                .await?;
        }
        Ok(())
    }

    /// `set($key, $value)` in `collection`.
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn set(
        &self,
        collection: &str,
        name: &str,
        value: &Value,
    ) -> Result<(), InstallError> {
        self.ensure_table().await?;
        let mut q = self.conn.merge("key_value");
        q.keys([
            ("collection", DbValue::from(collection)),
            ("name", DbValue::from(name)),
        ])
        .fields([("value", DbValue::Bytes(serialize(value)))]);
        self.conn.execute_merge(&q).await?;
        Ok(())
    }

    /// `get($key)`: the PHP value of a row written by this writer (or PHP).
    ///
    /// # Errors
    ///
    /// A database error or a value that is not PHP `serialize()` data.
    pub async fn get(&self, collection: &str, name: &str) -> Result<Option<Value>, InstallError> {
        self.ensure_table().await?;
        let mut args = rupal_database::Args::new();
        args.add(":c", collection);
        args.add(":n", name);
        let v = self
            .conn
            .fetch_field(
                "SELECT value FROM {key_value} WHERE collection = :c AND name = :n",
                &args,
            )
            .await?;
        let bytes = match v {
            Some(DbValue::Bytes(b)) => b,
            Some(DbValue::Str(s)) => s.into_bytes(),
            _ => return Ok(None),
        };
        match rupal_php_compat::unserialize(&bytes) {
            Ok(v) => Ok(Some(v)),
            // A row that Rupal wrote at runtime (JSON).
            Err(e) => rupal_keyvalue::decode_stored(&bytes)
                .map(|j| Some(rupal_keyvalue::json_to_php(&j)))
                .map_err(|_| InstallError::Data(format!("key_value {collection}.{name}: {e}"))),
        }
    }

    /// `delete($key)` in `collection`.
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn delete(&self, collection: &str, name: &str) -> Result<(), InstallError> {
        self.ensure_table().await?;
        let mut q = self.conn.delete("key_value");
        q.condition("collection", collection, "=")
            .condition("name", name, "=");
        self.conn.execute_delete(&q).await?;
        Ok(())
    }

    /// The names in `collection`, sorted.
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn names(&self, collection: &str) -> Result<Vec<String>, InstallError> {
        self.ensure_table().await?;
        let mut args = rupal_database::Args::new();
        args.add(":c", collection);
        let rows = self
            .conn
            .fetch_all(
                "SELECT name FROM {key_value} WHERE collection = :c ORDER BY name",
                &args,
            )
            .await?;
        Ok(rows
            .iter()
            .filter_map(|r| r.get("name").and_then(DbValue::to_php_string))
            .collect())
    }

    /// Appends `item` to the list stored at `name` (a new list when missing),
    /// like `KeyValueStoreInterface::set($key, array_merge($old, [$item]))`.
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn append(
        &self,
        collection: &str,
        name: &str,
        item: Value,
    ) -> Result<(), InstallError> {
        let mut list = match self.get(collection, name).await? {
            Some(Value::Array(a)) => a,
            _ => PhpArray::new(),
        };
        list.push(item);
        self.set(collection, name, &Value::Array(list)).await
    }
}
