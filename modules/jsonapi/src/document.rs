//! Document helpers: links, query strings, errors (`HttpExceptionNormalizer`),
//! the top-level `jsonapi` member and the omitted-data link keys.

use rupal_php_compat::{ArrayKey, PhpArray, Value};

/// `JsonApiSpec::SUPPORTED_SPECIFICATION_VERSION` member.
#[must_use]
pub fn jsonapi_member() -> Value {
    let mut href = PhpArray::new();
    href.insert("href", Value::str("https://jsonapi.org/format/1.1/"));
    let mut links = PhpArray::new();
    links.insert("self", Value::Array(href));
    let mut meta = PhpArray::new();
    meta.insert("links", Value::Array(links));
    let mut out = PhpArray::new();
    out.insert("version", Value::str("1.1"));
    out.insert("meta", Value::Array(meta));
    Value::Array(out)
}

/// `{"href": ...}`.
#[must_use]
pub fn href(url: &str) -> Value {
    let mut a = PhpArray::new();
    a.insert("href", Value::str(url));
    Value::Array(a)
}

/// PHP `rawurlencode()`.
#[must_use]
pub fn rawurlencode(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

fn key_text(k: &ArrayKey) -> String {
    String::from_utf8_lossy(&k.to_php_string()).into_owned()
}

fn build(out: &mut Vec<String>, prefix: Option<&str>, a: &PhpArray, drupal: bool) {
    for (k, v) in a.iter() {
        let key = key_text(k);
        let name = match prefix {
            Some(p) if drupal => format!("{p}{}", rawurlencode(&format!("[{key}]"))),
            Some(p) => format!("{p}%5B{}%5D", rawurlencode(&key)),
            None => rawurlencode(&key),
        };
        match v {
            Value::Array(inner) => build(out, Some(&name), inner, drupal),
            Value::Null if drupal => out.push(name),
            other => {
                let text = rupal_typed_data::php::to_string(other).unwrap_or_default();
                let mut value = rawurlencode(&text);
                if drupal {
                    value = value.replace("%2F", "/");
                }
                out.push(format!("{name}={value}"));
            }
        }
    }
}

/// `UrlHelper::buildQuery()` (Drupal URLs: `%2F` back to `/`).
#[must_use]
pub fn build_query(a: &PhpArray) -> String {
    let mut out = Vec::new();
    build(&mut out, None, a, true);
    out.join("&")
}

/// `Request::getUri()`: the query string normalized by
/// `Request::normalizeQueryString()` (top-level keys sorted,
/// `http_build_query(..., PHP_QUERY_RFC3986)`).
#[must_use]
pub fn request_uri(scheme_and_host: &str, path: &str, raw_query: &str) -> String {
    if raw_query.is_empty() {
        return format!("{scheme_and_host}{path}");
    }
    let parsed = rupal_component::php::parse_str(raw_query.as_bytes());
    let mut entries: Vec<(ArrayKey, Value)> =
        parsed.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
    entries.sort_by_key(|a| a.0.to_php_string());
    let mut sorted = PhpArray::new();
    for (k, v) in entries {
        sorted.insert(k, v);
    }
    let mut out = Vec::new();
    build(&mut out, None, &sorted, false);
    let qs = out.join("&");
    if qs.is_empty() {
        format!("{scheme_and_host}{path}")
    } else {
        format!("{scheme_and_host}{path}?{qs}")
    }
}

/// A JSON:API error (`HttpExceptionNormalizer::buildErrorObjects()`).
#[derive(Debug, Clone)]
pub struct JsonApiError {
    /// The status code.
    pub status: u16,
    /// The message (`detail`).
    pub detail: String,
    /// `source.pointer` (403 of entity access: `/data`).
    pub pointer: Option<String>,
    /// PHP throws it while routing (`ParamNotConvertedException` of the
    /// `{entity}` converter), not in the controller (see
    /// [`rupal_page::api::ApiResponse::routing_exception`]).
    pub routing: bool,
    /// The exception's single `Link` header: the `info` link of the error
    /// object and a response header (`HttpExceptionNormalizer`).
    pub link: Option<String>,
    /// Cache contexts of a `CacheableHttpException`.
    pub contexts: Vec<String>,
    /// The parts of the write errors (boxed: `Result<_, JsonApiError>`
    /// stays small).
    pub extra: Box<ErrorExtra>,
}

/// The parts of a JSON:API error that only write requests use.
#[derive(Debug, Clone, Default)]
pub struct ErrorExtra {
    /// `EntityAccessDeniedHttpException` with an entity: the `via` link is
    /// the entity's individual (or related) URL, not the request URI.
    pub via: Option<String>,
    /// `UnprocessableHttpEntityException`: one error object per violation
    /// (`detail`, `source.pointer`), without links.
    pub violations: Vec<(String, String)>,
    /// Extra response headers (`Allow` of a 405).
    pub headers: Vec<(String, String)>,
    /// Cache tags of a `CacheableHttpException` (basic_auth's challenge:
    /// `config:system.site`, `config:user.role.anonymous`).
    pub tags: Vec<String>,
    /// `source.parameter` of a query parameter error: Rupal's 400 of an
    /// invalid `page[offset]` (PHP answers a
    /// 500 there and prints no `source.parameter` anywhere).
    pub parameter: Option<String>,
}

impl JsonApiError {
    /// An error.
    #[must_use]
    pub fn new(status: u16, detail: impl Into<String>) -> Self {
        Self {
            status,
            detail: detail.into(),
            pointer: None,
            routing: false,
            link: None,
            contexts: Vec::new(),
            extra: Box::default(),
        }
    }

    /// An error of the router (parameter conversion).
    #[must_use]
    pub fn routing(status: u16, detail: impl Into<String>) -> Self {
        Self {
            routing: true,
            ..Self::new(status, detail)
        }
    }
}

/// The reason phrase and the RFC 2616 section of a status code
/// (`HttpExceptionNormalizer::getInfoUrl()`: none for 422).
fn status_info(status: u16) -> (&'static str, Option<&'static str>) {
    match status {
        400 => ("Bad Request", Some("sec10.4.1")),
        401 => ("Unauthorized", Some("sec10.4.2")),
        403 => ("Forbidden", Some("sec10.4.4")),
        404 => ("Not Found", Some("sec10.4.5")),
        405 => ("Method Not Allowed", Some("sec10.4.6")),
        406 => ("Not Acceptable", Some("sec10.4.7")),
        409 => ("Conflict", Some("sec10.4.10")),
        415 => ("Unsupported Media Type", Some("sec10.4.16")),
        422 => ("Unprocessable Content", None),
        501 => ("Not Implemented", Some("sec10.5.2")),
        _ => ("Internal Server Error", Some("sec10.5.1")),
    }
}

/// The error object of `error` with the `via` link.
#[must_use]
pub fn error_object(error: &JsonApiError, via: &str) -> Value {
    let (title, section) = status_info(error.status);
    let mut o = PhpArray::new();
    o.insert("title", Value::str(title));
    o.insert("status", Value::str(&error.status.to_string()));
    o.insert("detail", Value::str(&error.detail));
    let mut links = PhpArray::new();
    links.insert("via", href(error.extra.via.as_deref().unwrap_or(via)));
    let info = error.link.clone().or_else(|| {
        section.map(|s| format!("https://www.w3.org/Protocols/rfc2616/rfc2616-sec10.html#{s}"))
    });
    if let Some(info) = info {
        links.insert("info", href(&info));
    }
    o.insert("links", Value::Array(links));
    if let Some(p) = &error.pointer {
        let mut source = PhpArray::new();
        source.insert("pointer", Value::str(p));
        o.insert("source", Value::Array(source));
    } else if let Some(p) = &error.extra.parameter {
        let mut source = PhpArray::new();
        source.insert("parameter", Value::str(p));
        o.insert("source", Value::Array(source));
    }
    Value::Array(o)
}

/// The error document.
#[must_use]
pub fn error_document(error: &JsonApiError, via: &str) -> Value {
    let mut doc = PhpArray::new();
    doc.insert("jsonapi", jsonapi_member());
    let mut errors = PhpArray::new();
    if error.extra.violations.is_empty() {
        errors.push(error_object(error, via));
    } else {
        // UnprocessableHttpEntityExceptionNormalizer: the base object
        // without links, one per violation.
        for (detail, pointer) in &error.extra.violations {
            let mut o = PhpArray::new();
            o.insert("title", Value::str(status_info(error.status).0));
            o.insert("status", Value::str(&error.status.to_string()));
            o.insert("detail", Value::str(detail));
            let mut source = PhpArray::new();
            source.insert("pointer", Value::str(pointer));
            o.insert("source", Value::Array(source));
            errors.push(Value::Array(o));
        }
    }
    doc.insert("errors", Value::Array(errors));
    Value::Array(doc)
}

/// `getLinkHash()` of an omitted item: PHP salts it with random bytes per
/// response, so the key is not reproducible; Rupal hashes the href with an
/// empty salt (the parity compare masks `item--XXXXXXX`).
#[must_use]
pub fn omitted_link_key(href: &str) -> String {
    let hash = rupal_component::crypt::hash_base64(href.as_bytes()).replace(['-', '_'], "");
    format!("item--{}", hash.chars().take(7).collect::<String>())
}
