//! The lazy aggregate routes `system.css_asset` and `system.js_asset`
//! (`AssetRoutes`: `/<assets path>/css/{file_name}`, `/js/{file_name}`).
//!
//! Rupal builds the aggregate in memory and never writes it: the
//! reference site's public files directory belongs to PHP. The controller
//! runs before the static file rules, so Rupal's own bytes are served even
//! when PHP has already written the file. When the hash of the URL does not
//! match (an outdated URL) and the file exists on disk, the file is served,
//! as nginx would serve it before PHP runs.

use crate::HttpSite;
use crate::static_files::{StaticDecision, assets_url, content_type};
use axum::body::Body;
use axum::extract::Request;
use axum::http::{HeaderValue, Method, StatusCode, header};
use axum::response::Response;
use rupal_asset::{AggregateKind, Delivery};

/// The response of an aggregate request, or `None` when the path is not an
/// aggregate route (or Rupal cannot build it: the static rules decide).
pub(crate) fn handle(site: &HttpSite, req: &Request) -> Option<Response> {
    if req.method() != Method::GET && req.method() != Method::HEAD {
        return None;
    }
    let base = assets_url(&site.settings);
    let rest = req.uri().path().strip_prefix(&base)?;
    let (kind, file_name) = if let Some(f) = rest.strip_prefix("/css/") {
        (AggregateKind::Css, f)
    } else {
        (AggregateKind::Js, rest.strip_prefix("/js/")?)
    };
    if file_name.is_empty() || file_name.contains('/') || file_name.contains('%') {
        return None;
    }
    let query = rupal_component::php::parse_str(req.uri().query().unwrap_or("").as_bytes());
    // The site of the `theme` argument: the admin theme's when it has its
    // own.
    let page = match (site.admin_page.as_ref(), query.get("theme")) {
        (Some(admin), Some(theme)) if theme.as_str() == Some(admin.theme().name.as_str()) => admin,
        _ => site.page.as_ref()?,
    };
    let delivery = page
        .deliver_aggregate(kind, file_name, &query, &site.settings.hash_salt, &base)
        .ok()??;
    let on_disk = || match site.files.as_ref().map(|f| f.decide(req.uri().path())) {
        Some(StaticDecision::File(p)) => std::fs::read(&p).ok().map(|b| (p, b)),
        _ => None,
    };
    Some(match delivery {
        Delivery::Aggregate(body) => {
            let mut r = Response::new(Body::from(body));
            let h = r.headers_mut();
            h.insert(
                header::CONTENT_TYPE,
                HeaderValue::from_static(kind.content_type()),
            );
            h.insert(
                header::CACHE_CONTROL,
                HeaderValue::from_static("private, no-store"),
            );
            r
        }
        other => {
            if let Some((path, bytes)) = on_disk() {
                let mut r = Response::new(Body::from(bytes));
                r.headers_mut().insert(
                    header::CONTENT_TYPE,
                    HeaderValue::from_static(content_type(&path)),
                );
                return Some(r);
            }
            match other {
                Delivery::Redirect(expected) => {
                    let uri = req
                        .uri()
                        .path_and_query()
                        .map_or_else(String::new, |p| p.as_str().to_owned());
                    let location = uri.replace(file_name, &expected);
                    let mut r = Response::new(Body::empty());
                    *r.status_mut() = StatusCode::MOVED_PERMANENTLY;
                    let h = r.headers_mut();
                    if let Ok(v) = HeaderValue::from_str(&location) {
                        h.insert(header::LOCATION, v);
                    }
                    h.insert(
                        header::CACHE_CONTROL,
                        HeaderValue::from_static("public, max-age=3600, must-revalidate"),
                    );
                    r
                }
                Delivery::BadRequest(message) => {
                    let mut r = Response::new(Body::from(message));
                    *r.status_mut() = StatusCode::BAD_REQUEST;
                    r.headers_mut().insert(
                        header::CONTENT_TYPE,
                        HeaderValue::from_static("text/plain; charset=UTF-8"),
                    );
                    r
                }
                Delivery::Aggregate(_) => return None,
            }
        }
    })
}
