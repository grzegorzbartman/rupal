//! `ChainedFastBackend`: a fast local bin (memory) in front of a consistent
//! shared bin (database). The consistent bin stores the time of the last
//! write (`last_write_timestamp_cache_<bin>`); fast items older than that are
//! misses, so several processes stay consistent.
//!
//! PHP reads the last write time once per request (a new object per
//! request). A Rupal backend lives across requests: call
//! [`ChainedFastBackend::reset`] at the start of each request.

use super::{CacheBackend, CacheData, CacheItem, CacheSet, Result, TagInvalidator};
use rupal_kernel::TimeInterface;
use std::sync::{Arc, Mutex, MutexGuard};

/// `ChainedFastBackend::LAST_WRITE_TIMESTAMP_PREFIX`.
pub const LAST_WRITE_TIMESTAMP_PREFIX: &str = "last_write_timestamp_";

fn round3(f: f64) -> f64 {
    (f * 1000.0).round() / 1000.0
}

/// `Drupal\Core\Cache\ChainedFastBackend`.
#[derive(Debug)]
pub struct ChainedFastBackend {
    consistent: Arc<dyn CacheBackend>,
    fast: Arc<dyn CacheBackend>,
    invalidators: Vec<Arc<dyn TagInvalidator>>,
    bin: String,
    time: Arc<dyn TimeInterface>,
    last_write: Mutex<Option<f64>>,
}

impl ChainedFastBackend {
    /// A chain for bin `bin` (without `cache_`). `invalidators` are the
    /// backends of the chain that invalidate by tag themselves (PHP checks
    /// `instanceof CacheTagsInvalidatorInterface`), usually the fast bin.
    pub fn new(
        consistent: Arc<dyn CacheBackend>,
        fast: Arc<dyn CacheBackend>,
        invalidators: Vec<Arc<dyn TagInvalidator>>,
        bin: &str,
        time: Arc<dyn TimeInterface>,
    ) -> Self {
        Self {
            consistent,
            fast,
            invalidators,
            bin: format!("cache_{bin}"),
            time,
            last_write: Mutex::new(None),
        }
    }

    fn slot(&self) -> MutexGuard<'_, Option<f64>> {
        self.last_write.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn timestamp_cid(&self) -> String {
        format!("{LAST_WRITE_TIMESTAMP_PREFIX}{}", self.bin)
    }

    /// `reset()`: reads the last write time again on the next call.
    pub fn reset(&self) {
        *self.slot() = None;
    }

    /// `getLastWriteTimestamp()`: 0 when no write was recorded.
    async fn last_write_timestamp(&self) -> Result<f64> {
        if let Some(t) = *self.slot() {
            return Ok(t);
        }
        let t = self
            .consistent
            .get(&self.timestamp_cid(), false)
            .await?
            .and_then(|i| i.data.as_f64())
            .unwrap_or(0.0);
        *self.slot() = Some(t);
        Ok(t)
    }

    /// `markAsOutdated()`: the last write time becomes now + 1 second.
    async fn mark_as_outdated(&self) -> Result<()> {
        let now = self.time.current_micro_time();
        if round3(now + 0.001) > self.last_write_timestamp().await? {
            let t = round3(now + 1.0);
            *self.slot() = Some(t);
            self.consistent
                .set(
                    &self.timestamp_cid(),
                    CacheData::from(t),
                    super::CACHE_PERMANENT,
                    &[],
                )
                .await?;
        }
        Ok(())
    }
}

#[async_trait::async_trait]
impl CacheBackend for ChainedFastBackend {
    async fn get_multiple(
        &self,
        cids: &mut Vec<String>,
        allow_invalid: bool,
    ) -> Result<Vec<CacheItem>> {
        let original = cids.clone();
        let mut found: Vec<CacheItem> = Vec::new();
        let last_write = self.last_write_timestamp().await?;
        if last_write == 0.0 {
            self.mark_as_outdated().await?;
        }
        let compare = round3(self.time.current_micro_time());
        if last_write > 0.0 && compare > last_write {
            let mut rest = cids.clone();
            let items = match self.fast.get_multiple(&mut rest, allow_invalid).await {
                Ok(items) => items,
                Err(_) => {
                    rest = original.clone();
                    Vec::new()
                }
            };
            for item in items {
                if item.created < last_write {
                    // Written before the last write elsewhere: ask again.
                    rest.push(item.cid.clone());
                } else {
                    found.push(item);
                }
            }
            // Keep the order of the request.
            *cids = original
                .iter()
                .filter(|c| rest.contains(c))
                .cloned()
                .collect();
        }
        if !cids.is_empty() {
            for item in self.consistent.get_multiple(cids, allow_invalid).await? {
                if (!allow_invalid || item.valid) && compare > last_write {
                    self.fast
                        .set(&item.cid, item.data.clone(), item.expire, &item.tags)
                        .await?;
                }
                found.push(item);
            }
        }
        cids.retain(|c| !found.iter().any(|i| &i.cid == c));
        Ok(found)
    }

    async fn set_multiple(&self, items: Vec<(String, CacheSet)>) -> Result<()> {
        let mut cids: Vec<String> = items.iter().map(|(c, _)| c.clone()).collect();
        let cached = self.consistent.get_multiple(&mut cids, false).await?;
        self.consistent.set_multiple(items).await?;
        if !cached.is_empty() {
            self.mark_as_outdated().await?;
        }
        Ok(())
    }

    async fn delete_multiple(&self, cids: &[String]) -> Result<()> {
        self.consistent.delete_multiple(cids).await?;
        self.mark_as_outdated().await
    }

    async fn delete_all(&self) -> Result<()> {
        self.consistent.delete_all().await?;
        self.mark_as_outdated().await
    }

    async fn invalidate_multiple(&self, cids: &[String]) -> Result<()> {
        self.consistent.invalidate_multiple(cids).await?;
        self.mark_as_outdated().await
    }

    async fn invalidate_all(&self) -> Result<()> {
        self.consistent.invalidate_all().await?;
        self.mark_as_outdated().await
    }

    async fn garbage_collection(&self) -> Result<()> {
        self.consistent.garbage_collection().await?;
        self.fast.garbage_collection().await
    }

    async fn remove_bin(&self) -> Result<()> {
        self.consistent.remove_bin().await?;
        self.fast.remove_bin().await
    }
}

#[async_trait::async_trait]
impl TagInvalidator for ChainedFastBackend {
    async fn invalidate_tags(&self, tags: &[String]) -> Result<()> {
        for i in &self.invalidators {
            i.invalidate_tags(tags).await?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::MemoryBackend;
    use rupal_kernel::ManualTime;
    use serde_json::json;

    /// Two processes: each has its own fast bin, both share the consistent bin.
    #[tokio::test]
    async fn a_write_in_one_process_hides_stale_fast_items_in_another() {
        let time = Arc::new(ManualTime::new(1000));
        let t: Arc<dyn TimeInterface> = time.clone();
        let shared: Arc<dyn CacheBackend> = Arc::new(MemoryBackend::new(t.clone()));
        let fast_a = Arc::new(MemoryBackend::new(t.clone()));
        let fast_b = Arc::new(MemoryBackend::new(t.clone()));
        let a = ChainedFastBackend::new(
            shared.clone(),
            fast_a.clone(),
            vec![fast_a.clone()],
            "x",
            t.clone(),
        );
        let b = ChainedFastBackend::new(
            shared.clone(),
            fast_b.clone(),
            vec![fast_b.clone()],
            "x",
            t.clone(),
        );

        a.set("k", json!(1), crate::CACHE_PERMANENT, &[])
            .await
            .unwrap();
        // First read marks the bin as written (timestamp now + 1 s).
        assert_eq!(b.get("k", false).await.unwrap().unwrap().data, json!(1));
        time.advance(2.0);
        b.reset();
        // Now B reads and fills its fast bin.
        assert_eq!(b.get("k", false).await.unwrap().unwrap().data, json!(1));
        assert!(fast_b.get("k", false).await.unwrap().is_some());
        time.advance(2.0);
        // A overwrites: the last write time moves forward.
        a.reset();
        a.set("k", json!(2), crate::CACHE_PERMANENT, &[])
            .await
            .unwrap();
        b.reset();
        // B's fast item is older than the last write: B reads the new value.
        assert_eq!(b.get("k", false).await.unwrap().unwrap().data, json!(2));
        a.invalidate_tags(&["t".to_owned()]).await.unwrap();
    }
}
