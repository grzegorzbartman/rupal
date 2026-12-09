//! The dynamic page cache (`DynamicPageCacheSubscriber` of the
//! `dynamic_page_cache` module): the response of a route before its
//! placeholders are replaced, in the variation cache of the
//! `dynamic_page_cache` bin, keyed by `['response']` and the contexts
//! `route` and `request_format` plus the response's own contexts.
//!
//! What Rupal stores is the "prepared page" of rupal-page (HTML with
//! placeholders, attachments, cacheability): see `docs/guides/page.md`.

use std::sync::Arc;

use rupal_cache::{
    CacheBackend, CacheContextError, CacheContextsManager, CacheData, CacheableMetadata, MaxAge,
    VariationCache, VariationCacheError,
};
use rupal_kernel::TimeInterface;

/// `DynamicPageCacheSubscriber::HEADER`.
pub const HEADER: &str = "x-drupal-dynamic-cache";

/// `DynamicPageCacheSubscriber::$cacheContexts`.
pub const CACHE_CONTEXTS: [&str; 2] = ["route", "request_format"];

/// `renderer.config: auto_placeholder_conditions` (defaults of
/// `default.services.yml`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AutoPlaceholderConditions {
    /// `max-age`: at or below this the response is not cached (`-1`: off).
    pub max_age: i64,
    /// High-cardinality contexts.
    pub contexts: Vec<String>,
    /// High-invalidation-frequency tags.
    pub tags: Vec<String>,
}

impl Default for AutoPlaceholderConditions {
    fn default() -> Self {
        Self {
            max_age: 0,
            contexts: vec!["session".into(), "user".into()],
            tags: Vec::new(),
        }
    }
}

/// `DynamicPageCacheSubscriber::shouldCacheResponse()`.
///
/// # Errors
///
/// A context that the manager does not know (PHP: `LogicException`).
pub fn should_cache_response(
    cacheability: &CacheableMetadata,
    contexts: &CacheContextsManager,
    conditions: &AutoPlaceholderConditions,
) -> Result<bool, CacheContextError> {
    let max_age = cacheability.max_age;
    if max_age != MaxAge::Permanent && max_age.to_php() <= conditions.max_age {
        return Ok(false);
    }
    let mut c = cacheability.clone();
    let keys = contexts.convert_tokens_to_keys(&c.contexts)?;
    c.add_dependency(&keys.cacheability);
    c.contexts = contexts.optimize_tokens(&c.contexts)?;
    if c.contexts.iter().any(|x| conditions.contexts.contains(x)) {
        return Ok(false);
    }
    Ok(!c.tags.iter().any(|x| conditions.tags.contains(x)))
}

/// The header of a main request whose response came from an exception
/// sub-request (403, 404): `UNCACHEABLE (404, sub-request: HIT)`.
pub fn sub_request_header(status: u16, sub_request: Option<&str>) -> String {
    match sub_request {
        Some(s) => format!("UNCACHEABLE ({status}, sub-request: {s})"),
        None => format!("UNCACHEABLE ({status})"),
    }
}

/// The header of a main request whose controller threw a plain
/// `NotFoundHttpException` or `AccessDeniedHttpException`, from the header of its exception sub-request
/// (`sub_request_header()` form or a plain value).
/// `DynamicPageCacheSubscriber::onResponse()` of the main request returns
/// early on a sub-request `HIT` (the header stays `HIT`); otherwise the
/// exception, no cacheable dependency, gave the response max-age 0:
/// `UNCACHEABLE (poor cacheability)`.
#[must_use]
pub fn controller_exception_header(sub_request: Option<&str>) -> &'static str {
    let hit = sub_request.is_some_and(|h| {
        h == "HIT" || (h.starts_with("UNCACHEABLE (") && h.ends_with(", sub-request: HIT)"))
    });
    if hit {
        "HIT"
    } else {
        "UNCACHEABLE (poor cacheability)"
    }
}

/// The variation cache of the `dynamic_page_cache` bin for one request.
#[derive(Debug, Clone)]
pub struct DynamicPageCache {
    cache: VariationCache,
}

fn initial() -> CacheableMetadata {
    CacheableMetadata {
        contexts: CACHE_CONTEXTS.iter().map(|c| (*c).to_owned()).collect(),
        ..CacheableMetadata::new()
    }
}

fn keys() -> Vec<String> {
    vec!["response".to_owned()]
}

impl DynamicPageCache {
    /// The cache on `backend` with the request's contexts.
    pub fn new(
        backend: Arc<dyn CacheBackend>,
        contexts: Arc<CacheContextsManager>,
        time: Arc<dyn TimeInterface>,
    ) -> Self {
        Self {
            cache: VariationCache::new(backend, contexts, time),
        }
    }

    /// `onRequest()`: the cached data of the current route, if any.
    ///
    /// # Errors
    ///
    /// A cache or context error.
    pub async fn get(&self) -> Result<Option<CacheData>, VariationCacheError> {
        Ok(self
            .cache
            .get(&keys(), &initial())
            .await?
            .map(|item| item.data))
    }

    /// `onResponse()`: stores the data with the response's cacheability
    /// plus the subscriber's contexts.
    ///
    /// # Errors
    ///
    /// A cache or context error.
    pub async fn set(
        &self,
        data: CacheData,
        cacheability: &CacheableMetadata,
    ) -> Result<(), VariationCacheError> {
        let mut c = cacheability.clone();
        c.add_contexts(&initial().contexts);
        self.cache.set(&keys(), data, &c, &initial()).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::contexts::{RequestContextFacts, manager};
    use rupal_cache::MemoryBackend;

    fn s(v: &[&str]) -> Vec<String> {
        v.iter().map(|x| (*x).to_owned()).collect()
    }

    fn meta(contexts: &[&str], max_age: MaxAge) -> CacheableMetadata {
        CacheableMetadata {
            contexts: s(contexts),
            tags: s(&["node:1"]),
            max_age,
        }
    }

    #[test]
    fn should_cache_like_php() {
        let m = manager(RequestContextFacts::default());
        let c = AutoPlaceholderConditions::default();
        let ok = |x: &CacheableMetadata| should_cache_response(x, &m, &c).unwrap();
        assert!(ok(&meta(&["route", "user.permissions"], MaxAge::Permanent)));
        assert!(!ok(&meta(&["route"], MaxAge::UNCACHEABLE)));
        assert!(ok(&meta(&["route"], MaxAge::Seconds(60))));
        assert!(!ok(&meta(&["route", "user"], MaxAge::Permanent)));
        // `user.permissions` is optimized away by `user`.
        assert!(!ok(&meta(&["user", "user.permissions"], MaxAge::Permanent)));
        assert!(!ok(&meta(&["session"], MaxAge::Permanent)));
        assert!(should_cache_response(&meta(&["nope"], MaxAge::Permanent), &m, &c).is_err());
    }

    #[test]
    fn header_texts() {
        assert_eq!(
            sub_request_header(404, Some("HIT")),
            "UNCACHEABLE (404, sub-request: HIT)"
        );
        assert_eq!(sub_request_header(403, None), "UNCACHEABLE (403)");
    }

    /// The image journey (`parity/journeys/image`): the second wrong-`itok`
    /// 404 in a row is a dynamic page cache HIT of the `system.404`
    /// sub-request on PHP; the first is `UNCACHEABLE (poor cacheability)`.
    #[test]
    fn controller_exception_keeps_a_sub_request_hit() {
        assert_eq!(
            controller_exception_header(Some(&sub_request_header(404, Some("HIT")))),
            "HIT"
        );
        assert_eq!(controller_exception_header(Some("HIT")), "HIT");
        assert_eq!(
            controller_exception_header(Some(&sub_request_header(404, Some("MISS")))),
            "UNCACHEABLE (poor cacheability)"
        );
        assert_eq!(
            controller_exception_header(Some(&sub_request_header(
                403,
                Some("UNCACHEABLE (poor cacheability)")
            ))),
            "UNCACHEABLE (poor cacheability)"
        );
        assert_eq!(
            controller_exception_header(None),
            "UNCACHEABLE (poor cacheability)"
        );
    }

    #[tokio::test]
    async fn variation_round_trip() {
        let time: Arc<dyn TimeInterface> = Arc::new(rupal_kernel::ManualTime::new(1000));
        let backend: Arc<dyn CacheBackend> = Arc::new(MemoryBackend::new(Arc::clone(&time)));
        let facts = RequestContextFacts {
            route_name: "entity.node.canonical".into(),
            route_parameters: vec![("node".into(), "1".into())],
            format: "html".into(),
            ..Default::default()
        };
        let dpc = |f: RequestContextFacts| {
            DynamicPageCache::new(
                Arc::clone(&backend),
                Arc::new(manager(f)),
                Arc::clone(&time),
            )
        };
        let one = dpc(facts.clone());
        assert_eq!(one.get().await.unwrap(), None);
        one.set(
            serde_json::json!({"page": 1}),
            &meta(&["url.query_args:page"], MaxAge::Permanent),
        )
        .await
        .unwrap();
        assert_eq!(
            one.get().await.unwrap(),
            Some(serde_json::json!({"page": 1}))
        );
        // Another node: another route context value.
        let two = dpc(RequestContextFacts {
            route_parameters: vec![("node".into(), "2".into())],
            ..facts.clone()
        });
        assert_eq!(two.get().await.unwrap(), None);
        // Another query argument: the redirect sends it to another item.
        let paged = dpc(RequestContextFacts {
            query: vec![("page".into(), "1".into())],
            ..facts
        });
        assert_eq!(paged.get().await.unwrap(), None);
    }
}
