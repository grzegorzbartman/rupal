//! The HTTP exceptions of a request in a non-HTML format: serialization's `DefaultExceptionSubscriber`, core's
//! `ExceptionJsonSubscriber` and `FinalExceptionSubscriber::on4xx()`
//! (`rupal_page::exception_format`), with `FinishResponseSubscriber`'s
//! headers, the dynamic page cache header and the page cache of a
//! `CacheableResponse`.
//!
//! JSON:API and REST resource routes answer their own errors (their API
//! controllers); this is every other route of a data format: a views
//! `rest_export` display, the router's 404/405/406/415, a route access
//! denial, an HTML route asked for a data format (406).

use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use rupal_session::{AccountInterface, UserSession};

use crate::HttpSite;
use crate::page_cache::CacheRequest;

/// One HTTP exception of a non-HTML request.
#[derive(Debug, Clone)]
pub(crate) struct FormatException {
    /// The status (`getStatusCode()`).
    pub status: StatusCode,
    /// `getMessage()`.
    pub message: String,
    /// `getHeaders()` (`Allow`, `Link`, `WWW-Authenticate`).
    pub headers: Vec<(String, String)>,
    /// The exception is a `CacheableDependencyInterface` (the router's
    /// "no routes" 404, a route access denial, basic_auth's 401): the
    /// response is a `CacheableResponse` that the page cache stores.
    pub cacheable: bool,
    /// The `X-Drupal-Dynamic-Cache` value of a GET/HEAD: `UNCACHEABLE
    /// (<status>)` for an exception of the router (thrown before the dynamic
    /// page cache's request listener), `UNCACHEABLE (no cacheability)` for an
    /// exception of the view stage.
    pub dynamic_cache: String,
}

impl FormatException {
    /// An exception of the router (match, parameter conversion, access).
    pub(crate) fn routing(status: StatusCode, message: impl Into<String>, cacheable: bool) -> Self {
        Self {
            status,
            message: message.into(),
            headers: Vec::new(),
            cacheable,
            dynamic_cache: rupal_page_cache::dynamic::sub_request_header(status.as_u16(), None),
        }
    }

    /// With an exception header.
    pub(crate) fn header(mut self, name: &str, value: impl Into<String>) -> Self {
        self.headers.push((name.to_owned(), value.into()));
        self
    }
}

/// `MainContentViewSubscriber::onViewRenderArray()` for a request format
/// without a main content renderer: the 406 of a route whose controller
/// returns a render array.
pub(crate) fn render_array_not_acceptable() -> FormatException {
    FormatException {
        dynamic_cache: "UNCACHEABLE (no cacheability)".to_owned(),
        ..FormatException::routing(
            StatusCode::NOT_ACCEPTABLE,
            "A route that returns a rendered array as its response only supports the HTML format.",
            false,
        )
    }
}

/// Whether the controller of a route returns a render array for the
/// request's method: an entity view or list, a views page display (every
/// method), an entity form or a form (GET and HEAD: a submitted form may
/// redirect). Other controllers may return a response object (Rupal
/// answers 501 for them in a data format).
pub(crate) fn returns_render_array(route: &rupal_routing::Route, method: &str) -> bool {
    let view = ["_entity_view", "_entity_list"]
        .iter()
        .any(|k| route.default(k).is_some())
        || route
            .option("_view_display_plugin_id")
            .and_then(rupal_php_compat::Value::as_str)
            == Some("page");
    let form = ["_entity_form", "_form"]
        .iter()
        .any(|k| route.default(k).is_some());
    view || (form && matches!(method, "GET" | "HEAD"))
}

/// `RequestFormatRouteFilter`'s `Link` header of a 406: one alternate link
/// per available format, `Url::fromUri($request->getUri(), ['query' =>
/// ['_format' => <format>]])` (Symfony's normalized query string, sorted by
/// name, with `_format` set).
pub(crate) fn alternate_links(
    http_host: &str,
    path: &str,
    raw_query: &str,
    formats: &[String],
) -> String {
    let mut pairs = crate::pipeline::parse_query_pairs(raw_query);
    pairs.sort_by(|a, b| a.0.cmp(&b.0));
    formats
        .iter()
        .map(|f| {
            let mut q = pairs.clone();
            match q.iter_mut().find(|(k, _)| k == "_format") {
                Some(slot) => slot.1.clone_from(f),
                None => q.push(("_format".to_owned(), f.clone())),
            }
            let query = q
                .iter()
                .map(|(k, v)| {
                    format!(
                        "{}={}",
                        rawurlencode(k),
                        rawurlencode(v).replace("%2F", "/")
                    )
                })
                .collect::<Vec<_>>()
                .join("&");
            let mime = rupal_routing::format_mime_type(f).unwrap_or_default();
            format!("<http://{http_host}{path}?{query}>; rel=\"alternate\"; type=\"{mime}\"")
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// PHP `rawurlencode()` (`UrlHelper::buildQuery()`).
fn rawurlencode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(char::from(b));
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// The response of an HTTP exception in the request format `format` (not
/// `html`).
pub(crate) async fn response(
    site: &HttpSite,
    account: &UserSession,
    cache: &CacheRequest,
    method: &str,
    format: &str,
    e: FormatException,
) -> Response {
    let (body, content_type) =
        match rupal_page::exception_format::body(format, &e.message, |m| site.module_enabled(m)) {
            Ok(b) => b,
            // An encoder exception: FinalExceptionSubscriber's 500.
            Err(detail) => return crate::pipeline::internal_error(&detail),
        };
    let mut r = (e.status, body).into_response();
    let h = r.headers_mut();
    if let Ok(v) = HeaderValue::from_str(&content_type) {
        h.insert(header::CONTENT_TYPE, v);
    }
    for (name, value) in &e.headers {
        if let (Ok(n), Ok(v)) = (
            header::HeaderName::from_bytes(name.as_bytes()),
            HeaderValue::from_str(value),
        ) {
            h.insert(n, v);
        }
    }
    for (name, value) in [
        ("content-language", "en"),
        ("x-content-type-options", "nosniff"),
        ("x-frame-options", "SAMEORIGIN"),
        ("x-generator", "Drupal 12 (https://www.drupal.org)"),
    ] {
        h.insert(name, HeaderValue::from_static(value));
    }
    let method_cacheable = matches!(method, "GET" | "HEAD");
    if site.module_enabled("dynamic_page_cache")
        && method_cacheable
        && let Ok(v) = HeaderValue::from_str(&e.dynamic_cache)
    {
        h.insert(rupal_page_cache::dynamic::HEADER, v);
    }
    if !e.cacheable {
        // FinishResponseSubscriber::setResponseNotCacheable(); the page
        // cache says `UNCACHEABLE (no cacheability)`.
        for (name, value) in rupal_page_cache::page_cache::finish_cache_headers(false, 0, 0, false)
        {
            if let Ok(v) = HeaderValue::from_str(&value) {
                h.insert(name, v);
            }
        }
        return r;
    }
    // A `CacheableResponse`: `http_response`, `4xx-response`
    // (ClientErrorResponseSubscriber) and the anonymous role's tag.
    let mut tags = vec!["http_response".to_owned()];
    if e.status.is_client_error() {
        tags.push("4xx-response".to_owned());
    }
    if !account.is_authenticated() && site.module_enabled("user") {
        tags.push("config:user.role.anonymous".to_owned());
    }
    let policy =
        rupal_page_cache::policy::page_cache_response_policy(&rupal_page_cache::ResponseFacts {
            status: e.status.as_u16(),
            route_no_cache: false,
            route_admin: false,
            kill_switch: cache.kill_switch.is_triggered(),
        });
    let cacheable = cache.page_cache_policy(method) == Some(rupal_page_cache::Policy::Allow)
        && policy != Some(rupal_page_cache::Policy::Deny);
    let max_age = crate::page_cache::site_page_max_age(site).await;
    let request_time = rupal_kernel::RequestContext::with(|c| c.time.request_time())
        .unwrap_or_else(|| site.clock.now());
    for (name, value) in
        rupal_page_cache::page_cache::finish_cache_headers(cacheable, max_age, request_time, false)
    {
        if let Ok(v) = HeaderValue::from_str(&value) {
            h.insert(name, v);
        }
    }
    r.extensions_mut()
        .insert(crate::page_cache::ResponseCacheability { tags, policy });
    r
}

#[cfg(test)]
mod tests {
    use super::alternate_links;

    /// PHP's `Link` headers of the 406 of `/vr-rest` (formats `json|xml`).
    #[test]
    fn link_header_like_php() {
        assert_eq!(
            alternate_links(
                "vrest-scratch",
                "/vr-rest",
                "",
                &["json".to_owned(), "xml".to_owned()]
            ),
            "<http://vrest-scratch/vr-rest?_format=json>; rel=\"alternate\"; type=\"application/json\", \
             <http://vrest-scratch/vr-rest?_format=xml>; rel=\"alternate\"; type=\"text/xml\""
        );
        assert_eq!(
            alternate_links("h", "/admin/content", "_format=xml", &["html".to_owned()]),
            "<http://h/admin/content?_format=html>; rel=\"alternate\"; type=\"text/html\""
        );
        assert_eq!(
            alternate_links("h", "/a", "z=1&b=a%20b", &["json".to_owned()]),
            "<http://h/a?b=a%20b&z=1&_format=json>; rel=\"alternate\"; type=\"application/json\""
        );
    }
}
