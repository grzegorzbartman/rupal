//! URL generation: `Drupal\Core\Url`, `Drupal\Core\Routing\UrlGenerator`,
//! `Drupal\Core\Utility\UnroutedUrlAssembler` and the part of
//! `Drupal\Core\Path\PathValidator` that `internal:` URIs use.
//!
//! Options stay a PHP array ([`PhpArray`]): Drupal merges them with `+=` and
//! tests them with `isset()`/`empty()`, and modules add their own keys
//! (`language`, `attributes`, `set_active_class`, ...).

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use fancy_regex::Regex;
use rupal_component::php::{parse_str, parse_url, rawurlencode, to_php_string};
use rupal_component::url_helper::{self, AllowedProtocols};
use rupal_php_compat::{ArrayKey, PhpArray, Value};

use crate::compiler::{Token, compile};
use crate::matcher::{MatchRequest, Router};
use crate::provider::RouteProvider;
use crate::route::{Route, RouteDefinition};

/// The request data that URL generation reads (Symfony `RequestContext`
/// plus `Request::getBasePath()` and `getScriptName()` for unrouted URLs).
#[derive(Debug, Clone, PartialEq)]
pub struct UrlContext {
    /// `getBaseUrl()`: the base path, with the script name when the request
    /// URL contains it (`/sub/index.php`), or `""`.
    pub base_url: String,
    /// `Request::getBasePath()`: the folder of the front controller (`/sub`).
    pub base_path: String,
    /// `Request::getScriptName()` (`/sub/index.php`), or `""`.
    pub script_name: String,
    /// `http` or `https`.
    pub scheme: String,
    /// The host name, or `""` (then absolute URLs are not possible).
    pub host: String,
    /// The HTTP port.
    pub http_port: u16,
    /// The HTTPS port.
    pub https_port: u16,
    /// `getParameters()`: default route parameters (empty in Drupal).
    pub parameters: PhpArray,
    /// The outbound path processors of the request (`path_processor_manager`:
    /// the language prefix of the language module).
    /// Every generator made with this context runs them before its own.
    pub outbound: OutboundProcessors,
}

/// The outbound path processors of a request, in priority order.
#[derive(Clone, Default)]
pub struct OutboundProcessors(pub Vec<std::sync::Arc<dyn OutboundPathProcessor>>);

impl std::fmt::Debug for OutboundProcessors {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_list().entries(self.0.iter()).finish()
    }
}

impl PartialEq for OutboundProcessors {
    fn eq(&self, other: &Self) -> bool {
        self.0.len() == other.0.len()
            && self
                .0
                .iter()
                .zip(other.0.iter())
                .all(|(a, b)| std::sync::Arc::ptr_eq(a, b))
    }
}

impl UrlContext {
    /// A site at the root of `scheme://host` on the default ports.
    pub fn root(scheme: &str, host: &str) -> Self {
        Self {
            base_url: String::new(),
            base_path: String::new(),
            script_name: String::new(),
            scheme: scheme.to_owned(),
            host: host.to_owned(),
            http_port: 80,
            https_port: 443,
            parameters: PhpArray::new(),
            outbound: OutboundProcessors::default(),
        }
    }

    /// The same context with the outbound path processors of the request.
    #[must_use]
    pub fn with_outbound(mut self, outbound: OutboundProcessors) -> Self {
        self.outbound = outbound;
        self
    }

    /// `Request::getSchemeAndHttpHost()`.
    fn scheme_and_http_host(&self) -> String {
        let port = match self.scheme.as_str() {
            "http" if self.http_port != 80 => format!(":{}", self.http_port),
            "https" if self.https_port != 443 => format!(":{}", self.https_port),
            _ => String::new(),
        };
        format!("{}://{}{port}", self.scheme, self.host)
    }
}

/// An error of URL generation. Each variant is one PHP exception class.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum UrlError {
    /// `RouteNotFoundException`.
    #[error("Route \"{0}\" does not exist.")]
    RouteNotFound(String),
    /// `MissingMandatoryParametersException`.
    #[error(
        "Some mandatory parameters are missing (\"{missing}\") to generate a URL for route \"{route}\"."
    )]
    MissingParameters {
        /// The route.
        route: String,
        /// The missing parameters, joined with `", "`.
        missing: String,
    },
    /// `InvalidParameterException`.
    #[error(
        "Parameter \"{parameter}\" for route \"{route}\" must match \"{requirement}\" (\"{value}\" given) to generate a corresponding URL."
    )]
    InvalidParameter {
        /// The route.
        route: String,
        /// The parameter.
        parameter: String,
        /// The requirement regex.
        requirement: String,
        /// The value.
        value: String,
    },
    /// `InvalidArgumentException` (`Url::fromUri()`, unrouted assembler).
    #[error("{0}")]
    InvalidArgument(String),
}

impl UrlError {
    /// The PHP exception class.
    pub fn php_class(&self) -> &'static str {
        match self {
            Self::RouteNotFound(_) => {
                "Symfony\\Component\\Routing\\Exception\\RouteNotFoundException"
            }
            Self::MissingParameters { .. } => {
                "Symfony\\Component\\Routing\\Exception\\MissingMandatoryParametersException"
            }
            Self::InvalidParameter { .. } => {
                "Symfony\\Component\\Routing\\Exception\\InvalidParameterException"
            }
            Self::InvalidArgument(_) => "InvalidArgumentException",
        }
    }
}

/// `GeneratedUrl`: the URL string and the cache contexts it depends on.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct GeneratedUrl {
    /// The URL.
    pub url: String,
    /// `url.site` for absolute URLs, `route` for `<current>`.
    pub cache_contexts: Vec<String>,
    /// CSRF token placeholders (`#attached['placeholders']`): the
    /// placeholder string in the URL and the path whose token replaces it
    /// (lazy builder `route_processor_csrf:renderPlaceholderCsrfToken`).
    pub csrf_placeholders: Vec<(String, String)>,
}

impl GeneratedUrl {
    /// Adds a cache context (`BubbleableMetadata::addCacheContexts()`).
    pub fn add_context(&mut self, context: &str) {
        if !self.cache_contexts.iter().any(|c| c == context) {
            self.cache_contexts.push(context.to_owned());
        }
    }
}

/// An outbound path processor (`OutboundPathProcessorInterface`), for
/// example the path alias processor. It gets the internal path (`/node/1`),
/// the URL options (it may change them: `prefix`, `base_url`, `absolute`,
/// `query`) and the bubbleable metadata of the URL; it returns the path to
/// use.
pub trait OutboundPathProcessor: Send + Sync + std::fmt::Debug {
    /// `processOutbound($path, &$options, $request, $bubbleable_metadata)`.
    fn process_outbound(
        &self,
        path: &str,
        options: &mut PhpArray,
        metadata: &mut GeneratedUrl,
    ) -> String;
}

/// The current route for `<current>` (`RouteProcessorCurrent`).
#[derive(Debug, Clone)]
pub struct CurrentRoute {
    /// The route object of the current request.
    pub route: Route,
    /// Its raw parameters (`_raw_variables`).
    pub raw_parameters: PhpArray,
}

/// What a [`Url`] points to.
#[derive(Debug, Clone, PartialEq)]
pub enum UrlTarget {
    /// A Drupal route and its parameters.
    Route {
        /// The route name (`entity.node.canonical`, `<front>`).
        name: String,
        /// The route parameters.
        parameters: PhpArray,
    },
    /// An unrouted URI: `base:` or an external URL.
    Unrouted {
        /// The URI.
        uri: String,
        /// `isExternal()`.
        external: bool,
    },
}

/// `Drupal\Core\Url`.
#[derive(Debug, Clone, PartialEq)]
pub struct Url {
    /// The target.
    pub target: UrlTarget,
    /// The options (`query`, `fragment`, `absolute`, `https`, `base_url`,
    /// `prefix`, `path_processing`, ...).
    pub options: PhpArray,
}

/// Resolves `internal:` paths (`PathValidator::getUrlIfValidWithoutAccessCheck()`).
pub trait PathValidator {
    /// The routed URL of a path without its leading `/`, or `None`.
    fn url_if_valid_without_access_check(&self, path: &str) -> Option<Url>;
}

/// The most compiled route requirements kept (routes use a few patterns:
/// `\d+`, `[^/]+`, ...); the cache is cleared when it is full.
const REQUIREMENT_CACHE_SIZE: usize = 512;

type RequirementCache = Mutex<Option<HashMap<String, Arc<Regex>>>>;

/// Compiled `^(?:<requirement>)$` regexes by requirement: URL generation
/// compiled one for each variable of each generated URL.
static REQUIREMENTS: RequirementCache = Mutex::new(None);

/// The regex that checks a parameter against a route requirement (`None`:
/// the requirement does not compile, so no value matches).
fn requirement_regex(requirement: &str) -> Option<Arc<Regex>> {
    if let Some(re) = REQUIREMENTS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .as_ref()
        .and_then(|m| m.get(requirement))
    {
        return Some(Arc::clone(re));
    }
    let re = Arc::new(Regex::new(&format!("^(?:{requirement})$")).ok()?);
    let mut cache = REQUIREMENTS.lock().unwrap_or_else(|e| e.into_inner());
    let map = cache.get_or_insert_with(HashMap::new);
    if map.len() >= REQUIREMENT_CACHE_SIZE {
        map.clear();
    }
    map.insert(requirement.to_owned(), Arc::clone(&re));
    Some(re)
}

fn isset<'a>(options: &'a PhpArray, key: &str) -> Option<&'a Value> {
    options.get(key).filter(|v| !matches!(v, Value::Null))
}

/// PHP `empty()`.
fn php_empty(v: Option<&Value>) -> bool {
    match v {
        None | Some(Value::Null) | Some(Value::Bool(false)) => true,
        Some(Value::Int(0)) => true,
        Some(Value::Float(f)) => *f == 0.0,
        Some(Value::String(s)) => s.is_empty() || s == b"0",
        Some(Value::Array(a)) => a.is_empty(),
        _ => false,
    }
}

fn php_string(v: &Value) -> String {
    match v {
        Value::Array(_) => "Array".to_owned(),
        other => String::from_utf8_lossy(&to_php_string(other).unwrap_or_default()).into_owned(),
    }
}

/// `$a += [$key => $value]`.
fn add_default(options: &mut PhpArray, key: &str, value: Value) {
    if !options.contains_key(key) {
        options.insert(key, value);
    }
}

/// `$a + $b` (array union).
fn union(a: &PhpArray, b: &PhpArray) -> PhpArray {
    let mut out = a.clone();
    for (k, v) in b.iter() {
        if !out.contains_key(k.clone()) {
            out.insert(k.clone(), v.clone());
        }
    }
    out
}

fn query_of(options: &PhpArray) -> PhpArray {
    match options.get("query") {
        Some(Value::Array(a)) => a.clone(),
        _ => PhpArray::new(),
    }
}

/// `$query ? '?' . UrlHelper::buildQuery($query) : ''`.
fn query_string(query: &PhpArray) -> String {
    if query.is_empty() {
        String::new()
    } else {
        format!("?{}", url_helper::build_query(query))
    }
}

/// PHP `trim()` with the default characters.
fn php_trim(s: &str) -> &str {
    s.trim_matches([' ', '\t', '\n', '\r', '\0', '\x0B'])
}

/// The fragment part of `generateFromRoute()`: `#` + trimmed fragment.
fn route_fragment(options: &PhpArray) -> String {
    match isset(options, "fragment") {
        Some(f) => {
            let f = php_string(f);
            let t = php_trim(&f);
            if t.is_empty() {
                String::new()
            } else {
                format!("#{t}")
            }
        }
        None => String::new(),
    }
}

/// `str_replace('%2F', '/', rawurlencode($s))`.
fn encode_keep_slash(s: &str) -> String {
    rawurlencode(s.as_bytes()).replace("%2F", "/")
}

/// The URL generator (`url_generator` service) and the unrouted URL
/// assembler (`unrouted_url_assembler`).
#[derive(Debug)]
pub struct UrlGenerator<'a> {
    provider: &'a RouteProvider,
    context: UrlContext,
    processors: Vec<Box<dyn OutboundPathProcessor + 'a>>,
    current: Option<CurrentRoute>,
    protocols: AllowedProtocols,
}

impl<'a> UrlGenerator<'a> {
    /// A generator on a router table with a request context. Allowed
    /// protocols are Drupal's `filter_protocols` container parameter.
    pub fn new(provider: &'a RouteProvider, context: UrlContext) -> Self {
        Self {
            provider,
            context,
            processors: Vec::new(),
            current: None,
            protocols: default_filter_protocols(),
        }
    }

    /// Adds an outbound path processor (in priority order).
    pub fn add_processor(&mut self, processor: Box<dyn OutboundPathProcessor + 'a>) {
        self.processors.push(processor);
    }

    /// Sets the current route (for `<current>`).
    pub fn set_current_route(&mut self, current: Option<CurrentRoute>) {
        self.current = current;
    }

    /// Sets the allowed protocols (`UrlHelper::setAllowedProtocols()`).
    pub fn set_allowed_protocols(&mut self, protocols: AllowedProtocols) {
        self.protocols = protocols;
    }

    /// The allowed protocols.
    pub fn allowed_protocols(&self) -> &AllowedProtocols {
        &self.protocols
    }

    /// The request context.
    pub fn context(&self) -> &UrlContext {
        &self.context
    }

    /// `Url::toString(TRUE)`.
    ///
    /// # Errors
    ///
    /// The PHP exceptions of URL generation as [`UrlError`].
    pub fn to_string(&self, url: &Url) -> Result<GeneratedUrl, UrlError> {
        match &url.target {
            UrlTarget::Route { name, parameters } => {
                self.generate_from_route(name, parameters, &url.options)
            }
            UrlTarget::Unrouted { uri, .. } => self.assemble(uri, &url.options),
        }
    }

    fn process_path(
        &self,
        path: &str,
        options: &mut PhpArray,
        generated: &mut GeneratedUrl,
    ) -> String {
        let mut path = path.to_owned();
        for p in &self.context.outbound.0 {
            path = p.process_outbound(&path, options, generated);
        }
        for p in &self.processors {
            path = p.process_outbound(&path, options, generated);
        }
        path
    }

    /// `UrlGenerator::getPathFromRoute()` (`Url::getInternalPath()`): the
    /// path without the leading `/`, without query, before outbound path
    /// processing (`node/1`, `''` for `<front>`).
    ///
    /// # Errors
    ///
    /// As [`UrlGenerator::generate_from_route`].
    pub fn path_from_route(&self, name: &str, parameters: &PhpArray) -> Result<String, UrlError> {
        let entry = self
            .provider
            .route_by_name(name)
            .ok_or_else(|| UrlError::RouteNotFound(name.to_owned()))?;
        let mut parameters = parameters.clone();
        let current;
        let (route, compiled) = match (&self.current, name) {
            (Some(c), "<current>") => {
                for (k, v) in c.raw_parameters.iter() {
                    parameters.insert(k.clone(), v.clone());
                }
                current =
                    compile(&c.route).map_err(|e| UrlError::InvalidArgument(e.to_string()))?;
                (&c.route, &current)
            }
            (None, "<current>") => return Ok(String::new()),
            _ => (&entry.route, &entry.compiled),
        };
        let mut query = PhpArray::new();
        let path = self.do_generate(
            name,
            route,
            &compiled.variables,
            &compiled.tokens,
            &parameters,
            &mut query,
        )?;
        let path = path.split('?').next().unwrap_or_default();
        Ok(path.trim_matches('/').to_owned())
    }

    /// `UrlGenerator::generateFromRoute($name, $parameters, $options, TRUE)`.
    ///
    /// # Errors
    ///
    /// [`UrlError::RouteNotFound`], [`UrlError::MissingParameters`],
    /// [`UrlError::InvalidParameter`].
    pub fn generate_from_route(
        &self,
        name: &str,
        parameters: &PhpArray,
        options: &PhpArray,
    ) -> Result<GeneratedUrl, UrlError> {
        let mut options = options.clone();
        add_default(&mut options, "prefix", Value::str(""));
        if !matches!(isset(&options, "query"), Some(Value::Array(_))) {
            options.insert("query", Value::Array(PhpArray::new()));
        }
        let entry = self
            .provider
            .route_by_name(name)
            .ok_or_else(|| UrlError::RouteNotFound(name.to_owned()))?;
        let mut generated = GeneratedUrl::default();

        if entry
            .route
            .option("_no_path")
            .is_some_and(|v| !php_empty(Some(v)))
        {
            generated.url = format!(
                "{}{}",
                query_string(&query_of(&options)),
                route_fragment(&options)
            );
            return Ok(generated);
        }
        if let Some(Value::Array(defaults)) = entry.route.option("default_url_options") {
            options = union(&options, defaults);
        }
        add_default(&mut options, "prefix", Value::str(""));
        add_default(&mut options, "path_processing", Value::Bool(true));

        // Outbound route processors: RouteProcessorCurrent.
        let mut parameters = parameters.clone();
        let processed;
        let (route, compiled) = if name == "<current>" {
            processed = match &self.current {
                Some(current) => {
                    for (k, v) in current.raw_parameters.iter() {
                        parameters.insert(k.clone(), v.clone());
                    }
                    generated.add_context("route");
                    current.route.clone()
                }
                None => {
                    let mut def = RouteDefinition {
                        path: "/".into(),
                        defaults: entry.route.defaults().clone(),
                        options: entry.route.options().clone(),
                        ..RouteDefinition::default()
                    };
                    def.requirements = entry.route.requirements().to_vec();
                    Route::new(def).map_err(|e| UrlError::InvalidArgument(e.to_string()))?
                }
            };
            let compiled =
                compile(&processed).map_err(|e| UrlError::InvalidArgument(e.to_string()))?;
            (&processed, std::borrow::Cow::Owned(compiled))
        } else {
            (&entry.route, std::borrow::Cow::Borrowed(&entry.compiled))
        };

        // RouteProcessorCsrf (HTML request, metadata collected): the token is
        // a placeholder that the renderer replaces.
        if route.requirement("_csrf_token").is_some() {
            let path = generate_route_path(route, &parameters);
            let placeholder = rupal_component::crypt::hash_base64(path.as_bytes());
            parameters.insert("token", Value::str(&placeholder));
            generated.csrf_placeholders.push((placeholder, path));
        }
        let mut query = query_of(&options);
        let path = self.do_generate(
            name,
            route,
            &compiled.variables,
            &compiled.tokens,
            &parameters,
            &mut query,
        )?;
        options.insert("query", Value::Array(query.clone()));
        let mut path = if php_empty(options.get("path_processing")) {
            path
        } else {
            let actual = if path == "/" {
                path.clone()
            } else {
                path.trim_end_matches('/').to_owned()
            };
            let processed = self.process_path(&actual, &mut options, &mut generated);
            // A processor may add query parameters (the session language).
            query = query_of(&options);
            processed
        };
        if path.starts_with("//") {
            path = format!("/{}", path.trim_start_matches('/'));
        }
        let mut path = encode_keep_slash(&path);
        if path.contains("/.") {
            path = path
                .split('/')
                .map(|s| match s {
                    "." => "%2E",
                    ".." => "%2E%2E",
                    other => other,
                })
                .collect::<Vec<_>>()
                .join("/");
        }
        if !php_empty(options.get("prefix")) {
            let prefix_opt = php_string(options.get("prefix").unwrap_or(&Value::Null));
            let trimmed = path.trim_start_matches('/').to_owned();
            let prefix = if php_empty(Some(&Value::str(&trimmed))) {
                prefix_opt.trim_end_matches('/').to_owned()
            } else {
                prefix_opt
            };
            path = format!("/{}{trimmed}", encode_keep_slash(&prefix));
        }
        let query = query_string(&query);
        let fragment = route_fragment(&options);

        if let Some(base) = isset(&options, "base_url") {
            let mut base_url = php_string(base);
            match options.get("https") {
                Some(Value::Bool(true)) => base_url = base_url.replace("http://", "https://"),
                Some(Value::Bool(false)) => base_url = base_url.replace("https://", "http://"),
                _ => {}
            }
            generated.url = format!("{base_url}{path}{query}{fragment}");
            return Ok(generated);
        }
        let base_url = &self.context.base_url;
        let absolute = !php_empty(options.get("absolute"));
        if !absolute || self.context.host.is_empty() {
            generated.url = format!("{base_url}{path}{query}{fragment}");
            return Ok(generated);
        }
        let mut scheme = match isset(&options, "https") {
            Some(v) => {
                if php_empty(Some(v)) {
                    "http".to_owned()
                } else {
                    "https".to_owned()
                }
            }
            None => self.context.scheme.clone(),
        };
        if let Some(req) = route.schemes().first()
            && !req.is_empty()
            && *req != scheme
        {
            scheme = req.clone();
        }
        let port = if scheme == "http" && self.context.http_port != 80 {
            format!(":{}", self.context.http_port)
        } else if scheme == "https" && self.context.https_port != 443 {
            format!(":{}", self.context.https_port)
        } else {
            String::new()
        };
        generated.add_context("url.site");
        generated.url = format!(
            "{scheme}://{}{port}{base_url}{path}{query}{fragment}",
            self.context.host
        );
        Ok(generated)
    }

    /// `UrlGenerator::doGenerate()`.
    fn do_generate(
        &self,
        name: &str,
        route: &Route,
        variables: &[String],
        tokens: &[Token],
        parameters: &PhpArray,
        query: &mut PhpArray,
    ) -> Result<String, UrlError> {
        let defaults = route.defaults();
        // array_replace($defaults, $context->getParameters(), $parameters)
        let mut merged = defaults.clone();
        for (k, v) in self.context.parameters.iter().chain(parameters.iter()) {
            merged.insert(k.clone(), v.clone());
        }
        let missing: Vec<&str> = variables
            .iter()
            .filter(|v| !merged.contains_key(ArrayKey::php(v.as_bytes())))
            .map(String::as_str)
            .collect();
        if !missing.is_empty() {
            return Err(UrlError::MissingParameters {
                route: name.to_owned(),
                missing: missing.join("\", \""),
            });
        }
        let mut url = String::new();
        let mut optional = true;
        for token in tokens.iter().rev() {
            match token {
                Token::Variable {
                    separator,
                    regex,
                    rust_regex,
                    name: var,
                    ..
                } => {
                    let key = ArrayKey::php(var.as_bytes());
                    let value = merged.get(key.clone());
                    let default = defaults.get(key.clone());
                    let differs = match (value, default) {
                        (Some(v), Some(d)) if !matches!(v, Value::Null) => {
                            php_string(v) != php_string(d)
                        }
                        _ => false,
                    };
                    if !optional || default.is_none() || differs {
                        let value = value.map(php_string).unwrap_or_default();
                        let ok = requirement_regex(rust_regex)
                            .and_then(|re| re.is_match(&value).ok())
                            .unwrap_or(false);
                        if !ok {
                            return Err(UrlError::InvalidParameter {
                                route: name.to_owned(),
                                parameter: var.clone(),
                                requirement: regex.clone(),
                                value,
                            });
                        }
                        url = format!("{separator}{value}{url}");
                        optional = false;
                    }
                }
                Token::Text(text) => {
                    url = format!("{text}{url}");
                    optional = false;
                }
            }
        }
        if url.is_empty() {
            url = "/".to_owned();
        }
        // $query_params += array_diff_key($parameters, $variables, $defaults)
        for (k, v) in parameters.iter() {
            let is_var = variables
                .iter()
                .any(|var| ArrayKey::php(var.as_bytes()) == *k);
            if !is_var && !defaults.contains_key(k.clone()) && !query.contains_key(k.clone()) {
                query.insert(k.clone(), v.clone());
            }
        }
        Ok(url)
    }

    /// `UnroutedUrlAssembler::assemble($uri, $options, TRUE)`.
    ///
    /// # Errors
    ///
    /// [`UrlError::InvalidArgument`] for a URI that is neither `base:` nor
    /// an external URL with an allowed protocol.
    pub fn assemble(&self, uri: &str, options: &PhpArray) -> Result<GeneratedUrl, UrlError> {
        if uri.len() >= 5
            && uri.as_bytes()[..5].eq_ignore_ascii_case(b"base:")
            && parse_url(uri.as_bytes()).is_some()
        {
            return Ok(self.build_local_url(uri, options));
        }
        if url_helper::is_external(uri, &self.protocols) {
            return Ok(self.build_external_url(uri, options));
        }
        Err(UrlError::InvalidArgument(format!(
            "The URI '{uri}' is invalid. You must use a valid URI scheme. Use base: for a path, e.g., to a Drupal file that needs the base path. Do not use this for internal paths controlled by Drupal."
        )))
    }

    /// `addOptionDefaults()`.
    fn add_option_defaults(&self, options: &mut PhpArray) {
        let base_path = format!("{}/", self.context.base_path);
        let mut script = String::new();
        let with_script = &self.context.base_url;
        if !with_script.is_empty() && with_script.contains(&self.context.script_name) {
            let rest = self
                .context
                .script_name
                .get(base_path.len()..)
                .unwrap_or_default();
            script = format!("{}/", rest.trim_start_matches('/'));
        }
        add_default(options, "fragment", Value::str(""));
        add_default(options, "query", Value::Array(PhpArray::new()));
        add_default(options, "absolute", Value::Bool(false));
        add_default(options, "prefix", Value::str(""));
        add_default(options, "script", Value::str(&script));
        if let Some(f) = isset(options, "fragment")
            && !matches!(f, Value::String(s) if s.is_empty())
        {
            let f = format!("#{}", php_string(f));
            options.insert("fragment", Value::str(&f));
        }
    }

    fn build_external_url(&self, uri: &str, options: &PhpArray) -> GeneratedUrl {
        let mut generated = GeneratedUrl::default();
        if php_empty(options.get("query"))
            && php_empty(options.get("fragment"))
            && isset(options, "https").is_none()
        {
            generated.url = uri.to_owned();
            return generated;
        }
        let mut options = options.clone();
        self.add_option_defaults(&mut options);
        let parsed = url_helper::parse(uri);
        let mut uri = parsed.path.clone().unwrap_or_default();
        let query = rupal_component::nested_array::merge_deep_array(
            &[parsed.query.clone(), query_of(&options)],
            true,
        );
        let fragment_empty = php_empty(options.get("fragment"));
        if !parsed.fragment.is_empty() && parsed.fragment != "0" && fragment_empty {
            options.insert("fragment", Value::str(&format!("#{}", parsed.fragment)));
        }
        match options.get("https") {
            Some(Value::Bool(true)) => uri = uri.replace("http://", "https://"),
            Some(Value::Bool(false)) => uri = uri.replace("https://", "http://"),
            _ => {}
        }
        if !query.is_empty() {
            uri.push('?');
            uri.push_str(&url_helper::build_query(&query));
        }
        let fragment = options.get("fragment").map(php_string).unwrap_or_default();
        generated.url = format!("{uri}{fragment}");
        generated
    }

    fn build_local_url(&self, uri: &str, options: &PhpArray) -> GeneratedUrl {
        let mut generated = GeneratedUrl::default();
        let mut options = options.clone();
        self.add_option_defaults(&mut options);
        let mut uri = uri[5..].to_owned();
        if !php_empty(options.get("path_processing")) {
            uri = self.process_path(&uri, &mut options, &mut generated);
        }
        let uri = uri.trim_start_matches('/').to_owned();
        let base_path = format!("{}/", self.context.base_path);
        let base = if !php_empty(options.get("absolute")) {
            let base_url = format!("{}{base_path}", self.context.scheme_and_http_host());
            let base = match isset(&options, "https") {
                Some(v) if !php_empty(Some(v)) => base_url.replace("http://", "https://"),
                Some(_) => base_url.replace("https://", "http://"),
                None => base_url,
            };
            generated.add_context("url.site");
            base
        } else {
            base_path
        };
        let prefix_opt = options.get("prefix").map(php_string).unwrap_or_default();
        let prefix = if php_empty(Some(&Value::str(&uri))) {
            prefix_opt.trim_end_matches('/').to_owned()
        } else {
            prefix_opt
        };
        let uri = encode_keep_slash(&format!("{prefix}{uri}"));
        let query = query_string(&query_of(&options));
        let script = options.get("script").map(php_string).unwrap_or_default();
        let fragment = options.get("fragment").map(php_string).unwrap_or_default();
        generated.url = format!("{base}{script}{uri}{query}{fragment}");
        generated
    }
}

/// `RoutePathGenerationTrait::generateRoutePath()`: the route path with the
/// parameters, without the leading `/`, other placeholders removed.
fn generate_route_path(route: &Route, parameters: &PhpArray) -> String {
    let mut path = route.path().trim_start_matches('/').to_owned();
    for (k, v) in parameters.iter() {
        if !matches!(v, Value::Null) {
            let key = String::from_utf8_lossy(&k.to_php_string()).into_owned();
            path = path.replace(&format!("{{{key}}}"), &php_string(v));
        }
    }
    // preg_replace('/\/{[^}]+}/', '', $path)
    let mut out = String::with_capacity(path.len());
    let mut rest = path.as_str();
    while let Some(i) = rest.find("/{") {
        match rest[i + 2..].find('}') {
            Some(j) if j > 0 => {
                out.push_str(&rest[..i]);
                rest = &rest[i + 2 + j + 1..];
            }
            _ => {
                out.push_str(&rest[..i + 2]);
                rest = &rest[i + 2..];
            }
        }
    }
    out.push_str(rest);
    out.trim_end_matches('/').to_owned()
}

/// Drupal's `filter_protocols` container parameter (`core.services.yml`).
pub fn default_filter_protocols() -> AllowedProtocols {
    AllowedProtocols::new([
        "http", "https", "ftp", "news", "nntp", "tel", "telnet", "mailto", "irc", "ssh", "sftp",
        "webcal", "rtsp",
    ])
}

fn lossy(b: &[u8]) -> String {
    String::from_utf8_lossy(b).into_owned()
}

impl Url {
    /// `Url::fromRoute($route_name, $route_parameters, $options)`.
    pub fn from_route(name: &str, parameters: PhpArray, options: PhpArray) -> Self {
        Self {
            target: UrlTarget::Route {
                name: name.to_owned(),
                parameters,
            },
            options,
        }
    }

    /// `Url::fromUri($uri, $options)`. `validator` resolves `internal:`
    /// paths to routes; `protocols` are the allowed protocols.
    ///
    /// # Errors
    ///
    /// [`UrlError::InvalidArgument`] as PHP `InvalidArgumentException`.
    pub fn from_uri(
        uri: &str,
        options: PhpArray,
        validator: &dyn PathValidator,
        protocols: &AllowedProtocols,
    ) -> Result<Self, UrlError> {
        let mut uri = uri.to_owned();
        if uri.starts_with("base:") && uri.as_bytes().get(5).is_some_and(u8::is_ascii_digit) {
            uri = uri.replace("base:", "base:/");
        }
        let parts = parse_url(uri.as_bytes())
            .ok_or_else(|| UrlError::InvalidArgument(format!("The URI '{uri}' is malformed.")))?;
        let scheme = if uri.starts_with("//") {
            String::new()
        } else {
            match parts.scheme.as_deref() {
                Some(s) if !s.is_empty() && s != b"0" => lossy(s),
                _ => {
                    return Err(UrlError::InvalidArgument(format!(
                        "The URI '{uri}' is invalid. You must use a valid URI scheme."
                    )));
                }
            }
        };
        let path = parts.path.as_deref().map(lossy).unwrap_or_default();
        let mut options = options;
        if let Some(f) = options.get("fragment")
            && !matches!(f, Value::Null)
            && php_string(f).is_empty()
        {
            options.remove("fragment");
        }
        let mut uri_options = options.clone();
        if let Some(f) = parts.fragment.as_deref()
            && !f.is_empty()
        {
            add_default(&mut uri_options, "fragment", Value::str(&lossy(f)));
        }
        if let Some(q) = parts.query.as_deref()
            && !php_empty(Some(&Value::String(q.to_vec())))
        {
            let uri_query = parse_str(q);
            let query = match isset(&uri_options, "query") {
                Some(Value::Array(a)) => union(a, &uri_query),
                Some(_) => {
                    // PHP: `$string + $array` is a TypeError; keep the array.
                    uri_query
                }
                None => uri_query,
            };
            uri_options.insert("query", Value::Array(query));
        }
        match scheme.as_str() {
            "entity" => {
                let (entity_type, id) = match path.split_once('/') {
                    Some((t, id)) => (t.to_owned(), Some(id.to_owned())),
                    None => (path.clone(), None),
                };
                if id.as_deref() == Some("") {
                    return Err(UrlError::InvalidArgument(format!(
                        "The entity URI '{uri}' is invalid. You must specify the entity id in the URL. e.g., entity:node/1 for loading the canonical path to node entity with id 1."
                    )));
                }
                let mut params = PhpArray::new();
                params.insert(
                    ArrayKey::php(entity_type.as_bytes()),
                    id.map_or(Value::Null, |i| Value::str(i.as_str())),
                );
                Ok(Self::from_route(
                    &format!("entity.{entity_type}.canonical"),
                    params,
                    uri_options,
                ))
            }
            "internal" => Self::from_internal_uri(&path, uri_options, validator, protocols),
            "route" => {
                let (name, params) = match path.split_once(';') {
                    Some((n, p)) => (n, Some(p)),
                    None => (path.as_str(), None),
                };
                if name.is_empty() {
                    return Err(UrlError::InvalidArgument(format!(
                        "The route URI '{uri}' is invalid. You must have a route name in the URI. e.g., route:system.admin"
                    )));
                }
                let parameters = match params {
                    Some(p) if !p.is_empty() && p != "0" => parse_str(p.as_bytes()),
                    _ => PhpArray::new(),
                };
                Ok(Self::from_route(name, parameters, uri_options))
            }
            _ => {
                let external = scheme != "base";
                let mut options = options;
                if external {
                    options.insert("external", Value::Bool(true));
                }
                Ok(Self {
                    target: UrlTarget::Unrouted { uri, external },
                    options,
                })
            }
        }
    }

    fn from_internal_uri(
        path: &str,
        options: PhpArray,
        validator: &dyn PathValidator,
        protocols: &AllowedProtocols,
    ) -> Result<Self, UrlError> {
        let path = if path.is_empty() {
            "<none>".to_owned()
        } else if path == "/" {
            "<front>".to_owned()
        } else {
            let Some(rest) = path.strip_prefix('/') else {
                return Err(UrlError::InvalidArgument(format!(
                    "The internal path component '{path}' is invalid. Its path component must have a leading slash, e.g. internal:/foo."
                )));
            };
            if url_helper::is_external(rest, protocols) {
                return Err(UrlError::InvalidArgument(format!(
                    "The internal path component '{rest}' is external. You are not allowed to specify an external URL together with internal:/."
                )));
            }
            rest.to_owned()
        };
        let mut url = match validator.url_if_valid_without_access_check(&path) {
            Some(u) => u,
            None => Self::from_uri(
                &format!("base:{path}"),
                options.clone(),
                validator,
                protocols,
            )?,
        };
        url.options = union(&options, &url.options);
        Ok(url)
    }
}

/// `PathValidator::getUrlIfValidWithoutAccessCheck()` on a [`Router`]
/// without access checks. Parameter conversion is not ported: a path to a
/// missing entity still gives a routed URL (PHP falls back to `base:`; the
/// generated string is the same).
#[derive(Debug)]
pub struct RouterPathValidator<'a> {
    router: &'a Router,
    protocols: AllowedProtocols,
}

impl<'a> RouterPathValidator<'a> {
    /// A validator on a router.
    pub fn new(router: &'a Router, protocols: AllowedProtocols) -> Self {
        Self { router, protocols }
    }
}

impl PathValidator for RouterPathValidator<'_> {
    fn url_if_valid_without_access_check(&self, path: &str) -> Option<Url> {
        let path = path.trim_start_matches('/');
        let parsed = url_helper::parse(path);
        let mut options = PhpArray::new();
        if !parsed.query.is_empty() {
            options.insert("query", Value::Array(parsed.query.clone()));
        }
        if !php_empty(Some(&Value::str(&parsed.fragment))) {
            options.insert("fragment", Value::str(&parsed.fragment));
        }
        match parsed.path.as_deref() {
            Some("<front>") => return Some(Url::from_route("<front>", PhpArray::new(), options)),
            Some("<none>") => return Some(Url::from_route("<none>", PhpArray::new(), options)),
            _ => {}
        }
        if url_helper::is_external(path, &self.protocols) && url_helper::is_valid(path, false) {
            if php_empty(parsed.path.as_ref().map(|p| Value::str(p)).as_ref()) {
                return None;
            }
            let validator = NoPathValidator;
            return Url::from_uri(path, PhpArray::new(), &validator, &self.protocols).ok();
        }
        // Request::create('/' . $path): the path info ends at '?' or '#'.
        let full = format!("/{path}");
        let end = full.find(['?', '#']).unwrap_or(full.len());
        let request_path = &full[..end];
        let request_query = match full[end..].strip_prefix('?') {
            Some(q) => parse_str(q.split('#').next().unwrap_or_default().as_bytes()),
            None => PhpArray::new(),
        };
        let m = self
            .router
            .match_request(&MatchRequest::get(request_path))
            .ok()?;
        add_default(&mut options, "query", Value::Array(request_query));
        Some(Url::from_route(
            m.route_name.as_str(),
            m.raw_parameters,
            options,
        ))
    }
}

/// A validator that resolves nothing (all `internal:` paths become `base:`).
#[derive(Debug, Clone, Copy, Default)]
pub struct NoPathValidator;

impl PathValidator for NoPathValidator {
    fn url_if_valid_without_access_check(&self, _path: &str) -> Option<Url> {
        None
    }
}
