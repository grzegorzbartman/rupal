//! `Drupal\Core\Cache\DatabaseBackend` on the PHP `cache_<bin>` table schema.

use super::checksum::INVALID_CHECKSUM_WHILE_IN_TRANSACTION;
use super::{
    CACHE_PERMANENT, CacheBackend, CacheData, CacheItem, CacheSet, CacheTagsChecksum, Result,
    SERIALIZED_JSON, php_sort_tags,
};
use base64::Engine;
use rupal_database::schema::{
    ColumnSize, ColumnType, DefaultValue, FieldSpec, KeyColumn, TableSpec,
};
use rupal_database::{CondValue, Connection, Driver, Row, Value};
use rupal_kernel::TimeInterface;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::sync::Arc;

/// `DatabaseBackend::DEFAULT_MAX_ROWS`.
pub const DEFAULT_MAX_ROWS: u64 = 5000;

/// `DatabaseBackend::MAX_ITEMS_PER_CACHE_SET`.
pub const MAX_ITEMS_PER_CACHE_SET: usize = 100;

/// `Crypt::hashBase64()` (same as `rupal_component::crypt::hash_base64`).
fn hash_base64(data: &[u8]) -> String {
    let hash = Sha256::digest(data);
    base64::engine::general_purpose::STANDARD
        .encode(hash)
        .replace('+', "-")
        .replace('/', "_")
        .replace('=', "")
}

/// `DatabaseBackend::normalizeCid()`: an ASCII cache ID of at most 255
/// bytes without a trailing space is kept. A longer ASCII ID is cut and gets
/// the hash at the end; a non-ASCII ID becomes the hash.
pub fn normalize_cid(cid: &str) -> String {
    let ascii = cid.is_ascii();
    if cid.len() <= 255 && ascii && !cid.ends_with(' ') {
        return cid.to_owned();
    }
    let hash = hash_base64(cid.as_bytes());
    if !ascii {
        return hash;
    }
    let keep = cid.len().min(255 - hash.len());
    format!("{}{hash}", &cid[..keep])
}

/// A cache bin in the database table `cache_<bin>`.
#[derive(Debug)]
pub struct DatabaseBackend {
    conn: Arc<Connection>,
    checksum: Arc<dyn CacheTagsChecksum>,
    bin: String,
    time: Arc<dyn TimeInterface>,
    max_rows: Option<u64>,
}

fn field(type_: ColumnType, description: &str) -> FieldSpec {
    FieldSpec {
        description: Some(description.to_owned()),
        ..FieldSpec::of(type_)
    }
}

impl DatabaseBackend {
    /// A bin: `bin` without the `cache_` prefix (`render`, `data`, ...).
    /// `max_rows` is `Some(DEFAULT_MAX_ROWS)` by default; `None` is
    /// `MAXIMUM_NONE` (no bound).
    pub fn new(
        conn: Arc<Connection>,
        checksum: Arc<dyn CacheTagsChecksum>,
        bin: &str,
        time: Arc<dyn TimeInterface>,
        max_rows: Option<u64>,
    ) -> Self {
        Self {
            conn,
            checksum,
            bin: format!("cache_{bin}"),
            time,
            max_rows,
        }
    }

    /// The table name (`cache_<bin>`).
    pub fn table(&self) -> &str {
        &self.bin
    }

    /// `getMaxRows()`.
    pub fn max_rows(&self) -> Option<u64> {
        self.max_rows
    }

    /// `schemaDefinition()`: the same table as PHP.
    pub fn schema_definition() -> TableSpec {
        TableSpec {
            description: Some("Storage for the cache API.".into()),
            fields: vec![
                (
                    "cid".into(),
                    FieldSpec {
                        binary: Some(true),
                        ..field(ColumnType::VarcharAscii, "Primary Key: Unique cache ID.")
                            .length(255)
                            .not_null(true)
                            .default_value(DefaultValue::Str(String::new()))
                    },
                ),
                (
                    "data".into(),
                    field(ColumnType::Blob, "A collection of data to cache.")
                        .not_null(false)
                        .size(ColumnSize::Big),
                ),
                (
                    "expire".into(),
                    field(
                        ColumnType::Int,
                        "A Unix timestamp indicating when the cache entry should expire, or -1 for never.",
                    )
                    .not_null(true)
                    .default_value(DefaultValue::Int(0))
                    .size(ColumnSize::Big),
                ),
                (
                    "created".into(),
                    FieldSpec {
                        precision: Some(14),
                        scale: Some(3),
                        ..field(
                            ColumnType::Numeric,
                            "A timestamp with millisecond precision indicating when the cache entry was created.",
                        )
                        .not_null(true)
                        .default_value(DefaultValue::Int(0))
                    },
                ),
                (
                    "serialized".into(),
                    field(
                        ColumnType::Int,
                        "A flag to indicate whether content is serialized (1) or not (0).",
                    )
                    .size(ColumnSize::Small)
                    .not_null(true)
                    .default_value(DefaultValue::Int(0)),
                ),
                (
                    "tags".into(),
                    field(
                        ColumnType::Text,
                        "Space-separated list of cache tags for this entry.",
                    )
                    .size(ColumnSize::Big)
                    .not_null(false),
                ),
                (
                    "checksum".into(),
                    field(
                        ColumnType::VarcharAscii,
                        "The tag invalidation checksum when this entry was saved.",
                    )
                    .length(255)
                    .not_null(true),
                ),
            ],
            indexes: vec![
                ("expire".into(), vec![KeyColumn::new("expire")]),
                ("created".into(), vec![KeyColumn::new("created")]),
            ],
            primary_key: vec![KeyColumn::new("cid")],
            ..TableSpec::default()
        }
    }

    /// `ensureBinExists()`: `true` when this call made the table (or another
    /// process made it at the same time).
    async fn ensure_bin_exists(&self) -> Result<bool> {
        if self.conn.table_exists(&self.bin).await? {
            return Ok(false);
        }
        // A concurrent create fails; Drupal returns TRUE then.
        let _ = self
            .conn
            .create_table(&self.bin, &Self::schema_definition())
            .await;
        Ok(true)
    }

    fn created_now(&self) -> f64 {
        (self.time.current_micro_time() * 1000.0).round() / 1000.0
    }

    /// Decodes one row (`prepareItem()`); `None` for a miss.
    async fn prepare_item(
        &self,
        row: &Row,
        cid: String,
        allow_invalid: bool,
    ) -> Result<Option<CacheItem>> {
        let raw: Vec<u8> = match row.get("data") {
            Some(Value::Bytes(b)) => b.clone(),
            Some(Value::Str(s)) => s.clone().into_bytes(),
            _ => return Ok(None),
        };
        let tags: Vec<String> = row
            .get_str("tags")
            .filter(|t| !t.is_empty())
            .map(|t| t.split(' ').map(str::to_owned).collect())
            .unwrap_or_default();
        let expire = row.get_i64("expire").unwrap_or(0);
        let checksum = row
            .get("checksum")
            .and_then(Value::to_php_string)
            .unwrap_or_default();
        let mut valid = expire == CACHE_PERMANENT || expire >= self.time.request_time();
        if !self.checksum.is_valid(&checksum, &tags).await? {
            valid = false;
        }
        if !allow_invalid && !valid {
            return Ok(None);
        }
        let data = match row.get_i64("serialized").unwrap_or(0) {
            0 => CacheData::String(String::from_utf8_lossy(&raw).into_owned()),
            SERIALIZED_JSON => serde_json::from_slice(&raw)?,
            // PHP serialize() data that PHP Drupal wrote: a miss for Rupal.
            _ => return Ok(None),
        };
        let created = match row.get("created") {
            Some(Value::Float(f)) => *f,
            Some(Value::Int(i)) => *i as f64,
            Some(Value::Str(s)) => s.trim().parse().unwrap_or(0.0),
            _ => 0.0,
        };
        Ok(Some(CacheItem {
            cid,
            data,
            created,
            expire,
            tags,
            valid,
            checksum,
        }))
    }

    async fn do_set_multiple(&self, items: &[(String, CacheSet)]) -> Result<()> {
        for chunk in items.chunks(MAX_ITEMS_PER_CACHE_SET) {
            let mut values: Vec<Vec<Value>> = Vec::with_capacity(chunk.len());
            for (cid, item) in chunk {
                let tags = php_sort_tags(&item.tags);
                let checksum = self.checksum.get_current_checksum(&tags).await?;
                // Avoid useless writes.
                if checksum == INVALID_CHECKSUM_WHILE_IN_TRANSACTION {
                    continue;
                }
                let (data, serialized) = match &item.data {
                    CacheData::String(s) => (s.clone().into_bytes(), 0),
                    other => (serde_json::to_vec(other)?, SERIALIZED_JSON),
                };
                values.push(vec![
                    Value::from(normalize_cid(cid)),
                    Value::Int(item.expire),
                    Value::Float(self.created_now()),
                    Value::from(tags.join(" ")),
                    Value::from(checksum),
                    Value::Bytes(data),
                    Value::Int(serialized),
                ]);
            }
            if values.is_empty() {
                return Ok(());
            }
            let mut q = self.conn.upsert(&self.bin);
            q.key("cid").fields(&[
                "cid",
                "expire",
                "created",
                "tags",
                "checksum",
                "data",
                "serialized",
            ]);
            for v in values {
                q.values(v);
            }
            self.conn.execute_upsert(&q).await?;
        }
        Ok(())
    }

    async fn do_delete_multiple(&self, cids: &[String]) -> Result<()> {
        for chunk in cids.chunks(1000) {
            let mut q = self.conn.delete(&self.bin);
            q.condition(
                "cid",
                CondValue::list(chunk.iter().map(String::as_str)),
                "IN",
            );
            self.conn.execute_delete(&q).await?;
        }
        Ok(())
    }

    async fn do_invalidate_multiple(&self, cids: &[String]) -> Result<()> {
        let expire = self.time.request_time() - 1;
        for chunk in cids.chunks(1000) {
            let mut q = self.conn.update(&self.bin);
            q.fields([("expire", expire)]).condition(
                "cid",
                CondValue::list(chunk.iter().map(String::as_str)),
                "IN",
            );
            self.conn.execute_update(&q).await?;
        }
        Ok(())
    }

    async fn do_garbage_collection(&self) -> Result<()> {
        if let Some(max) = self.max_rows {
            let mut q = self.conn.select(&self.bin, None);
            if self.conn.driver() == Driver::PgSql {
                // sqlx does not decode PostgreSQL NUMERIC (database guide).
                q.add_expression(
                    &format!("CAST({}.[created] AS VARCHAR)", self.bin),
                    Some("created"),
                    rupal_database::Args::new(),
                );
            } else {
                q.fields(&self.bin, &["created"]);
            }
            q.order_by(&format!("{}.created", self.bin), "DESC")
                .range(max, 1);
            let rows = self.conn.execute_select(&q).await?;
            let first = rows.first().and_then(|r| match r.get("created") {
                Some(Value::Float(f)) => Some(*f),
                Some(Value::Int(i)) => Some(*i as f64),
                Some(Value::Str(s)) => s.trim().parse::<f64>().ok(),
                _ => None,
            });
            if let Some(t) = first.filter(|t| *t != 0.0) {
                let mut d = self.conn.delete(&self.bin);
                d.condition("created", t, "<=");
                self.conn.execute_delete(&d).await?;
            }
        }
        let mut d = self.conn.delete(&self.bin);
        d.condition("expire", CACHE_PERMANENT, "<>").condition(
            "expire",
            self.time.request_time(),
            "<",
        );
        self.conn.execute_delete(&d).await?;
        Ok(())
    }
}

#[async_trait::async_trait]
impl CacheBackend for DatabaseBackend {
    async fn get_multiple(
        &self,
        cids: &mut Vec<String>,
        allow_invalid: bool,
    ) -> Result<Vec<CacheItem>> {
        if cids.is_empty() {
            return Ok(Vec::new());
        }
        let mut mapping: HashMap<String, String> = HashMap::new();
        for cid in cids.iter() {
            mapping.insert(normalize_cid(cid), cid.clone());
        }
        let mut keys: Vec<&str> = mapping.keys().map(String::as_str).collect();
        keys.sort_unstable();
        let mut q = self.conn.select(&self.bin, Some("c"));
        q.fields("c", &["cid", "data"]);
        if self.conn.driver() == Driver::PgSql {
            q.add_expression(
                "CAST(c.created AS VARCHAR)",
                Some("created"),
                rupal_database::Args::new(),
            );
        } else {
            q.fields("c", &["created"]);
        }
        q.fields("c", &["expire", "serialized", "tags", "checksum"])
            .condition("c.cid", CondValue::list(keys), "IN")
            .order_by("c.cid", "ASC");
        let rows = match self.conn.execute_select(&q).await {
            Ok(rows) => rows,
            // PHP ignores all errors here; Rupal only a missing table. The
            // error decides first: another request may make the bin between
            // the read and the check (`Connection::missing_table`).
            Err(e) => {
                if !self.conn.missing_table(&self.bin, &e).await? {
                    return Err(e.into());
                }
                Vec::new()
            }
        };
        let preload: Vec<String> = rows
            .iter()
            .filter_map(|r| r.get_str("tags"))
            .filter(|t| !t.is_empty())
            .flat_map(|t| t.split(' ').map(str::to_owned))
            .collect();
        self.checksum.register_for_preload(&preload);
        let mut found = Vec::new();
        for row in &rows {
            // MySQL reports `cid` (ascii_bin collation) as a binary column.
            let Some(cid) = row
                .get("cid")
                .and_then(Value::to_php_string)
                .and_then(|c| mapping.get(&c))
            else {
                continue;
            };
            if let Some(item) = self.prepare_item(row, cid.clone(), allow_invalid).await? {
                found.push(item);
            }
        }
        cids.retain(|c| !found.iter().any(|i| &i.cid == c));
        Ok(found)
    }

    async fn set_multiple(&self, items: Vec<(String, CacheSet)>) -> Result<()> {
        if self.do_set_multiple(&items).await.is_err() {
            // The bin table can be missing: make it and try again. Another
            // error happens again and goes to the caller.
            self.ensure_bin_exists().await?;
            self.do_set_multiple(&items).await?;
        }
        Ok(())
    }

    async fn delete_multiple(&self, cids: &[String]) -> Result<()> {
        let cids: Vec<String> = cids.iter().map(|c| normalize_cid(c)).collect();
        if let Err(e) = self.do_delete_multiple(&cids).await {
            if self.ensure_bin_exists().await? {
                return Ok(());
            }
            // The table exists: another process made it, or a real error.
            self.do_delete_multiple(&cids).await.map_err(|_| e)?;
        }
        Ok(())
    }

    async fn delete_all(&self) -> Result<()> {
        let q = self.conn.truncate(&self.bin);
        if self.conn.execute_truncate(&q).await.is_err() && !self.ensure_bin_exists().await? {
            self.conn.execute_truncate(&q).await?;
        }
        Ok(())
    }

    async fn invalidate_multiple(&self, cids: &[String]) -> Result<()> {
        let cids: Vec<String> = cids.iter().map(|c| normalize_cid(c)).collect();
        if self.do_invalidate_multiple(&cids).await.is_err()
            && self.conn.table_exists(&self.bin).await?
        {
            self.do_invalidate_multiple(&cids).await?;
        }
        Ok(())
    }

    async fn invalidate_all(&self) -> Result<()> {
        let mut q = self.conn.update(&self.bin);
        q.fields([("expire", self.time.request_time() - 1)]);
        if let Err(e) = self.conn.execute_update(&q).await
            && !self.conn.missing_table(&self.bin, &e).await?
        {
            return Err(e.into());
        }
        Ok(())
    }

    async fn garbage_collection(&self) -> Result<()> {
        // PHP ignores all errors: a missing table has no garbage, and the
        // next run cleans up otherwise.
        let _ = self.do_garbage_collection().await;
        Ok(())
    }

    async fn remove_bin(&self) -> Result<()> {
        if let Err(e) = self.conn.drop_table(&self.bin).await
            && self.conn.table_exists(&self.bin).await?
        {
            return Err(e.into());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_cid_follows_php() {
        assert_eq!(normalize_cid("abc"), "abc");
        let long = "cid-".repeat(80);
        let n = normalize_cid(&long);
        assert_eq!(n.len(), 255);
        assert!(n.starts_with("cid-cid-"));
        // Values from the PHP fixture (DatabaseBackend::normalizeCid()).
        assert_eq!(
            normalize_cid("cid-ü"),
            "3WymPrDQV_PYVdWD3CGPWnt7T91oGKCflOR0Z5WC1nw"
        );
        assert!(n.ends_with("rD94DxdJIcE_5UAMRxv4THtRzIvNe4Ka20bl8xnlTnA"));
        // A trailing space is hashed (MySQL ignores trailing spaces).
        let sp = normalize_cid("sp ");
        assert!(sp.starts_with("sp "));
        assert_eq!(sp.len(), 3 + 43);
    }
}
