//! Rupal's own static files, served from the
//! binary:
//!
//! - `/rupal/themes/<theme>/<path>`: a file of a Rupal theme
//!   (`rupal_template::asset()`); the URLs carry a content hash (`?v=`).
//! - `/rupal/assets/<css|js>/<hash>.<ext>?include=<libraries>`: the
//!   aggregate of Rupal libraries (`rupal_template::libraries::deliver()`);
//!   an outdated hash redirects to the current URL.
//! - `/favicon.ico` and `/robots.txt` of a Rupal site root (no `index.php`)
//!   or of a server without a document root, when the site root has no such
//!   file: Rupal's favicon and Rupal's `robots.txt`.
//!
//! Nothing here reads a Drupal file.

use axum::body::Body;
use axum::http::{HeaderValue, Method, StatusCode, header};
use axum::response::Response;
use rupal_template::libraries::{self, Delivery};

/// Rupal's default `robots.txt`.
const ROBOTS_TXT: &str = include_str!("../files/robots.txt");

/// A year: the URLs of these files change with their content.
const IMMUTABLE: &str = "public, max-age=31536000, immutable";

fn response(bytes: Vec<u8>, content_type: &'static str, cache: &'static str) -> Response {
    let mut r = Response::new(Body::from(bytes));
    let h = r.headers_mut();
    h.insert(header::CONTENT_TYPE, HeaderValue::from_static(content_type));
    h.insert(header::CACHE_CONTROL, HeaderValue::from_static(cache));
    r
}

fn status(code: StatusCode) -> Response {
    let mut r = Response::new(Body::empty());
    *r.status_mut() = code;
    r
}

/// The response for `path` (with `query`) when it is one of Rupal's own
/// static files; `None` otherwise.
pub(crate) fn handle(method: &Method, path: &str, query: Option<&str>) -> Option<Response> {
    if let Some(rest) = path.strip_prefix(rupal_template::ASSET_PREFIX) {
        return Some(allowed(method).unwrap_or_else(|| theme_file(rest)));
    }
    if let Some(rest) = path.strip_prefix(libraries::AGGREGATE_PREFIX) {
        return Some(allowed(method).unwrap_or_else(|| aggregate(rest, query)));
    }
    None
}

fn allowed(method: &Method) -> Option<Response> {
    (method != Method::GET && method != Method::HEAD)
        .then(|| status(StatusCode::METHOD_NOT_ALLOWED))
}

/// `/rupal/themes/<theme>/<path>`.
fn theme_file(rest: &str) -> Response {
    let Some((theme, path)) = rest.split_once('/') else {
        return status(StatusCode::NOT_FOUND);
    };
    match rupal_template::asset(theme, path) {
        Some(asset) => response(asset.bytes.into_owned(), asset.content_type, IMMUTABLE),
        None => status(StatusCode::NOT_FOUND),
    }
}

/// `/rupal/assets/<kind>/<file>?include=...`.
fn aggregate(rest: &str, query: Option<&str>) -> Response {
    let query = rupal_component::php::parse_str(query.unwrap_or("").as_bytes());
    let include = query
        .get("include")
        .and_then(rupal_php_compat::Value::as_str)
        .unwrap_or_default();
    match libraries::deliver(rest, include) {
        Delivery::Aggregate {
            bytes,
            content_type,
        } => response(bytes.as_ref().clone(), content_type, IMMUTABLE),
        Delivery::Redirect(location) => {
            let mut r = status(StatusCode::FOUND);
            if let Ok(v) = HeaderValue::from_str(&location) {
                r.headers_mut().insert(header::LOCATION, v);
            }
            r.headers_mut()
                .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-cache"));
            r
        }
        Delivery::NotFound => status(StatusCode::NOT_FOUND),
    }
}

/// Rupal's `/favicon.ico` (`rupal_base`'s icon).
pub(crate) fn favicon(method: &Method) -> Response {
    if let Some(r) = allowed(method) {
        return r;
    }
    match rupal_template::asset("rupal_base", "images/favicon.ico") {
        Some(asset) => response(
            asset.bytes.into_owned(),
            asset.content_type,
            "public, max-age=86400",
        ),
        None => status(StatusCode::NOT_FOUND),
    }
}

/// Rupal's `/robots.txt`.
pub(crate) fn robots_txt(method: &Method) -> Response {
    if let Some(r) = allowed(method) {
        return r;
    }
    response(
        ROBOTS_TXT.as_bytes().to_vec(),
        "text/plain; charset=utf-8",
        "public, max-age=86400",
    )
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn theme_files_aggregates_and_defaults() {
        let get = Method::GET;
        let r = handle(&get, "/rupal/themes/rupal_base/css/base.css", None).unwrap();
        assert_eq!(r.status(), StatusCode::OK);
        assert_eq!(r.headers()[header::CACHE_CONTROL], IMMUTABLE);
        let r = handle(
            &get,
            "/rupal/themes/rupal_base/templates/page.html.jinja",
            None,
        )
        .unwrap();
        assert_eq!(r.status(), StatusCode::NOT_FOUND);
        let libs = libraries::page_libraries("rupal_admin", &[]);
        let url = libraries::aggregate_url(libraries::Kind::Js, &libs);
        let (path, query) = url.split_once('?').unwrap();
        let r = handle(&get, path, Some(query)).unwrap();
        assert_eq!(r.status(), StatusCode::OK);
        assert_eq!(
            r.headers()[header::CONTENT_TYPE],
            "text/javascript; charset=utf-8"
        );
        assert_eq!(r.headers()[header::CACHE_CONTROL], IMMUTABLE);
        let r = handle(&get, "/rupal/assets/js/0123.js", Some(query)).unwrap();
        assert_eq!(r.status(), StatusCode::FOUND);
        assert_eq!(r.headers()[header::LOCATION], url.as_str());
        let r = handle(&Method::POST, path, Some(query)).unwrap();
        assert_eq!(r.status(), StatusCode::METHOD_NOT_ALLOWED);
        assert!(handle(&get, "/core/misc/drupal.js", None).is_none());
        let r = favicon(&get);
        assert_eq!(r.status(), StatusCode::OK);
        assert_eq!(
            r.headers()[header::CONTENT_TYPE],
            "image/vnd.microsoft.icon"
        );
        let r = robots_txt(&get);
        assert_eq!(
            r.headers()[header::CONTENT_TYPE],
            "text/plain; charset=utf-8"
        );
    }
}
