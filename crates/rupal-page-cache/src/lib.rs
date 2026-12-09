//! Page Cache and Dynamic Page Cache (`docs/guides/page.md`).
//!
//! | PHP | Rupal |
//! |---|---|
//! | `page_cache` `PageCache` middleware (priority 200) | [`page_cache`]: cache ID, stored response, expiry, revalidation; the tower layer is in rupal-http |
//! | `page_cache_request_policy`, `page_cache_response_policy`, `page_cache_kill_switch` | [`policy`] |
//! | `FinishResponseSubscriber` cache headers (`system.performance:cache.page.max_age`) | [`page_cache::finish_cache_headers`] |
//! | `DynamicPageCacheSubscriber`, `DenyAdminRoutes`, `shouldCacheResponse()` | [`dynamic`] |
//! | `cache_context.*` services | [`contexts`] (values per request) |
//!
//! Both caches store Rupal-format rows (JSON) in the
//! PHP tables `cache_page` and `cache_dynamic_page_cache` with PHP cache tags
//! and checksums (`cachetags`), so invalidations work across PHP and Rupal.

pub mod contexts;
pub mod dynamic;
pub mod page_cache;
pub mod policy;

pub use dynamic::DynamicPageCache;
pub use page_cache::{PageCache, StoredResponse};
pub use policy::{KillSwitch, Policy, RequestFacts, ResponseFacts};
