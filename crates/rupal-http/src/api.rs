//! API controllers: routes whose controller is a
//! [`rupal_page::api::ApiController`] plugin get the plugin's complete
//! response (JSON:API) instead of an HTML page. The response passes the
//! same `FinishResponseSubscriber` headers and the page cache as pages.

use std::sync::Arc;

use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use rupal_page::api::ApiResponse;
use rupal_session::{AccountInterface, UserSession};

use crate::HttpSite;
use crate::page_cache::CacheRequest;

/// What [`dispatch`] needs of the request.
pub(crate) struct ApiCall<'a> {
    pub route_name: &'a str,
    pub account: &'a UserSession,
    pub path: &'a str,
    pub raw_query: &'a str,
    pub http_host: &'a str,
    pub cache: &'a CacheRequest,
    pub request: Arc<rupal_page::ControllerRequest>,
    /// A router exception that the API controller answers.
    pub exception: Option<rupal_page::api::ApiException>,
}

/// The API controller of a route, if any.
fn api_handler(site: &HttpSite, route_name: &str) -> Option<Box<dyn rupal_page::api::ApiHandler>> {
    let entry = site.routes.router().provider().route_by_name(route_name)?;
    let id = rupal_page::route_controller_id(&entry.route)?;
    let snapshot = rupal_kernel::RequestContext::with(|c| Arc::clone(&c.snapshot))?;
    snapshot
        .plugins::<rupal_page::api::ApiController>()
        .create_instance(&id, ())
        .ok()
}

/// `MethodNotAllowedHttpException` of the router for a path whose candidate
/// routes all have API controllers (JSON:API's `EarlyFormatSetter`: the
/// request format is `api_json`, so the JSON:API exception subscriber
/// answers): the API controller of the first candidate builds the error.
/// A request with a non-HTML `_format` (REST, `ExceptionJsonSubscriber`) is answered by the first API route of that format
/// among the candidates. `None` for other paths (the HTML error page).
pub(crate) fn api_exception_route(
    site: &HttpSite,
    processed_path: &[u8],
    format: Option<&str>,
) -> Option<String> {
    let provider = site.routes.router().provider();
    let candidates = provider.routes_by_path(processed_path);
    let entries = provider.entries();
    let mut first = None;
    let mut all_api = true;
    let mut of_format = None;
    for i in candidates {
        let name = entries[i].name.as_str();
        if api_handler(site, name).is_none() {
            all_api = false;
            continue;
        }
        first.get_or_insert_with(|| name.to_owned());
        if let Some(f) = format.filter(|f| *f != "html")
            && entries[i]
                .route
                .requirement("_format")
                .is_some_and(|r| r.split('|').any(|x| x == f))
        {
            of_format.get_or_insert_with(|| name.to_owned());
        }
    }
    if all_api { first } else { of_format }
}

/// The response of the API controller of the route, or `None` when the
/// route's controller is not an API controller.
pub(crate) async fn dispatch(site: &HttpSite, call: ApiCall<'_>) -> Option<Response> {
    let entry = site
        .routes
        .router()
        .provider()
        .route_by_name(call.route_name)?;
    let handler = api_handler(site, call.route_name)?;
    let api_request = rupal_page::api::ApiRequest {
        route_name: call.route_name.to_owned(),
        route: entry.route.clone(),
        account: call.account.clone(),
        scheme_and_http_host: format!("http://{}", call.http_host),
        path: call.path.to_owned(),
        raw_query: call.raw_query.to_owned(),
        request: Arc::clone(&call.request),
        exception: call.exception.clone(),
        site_root: site
            .page
            .as_ref()
            .map(|p| p.site_root().to_path_buf())
            .unwrap_or_default(),
    };
    // DynamicPageCacheSubscriber: the
    // whole response, like PHP's `CacheableResponse` of JSON:API. A router
    // exception happens before its request listener: no lookup.
    let method_cacheable = matches!(call.request.method.as_str(), "GET" | "HEAD");
    let dpc = if site.module_enabled("dynamic_page_cache")
        && method_cacheable
        && call.exception.is_none()
    {
        Some(api_dynamic_cache(site, &call, &entry.route).await)
    } else {
        None
    };
    let hit = match &dpc {
        Some((cache, _)) => cache
            .get()
            .await
            .ok()
            .flatten()
            .and_then(|data| stored_from_json(&data)),
        None => None,
    };
    let (api, dpc_header) = match hit {
        Some(api) => (api, Some("HIT".to_owned())),
        None => {
            let api = handler.handle(&api_request).await;
            let header = if api.routing_exception {
                // Thrown by the router before onRequest(): no policy result.
                (site.module_enabled("dynamic_page_cache") && method_cacheable)
                    .then(|| rupal_page_cache::dynamic::sub_request_header(api.status, None))
            } else {
                match &dpc {
                    Some((cache, contexts)) => Some(
                        dynamic_store(
                            cache,
                            contexts,
                            &api,
                            rupal_page_cache::ResponseFacts {
                                status: api.status,
                                route_no_cache: entry
                                    .route
                                    .option("no_cache")
                                    .is_some_and(|v| !rupal_render::markup::php_empty(v)),
                                route_admin: false,
                                kill_switch: call.cache.kill_switch.is_triggered(),
                            },
                        )
                        .await,
                    ),
                    None => None,
                }
            };
            (api, header)
        }
    };
    let status = StatusCode::from_u16(api.status).unwrap_or(StatusCode::OK);
    let mut r = (status, api.body).into_response();
    let h = r.headers_mut();
    for (name, value) in &api.headers {
        if let (Ok(n), Ok(v)) = (
            header::HeaderName::from_bytes(name.as_bytes()),
            HeaderValue::from_str(value),
        ) {
            h.insert(n, v);
        }
    }
    if status == StatusCode::NO_CONTENT {
        // `new ResourceResponse(NULL, 204)`: no body, no `Content-Type`.
        h.remove(header::CONTENT_TYPE);
    }
    for (name, value) in [
        ("content-language", "en"),
        ("x-content-type-options", "nosniff"),
        ("x-frame-options", "SAMEORIGIN"),
        ("x-generator", "Drupal 12 (https://www.drupal.org)"),
    ] {
        h.insert(name, HeaderValue::from_static(value));
    }
    if let Some(value) = dpc_header
        && let Ok(v) = HeaderValue::from_str(&value)
    {
        h.insert(rupal_page_cache::dynamic::HEADER, v);
    }
    // FinishResponseSubscriber::onRespond() and the page cache
    // (`CacheableResponseInterface`): tags of the response plus
    // `http_response`, `4xx-response` and the anonymous role.
    let mut extra = vec!["http_response".to_owned()];
    if status.is_client_error() {
        extra.push("4xx-response".to_owned());
    }
    if !call.account.is_authenticated() && site.module_enabled("user") {
        extra.push("config:user.role.anonymous".to_owned());
    }
    let tags = rupal_cache::merge_tags([api.cacheability.tags.as_slice(), extra.as_slice()]);
    let no_cache = entry
        .route
        .option("no_cache")
        .is_some_and(|v| !rupal_render::markup::php_empty(v));
    let policy =
        rupal_page_cache::policy::page_cache_response_policy(&rupal_page_cache::ResponseFacts {
            status: status.as_u16(),
            route_no_cache: no_cache,
            route_admin: false,
            kill_switch: call.cache.kill_switch.is_triggered(),
        });
    // The request policy sees the real method: a write (POST, PATCH,
    // DELETE) is never cacheable (`CommandLineOrUnsafeMethod`).
    let cacheable = call.cache.page_cache_policy(call.request.method.as_str())
        == Some(rupal_page_cache::Policy::Allow)
        && policy != Some(rupal_page_cache::Policy::Deny)
        && api.cacheability.max_age != rupal_cache::MaxAge::Seconds(0);
    let max_age = page_max_age(site).await;
    let request_time = rupal_kernel::RequestContext::with(|c| c.time.request_time())
        .unwrap_or_else(|| site.clock.now());
    for (name, value) in
        rupal_page_cache::page_cache::finish_cache_headers(cacheable, max_age, request_time, false)
    {
        if let Ok(v) = HeaderValue::from_str(&value) {
            h.insert(name, v);
        }
    }
    // A plain `Response` (an exception without cacheability): the page
    // cache says `UNCACHEABLE (no cacheability)`.
    if api.cacheable_response {
        r.extensions_mut()
            .insert(crate::page_cache::ResponseCacheability { tags, policy });
    }
    Some(r)
}

/// `system.performance:cache.page.max_age`.
async fn page_max_age(site: &HttpSite) -> i64 {
    let storage = rupal_config::DatabaseStorage::cached(&site.conn);
    let Ok(Some(data)) = storage.read("", "system.performance").await else {
        return 0;
    };
    data.get("cache")
        .and_then(|c| c.get("page"))
        .and_then(|p| p.get("max_age"))
        .map(crate::access::php_text)
        .and_then(|v| v.parse().ok())
        .unwrap_or(0)
}

/// The dynamic page cache of an API request and its context manager. The
/// rows are Rupal's own: the context values only have
/// to separate requests with different responses.
async fn api_dynamic_cache(
    site: &HttpSite,
    call: &ApiCall<'_>,
    route: &rupal_routing::Route,
) -> (
    rupal_page_cache::DynamicPageCache,
    Arc<rupal_cache::CacheContextsManager>,
) {
    let text = crate::access::php_text;
    let key =
        |k: &rupal_php_compat::ArrayKey| String::from_utf8_lossy(&k.to_php_string()).into_owned();
    // RouteMatch::getRawParameters(): defaults without `_`, then the path values.
    let mut route_parameters: Vec<(String, String)> = route
        .defaults()
        .iter()
        .map(|(k, v)| (key(k), text(v)))
        .filter(|(k, _)| !k.starts_with('_'))
        .collect();
    for (k, v) in call.request.raw_parameters.iter() {
        let (k, v) = (key(k), text(v));
        match route_parameters.iter_mut().find(|(x, _)| *x == k) {
            Some(slot) => slot.1 = v,
            None => route_parameters.push((k, v)),
        }
    }
    let permissions = rupal_access::AccessPolicyProcessor::default()
        .calculate(&site.conn, call.account)
        .await
        .ok()
        .and_then(|c| c.item)
        .unwrap_or_default();
    let permissions_hash = if permissions.is_admin {
        "is-admin".to_owned()
    } else {
        let list: Vec<&str> = permissions.names.iter().map(String::as_str).collect();
        rupal_component::crypt::sha256_hex(list.join("\n").as_bytes())
    };
    let host = call
        .http_host
        .rsplit_once(':')
        .map_or(call.http_host, |(h, _)| h);
    let facts = rupal_page_cache::contexts::RequestContextFacts {
        route_name: call.route_name.to_owned(),
        route_parameters,
        // FormatSetter: every /jsonapi request is `api_json`; a REST route
        // has the `_format` of the query (`json`, `xml`: one route, one
        // cache item per format).
        format: api_request_format(route, call.raw_query),
        scheme_and_http_host: format!("http://{}", call.http_host),
        host: host.to_owned(),
        path: call.path.to_owned(),
        query: crate::pipeline::parse_query_pairs(call.raw_query),
        uid: call.account.id(),
        roles: call.account.roles(false),
        permissions_hash,
        langcode: "en".into(),
        session_id: call.request.services.session.id(),
        has_session_cookie: call.cache.has_session,
        protocol_version: "HTTP/1.1".into(),
        ..rupal_page_cache::contexts::RequestContextFacts::default()
    };
    let contexts = Arc::new(rupal_page_cache::contexts::manager(facts));
    let checksum = Arc::new(rupal_cache::DatabaseCacheTagsChecksum::new(Arc::clone(
        &site.conn,
    )));
    crate::page_cache::dynamic_cache(site, checksum, contexts)
}

/// The request format of an API route for the `request_format` cache
/// context: the query's `_format` when the route's `_format` requirement
/// lists it, else `api_json`.
fn api_request_format(route: &rupal_routing::Route, raw_query: &str) -> String {
    let query = crate::pipeline::parse_query_pairs(raw_query);
    query
        .iter()
        .find(|(k, _)| k == "_format")
        .map(|(_, v)| v.as_str())
        .filter(|f| {
            route
                .requirement("_format")
                .is_some_and(|r| r.split('|').any(|x| x == *f))
        })
        .unwrap_or("api_json")
        .to_owned()
}

/// The cached form of an API response.
fn stored_to_json(api: &ApiResponse) -> rupal_cache::CacheData {
    serde_json::json!({
        "status": api.status,
        "headers": api.headers,
        "body": api.body,
        "cacheability": api.cacheability,
    })
}

fn stored_from_json(data: &rupal_cache::CacheData) -> Option<ApiResponse> {
    Some(ApiResponse {
        status: u16::try_from(data.get("status")?.as_u64()?).ok()?,
        headers: serde_json::from_value(data.get("headers")?.clone()).ok()?,
        body: data.get("body")?.as_str()?.to_owned(),
        cacheability: serde_json::from_value(data.get("cacheability")?.clone()).ok()?,
        routing_exception: false,
        cacheable_response: true,
    })
}

/// `DynamicPageCacheSubscriber::onResponse()` for an API response that was
/// not a hit: stores it when it may be cached; returns the header value.
async fn dynamic_store(
    cache: &rupal_page_cache::DynamicPageCache,
    contexts: &rupal_cache::CacheContextsManager,
    api: &ApiResponse,
    response: rupal_page_cache::ResponseFacts,
) -> String {
    let conditions = rupal_page_cache::dynamic::AutoPlaceholderConditions::default();
    match rupal_page_cache::dynamic::should_cache_response(&api.cacheability, contexts, &conditions)
    {
        Ok(true) => {}
        Ok(false) | Err(_) => return "UNCACHEABLE (poor cacheability)".into(),
    }
    if rupal_page_cache::policy::dynamic_page_cache_response_policy(&response)
        == Some(rupal_page_cache::Policy::Deny)
    {
        return "UNCACHEABLE (response policy)".into();
    }
    // Rupal's own rule (like `url.path` of HTML pages): the JSON:API
    // controllers do not bubble every context that PHP's normalizers do, so
    // a stored response varies by the whole query string, the site and the
    // permissions.
    let mut cacheability = api.cacheability.clone();
    cacheability.add_contexts(&[
        "url.query_args".to_owned(),
        "url.site".to_owned(),
        "user.permissions".to_owned(),
    ]);
    cacheability.tags =
        rupal_cache::merge_tags([cacheability.tags.as_slice(), &["http_response".to_owned()]]);
    // A storage error leaves the response uncached; the response is the same.
    let _ = cache.set(stored_to_json(api), &cacheability).await;
    "MISS".into()
}
