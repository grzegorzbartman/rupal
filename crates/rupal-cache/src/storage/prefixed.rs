//! `PrefixedBackend`: a cache bin whose cache IDs get a fixed prefix in the
//! backend.
//!
//! Rupal and PHP Drupal share the `cache_render` table of the reference
//! database. A Rupal row (JSON, `serialized = 2`) under a cache ID that PHP
//! computes makes PHP log an `unserialize()` warning, and the kill switch
//! then makes PHP's response uncacheable; PHP overwrites the row, Rupal
//! overwrites it again. The prefix keeps the two
//! sets of rows apart while the cache IDs after it stay PHP's.
//! Tags, expiry and checksums are not changed: an invalidation by PHP
//! invalidates Rupal's rows and the other way around.

use super::{CacheBackend, CacheData, CacheItem, CacheSet, Result};
use std::sync::Arc;

/// The prefix of Rupal's rows in shared render cache bins.
pub const RUPAL_CID_PREFIX: &str = "rupal:";

/// A cache bin that stores every cache ID as `<prefix><cid>`.
#[derive(Debug, Clone)]
pub struct PrefixedBackend {
    inner: Arc<dyn CacheBackend>,
    prefix: String,
    log_label: Option<String>,
}

impl PrefixedBackend {
    /// `inner` with `prefix` before each cache ID.
    pub fn new(inner: Arc<dyn CacheBackend>, prefix: &str) -> Self {
        Self {
            inner,
            prefix: prefix.to_owned(),
            log_label: None,
        }
    }

    /// With the environment variable `RUPAL_RENDER_CACHE_LOG` set, each
    /// `set()` prints `rupal <label> set: <cid>` (the cache ID without the
    /// prefix) to stderr: the cache ID parity check.
    #[must_use]
    pub fn with_log_label(mut self, label: &str) -> Self {
        self.log_label = Some(label.to_owned());
        self
    }

    /// The prefix.
    pub fn prefix(&self) -> &str {
        &self.prefix
    }

    fn map(&self, cid: &str) -> String {
        format!("{}{cid}", self.prefix)
    }

    fn map_all(&self, cids: &[String]) -> Vec<String> {
        cids.iter().map(|c| self.map(c)).collect()
    }

    fn unmap(&self, cid: &str) -> String {
        cid.strip_prefix(self.prefix.as_str())
            .unwrap_or(cid)
            .to_owned()
    }
}

#[async_trait::async_trait]
impl CacheBackend for PrefixedBackend {
    async fn get_multiple(
        &self,
        cids: &mut Vec<String>,
        allow_invalid: bool,
    ) -> Result<Vec<CacheItem>> {
        let mut mapped = self.map_all(cids);
        let items = self.inner.get_multiple(&mut mapped, allow_invalid).await?;
        *cids = mapped.iter().map(|c| self.unmap(c)).collect();
        Ok(items
            .into_iter()
            .map(|mut i| {
                i.cid = self.unmap(&i.cid);
                i
            })
            .collect())
    }

    async fn set(&self, cid: &str, data: CacheData, expire: i64, tags: &[String]) -> Result<()> {
        if let Some(label) = &self.log_label
            && std::env::var_os("RUPAL_RENDER_CACHE_LOG").is_some()
        {
            eprintln!("rupal {label} set: {cid}");
        }
        self.inner.set(&self.map(cid), data, expire, tags).await
    }

    async fn set_multiple(&self, items: Vec<(String, CacheSet)>) -> Result<()> {
        let items = items
            .into_iter()
            .map(|(cid, item)| (self.map(&cid), item))
            .collect();
        self.inner.set_multiple(items).await
    }

    async fn delete_multiple(&self, cids: &[String]) -> Result<()> {
        self.inner.delete_multiple(&self.map_all(cids)).await
    }

    /// Empties the whole bin (also the rows without the prefix), like
    /// `deleteAll()` of the bin.
    async fn delete_all(&self) -> Result<()> {
        self.inner.delete_all().await
    }

    async fn invalidate_multiple(&self, cids: &[String]) -> Result<()> {
        self.inner.invalidate_multiple(&self.map_all(cids)).await
    }

    async fn invalidate_all(&self) -> Result<()> {
        self.inner.invalidate_all().await
    }

    async fn garbage_collection(&self) -> Result<()> {
        self.inner.garbage_collection().await
    }

    async fn remove_bin(&self) -> Result<()> {
        self.inner.remove_bin().await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::{CACHE_PERMANENT, MemoryBackend};
    use rupal_kernel::ManualTime;

    #[tokio::test]
    async fn stores_under_the_prefix_and_returns_the_plain_cid() {
        let time = Arc::new(ManualTime::new(1_000));
        let inner: Arc<dyn CacheBackend> = Arc::new(MemoryBackend::new(time));
        let prefixed = PrefixedBackend::new(Arc::clone(&inner), RUPAL_CID_PREFIX);
        prefixed
            .set("a:b", serde_json::json!({"x": 1}), CACHE_PERMANENT, &[])
            .await
            .unwrap();
        assert!(inner.get("a:b", false).await.unwrap().is_none());
        assert!(inner.get("rupal:a:b", false).await.unwrap().is_some());
        let mut cids = vec!["a:b".to_owned(), "c".to_owned()];
        let items = prefixed.get_multiple(&mut cids, false).await.unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].cid, "a:b");
        assert_eq!(cids, vec!["c".to_owned()]);
        prefixed.delete("a:b").await.unwrap();
        assert!(inner.get("rupal:a:b", false).await.unwrap().is_none());
    }
}
