//! `CacheTagsInvalidatorInterface` and the `cache_tags.invalidator` service.

use super::Result;
use std::sync::Arc;

/// `CacheTagsInvalidatorInterface` (with the optional `reset()` of
/// `CacheTagsChecksumInterface` and `purge()` of `CacheTagsPurgeInterface`).
#[async_trait::async_trait]
pub trait TagInvalidator: Send + Sync + std::fmt::Debug {
    /// `invalidateTags($tags)`.
    async fn invalidate_tags(&self, tags: &[String]) -> Result<()>;

    /// `reset()`: forgets the static tag cache (checksum providers only).
    fn reset(&self) {}

    /// `purge()`: removes all tag invalidation data (checksum providers only).
    async fn purge(&self) -> Result<()> {
        Ok(())
    }
}

/// The `cache_tags.invalidator` service (`CacheTagsInvalidator`): passes tag
/// invalidations to the invalidators (checksum providers) and to the bins
/// that invalidate by tag themselves (memory bins).
#[derive(Debug, Default, Clone)]
pub struct CacheTagsInvalidator {
    invalidators: Vec<Arc<dyn TagInvalidator>>,
    bins: Vec<Arc<dyn TagInvalidator>>,
}

impl CacheTagsInvalidator {
    /// An invalidator without services.
    pub fn new() -> Self {
        Self::default()
    }

    /// `addInvalidator()` (service tag `cache_tags_invalidator`).
    pub fn add_invalidator(&mut self, invalidator: Arc<dyn TagInvalidator>) -> &mut Self {
        self.invalidators.push(invalidator);
        self
    }

    /// `addBin()` for a bin that implements `CacheTagsInvalidatorInterface`.
    pub fn add_bin(&mut self, bin: Arc<dyn TagInvalidator>) -> &mut Self {
        self.bins.push(bin);
        self
    }

    /// `invalidateTags($tags)`: invalidators first, then bins.
    pub async fn invalidate_tags(&self, tags: &[String]) -> Result<()> {
        for i in self.invalidators.iter().chain(&self.bins) {
            i.invalidate_tags(tags).await?;
        }
        Ok(())
    }

    /// `resetChecksums()`.
    pub fn reset_checksums(&self) {
        for i in &self.invalidators {
            i.reset();
        }
    }

    /// `purge()`.
    pub async fn purge(&self) -> Result<()> {
        for i in &self.invalidators {
            i.purge().await?;
        }
        Ok(())
    }
}
