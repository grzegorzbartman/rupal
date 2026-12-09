//! The oEmbed part of the media module:
//! `Drupal\media\OEmbed\{Provider, Endpoint, ProviderRepository,
//! UrlResolver, ResourceFetcher, Resource}` and the `oembed:video` source's
//! metadata and local thumbnail (`OEmbed::getLocalThumbnailUri()`).
//!
//! The provider database is kept like PHP keeps it: the `media` key/value
//! collection, key `oembed_providers`, PHP serialized `Provider` and
//! `Endpoint` objects (so PHP and Rupal read each other's row). Not ported:
//! resource discovery (`<link type="application/json+oembed">` of the page),
//! XML resources, `hook_oembed_resource_url_alter()`, the persistent
//! `cache.default` items of the resource URL and the resource (each request
//! fetches again; a [`Fetcher`] keeps them for the request).

use rupal_php_compat::{ArrayKey, ClassName, PhpArray, PhpObject, Value};
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::Duration;

/// `ProviderRepository::$maxAge` (one week).
pub const PROVIDERS_MAX_AGE: i64 = 604_800;
/// `ResourceFetcher::$timeout` (seconds).
pub const RESOURCE_TIMEOUT: u64 = 5;
/// The `media` key/value collection and key of the provider database.
pub const PROVIDERS_COLLECTION: &str = "media";
/// See [`PROVIDERS_COLLECTION`].
pub const PROVIDERS_KEY: &str = "oembed_providers";

const PROVIDER_CLASS: &str = "Drupal\\media\\OEmbed\\Provider";
const ENDPOINT_CLASS: &str = "Drupal\\media\\OEmbed\\Endpoint";

/// An oEmbed error with PHP's exception message.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum OEmbedError {
    /// `ProviderException`.
    #[error("{0}")]
    Provider(String),
    /// `ResourceException`.
    #[error("{0}")]
    Resource(String),
    /// A part of PHP's behavior that is not ported.
    #[error("not implemented: {0}")]
    NotImplemented(String),
}

/// `Endpoint`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Endpoint {
    /// The endpoint URL (`{format}` replaced).
    pub url: String,
    /// The URL schemes.
    pub schemes: Vec<String>,
    /// The formats, lower case.
    pub formats: Vec<String>,
    /// `supportsDiscovery()`.
    pub discovery: bool,
}

/// `Provider`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Provider {
    /// `getName()`.
    pub name: String,
    /// `getUrl()`.
    pub url: String,
    /// `getEndpoints()`.
    pub endpoints: Vec<Endpoint>,
}

fn valid_external(url: &str) -> bool {
    rupal_component::url_helper::is_valid(url, true)
        && rupal_component::url_helper::is_external(
            url,
            &rupal_component::url_helper::AllowedProtocols::default(),
        )
}

fn json_str(v: &serde_json::Value) -> String {
    match v {
        serde_json::Value::String(s) => s.clone(),
        serde_json::Value::Null => String::new(),
        serde_json::Value::Bool(true) => "1".into(),
        serde_json::Value::Bool(false) => String::new(),
        other => other.to_string(),
    }
}

fn json_list(v: Option<&serde_json::Value>) -> Vec<String> {
    match v {
        Some(serde_json::Value::Array(a)) => a.iter().map(json_str).collect(),
        Some(serde_json::Value::Object(o)) => o.values().map(json_str).collect(),
        _ => Vec::new(),
    }
}

fn truthy(v: Option<&serde_json::Value>) -> bool {
    match v {
        None | Some(serde_json::Value::Null) => false,
        Some(serde_json::Value::Bool(b)) => *b,
        Some(serde_json::Value::Number(n)) => n.as_f64().is_some_and(|f| f != 0.0),
        Some(serde_json::Value::String(s)) => !s.is_empty() && s != "0",
        Some(serde_json::Value::Array(a)) => !a.is_empty(),
        Some(serde_json::Value::Object(o)) => !o.is_empty(),
    }
}

impl Endpoint {
    /// `new Endpoint()`: `None` for an endpoint URL that is not a valid
    /// external URL (PHP throws `InvalidArgumentException`).
    fn from_json(e: &serde_json::Value) -> Option<Self> {
        let formats: Vec<String> = json_list(e.get("formats"))
            .iter()
            .map(|f| f.to_lowercase())
            .collect();
        let format = formats
            .first()
            .filter(|f| !f.is_empty())
            .map_or("json", String::as_str);
        let url = json_str(e.get("url")?).replace("{format}", format);
        if !valid_external(&url) {
            return None;
        }
        Some(Self {
            url,
            schemes: json_list(e.get("schemes")),
            formats,
            discovery: truthy(e.get("discovery")),
        })
    }

    /// `matchUrl()`: a scheme as a regular expression (`.` and `?`
    /// literal, `*` any).
    #[must_use]
    pub fn match_url(&self, url: &str) -> bool {
        self.schemes.iter().any(|scheme| {
            let pattern = scheme
                .replace('.', "\\.")
                .replace('*', ".*")
                .replace('?', "\\?");
            // PCRE `|^...$|`: `$` also matches before a final newline.
            regex::Regex::new(&format!("^(?:{pattern})\n?$")).is_ok_and(|re| re.is_match(url))
        })
    }

    /// `buildResourceUrl()`.
    #[must_use]
    pub fn build_resource_url(&self, url: &str) -> String {
        let mut query = PhpArray::new();
        query.insert("url", Value::str(url));
        format!(
            "{}?{}",
            self.url,
            rupal_component::url_helper::build_query(&query)
        )
    }
}

impl Provider {
    /// `new Provider()`.
    ///
    /// # Errors
    ///
    /// `ProviderException` messages of PHP: no valid external URL, no valid
    /// endpoint.
    pub fn new(name: &str, url: &str, endpoints: &serde_json::Value) -> Result<Self, OEmbedError> {
        if !valid_external(url) {
            return Err(OEmbedError::Provider(
                "Provider @name does not define a valid external URL.".into(),
            ));
        }
        // An invalid endpoint ends the loop: PHP catches the exception
        // outside the foreach.
        let mut list = Vec::new();
        let items: Vec<&serde_json::Value> = match endpoints {
            serde_json::Value::Array(a) => a.iter().collect(),
            serde_json::Value::Object(o) => o.values().collect(),
            _ => Vec::new(),
        };
        for e in items {
            match Endpoint::from_json(e) {
                Some(e) => list.push(e),
                None => break,
            }
        }
        if list.is_empty() {
            return Err(OEmbedError::Provider(
                "Provider @name does not define any valid endpoints.".into(),
            ));
        }
        Ok(Self {
            name: name.to_owned(),
            url: url.to_owned(),
            endpoints: list,
        })
    }
}

/// The providers of a `providers.json` body (`ProviderRepository::getAll()`
/// after the fetch), keyed by name in order; invalid providers are skipped.
///
/// # Errors
///
/// PHP's message for an invalid or empty list.
pub fn providers_from_json(body: &[u8]) -> Result<Vec<Provider>, OEmbedError> {
    let invalid = || {
        OEmbedError::Provider(
            "Remote oEmbed providers database returned invalid or empty list.".into(),
        )
    };
    let data: serde_json::Value = serde_json::from_slice(body).map_err(|_| invalid())?;
    let items: Vec<&serde_json::Value> = match &data {
        serde_json::Value::Array(a) if !a.is_empty() => a.iter().collect(),
        serde_json::Value::Object(o) if !o.is_empty() => o.values().collect(),
        _ => return Err(invalid()),
    };
    let mut out: Vec<Provider> = Vec::new();
    for p in items {
        let name = p.get("provider_name").map(json_str).unwrap_or_default();
        let url = p.get("provider_url").map(json_str).unwrap_or_default();
        let endpoints = p
            .get("endpoints")
            .cloned()
            .unwrap_or(serde_json::Value::Null);
        if let Ok(provider) = Provider::new(&name, &url, &endpoints) {
            // `$keyed_providers[$name] = ...`: a later provider of the same
            // name replaces the earlier one in its place.
            match out.iter_mut().find(|o| o.name == name) {
                Some(slot) => *slot = provider,
                None => out.push(provider),
            }
        }
    }
    Ok(out)
}

/// `UrlResolver::getProviderByUrl()` over a provider list (discovery not
/// ported).
///
/// # Errors
///
/// PHP's message when no scheme matches.
pub fn provider_by_url<'a>(
    providers: &'a [Provider],
    url: &str,
) -> Result<&'a Provider, OEmbedError> {
    providers
        .iter()
        .find(|p| p.endpoints.iter().any(|e| e.match_url(url)))
        .ok_or_else(|| {
            OEmbedError::Resource(format!(
                "No matching oEmbed provider found for resource: \"{url}\""
            ))
        })
}

/// `UrlResolver::getResourceUrl()` without max width/height and alter hook.
#[must_use]
pub fn resource_url(provider: &Provider, url: &str) -> String {
    resource_url_sized(provider, url, 0, 0)
}

/// [`resource_url`] with the `maxwidth` and `maxheight` query parameters
/// (`UrlResolver::getResourceUrl($url, $max_width, $max_height)`: set when
/// not 0).
pub fn resource_url_sized(
    provider: &Provider,
    url: &str,
    max_width: i64,
    max_height: i64,
) -> String {
    let endpoint = provider
        .endpoints
        .iter()
        .find(|e| e.match_url(url))
        .or_else(|| provider.endpoints.first());
    let resource_url = endpoint
        .map(|e| e.build_resource_url(url))
        .unwrap_or_default();
    let mut parsed = rupal_component::url_helper::parse(&resource_url);
    if max_width != 0 {
        parsed.query.insert("maxwidth", Value::Int(max_width));
    }
    if max_height != 0 {
        parsed.query.insert("maxheight", Value::Int(max_height));
    }
    format!(
        "{}?{}",
        parsed.path.unwrap_or_default(),
        rupal_component::url_helper::build_query(&parsed.query)
    )
}

fn obj(class: &str, props: Vec<(&str, Value)>) -> Value {
    let mut p = PhpArray::new();
    for (k, v) in props {
        // Protected properties: "\0*\0name".
        let mut key = b"\0*\0".to_vec();
        key.extend_from_slice(k.as_bytes());
        p.insert(ArrayKey::Str(key), v);
    }
    Value::Object(PhpObject {
        class: ClassName::new(class),
        props: p,
    })
}

fn str_list(items: &[String]) -> Value {
    let mut a = PhpArray::new();
    for i in items {
        a.push(Value::str(i));
    }
    Value::Array(a)
}

/// The number of `serialize()` slots of a value (every value counts, keys
/// do not), for `r:<slot>;` back references.
fn slots(v: &Value) -> u64 {
    match v {
        Value::Array(a) => 1 + a.iter().map(|(_, v)| slots(v)).sum::<u64>(),
        Value::Object(o) => 1 + o.props.iter().map(|(_, v)| slots(v)).sum::<u64>(),
        _ => 1,
    }
}

/// The key/value row of `ProviderRepository::getAll()`: `['data' =>
/// [name => Provider], 'expires' => time]` with PHP's objects (property
/// order of the classes; each endpoint's `provider` is `r:` of its
/// provider).
#[must_use]
pub fn providers_to_php(providers: &[Provider], expires: i64) -> Value {
    // Slot 1: the outer array, 2: `data`.
    let mut next = 3_u64;
    let mut data = PhpArray::new();
    for p in providers {
        let provider_slot = next;
        // Provider: url, endpoints, name (the promoted property is declared
        // with the constructor, after the others).
        let mut slot = provider_slot + 2; // url, then the endpoints array.
        let mut endpoints = PhpArray::new();
        for e in &p.endpoints {
            slot += 1; // the Endpoint object
            let e_value = obj(
                ENDPOINT_CLASS,
                vec![
                    ("url", Value::str(&e.url)),
                    ("formats", str_list(&e.formats)),
                    ("supportsDiscovery", Value::Bool(e.discovery)),
                    ("provider", Value::ObjectReference(provider_slot)),
                    ("schemes", str_list(&e.schemes)),
                ],
            );
            slot += slots(&e_value) - 1;
            endpoints.push(e_value);
        }
        let provider = obj(
            PROVIDER_CLASS,
            vec![
                ("url", Value::str(&p.url)),
                ("endpoints", Value::Array(endpoints)),
                ("name", Value::str(&p.name)),
            ],
        );
        next += slots(&provider);
        let _ = slot;
        data.insert(p.name.as_str(), provider);
    }
    let mut out = PhpArray::new();
    out.insert("data", Value::Array(data));
    out.insert("expires", Value::Int(expires));
    Value::Array(out)
}

fn php_list(v: Option<&Value>) -> Vec<String> {
    match v {
        Some(Value::Array(a)) => a
            .iter()
            .filter_map(|(_, v)| v.as_str().map(str::to_owned))
            .collect(),
        _ => Vec::new(),
    }
}

/// The providers and the expiry of a stored row ([`providers_to_php`]).
#[must_use]
pub fn providers_from_php(v: &Value) -> Option<(Vec<Provider>, i64)> {
    let Value::Array(row) = v else { return None };
    let expires = match row.get("expires") {
        Some(Value::Int(i)) => *i,
        _ => return None,
    };
    let Some(Value::Array(data)) = row.get("data") else {
        return None;
    };
    let mut out = Vec::new();
    for (_, p) in data.iter() {
        let Value::Object(p) = p else { return None };
        let endpoints = match p.prop("endpoints") {
            Some(Value::Array(a)) => a
                .iter()
                .filter_map(|(_, e)| match e {
                    Value::Object(e) => Some(Endpoint {
                        url: e
                            .prop("url")
                            .and_then(Value::as_str)
                            .unwrap_or_default()
                            .to_owned(),
                        schemes: php_list(e.prop("schemes")),
                        formats: php_list(e.prop("formats")),
                        discovery: matches!(e.prop("supportsDiscovery"), Some(Value::Bool(true))),
                    }),
                    _ => None,
                })
                .collect(),
            _ => Vec::new(),
        };
        out.push(Provider {
            name: p
                .prop("name")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned(),
            url: p
                .prop("url")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned(),
            endpoints,
        });
    }
    Some((out, expires))
}

/// `Resource` (the fields the media source reads).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Resource {
    /// `getType()`.
    pub kind: String,
    /// `getTitle()`.
    pub title: Option<String>,
    /// `getAuthorName()`.
    pub author_name: Option<String>,
    /// `getAuthorUrl()`.
    pub author_url: Option<String>,
    /// `provider_name` of the data.
    pub provider_name: Option<String>,
    /// `getCacheMaxAge()`.
    pub cache_age: Option<i64>,
    /// `getThumbnailUrl()`.
    pub thumbnail_url: Option<String>,
    /// `getThumbnailWidth()`.
    pub thumbnail_width: Option<i64>,
    /// `getThumbnailHeight()`.
    pub thumbnail_height: Option<i64>,
    /// `getWidth()`.
    pub width: Option<i64>,
    /// `getHeight()`.
    pub height: Option<i64>,
    /// `getUrl()` (photo and link resources).
    pub url: Option<String>,
    /// `getHtml()` (video and rich resources).
    pub html: Option<String>,
}

fn opt_str(d: &serde_json::Value, k: &str) -> Option<String> {
    match d.get(k) {
        None | Some(serde_json::Value::Null) => None,
        Some(v) => Some(json_str(v)),
    }
}

fn opt_int(d: &serde_json::Value, k: &str) -> Option<i64> {
    match d.get(k)? {
        serde_json::Value::Number(n) => n.as_i64().or_else(|| n.as_f64().map(|f| f as i64)),
        serde_json::Value::String(s) => s.trim().parse().ok(),
        _ => None,
    }
}

impl Resource {
    /// `ResourceFetcher::createResource()` of decoded JSON data, with the
    /// checks of the `Resource` factories that core's video/rich/photo/link
    /// providers can fail.
    ///
    /// # Errors
    ///
    /// PHP's `ResourceException` messages.
    pub fn from_json(body: &[u8]) -> Result<Self, OEmbedError> {
        let d: serde_json::Value = serde_json::from_slice(body)
            .map_err(|e| OEmbedError::Resource(format!("Error decoding oEmbed resource: {e}")))?;
        if !d.is_object() || d.as_object().is_some_and(serde_json::Map::is_empty) {
            return Err(OEmbedError::Resource(
                "The oEmbed resource could not be decoded.".into(),
            ));
        }
        if d.get("version").and_then(serde_json::Value::as_str) != Some("1.0") {
            return Err(OEmbedError::Resource(
                "Resource version must be '1.0'".into(),
            ));
        }
        let kind = opt_str(&d, "type").unwrap_or_default();
        if !matches!(kind.as_str(), "link" | "photo" | "rich" | "video") {
            return Err(OEmbedError::Resource(format!(
                "Unknown resource type: {kind}"
            )));
        }
        // Resource::link() sets no dimensions; photo, rich and video
        // resources check them (Resource::setDimensions()).
        let dimension = |k: &str| (kind != "link").then(|| opt_int(&d, k)).flatten();
        let dimension_given = |k: &str| kind != "link" && d.get(k).is_some_and(|v| !v.is_null());
        if (dimension_given("width") && dimension("width").is_none_or(|w| w <= 0))
            || (dimension_given("height") && dimension("height").is_none_or(|h| h <= 0))
        {
            return Err(OEmbedError::Resource(
                "The dimensions must be NULL or numbers greater than zero.".into(),
            ));
        }
        if kind == "photo" && opt_str(&d, "url").is_none_or(|u| u.is_empty() || u == "0") {
            return Err(OEmbedError::Resource(
                "Photo resources must provide a URL.".into(),
            ));
        }
        let r = Self {
            kind: kind.clone(),
            title: opt_str(&d, "title"),
            author_name: opt_str(&d, "author_name"),
            author_url: opt_str(&d, "author_url"),
            provider_name: opt_str(&d, "provider_name"),
            cache_age: opt_int(&d, "cache_age"),
            thumbnail_url: opt_str(&d, "thumbnail_url"),
            thumbnail_width: opt_int(&d, "thumbnail_width"),
            thumbnail_height: opt_int(&d, "thumbnail_height"),
            width: dimension("width"),
            height: dimension("height"),
            url: opt_str(&d, "url"),
            html: opt_str(&d, "html"),
        };
        // Resource::__construct(): a thumbnail URL needs both dimensions.
        if r.thumbnail_url.is_some()
            && (r.thumbnail_width.is_none() || r.thumbnail_height.is_none())
        {
            return Err(OEmbedError::Resource(
                "The thumbnail dimensions must be numbers greater than zero.".into(),
            ));
        }
        Ok(r)
    }
}

/// The HTTP side of the oEmbed services for one request: the provider
/// list, resource URLs and resources, kept for the request (PHP's static
/// caches).
#[derive(Debug)]
pub struct Fetcher {
    client: reqwest::Client,
    providers: Mutex<Option<Vec<Provider>>>,
    resources: Mutex<HashMap<String, Resource>>,
}

impl Fetcher {
    /// A fetcher on an HTTP client (`http_client`).
    #[must_use]
    pub fn new(client: reqwest::Client) -> Self {
        Self {
            client,
            providers: Mutex::new(None),
            resources: Mutex::new(HashMap::new()),
        }
    }

    /// The HTTP client.
    #[must_use]
    pub fn client(&self) -> &reqwest::Client {
        &self.client
    }

    /// `ProviderRepository::getAll()`: the stored row while it has not
    /// expired, else the providers URL (stale data when the fetch fails).
    /// `store` writes the new row.
    ///
    /// # Errors
    ///
    /// `ProviderException` messages.
    pub async fn providers<F, Fut>(
        &self,
        stored: Option<Value>,
        now: i64,
        providers_url: &str,
        store: F,
    ) -> Result<Vec<Provider>, OEmbedError>
    where
        F: FnOnce(Value) -> Fut,
        Fut: std::future::Future<Output = ()>,
    {
        if let Some(p) = self.providers.lock().ok().and_then(|g| g.clone()) {
            return Ok(p);
        }
        let stored = stored.as_ref().and_then(providers_from_php);
        if let Some((p, expires)) = &stored
            && *expires > now
        {
            return Ok(self.keep(p.clone()));
        }
        let body = match self.client.get(providers_url).send().await {
            Ok(r) => r.bytes().await.ok(),
            Err(_) => None,
        };
        let Some(body) = body else {
            return match stored {
                Some((p, _)) => Ok(self.keep(p)),
                None => Err(OEmbedError::Provider(format!(
                    "Could not retrieve the oEmbed provider database from {providers_url}"
                ))),
            };
        };
        match providers_from_json(&body) {
            Ok(p) => {
                store(providers_to_php(&p, now + PROVIDERS_MAX_AGE)).await;
                Ok(self.keep(p))
            }
            Err(e) => match stored {
                Some((p, _)) => Ok(self.keep(p)),
                None => Err(e),
            },
        }
    }

    fn keep(&self, p: Vec<Provider>) -> Vec<Provider> {
        if let Ok(mut g) = self.providers.lock() {
            *g = Some(p.clone());
        }
        p
    }

    /// `ResourceFetcher::fetchResource()` (JSON resources).
    ///
    /// # Errors
    ///
    /// `ResourceException` messages; XML resources are not ported.
    pub async fn resource(&self, url: &str) -> Result<Resource, OEmbedError> {
        if let Some(r) = self.resources.lock().ok().and_then(|g| g.get(url).cloned()) {
            return Ok(r);
        }
        let response = self
            .client
            .get(url)
            .timeout(Duration::from_secs(RESOURCE_TIMEOUT))
            .send()
            .await
            .and_then(reqwest::Response::error_for_status)
            .map_err(|_| OEmbedError::Resource("Could not retrieve the oEmbed resource.".into()))?;
        let content_type = response
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .unwrap_or_default()
            .to_owned();
        if content_type.contains("text/xml") || content_type.contains("application/xml") {
            return Err(OEmbedError::NotImplemented("oEmbed XML resource".into()));
        }
        let body = response
            .bytes()
            .await
            .map_err(|_| OEmbedError::Resource("Could not retrieve the oEmbed resource.".into()))?;
        let r = Resource::from_json(&body)?;
        if let Ok(mut g) = self.resources.lock() {
            g.insert(url.to_owned(), r.clone());
        }
        Ok(r)
    }
}

/// The file extension of a thumbnail URL
/// (`getThumbnailFileExtensionFromUrl()`, the URL path part; the
/// `Content-Type` fallback maps the image types).
#[must_use]
pub fn thumbnail_extension(url: &str, content_type: Option<&str>) -> Option<String> {
    let path = url
        .split_once("://")
        .map_or(url, |(_, rest)| rest.find('/').map_or("", |i| &rest[i..]));
    let path = path.split(['?', '#']).next().unwrap_or_default();
    let base = path.rsplit('/').next().unwrap_or_default();
    if let Some((_, ext)) = base.rsplit_once('.')
        && !ext.is_empty()
    {
        return Some(ext.to_lowercase());
    }
    let mime = content_type?.split(';').next()?.trim().to_lowercase();
    match mime.as_str() {
        "image/jpeg" | "image/pjpeg" => Some("jpg".into()),
        "image/png" => Some("png".into()),
        "image/gif" => Some("gif".into()),
        "image/webp" => Some("webp".into()),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PROVIDERS: &[u8] = include_bytes!("../tests/fixtures/oembed/providers.json");
    const RESOURCE: &[u8] = include_bytes!("../tests/fixtures/oembed/youtube-jNQXAC9IVRw.json");

    #[test]
    fn providers_and_resource_url_like_php() {
        let p = providers_from_json(PROVIDERS).unwrap();
        assert_eq!(
            p.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(),
            ["Vimeo", "YouTube"]
        );
        let url = "https://www.youtube.com/watch?v=jNQXAC9IVRw";
        let yt = provider_by_url(&p, url).unwrap();
        assert_eq!(yt.name, "YouTube");
        // UrlHelper::buildQuery(): rawurlencode, `/` kept.
        assert_eq!(
            resource_url(yt, url),
            "https://www.youtube.com/oembed?url=https%3A//www.youtube.com/watch%3Fv%3DjNQXAC9IVRw"
        );
        assert!(provider_by_url(&p, "https://example.com/video").is_err());
        assert_eq!(
            provider_by_url(&p, "https://vimeo.com/76979871")
                .unwrap()
                .name,
            "Vimeo"
        );
    }

    #[test]
    fn provider_row_round_trips_with_php_back_references() {
        let p = providers_from_json(PROVIDERS).unwrap();
        let row = providers_to_php(&p, 1_000);
        let bytes = rupal_php_compat::serialize(&row);
        let text = String::from_utf8_lossy(&bytes);
        // Slot 3 is the first provider; its endpoint points back to it.
        assert!(text.starts_with(
            "a:2:{s:4:\"data\";a:2:{s:5:\"Vimeo\";O:28:\"Drupal\\media\\OEmbed\\Provider\":3:{"
        ));
        assert!(text.contains("s:11:\"\0*\0provider\";r:3;"));
        let second = 3 + slots(match &row {
            Value::Array(a) => match a.get("data") {
                Some(Value::Array(d)) => d.get("Vimeo").unwrap(),
                _ => unreachable!(),
            },
            _ => unreachable!(),
        });
        assert!(text.contains(&format!("s:11:\"\0*\0provider\";r:{second};")));
        let back = rupal_php_compat::unserialize_with(
            &bytes,
            &rupal_php_compat::UnserializeOptions {
                allowlist: rupal_php_compat::ClassAllowlist::new([PROVIDER_CLASS, ENDPOINT_CLASS]),
                max_depth: 16,
            },
        )
        .unwrap();
        assert_eq!(providers_from_php(&back), Some((p, 1_000)));
    }

    #[test]
    fn link_and_photo_resources_like_the_resource_factories() {
        let link =
            Resource::from_json(include_bytes!("../tests/fixtures/oembed/link-example.json"))
                .unwrap();
        assert_eq!(link.kind, "link");
        // Resource::link() sets no dimensions.
        assert_eq!((link.width, link.height), (None, None));
        let photo = Resource::from_json(include_bytes!(
            "../tests/fixtures/oembed/photo-example.json"
        ))
        .unwrap();
        assert_eq!((photo.width, photo.height), (Some(240), Some(160)));
        let err = |json: &str| match Resource::from_json(json.as_bytes()) {
            Err(OEmbedError::Resource(m)) => m,
            other => panic!("{other:?}"),
        };
        assert_eq!(
            err(r#"{"version":"1.0","type":"photo","width":10,"height":10}"#),
            "Photo resources must provide a URL."
        );
        assert_eq!(
            err(r#"{"version":"1.0","type":"photo","url":"http://x/a.png","width":0,"height":10}"#),
            "The dimensions must be NULL or numbers greater than zero."
        );
    }

    #[test]
    fn recorded_youtube_resource() {
        let r = Resource::from_json(RESOURCE).unwrap();
        assert_eq!(r.kind, "video");
        assert_eq!(r.title.as_deref(), Some("Me at the zoo"));
        assert_eq!(r.provider_name.as_deref(), Some("YouTube"));
        assert_eq!(
            (r.thumbnail_width, r.thumbnail_height),
            (Some(480), Some(360))
        );
        assert_eq!(
            thumbnail_extension(r.thumbnail_url.as_deref().unwrap(), None).as_deref(),
            Some("jpg")
        );
        assert!(Resource::from_json(b"{\"version\":\"2.0\",\"type\":\"video\"}").is_err());
    }
}
