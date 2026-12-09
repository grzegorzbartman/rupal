//! The page cache (`Drupal\page_cache\StackMiddleware\PageCache`, HTTP
//! middleware priority 200): whole responses for anonymous requests in the
//! `page` bin (`cache_page`), keyed by the full URL and the request format.
//!
//! Storage follows Rupal writes the response as JSON
//! (`serialized = 2`), so PHP Drupal and Rupal never read each other's
//! `cache_page` rows; cache tags, checksums and expiry are the PHP ones, so
//! a tag that PHP Drupal invalidates (`node:1` on a node save) also
//! invalidates Rupal's entry and the other way around.

use std::sync::Arc;

use rupal_cache::{CACHE_PERMANENT, CacheBackend, CacheError};
use serde::{Deserialize, Serialize};

/// `PageCache::HEADER`.
pub const HEADER: &str = "x-drupal-cache";

/// `Settings::get('cache_ttl_4xx', 3600)`.
pub const DEFAULT_CACHE_TTL_4XX: i64 = 3600;

/// A response as the page cache stores it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StoredResponse {
    /// The status code.
    pub status: u16,
    /// Header (lower-case name, value) pairs in order. `Set-Cookie` and the
    /// page cache's own header are never stored.
    pub headers: Vec<(String, String)>,
    /// The body.
    pub body: String,
}

impl StoredResponse {
    /// The first value of a header (case-insensitive name).
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(n, _)| n.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }

    /// Sets a header (replaces all values of the name).
    pub fn set_header(&mut self, name: &str, value: &str) {
        self.headers.retain(|(n, _)| !n.eq_ignore_ascii_case(name));
        self.headers
            .push((name.to_ascii_lowercase(), value.to_owned()));
    }
}

/// `PageCache::getCacheId()`: `getSchemeAndHttpHost() . getRequestUri()`,
/// `:`, and the request format (`NULL` before routing unless `?_format=`
/// set it in the negotiation middleware: an empty string).
pub fn cache_id(scheme_and_http_host: &str, request_uri: &str, format: Option<&str>) -> String {
    format!(
        "{scheme_and_http_host}{request_uri}:{}",
        format.unwrap_or_default()
    )
}

/// The expiry of a response to store (`PageCache::storeResponse()`), or
/// `None` when it must not be stored:
///
/// - 4xx: request time + `cache_ttl_4xx` (`0`: not stored);
/// - an `Expires` header in the future: that time; in the past: permanent;
/// - else permanent (page cache entries expire by cache tags).
pub fn expire_for(
    status: u16,
    expires: Option<i64>,
    request_time: i64,
    cache_ttl_4xx: i64,
) -> Option<i64> {
    let expire = if (400..500).contains(&status) {
        if cache_ttl_4xx > 0 {
            request_time + cache_ttl_4xx
        } else {
            0
        }
    } else {
        match expires {
            Some(date) if date > request_time => date,
            _ => CACHE_PERMANENT,
        }
    };
    (expire == CACHE_PERMANENT || expire > request_time).then_some(expire)
}

/// The `cache_page` bin.
#[derive(Debug, Clone)]
pub struct PageCache {
    backend: Arc<dyn CacheBackend>,
}

impl PageCache {
    /// The page cache on a bin (`DatabaseBackend` of `page`).
    pub fn new(backend: Arc<dyn CacheBackend>) -> Self {
        Self { backend }
    }

    /// `PageCache::get()`: the stored response, if valid. A row in another
    /// format (PHP `serialize()` data) is a miss.
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn get(&self, cid: &str) -> Result<Option<StoredResponse>, CacheError> {
        let Some(item) = self.backend.get(cid, false).await? else {
            return Ok(None);
        };
        Ok(serde_json::from_value(item.data).ok())
    }

    /// `PageCache::set()`.
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn set(
        &self,
        cid: &str,
        response: &StoredResponse,
        expire: i64,
        tags: &[String],
    ) -> Result<(), CacheError> {
        let data = serde_json::to_value(response)?;
        self.backend.set(cid, data, expire, tags).await
    }
}

/// `strtotime()` of an HTTP date (RFC 7231 IMF-fixdate, RFC 850, asctime).
pub fn parse_http_date(value: &str) -> Option<i64> {
    let t = httpdate::parse_http_date(value.trim()).ok()?;
    let secs = t.duration_since(std::time::UNIX_EPOCH).ok()?.as_secs();
    i64::try_from(secs).ok()
}

/// `gmdate(DateTimePlus::RFC7231, $timestamp)`.
pub fn format_http_date(timestamp: i64) -> String {
    let secs = u64::try_from(timestamp).unwrap_or(0);
    httpdate::fmt_http_date(std::time::UNIX_EPOCH + std::time::Duration::from_secs(secs))
}

/// HTTP revalidation of `PageCache::lookup()`: when the response has
/// `Last-Modified` and the request has both `If-Modified-Since` (same
/// timestamp) and `If-None-Match` (equal to the `ETag` after
/// `stripslashes()`), the response becomes `304` without a body and keeps
/// only `Content-Location`, `Expires`, `Cache-Control` and `Vary`.
/// Returns whether it became a 304.
pub fn revalidate(
    response: &mut StoredResponse,
    if_modified_since: Option<&str>,
    if_none_match: Option<&str>,
) -> bool {
    let Some(last_modified) = response.header("last-modified").and_then(parse_http_date) else {
        return false;
    };
    let (Some(since), Some(none_match)) =
        (if_modified_since.and_then(parse_http_date), if_none_match)
    else {
        return false;
    };
    let none_match = none_match.replace('\\', "");
    if response.header("etag") != Some(none_match.as_str()) || since != last_modified {
        return false;
    }
    response.status = 304;
    response.body.clear();
    response.headers.retain(|(n, _)| {
        matches!(
            n.to_ascii_lowercase().as_str(),
            "content-location" | "expires" | "cache-control" | "vary"
        )
    });
    true
}

/// The cache headers of `FinishResponseSubscriber::onRespond()` for a
/// cacheable response (`CacheableResponseInterface`).
///
/// `cacheable`: the page cache request policy allows and the response
/// policy does not deny. With `max_age > 0` (`system.performance:
/// cache.page.max_age`) the response is public (`setResponseCacheable()`),
/// else `setResponseNotCacheable()`.
pub fn finish_cache_headers(
    cacheable: bool,
    max_age: i64,
    request_time: i64,
    omit_vary_cookie: bool,
) -> Vec<(&'static str, String)> {
    // setExpiresNoCache(): 19 Nov 1978 05:00:00 GMT.
    let expires = ("expires", "Sun, 19 Nov 1978 05:00:00 GMT".to_owned());
    if cacheable && max_age > 0 {
        // Symfony sorts the Cache-Control directives (ksort()).
        let mut h = vec![
            expires,
            ("cache-control", format!("max-age={max_age}, public")),
            ("last-modified", format_http_date(request_time)),
            ("etag", format!("\"{request_time}\"")),
        ];
        if !omit_vary_cookie {
            h.push(("vary", "Cookie".to_owned()));
        }
        h
    } else {
        // `no-cache, must-revalidate`; Symfony adds `private` and sorts.
        vec![
            expires,
            (
                "cache-control",
                "must-revalidate, no-cache, private".to_owned(),
            ),
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cache_id_like_php() {
        // The rows of the reference site: `http://rupal-ref.ddev.site/node/1:`.
        assert_eq!(
            cache_id("http://rupal-ref.ddev.site", "/node/1", None),
            "http://rupal-ref.ddev.site/node/1:"
        );
        assert_eq!(
            cache_id("http://h", "/node/1?_format=json", Some("json")),
            "http://h/node/1?_format=json:json"
        );
    }

    #[test]
    fn expire_like_php() {
        assert_eq!(expire_for(200, None, 1000, 3600), Some(CACHE_PERMANENT));
        assert_eq!(expire_for(404, None, 1000, 3600), Some(4600));
        assert_eq!(expire_for(403, None, 1000, 0), None);
        // The `Expires` of setExpiresNoCache() is in the past: permanent.
        assert_eq!(
            expire_for(200, Some(280_299_600), 1_796_000_000, 3600),
            Some(CACHE_PERMANENT)
        );
        assert_eq!(expire_for(200, Some(2000), 1000, 3600), Some(2000));
    }

    #[test]
    fn http_dates() {
        assert_eq!(
            format_http_date(280_299_600),
            "Sun, 19 Nov 1978 05:00:00 GMT"
        );
        assert_eq!(
            parse_http_date("Sun, 19 Nov 1978 05:00:00 GMT"),
            Some(280_299_600)
        );
        assert_eq!(parse_http_date("nonsense"), None);
    }

    #[test]
    fn revalidation() {
        let fresh = || StoredResponse {
            status: 200,
            headers: vec![
                ("cache-control".into(), "max-age=300, public".into()),
                ("last-modified".into(), format_http_date(1_796_201_956)),
                ("etag".into(), "\"1796201956\"".into()),
                ("vary".into(), "Cookie".into()),
                ("content-type".into(), "text/html; charset=utf-8".into()),
            ],
            body: "<html>".into(),
        };
        let lm = format_http_date(1_796_201_956);
        let mut r = fresh();
        assert!(revalidate(&mut r, Some(&lm), Some("\"1796201956\"")));
        assert_eq!(r.status, 304);
        assert!(r.body.is_empty());
        assert_eq!(r.header("content-type"), None);
        assert_eq!(r.header("vary"), Some("Cookie"));
        // Both headers are needed.
        let mut r = fresh();
        assert!(!revalidate(&mut r, Some(&lm), None));
        let mut r = fresh();
        assert!(!revalidate(&mut r, Some(&lm), Some("\"1\"")));
        // No Last-Modified (max-age 0): never 304.
        let mut r = fresh();
        r.headers.retain(|(n, _)| n != "last-modified");
        assert!(!revalidate(&mut r, Some(&lm), Some("\"1796201956\"")));
    }

    #[test]
    fn finish_headers() {
        let h = finish_cache_headers(true, 0, 1000, false);
        assert_eq!(h[1].1, "must-revalidate, no-cache, private");
        assert_eq!(h.len(), 2);
        let h = finish_cache_headers(true, 300, 1000, false);
        assert_eq!(h[1].1, "max-age=300, public");
        assert_eq!(h[3].1, "\"1000\"");
        assert_eq!(h[4], ("vary", "Cookie".to_owned()));
        let h = finish_cache_headers(false, 300, 1000, false);
        assert_eq!(h.len(), 2);
    }
}
