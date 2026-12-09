//! Wiring of rupal-page-cache: the page cache tower
//! layer (`http_middleware.page_cache`, priority 200: after the kernel's
//! trusted host check, before the session middleware) and the request
//! facts that the kernel's cache steps read.

use std::sync::Arc;

use axum::body::Body;
use axum::extract::{Request, State};
use axum::http::{HeaderValue, Method, header};
use axum::middleware::Next;
use axum::response::Response;
use rupal_cache::{CacheBackend, DatabaseBackend, DatabaseCacheTagsChecksum};
use rupal_page_cache::page_cache::{self, HEADER, StoredResponse};
use rupal_page_cache::policy::{self, KillSwitch, Policy};
use rupal_page_cache::{PageCache, RequestFacts};

use crate::HttpSite;

/// Cache facts of the request (an extension set by [`page_cache_layer`]).
#[derive(Debug, Clone, Default)]
pub(crate) struct CacheRequest {
    /// `SessionConfiguration::hasSession()`.
    pub has_session: bool,
    /// `page_cache_kill_switch` of this request.
    pub kill_switch: KillSwitch,
    /// The request has the `big_pipe_nojs` cookie.
    pub big_pipe_nojs: bool,
    /// A module's authentication provider applies (`basic_auth`'s
    /// `DisallowBasicAuthRequests`): never cached.
    pub credentials: bool,
}

impl CacheRequest {
    /// The page cache request policy result for a method.
    pub fn page_cache_policy(&self, method: &str) -> Option<Policy> {
        if self.credentials {
            return Some(Policy::Deny);
        }
        policy::page_cache_request_policy(&RequestFacts {
            method,
            cli: false,
            has_session: self.has_session,
        })
    }
}

/// The cacheability of a response for the page cache (an extension of
/// responses that PHP sends as `CacheableResponseInterface`).
#[derive(Debug, Clone)]
pub(crate) struct ResponseCacheability {
    /// Cache tags (`http_response`, `4xx-response`, ... included).
    pub tags: Vec<String>,
    /// The page cache response policy result.
    pub policy: Option<Policy>,
}

/// A database cache bin for one request (a fresh checksum service: tag
/// counters are read once per request, like PHP's static cache).
pub(crate) fn bin(site: &HttpSite, name: &str) -> Arc<dyn CacheBackend> {
    bin_with(
        site,
        Arc::new(DatabaseCacheTagsChecksum::new(Arc::clone(&site.conn))),
        name,
    )
}

/// A database cache bin with a given checksum service.
pub(crate) fn bin_with(
    site: &HttpSite,
    checksum: Arc<DatabaseCacheTagsChecksum>,
    name: &str,
) -> Arc<dyn CacheBackend> {
    Arc::new(DatabaseBackend::new(
        Arc::clone(&site.conn),
        checksum,
        name,
        Arc::clone(&site.time),
        Some(rupal_cache::storage::DEFAULT_MAX_ROWS),
    ))
}

fn request_time(site: &HttpSite) -> i64 {
    rupal_kernel::RequestContext::with(|c| c.time.request_time())
        .unwrap_or_else(|| site.clock.now())
}

fn header_text(req: &Request, name: header::HeaderName) -> Option<String> {
    req.headers()
        .get(name)
        .and_then(|v| v.to_str().ok())
        .map(str::to_owned)
}

/// Response headers that the page cache never stores.
const NOT_STORED: [&str; 5] = [
    "set-cookie",
    "date",
    "content-length",
    "transfer-encoding",
    HEADER,
];

fn to_response(stored: StoredResponse) -> Response {
    let mut r = Response::new(Body::from(stored.body));
    *r.status_mut() =
        axum::http::StatusCode::from_u16(stored.status).unwrap_or(axum::http::StatusCode::OK);
    let h = r.headers_mut();
    for (name, value) in stored.headers {
        if let (Ok(n), Ok(v)) = (
            header::HeaderName::from_bytes(name.as_bytes()),
            HeaderValue::from_str(&value),
        ) {
            h.append(n, v);
        }
    }
    r
}

fn set_header(r: &mut Response, value: &str) {
    if let Ok(v) = HeaderValue::from_str(value) {
        r.headers_mut().insert(HEADER, v);
    }
}

/// `PageCache::handle()`.
pub(crate) async fn page_cache_layer(
    State(site): State<Arc<HttpSite>>,
    mut req: Request,
    next: Next,
) -> Response {
    let Some(request_info) = req
        .extensions()
        .get::<crate::pipeline::RequestFacts>()
        .map(|f| f.request.clone())
    else {
        return next.run(req).await;
    };
    let cookies = crate::pipeline::parse_cookies(req.headers());
    let facts = CacheRequest {
        has_session: site
            .sessions
            .configuration()
            .has_session(&request_info, |name| cookies.contains_key(name)),
        kill_switch: KillSwitch::default(),
        big_pipe_nojs: cookies.contains_key(rupal_render::placeholder::NOJS_COOKIE),
        credentials: {
            let headers = crate::pipeline::header_pairs(req.headers());
            rupal_page::auth::providers(|m| site.module_enabled(m))
                .iter()
                .any(|p| p.priority > 0 && (p.applies)(&headers))
        },
    };
    req.extensions_mut().insert(facts.clone());
    if !site.module_enabled("page_cache") {
        return next.run(req).await;
    }
    let method = req.method().clone();
    if facts.page_cache_policy(method.as_str()) != Some(Policy::Allow) {
        let mut r = next.run(req).await;
        if method == Method::GET || method == Method::HEAD {
            set_header(&mut r, "UNCACHEABLE (request policy)");
        }
        return r;
    }
    lookup(&site, req, next).await
}

/// `PageCache::lookup()` (with `get()`, `fetch()`, `storeResponse()`).
async fn lookup(site: &HttpSite, req: Request, next: Next) -> Response {
    let http_host = header_text(&req, header::HOST).unwrap_or_default();
    let request_uri = req
        .uri()
        .path_and_query()
        .map_or_else(|| req.uri().path().to_owned(), |p| p.as_str().to_owned());
    // The negotiation middleware sets the request format from `?_format=`.
    let format = req.uri().query().and_then(|q| {
        q.split('&')
            .filter_map(|p| p.split_once('='))
            .find(|(k, _)| *k == "_format")
            .map(|(_, v)| v.to_owned())
    });
    let cid = page_cache::cache_id(
        &format!("http://{http_host}"),
        &request_uri,
        format.as_deref(),
    );
    let since = header_text(&req, header::IF_MODIFIED_SINCE);
    let none_match = header_text(&req, header::IF_NONE_MATCH);
    let cache = PageCache::new(bin(site, "page"));
    let mut stored = match cache.get(&cid).await {
        Ok(Some(mut hit)) => {
            hit.set_header(HEADER, "HIT");
            hit
        }
        Ok(None) | Err(_) => {
            let response = next.run(req).await;
            match fetch(site, &cache, &cid, response).await {
                Ok(s) => s,
                Err(r) => return r,
            }
        }
    };
    page_cache::revalidate(&mut stored, since.as_deref(), none_match.as_deref());
    to_response(stored)
}

/// `PageCache::fetch()`: stores a cacheable response. `Err` gives back a
/// response that is passed through unchanged (streamed or unreadable).
async fn fetch(
    site: &HttpSite,
    cache: &PageCache,
    cid: &str,
    response: Response,
) -> Result<StoredResponse, Response> {
    let Some(cacheability) = response.extensions().get::<ResponseCacheability>().cloned() else {
        let mut r = response;
        set_header(&mut r, "UNCACHEABLE (no cacheability)");
        return Err(r);
    };
    let (parts, body) = response.into_parts();
    let Ok(bytes) = axum::body::to_bytes(body, usize::MAX).await else {
        return Err(Response::from_parts(parts, Body::empty()));
    };
    let Ok(text) = String::from_utf8(bytes.to_vec()) else {
        return Err(Response::from_parts(parts, Body::from(bytes)));
    };
    let mut headers = Vec::new();
    let mut set_cookies = Vec::new();
    for (name, value) in &parts.headers {
        let Ok(v) = value.to_str() else { continue };
        if name == header::SET_COOKIE {
            set_cookies.push(v.to_owned());
        } else if !NOT_STORED.contains(&name.as_str()) {
            headers.push((name.as_str().to_owned(), v.to_owned()));
        }
    }
    let mut stored = StoredResponse {
        status: parts.status.as_u16(),
        headers,
        body: text,
    };
    if cacheability.policy == Some(Policy::Deny) {
        stored.set_header(HEADER, "UNCACHEABLE (response policy)");
    } else {
        let now = request_time(site);
        let expires = stored
            .header("expires")
            .and_then(page_cache::parse_http_date);
        if let Some(expire) = page_cache::expire_for(
            stored.status,
            expires,
            now,
            page_cache::DEFAULT_CACHE_TTL_4XX,
        ) {
            // A storage error leaves the response uncached, like a PHP
            // backend that fails silently is not an option: log-free skip.
            let _ = cache.set(cid, &stored, expire, &cacheability.tags).await;
        }
        stored.set_header(HEADER, "MISS");
    }
    for c in set_cookies {
        stored.headers.push(("set-cookie".into(), c));
    }
    Ok(stored)
}

/// `system.performance:cache.page.max_age`.
pub(crate) fn page_max_age(config: &rupal_page::PageConfig) -> i64 {
    config
        .value("system.performance", &["cache", "page", "max_age"])
        .and_then(|v| match v {
            rupal_php_compat::Value::Int(i) => Some(*i),
            other => crate::access::php_text(other).parse().ok(),
        })
        .unwrap_or(0)
}

/// `system.performance:cache.page.max_age` read from the config storage,
/// for responses that are not built with a `PageContext` (redirects).
pub(crate) async fn site_page_max_age(site: &HttpSite) -> i64 {
    let storage = rupal_config::DatabaseStorage::cached(&site.conn);
    let Ok(Some(data)) = storage.read("", "system.performance").await else {
        return 0;
    };
    data.get("cache")
        .and_then(|c| c.get("page"))
        .and_then(|p| p.get("max_age"))
        .map(|v| match v {
            rupal_php_compat::Value::Int(i) => *i,
            other => crate::access::php_text(other).parse().unwrap_or(0),
        })
        .unwrap_or(0)
}

/// The dynamic page cache of one request (`variation_cache.dynamic_page_cache`).
pub(crate) fn dynamic_cache(
    site: &HttpSite,
    checksum: Arc<DatabaseCacheTagsChecksum>,
    contexts: Arc<rupal_cache::CacheContextsManager>,
) -> (
    rupal_page_cache::DynamicPageCache,
    Arc<rupal_cache::CacheContextsManager>,
) {
    // The context values are PHP's, so the cache
    // IDs of this bin are PHP's too: a Rupal row under PHP's cache ID made
    // PHP fail with "Call to a member function set() on null"
    // (DynamicPageCacheSubscriber::onRequest()).
    let backend: Arc<dyn CacheBackend> = Arc::new(rupal_cache::PrefixedBackend::new(
        bin_with(site, checksum, "dynamic_page_cache"),
        rupal_cache::RUPAL_CID_PREFIX,
    ));
    (
        rupal_page_cache::DynamicPageCache::new(
            backend,
            Arc::clone(&contexts),
            Arc::clone(&site.time),
        ),
        contexts,
    )
}

/// Whether requests use the persistent entity cache (`RUPAL_ENTITY_CACHE=0`
/// turns it off: measurements before/after).
pub(crate) fn entity_cache_enabled() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var("RUPAL_ENTITY_CACHE").map_or(true, |v| v != "0"))
}

/// The persistent entity cache of one request (`cache.entity`, bin
/// `entity`): PHP's cache IDs after [`rupal_cache::RUPAL_CID_PREFIX`],
/// because PHP reads the same `cache_entity` table and fails on a row it
/// cannot unserialize.
pub(crate) fn entity_cache(site: &HttpSite) -> Arc<dyn CacheBackend> {
    Arc::new(rupal_cache::PrefixedBackend::new(
        bin(site, "entity"),
        rupal_cache::RUPAL_CID_PREFIX,
    ))
}

/// Whether the page path uses the render cache (`RUPAL_RENDER_CACHE=0`
/// turns it off: measurements before/after).
pub(crate) fn render_cache_enabled() -> bool {
    std::env::var("RUPAL_RENDER_CACHE").map_or(true, |v| v != "0")
}

/// The render cache of one request (`render_cache` service, bin
/// `render`): PHP's cache IDs after [`rupal_cache::RUPAL_CID_PREFIX`],
/// because PHP reads the same `cache_render` table.
pub(crate) fn render_cache(
    site: &HttpSite,
    checksum: Arc<DatabaseCacheTagsChecksum>,
    contexts: Arc<rupal_cache::CacheContextsManager>,
    method_cacheable: bool,
) -> Arc<rupal_render::RenderCache> {
    let backend: Arc<dyn CacheBackend> = Arc::new(
        rupal_cache::PrefixedBackend::new(
            bin_with(site, checksum, rupal_render::render_cache::DEFAULT_BIN),
            rupal_cache::RUPAL_CID_PREFIX,
        )
        .with_log_label("render cache"),
    );
    Arc::new(
        rupal_render::RenderCache::new(backend, contexts, Arc::clone(&site.time))
            .with_method_cacheable(method_cacheable),
    )
}
