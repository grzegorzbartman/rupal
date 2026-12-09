//! Cache storage: the `CacheBackendInterface` of Drupal as [`CacheBackend`],
//! a [`MemoryBackend`], and (feature `database`) the database backend on the
//! PHP `cache_<bin>` table schema with cache tag checksums in `cachetags`.
//!
//! Data format: cache data is
//! Rust-only. A string is stored as its bytes with `serialized = 0` (the
//! same as PHP). Any other value is stored as JSON with `serialized = 2`
//! ([`SERIALIZED_JSON`]). A row with `serialized = 1` holds PHP
//! `serialize()` data that PHP Drupal wrote: Rupal treats it as a cache miss.

mod chained;
mod invalidator;
mod memory;
mod prefixed;

#[cfg(feature = "database")]
mod checksum;
#[cfg(feature = "database")]
mod database;

pub use chained::{ChainedFastBackend, LAST_WRITE_TIMESTAMP_PREFIX};
pub use invalidator::{CacheTagsInvalidator, TagInvalidator};
pub use memory::MemoryBackend;
pub use prefixed::{PrefixedBackend, RUPAL_CID_PREFIX};

#[cfg(feature = "database")]
pub use checksum::{
    CacheTagsChecksum, CacheTagsScope, DatabaseCacheTagsChecksum,
    INVALID_CHECKSUM_WHILE_IN_TRANSACTION, invalidate_tags_now,
};
#[cfg(feature = "database")]
pub use database::{DEFAULT_MAX_ROWS, DatabaseBackend, MAX_ITEMS_PER_CACHE_SET, normalize_cid};

use std::cmp::Ordering;

/// `CacheBackendInterface::CACHE_PERMANENT`.
pub const CACHE_PERMANENT: i64 = -1;

/// The `serialized` column value of a row whose data is PHP `serialize()`
/// output (written by PHP Drupal; never by Rupal).
pub const SERIALIZED_PHP: i64 = 1;

/// The `serialized` column value of a row whose data is JSON (Rupal format).
pub const SERIALIZED_JSON: i64 = 2;

/// Cached data. A JSON string is stored as a raw string (`serialized = 0`).
pub type CacheData = serde_json::Value;

/// A cache item (`$cache` object of `get()`).
#[derive(Debug, Clone, PartialEq)]
pub struct CacheItem {
    /// The cache ID as the caller gave it (not normalized).
    pub cid: String,
    /// The data.
    pub data: CacheData,
    /// Creation time in seconds with milliseconds.
    pub created: f64,
    /// Expiry time or [`CACHE_PERMANENT`].
    pub expire: i64,
    /// Cache tags, sorted.
    pub tags: Vec<String>,
    /// `false` when the item expired or one of its tags was invalidated.
    pub valid: bool,
    /// The tag checksum when the item was saved (database backend).
    pub checksum: String,
}

/// One item for [`CacheBackend::set_multiple`] (`['data' => ..., 'expire' => ..., 'tags' => ...]`).
#[derive(Debug, Clone, PartialEq)]
pub struct CacheSet {
    /// The data.
    pub data: CacheData,
    /// Expiry time or [`CACHE_PERMANENT`].
    pub expire: i64,
    /// Cache tags.
    pub tags: Vec<String>,
}

impl CacheSet {
    /// A permanent item without tags.
    pub fn new(data: impl Into<CacheData>) -> Self {
        Self {
            data: data.into(),
            expire: CACHE_PERMANENT,
            tags: Vec::new(),
        }
    }

    /// Sets the expiry time.
    pub fn expire(mut self, expire: i64) -> Self {
        self.expire = expire;
        self
    }

    /// Sets the cache tags.
    pub fn tags(mut self, tags: &[&str]) -> Self {
        self.tags = tags.iter().map(|t| (*t).to_owned()).collect();
        self
    }
}

/// An error of a cache backend.
#[derive(Debug, thiserror::Error)]
pub enum CacheError {
    /// A database error.
    #[cfg(feature = "database")]
    #[error(transparent)]
    Database(#[from] rupal_database::Error),
    /// Stored data is not valid JSON.
    #[error("cache data: {0}")]
    Json(#[from] serde_json::Error),
}

/// A result of the cache storage.
pub type Result<T, E = CacheError> = std::result::Result<T, E>;

/// `CacheBackendInterface`. All methods are async because the database
/// backend runs queries.
#[async_trait::async_trait]
pub trait CacheBackend: Send + Sync + std::fmt::Debug {
    /// `get($cid, $allow_invalid)`.
    async fn get(&self, cid: &str, allow_invalid: bool) -> Result<Option<CacheItem>> {
        let mut cids = vec![cid.to_owned()];
        Ok(self
            .get_multiple(&mut cids, allow_invalid)
            .await?
            .into_iter()
            .next())
    }

    /// `getMultiple(&$cids, $allow_invalid)`: returns the found items and
    /// leaves only the cache IDs that were not found in `cids`.
    async fn get_multiple(
        &self,
        cids: &mut Vec<String>,
        allow_invalid: bool,
    ) -> Result<Vec<CacheItem>>;

    /// `set($cid, $data, $expire, $tags)`.
    async fn set(&self, cid: &str, data: CacheData, expire: i64, tags: &[String]) -> Result<()> {
        let item = CacheSet {
            data,
            expire,
            tags: tags.to_vec(),
        };
        self.set_multiple(vec![(cid.to_owned(), item)]).await
    }

    /// `setMultiple($items)`.
    async fn set_multiple(&self, items: Vec<(String, CacheSet)>) -> Result<()>;

    /// `delete($cid)`.
    async fn delete(&self, cid: &str) -> Result<()> {
        self.delete_multiple(&[cid.to_owned()]).await
    }

    /// `deleteMultiple($cids)`.
    async fn delete_multiple(&self, cids: &[String]) -> Result<()>;

    /// `deleteAll()`.
    async fn delete_all(&self) -> Result<()>;

    /// `invalidate($cid)`: the item expires at request time - 1.
    async fn invalidate(&self, cid: &str) -> Result<()> {
        self.invalidate_multiple(&[cid.to_owned()]).await
    }

    /// `invalidateMultiple($cids)`.
    async fn invalidate_multiple(&self, cids: &[String]) -> Result<()>;

    /// Marks all items as invalid. Drupal 12 removed `invalidateAll()` from
    /// the interface; this has the Drupal 10 semantics (expire = request
    /// time - 1 for all items).
    async fn invalidate_all(&self) -> Result<()>;

    /// `garbageCollection()`.
    async fn garbage_collection(&self) -> Result<()>;

    /// `removeBin()`.
    async fn remove_bin(&self) -> Result<()>;
}

/// PHP `sort()` with `SORT_REGULAR` for cache tags: two numeric strings
/// compare as numbers, other strings byte by byte.
pub(crate) fn php_sort_tags(tags: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::with_capacity(tags.len());
    for t in tags {
        if !out.contains(t) {
            out.push(t.clone());
        }
    }
    out.sort_by(|a, b| php_compare(a, b));
    out
}

fn php_numeric(s: &str) -> Option<f64> {
    let t = s.trim_matches(|c: char| matches!(c, ' ' | '\t' | '\n' | '\r' | '\x0b' | '\x0c'));
    // PHP numeric strings: integer or float notation, no hex, no inf/nan.
    if !t
        .bytes()
        .all(|b| b.is_ascii_digit() || matches!(b, b'+' | b'-' | b'.' | b'e' | b'E'))
    {
        return None;
    }
    t.parse::<f64>().ok()
}

fn php_compare(a: &str, b: &str) -> Ordering {
    match (php_numeric(a), php_numeric(b)) {
        (Some(x), Some(y)) => x.partial_cmp(&y).unwrap_or(Ordering::Equal),
        _ => a.as_bytes().cmp(b.as_bytes()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tags_are_unique_and_sorted_like_php() {
        let tags: Vec<String> = ["tag2", "tag1", "tag1", "10", "9", "B", "a"]
            .iter()
            .map(|s| (*s).to_owned())
            .collect();
        assert_eq!(php_sort_tags(&tags), ["9", "10", "B", "a", "tag1", "tag2"]);
    }
}
