//! The router: `Drupal\Core\Routing\Router::matchRequest()` with the route
//! filters of `router.no_access_checks` and Symfony's `UrlMatcher` rules.
//! Route enhancers (parameter conversion, `_form`/`_entity_*` to
//! `_controller`) are not part of this crate yet.

use std::fmt;

use rupal_php_compat::{PhpArray, Value};

use crate::provider::RouteProvider;
use crate::route::{RouteName, php_truthy_str};

/// A request for the router: the path info (percent-encoded, no query
/// string), the method, the request format and the `Content-Type` header.
#[derive(Debug, Clone, Copy)]
pub struct MatchRequest<'a> {
    /// `Request::getPathInfo()` (`/node/1`).
    pub path: &'a [u8],
    /// The HTTP method (upper case).
    pub method: &'a str,
    /// The request format if set (`?_format=json` after content
    /// negotiation); `None` takes the default format of the candidates.
    pub format: Option<&'a str>,
    /// The `Content-Type` request header.
    pub content_type: Option<&'a str>,
}

impl<'a> MatchRequest<'a> {
    /// A `GET` request for a path.
    pub fn get(path: &'a str) -> Self {
        Self {
            path: path.as_bytes(),
            method: "GET",
            format: None,
            content_type: None,
        }
    }
}

/// A matched route.
#[derive(Debug, Clone, PartialEq)]
pub struct RouteMatch {
    /// `_route`.
    pub route_name: RouteName,
    /// The request attributes: the route defaults, the raw path parameters
    /// on top, and `_route` (PHP `$attributes` without `_route_object`).
    pub attributes: PhpArray,
    /// The path variables and their raw values (default if not in the path).
    pub raw_parameters: PhpArray,
}

impl RouteMatch {
    /// `_raw_variables` (`ParamConversionEnhancer::copyRawVariables()`):
    /// the path variables, then the route defaults whose name does not
    /// start with `_` (`entity_type_id` of `node.add_page`, `view_id` and
    /// `display_id` of a views route). `PathValidator::getUrl()` gives them
    /// as the route parameters of an `internal:` URL.
    pub fn raw_variables(&self) -> PhpArray {
        let mut out = self.raw_parameters.clone();
        for (k, v) in self.attributes.iter() {
            let name = k.to_php_string();
            if name.starts_with(b"_") || out.get(k.clone()).is_some() || matches!(v, Value::Null) {
                continue;
            }
            out.insert(k.clone(), v.clone());
        }
        out
    }
}

/// Why no route matched. Each variant is one PHP exception.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MatchError {
    /// No candidate route for the path (`CacheableResourceNotFoundException`).
    NoRoutes,
    /// Candidates, but no regex matched (`ResourceNotFoundException`).
    NotFound,
    /// Only routes for other methods (`MethodNotAllowedException`).
    MethodNotAllowed(Vec<String>),
    /// No route for the `Content-Type` (`UnsupportedMediaTypeHttpException`).
    UnsupportedMediaType,
    /// No route for the request format (`NotAcceptableHttpException`).
    NotAcceptable(Vec<String>),
}

impl MatchError {
    /// The class of the PHP exception.
    pub fn php_exception_class(&self) -> &'static str {
        match self {
            Self::NoRoutes => {
                "Drupal\\Core\\Routing\\Exception\\CacheableResourceNotFoundException"
            }
            Self::NotFound => "Symfony\\Component\\Routing\\Exception\\ResourceNotFoundException",
            Self::MethodNotAllowed(_) => {
                "Symfony\\Component\\Routing\\Exception\\MethodNotAllowedException"
            }
            Self::UnsupportedMediaType => {
                "Symfony\\Component\\HttpKernel\\Exception\\UnsupportedMediaTypeHttpException"
            }
            Self::NotAcceptable(_) => {
                "Symfony\\Component\\HttpKernel\\Exception\\NotAcceptableHttpException"
            }
        }
    }
}

impl fmt::Display for MatchError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.php_exception_class())
    }
}

impl std::error::Error for MatchError {}

/// An inbound path processor (`path_processor_inbound` services).
pub trait InboundPathProcessor: fmt::Debug + Send + Sync {
    /// `processInbound()`.
    fn process_inbound(&self, path: Vec<u8>) -> Vec<u8>;
}

/// `path_processor_decode` (priority 1000): `urldecode()`.
#[derive(Debug, Clone, Copy, Default)]
pub struct PathProcessorDecode;

impl InboundPathProcessor for PathProcessorDecode {
    fn process_inbound(&self, path: Vec<u8>) -> Vec<u8> {
        url_decode(&path, true)
    }
}

/// PHP `urldecode()` (`plus_is_space`) or `rawurldecode()`.
pub fn url_decode(s: &[u8], plus_is_space: bool) -> Vec<u8> {
    let hex = |b: u8| -> Option<u8> {
        match b {
            b'0'..=b'9' => Some(b - b'0'),
            b'a'..=b'f' => Some(b - b'a' + 10),
            b'A'..=b'F' => Some(b - b'A' + 10),
            _ => None,
        }
    };
    let mut out = Vec::with_capacity(s.len());
    let mut i = 0;
    while i < s.len() {
        match s[i] {
            b'+' if plus_is_space => out.push(b' '),
            b'%' if i + 2 < s.len() => match (hex(s[i + 1]), hex(s[i + 2])) {
                (Some(h), Some(l)) => {
                    out.push(h * 16 + l);
                    i += 2;
                }
                _ => out.push(b'%'),
            },
            b => out.push(b),
        }
        i += 1;
    }
    out
}

/// `RequestFormatRouteFilter::getAvailableFormats()` of some routes.
fn available_formats(provider: &RouteProvider, routes: &[usize]) -> Vec<String> {
    let mut all: Vec<String> = Vec::new();
    for &i in routes {
        let route = &provider.entry(i).route;
        let formats: Vec<String> = match route.requirement("_format") {
            None => vec!["html".to_owned()],
            Some(f) => f.split('|').map(str::to_owned).collect(),
        };
        for f in formats {
            if php_truthy_str(&f) && !all.contains(&f) {
                all.push(f);
            }
        }
    }
    all
}

/// Symfony 8.2's `Request::$formats` (format, MIME types).
const FORMATS: &[(&str, &[&str])] = &[
    ("html", &["text/html", "application/xhtml+xml"]),
    ("txt", &["text/plain"]),
    (
        "js",
        &[
            "application/javascript",
            "application/x-javascript",
            "text/javascript",
        ],
    ),
    ("css", &["text/css"]),
    ("json", &["application/json", "application/x-json"]),
    ("jsonld", &["application/ld+json"]),
    ("xml", &["text/xml", "application/xml", "application/x-xml"]),
    ("rdf", &["application/rdf+xml"]),
    ("atom", &["application/atom+xml"]),
    ("rss", &["application/rss+xml"]),
    (
        "form",
        &["application/x-www-form-urlencoded", "multipart/form-data"],
    ),
    ("soap", &["application/soap+xml"]),
    ("problem", &["application/problem+json"]),
    ("hal", &["application/hal+json", "application/hal+xml"]),
    ("jsonapi", &["application/vnd.api+json"]),
    ("yaml", &["text/yaml", "application/x-yaml"]),
    ("wbxml", &["application/vnd.wap.wbxml"]),
    ("pdf", &["application/pdf"]),
    ("csv", &["text/csv"]),
];

/// `Request::getFormat()` of a MIME type (Symfony 8.2 format list).
pub fn mime_format(mime: &str) -> Option<&'static str> {
    let canonical = mime.find(';').map(|p| mime[..p].trim());
    FORMATS
        .iter()
        .find(|(_, types)| types.contains(&mime) || canonical.is_some_and(|c| types.contains(&c)))
        .map(|(f, _)| *f)
}

/// `Request::getMimeType()` of a format: the first MIME type of the format,
/// with the formats that Drupal modules register on the request (`api_json`,
/// `bin`) first. `None` for an unknown format.
pub fn format_mime_type(format: &str) -> Option<&'static str> {
    match format {
        "api_json" => Some("application/vnd.api+json"),
        "bin" => Some("application/octet-stream"),
        _ => FORMATS
            .iter()
            .find(|(f, _)| *f == format)
            .and_then(|(_, types)| types.first().copied()),
    }
}

/// `Request::getContentTypeFormat()` with the formats that Drupal modules
/// register on the request (`NegotiationMiddleware`): `api_json` (jsonapi's
/// `JsonapiServiceProvider`) and `bin` (file's `FileServiceProvider`) come
/// before Symfony's list. Only routes of those modules name the two formats.
pub fn request_content_format(mime: &str) -> Option<&'static str> {
    let canonical = mime.split(';').next().unwrap_or("").trim();
    match canonical {
        "application/vnd.api+json" => Some("api_json"),
        "application/octet-stream" => Some("bin"),
        _ => mime_format(mime),
    }
}

/// The router (`router.no_access_checks` without route enhancers).
#[derive(Debug)]
pub struct Router {
    provider: std::sync::Arc<RouteProvider>,
    processors: Vec<Box<dyn InboundPathProcessor>>,
}

impl Router {
    /// A router with the inbound path processor `path_processor_decode`.
    pub fn new(provider: RouteProvider) -> Self {
        Self::shared(std::sync::Arc::new(provider))
    }

    /// A router on a shared route provider (a path validator of one
    /// request on the site's routes).
    pub fn shared(provider: std::sync::Arc<RouteProvider>) -> Self {
        Self {
            provider,
            processors: vec![Box::new(PathProcessorDecode)],
        }
    }

    /// Adds an inbound path processor after the existing ones.
    pub fn add_processor(&mut self, processor: Box<dyn InboundPathProcessor>) {
        self.processors.push(processor);
    }

    /// The route provider.
    pub fn provider(&self) -> &RouteProvider {
        &self.provider
    }

    /// The shared route provider (a second router on the same routes).
    pub fn shared_provider(&self) -> std::sync::Arc<RouteProvider> {
        std::sync::Arc::clone(&self.provider)
    }

    /// The path after the trailing slash cut and the inbound processors
    /// (`RouteProvider::getRouteCollectionForRequest()`; the current path).
    pub fn process_path(&self, path: &[u8]) -> Vec<u8> {
        let mut p = if path == b"/" {
            path.to_vec()
        } else {
            rtrim_slash(path).to_vec()
        };
        for processor in &self.processors {
            p = processor.process_inbound(p);
        }
        p
    }

    /// `Router::matchRequest()`.
    ///
    /// # Errors
    ///
    /// A [`MatchError`] for each PHP exception.
    pub fn match_request(&self, request: &MatchRequest<'_>) -> Result<RouteMatch, MatchError> {
        let processed = self.process_path(request.path);
        self.match_processed(&processed, request)
    }

    /// `Router::matchRequest()` for a path that the inbound path processors
    /// already processed (the current path).
    ///
    /// # Errors
    ///
    /// A [`MatchError`] for each PHP exception.
    pub fn match_processed(
        &self,
        processed: &[u8],
        request: &MatchRequest<'_>,
    ) -> Result<RouteMatch, MatchError> {
        let candidates = self.provider.routes_by_path(rtrim_slash(processed));
        if candidates.is_empty() {
            return Err(MatchError::NoRoutes);
        }
        let candidates = self.method_filter(candidates, request.method)?;
        let candidates = self.content_type_filter(candidates, request)?;
        let candidates = self.format_filter(candidates, request.format)?;
        let candidates = self.fit_order(candidates);
        self.match_collection(&url_decode(processed, false), candidates, request.method)
    }

    /// `$request->getRequestFormat()` after routing: the `_format` of the
    /// request, else the default format of `RequestFormatRouteFilter` (the
    /// only format of the routes that the method and content type filters
    /// keep), else `html` (also when no route is left: the filter did not
    /// run).
    #[must_use]
    pub fn request_format(&self, processed: &[u8], request: &MatchRequest<'_>) -> String {
        if let Some(f) = request.format {
            return f.to_owned();
        }
        let candidates = self.provider.routes_by_path(rtrim_slash(processed));
        let available = self
            .method_filter(candidates, request.method)
            .and_then(|c| self.content_type_filter(c, request))
            .map(|c| available_formats(&self.provider, &c))
            .unwrap_or_default();
        match available.as_slice() {
            [only] => only.clone(),
            _ => "html".to_owned(),
        }
    }

    /// `MethodFilter::filter()`.
    fn method_filter(&self, routes: Vec<usize>, method: &str) -> Result<Vec<usize>, MatchError> {
        let mut kept = Vec::new();
        let mut supported: Vec<String> = Vec::new();
        for i in routes {
            let methods = self.provider.entry(i).route.methods();
            if methods.is_empty() {
                kept.push(i);
                continue;
            }
            let mut allowed: Vec<String> = methods.to_vec();
            if allowed.iter().any(|m| m == "GET") {
                allowed.push("HEAD".to_owned());
            }
            if allowed.iter().any(|m| m == method) {
                kept.push(i);
            } else {
                supported.extend(allowed);
            }
        }
        if kept.is_empty() {
            let mut unique: Vec<String> = Vec::new();
            for m in supported {
                if !unique.contains(&m) {
                    unique.push(m);
                }
            }
            return Err(MatchError::MethodNotAllowed(unique));
        }
        Ok(kept)
    }

    /// `ContentTypeHeaderMatcher::filter()`. Routes without a
    /// `_content_type_format` requirement move to the end
    /// (`RouteCollection::add()` of an existing name).
    fn content_type_filter(
        &self,
        routes: Vec<usize>,
        request: &MatchRequest<'_>,
    ) -> Result<Vec<usize>, MatchError> {
        if matches!(
            request.method,
            "GET" | "HEAD" | "OPTIONS" | "TRACE" | "QUERY" | "DELETE"
        ) {
            return Ok(routes);
        }
        let format = request_content_format(request.content_type.unwrap_or(""));
        let mut with = Vec::new();
        let mut without = Vec::new();
        for i in routes {
            match self.provider.entry(i).route.content_type_formats() {
                Some(formats) if !formats.is_empty() => {
                    if format.is_some_and(|f| formats.contains(&f)) {
                        with.push(i);
                    }
                }
                _ => without.push(i),
            }
        }
        with.extend(without);
        if with.is_empty() {
            return Err(MatchError::UnsupportedMediaType);
        }
        Ok(with)
    }

    /// `RequestFormatRouteFilter::filter()`.
    fn format_filter(
        &self,
        routes: Vec<usize>,
        format: Option<&str>,
    ) -> Result<Vec<usize>, MatchError> {
        let available = available_formats(&self.provider, &routes);
        let format = match format {
            Some(f) => f.to_owned(),
            None if available.len() == 1 => available[0].clone(),
            None => "html".to_owned(),
        };
        let mut with = Vec::new();
        let mut without = Vec::new();
        for &i in &routes {
            match self.provider.entry(i).route.formats() {
                None => without.push(i),
                Some(formats) => {
                    if !formats.is_empty() && formats.contains(&format.as_str()) {
                        with.push(i);
                    }
                }
            }
        }
        with.extend(without);
        if with.is_empty() {
            return Err(MatchError::NotAcceptable(available));
        }
        Ok(with)
    }

    /// `Router::applyFitOrder()`: stable sort by fit, highest first.
    fn fit_order(&self, mut routes: Vec<usize>) -> Vec<usize> {
        routes.sort_by(|&a, &b| {
            self.provider
                .entry(b)
                .compiled
                .fit
                .cmp(&self.provider.entry(a).compiled.fit)
        });
        routes
    }

    /// `Router::matchCollection()`: a case-sensitive pass, then a
    /// case-insensitive pass over the routes that are left.
    fn match_collection(
        &self,
        pathinfo: &[u8],
        mut routes: Vec<usize>,
        method: &str,
    ) -> Result<RouteMatch, MatchError> {
        let mut allow: Vec<String> = Vec::new();
        // PCRE with /u fails on invalid UTF-8: no route matches.
        let path = std::str::from_utf8(pathinfo).ok();
        for case_sensitive in [true, false] {
            if !case_sensitive && routes.is_empty() {
                break;
            }
            let Some(path) = path else { break };
            let mut removed = Vec::new();
            for &i in &routes {
                let entry = self.provider.entry(i);
                let regex = if case_sensitive {
                    &entry.compiled.matcher
                } else {
                    &entry.compiled.matcher_ci
                };
                let Ok(Some(captures)) = regex.captures(path) else {
                    continue;
                };
                let methods = entry.route.methods();
                if !methods.is_empty() {
                    let m = if method == "HEAD" { "GET" } else { method };
                    if !methods.iter().any(|x| x == m) {
                        allow.extend(methods.iter().cloned());
                        removed.push(i);
                        continue;
                    }
                }
                if !entry.route.condition().is_empty() {
                    // Expression conditions are not supported: a mismatch.
                    removed.push(i);
                    continue;
                }
                // getAttributes(): mergeDefaults(captures + _route, defaults).
                let mut attributes = entry.route.defaults().clone();
                let mut raw = PhpArray::new();
                for name in &entry.compiled.path_variables {
                    match captures.name(name) {
                        Some(m) => {
                            let v = Value::str(m.as_str());
                            attributes.insert(name.as_str(), v.clone());
                            raw.insert(name.as_str(), v);
                        }
                        None => {
                            let v = entry.route.default(name).cloned().unwrap_or(Value::Null);
                            raw.insert(name.as_str(), v);
                        }
                    }
                }
                attributes.insert("_route", Value::str(entry.name.as_str()));
                return Ok(RouteMatch {
                    route_name: entry.name.clone(),
                    attributes,
                    raw_parameters: raw,
                });
            }
            routes.retain(|i| !removed.contains(i));
        }
        if allow.is_empty() {
            Err(MatchError::NotFound)
        } else {
            let mut unique: Vec<String> = Vec::new();
            for m in allow {
                if !unique.contains(&m) {
                    unique.push(m);
                }
            }
            Err(MatchError::MethodNotAllowed(unique))
        }
    }
}

/// `rtrim($path, '/')`.
fn rtrim_slash(path: &[u8]) -> &[u8] {
    let end = path.iter().rposition(|&b| b != b'/').map_or(0, |p| p + 1);
    &path[..end]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn url_decoding() {
        assert_eq!(url_decode(b"a+b%20c%2", true), b"a b c%2");
        assert_eq!(url_decode(b"a+b%41%zz", false), b"a+bA%zz");
        assert_eq!(url_decode(b"%", false), b"%");
    }

    #[test]
    fn formats_of_mime_types() {
        assert_eq!(mime_format("application/json"), Some("json"));
        assert_eq!(mime_format("text/html; charset=UTF-8"), Some("html"));
        assert_eq!(mime_format(""), None);
        // Drupal's request formats come first (jsonapi, file).
        assert_eq!(
            request_content_format("application/vnd.api+json"),
            Some("api_json")
        );
        assert_eq!(
            request_content_format("application/octet-stream; charset=x"),
            Some("bin")
        );
        assert_eq!(request_content_format("application/json"), Some("json"));
    }
}
