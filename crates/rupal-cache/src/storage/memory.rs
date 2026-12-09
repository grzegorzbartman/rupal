//! `MemoryBackend`: a cache bin in process memory (tests, `cache.backend.memory`).

use super::{
    CACHE_PERMANENT, CacheBackend, CacheItem, CacheSet, Result, TagInvalidator, php_sort_tags,
};
use rupal_kernel::TimeInterface;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard};

#[derive(Debug, Clone)]
struct Stored {
    data: super::CacheData,
    created: f64,
    expire: i64,
    tags: Vec<String>,
}

/// `Drupal\Core\Cache\MemoryBackend`. Items are copied on set and get (PHP
/// serializes them for the same reason). Invalidates by tag itself
/// ([`TagInvalidator`]): add it to the [`super::CacheTagsInvalidator`] as a bin.
#[derive(Debug)]
pub struct MemoryBackend {
    time: Arc<dyn TimeInterface>,
    cache: Mutex<HashMap<String, Stored>>,
}

impl MemoryBackend {
    /// An empty bin.
    pub fn new(time: Arc<dyn TimeInterface>) -> Self {
        Self {
            time,
            cache: Mutex::new(HashMap::new()),
        }
    }

    fn lock(&self) -> MutexGuard<'_, HashMap<String, Stored>> {
        self.cache.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// `reset()`: removes all items.
    pub fn reset(&self) {
        self.lock().clear();
    }

    fn prepare(&self, cid: &str, s: &Stored, allow_invalid: bool) -> Option<CacheItem> {
        let valid = s.expire == CACHE_PERMANENT || s.expire >= self.time.request_time();
        if !allow_invalid && !valid {
            return None;
        }
        Some(CacheItem {
            cid: cid.to_owned(),
            data: s.data.clone(),
            created: s.created,
            expire: s.expire,
            tags: s.tags.clone(),
            valid,
            checksum: String::new(),
        })
    }
}

#[async_trait::async_trait]
impl CacheBackend for MemoryBackend {
    async fn get_multiple(
        &self,
        cids: &mut Vec<String>,
        allow_invalid: bool,
    ) -> Result<Vec<CacheItem>> {
        let cache = self.lock();
        let mut found = Vec::new();
        for cid in cids.iter() {
            if found.iter().any(|i: &CacheItem| &i.cid == cid) {
                continue;
            }
            if let Some(item) = cache
                .get(cid)
                .and_then(|s| self.prepare(cid, s, allow_invalid))
            {
                found.push(item);
            }
        }
        cids.retain(|c| !found.iter().any(|i| &i.cid == c));
        Ok(found)
    }

    async fn set_multiple(&self, items: Vec<(String, CacheSet)>) -> Result<()> {
        let created = self.time.request_time() as f64;
        let mut cache = self.lock();
        for (cid, item) in items {
            cache.insert(
                cid,
                Stored {
                    data: item.data,
                    created,
                    expire: item.expire,
                    tags: php_sort_tags(&item.tags),
                },
            );
        }
        Ok(())
    }

    async fn delete_multiple(&self, cids: &[String]) -> Result<()> {
        let mut cache = self.lock();
        for cid in cids {
            cache.remove(cid);
        }
        Ok(())
    }

    async fn delete_all(&self) -> Result<()> {
        self.lock().clear();
        Ok(())
    }

    async fn invalidate_multiple(&self, cids: &[String]) -> Result<()> {
        let expire = self.time.request_time() - 1;
        let mut cache = self.lock();
        for cid in cids {
            if let Some(s) = cache.get_mut(cid) {
                s.expire = expire;
            }
        }
        Ok(())
    }

    async fn invalidate_all(&self) -> Result<()> {
        let expire = self.time.request_time() - 1;
        for s in self.lock().values_mut() {
            s.expire = expire;
        }
        Ok(())
    }

    async fn garbage_collection(&self) -> Result<()> {
        let now = self.time.request_time();
        self.lock()
            .retain(|_, s| s.expire == CACHE_PERMANENT || s.expire >= now);
        Ok(())
    }

    async fn remove_bin(&self) -> Result<()> {
        self.lock().clear();
        Ok(())
    }
}

#[async_trait::async_trait]
impl TagInvalidator for MemoryBackend {
    async fn invalidate_tags(&self, tags: &[String]) -> Result<()> {
        let expire = self.time.request_time() - 1;
        for s in self.lock().values_mut() {
            if s.tags.iter().any(|t| tags.contains(t)) {
                s.expire = expire;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rupal_kernel::ManualTime;
    use serde_json::json;

    fn tags(t: &[&str]) -> Vec<String> {
        t.iter().map(|s| (*s).to_owned()).collect()
    }

    #[tokio::test]
    async fn memory_backend_follows_php_semantics() {
        let time = Arc::new(ManualTime::new(1000));
        let bin = MemoryBackend::new(time.clone());
        bin.set(
            "a",
            json!({"x": 1}),
            CACHE_PERMANENT,
            &tags(&["t2", "t1", "t1"]),
        )
        .await
        .unwrap();
        bin.set("b", json!("s"), 1010, &[]).await.unwrap();
        let a = bin.get("a", false).await.unwrap().unwrap();
        assert_eq!(a.data, json!({"x": 1}));
        assert_eq!(a.tags, tags(&["t1", "t2"]));
        assert!(a.valid);
        assert_eq!(a.created, 1000.0);

        let mut cids = tags(&["a", "b", "zz"]);
        let found = bin.get_multiple(&mut cids, false).await.unwrap();
        assert_eq!(found.len(), 2);
        assert_eq!(cids, tags(&["zz"]));

        // Expiry uses the request time; expire == request time is valid.
        time.set(1010);
        assert!(bin.get("b", false).await.unwrap().is_some());
        time.set(1011);
        assert!(bin.get("b", false).await.unwrap().is_none());
        let b = bin.get("b", true).await.unwrap().unwrap();
        assert!(!b.valid);

        bin.invalidate_tags(&tags(&["t1"])).await.unwrap();
        assert!(bin.get("a", false).await.unwrap().is_none());
        assert_eq!(bin.get("a", true).await.unwrap().unwrap().expire, 1010);

        bin.set("c", json!(3), CACHE_PERMANENT, &[]).await.unwrap();
        bin.garbage_collection().await.unwrap();
        assert!(bin.get("a", true).await.unwrap().is_none());
        assert!(bin.get("c", false).await.unwrap().is_some());
        bin.invalidate("c").await.unwrap();
        assert!(bin.get("c", false).await.unwrap().is_none());
        bin.delete_all().await.unwrap();
        assert!(bin.get("c", true).await.unwrap().is_none());
    }
}
