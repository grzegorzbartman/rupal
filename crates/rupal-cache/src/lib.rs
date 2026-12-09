//! Rupal Cache API (`Drupal\Core\Cache`).
//!
//! - Cacheability metadata: cache tags, cache contexts and max-age, and the
//!   merge rules of `Cache` and `CacheableMetadata`.
//! - Cache storage ([`storage`]): the [`CacheBackend`] trait, a memory bin,
//!   cache tag invalidation and (feature `database`) the database backend on
//!   the PHP `cache_<bin>` and `cachetags` tables. See
//!   `docs/guides/cache-keyvalue.md`.
//! - Cache contexts ([`context`]): `CacheContextsManager` (token
//!   optimization, context cache keys) and the [`VariationCache`]
//!   ([`variation`]) with cache redirects (used by the render cache).

pub mod context;
mod max_age;
mod metadata;
pub mod storage;
pub mod variation;

pub use context::{
    CacheContext, CacheContextError, CacheContextsManager, ContextCacheKeys, FixedCacheContext,
};
pub use max_age::MaxAge;
pub use metadata::{
    CacheableDependency, CacheableMetadata, build_tags, merge_contexts, merge_tags,
};
pub use storage::{
    CACHE_PERMANENT, CacheBackend, CacheData, CacheError, CacheItem, CacheSet,
    CacheTagsInvalidator, ChainedFastBackend, MemoryBackend, PrefixedBackend, RUPAL_CID_PREFIX,
    TagInvalidator,
};
#[cfg(feature = "database")]
pub use storage::{
    CacheTagsChecksum, CacheTagsScope, DatabaseBackend, DatabaseCacheTagsChecksum,
    invalidate_tags_now,
};
pub use variation::{VariationCache, VariationCacheError};
