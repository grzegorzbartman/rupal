//! Rupal HTTP client: `Drupal\Core\Http\ClientFactory`
//! (`http_client_factory`) and `http_client`, on `reqwest` instead of Guzzle.
//!
//! The configuration is merged like `ClientFactory::fromOptions()`
//! (`NestedArray::mergeDeep($default, $settings['http_client_config'], $options)`):
//! defaults (TLS verification on, timeout 30 s, the user agent below, no
//! proxy), then the site settings, then the options of the caller. Lists of
//! `proxy.no` hosts are appended, other values replace.
//!
//! User agent: PHP sends `Drupal/12.0.0-rc1 (+https://www.drupal.org/) GuzzleHttp/7`.
//! Rupal sends `Drupal/12.0.0-rc1 (+https://www.drupal.org/) Rupal/<version>`:
//! the `Drupal/<version>` part stays, because remote services (update status,
//! oEmbed providers, feeds) identify Drupal sites by it, and Rupal implements
//! that Drupal version; the client token names Rupal instead of Guzzle, so
//! a server can tell the two apart. `http_client_config.user_agent` (TOML) or
//! `headers.User-Agent` (`settings.php`) replaces it.
//!
//! Proxies: with no proxy in the settings, `reqwest` uses the system proxy
//! variables (`HTTP_PROXY`, `HTTPS_PROXY`, `NO_PROXY`), like curl under Guzzle.
//! With a proxy in the settings, only the settings apply.
//! Not ported: Guzzle middleware (`http_client_middleware` tag), other
//! Guzzle request options (cookies, `allow_redirects` details, `auth`, ...).

use rupal_kernel::{HttpClientConfig, SettingsService};
use rupal_service::{Inject, declare_service, service};
use std::time::Duration;

/// The Drupal version that Rupal implements (`\Drupal::VERSION`).
pub const DRUPAL_VERSION: &str = rupal_kernel::version::DRUPAL_CORE_VERSION;

/// Default `timeout` of `ClientFactory` in seconds.
pub const DEFAULT_TIMEOUT: f64 = 30.0;

/// The default user agent: `Drupal/12.0.0-rc1 (+https://www.drupal.org/) Rupal/<version>`.
pub fn default_user_agent() -> String {
    format!(
        "Drupal/{DRUPAL_VERSION} (+https://www.drupal.org/) Rupal/{}",
        env!("CARGO_PKG_VERSION")
    )
}

/// An error when the client is built.
#[derive(Debug, thiserror::Error)]
pub enum HttpClientError {
    /// A proxy URL is not valid.
    #[error("invalid proxy URL `{url}`: {source}")]
    Proxy {
        /// The URL from the settings.
        url: String,
        /// The reqwest error.
        source: reqwest::Error,
    },
    /// A timeout is negative or not finite.
    #[error("invalid {0}")]
    Timeout(&'static str),
    /// `reqwest` could not build the client (TLS backend).
    #[error(transparent)]
    Build(#[from] reqwest::Error),
}

/// `ClientFactory`: makes clients with the site's `http_client_config`.
#[derive(Debug, Clone, Default)]
pub struct ClientFactory {
    settings: HttpClientConfig,
}

/// `NestedArray::mergeDeep()` of two configurations: `b` wins for single
/// values, `proxy.no` lists are appended.
pub fn merge_config(a: &HttpClientConfig, b: &HttpClientConfig) -> HttpClientConfig {
    let mut out = a.clone();
    if b.timeout.is_some() {
        out.timeout = b.timeout;
    }
    if b.connect_timeout.is_some() {
        out.connect_timeout = b.connect_timeout;
    }
    if b.verify.is_some() {
        out.verify = b.verify;
    }
    if b.user_agent.is_some() {
        out.user_agent.clone_from(&b.user_agent);
    }
    if b.proxy.http.is_some() {
        out.proxy.http.clone_from(&b.proxy.http);
    }
    if b.proxy.https.is_some() {
        out.proxy.https.clone_from(&b.proxy.https);
    }
    out.proxy.no.extend(b.proxy.no.iter().cloned());
    out.unsupported.extend(b.unsupported.iter().cloned());
    out
}

fn duration(seconds: f64, what: &'static str) -> Result<Duration, HttpClientError> {
    Duration::try_from_secs_f64(seconds).map_err(|_| HttpClientError::Timeout(what))
}

impl ClientFactory {
    /// A factory with `$settings['http_client_config']`.
    pub fn new(settings: HttpClientConfig) -> Self {
        Self { settings }
    }

    /// The configuration for `options`: defaults, settings, options.
    pub fn config(&self, options: &HttpClientConfig) -> HttpClientConfig {
        let defaults = HttpClientConfig {
            timeout: Some(DEFAULT_TIMEOUT),
            verify: Some(true),
            user_agent: Some(default_user_agent()),
            ..HttpClientConfig::default()
        };
        merge_config(&merge_config(&defaults, &self.settings), options)
    }

    /// `fromOptions($config)`: a new client.
    pub fn from_options(
        &self,
        options: &HttpClientConfig,
    ) -> Result<reqwest::Client, HttpClientError> {
        let c = self.config(options);
        let mut builder = reqwest::Client::builder();
        // Guzzle: timeout 0 means no timeout.
        if let Some(t) = c.timeout.filter(|t| *t != 0.0) {
            builder = builder.timeout(duration(t, "timeout")?);
        }
        if let Some(t) = c.connect_timeout.filter(|t| *t != 0.0) {
            builder = builder.connect_timeout(duration(t, "connect_timeout")?);
        }
        if let Some(ua) = &c.user_agent {
            builder = builder.user_agent(ua.as_str());
        }
        if c.verify == Some(false) {
            builder = builder.tls_danger_accept_invalid_certs(true);
        }
        let no_proxy = reqwest::NoProxy::from_string(&c.proxy.no.join(","));
        let proxy = |url: &str, make: fn(&str) -> reqwest::Result<reqwest::Proxy>| {
            make(url)
                .map(|p| p.no_proxy(no_proxy.clone()))
                .map_err(|source| HttpClientError::Proxy {
                    url: url.to_owned(),
                    source,
                })
        };
        if let Some(url) = c.proxy.http.as_deref().filter(|u| !u.is_empty()) {
            builder = builder.proxy(proxy(url, |u| reqwest::Proxy::http(u))?);
        }
        if let Some(url) = c.proxy.https.as_deref().filter(|u| !u.is_empty()) {
            builder = builder.proxy(proxy(url, |u| reqwest::Proxy::https(u))?);
        }
        Ok(builder.build()?)
    }
}

declare_service! {
    /// `http_client_factory`
    pub struct HttpClientFactoryService: "http_client_factory" => ClientFactory;
}

declare_service! {
    /// `http_client` (`GuzzleHttp\Client` in PHP).
    pub struct HttpClientService: "http_client" => reqwest::Client;
}

/// `http_client_factory`.
#[service(HttpClientFactoryService, module = "core")]
fn http_client_factory(settings: Inject<SettingsService>) -> ClientFactory {
    ClientFactory::new(settings.http_client_config.clone())
}

/// `http_client` (`factory: ['@http_client_factory', 'fromOptions']`).
#[service(HttpClientService, module = "core")]
fn http_client(
    factory: Inject<HttpClientFactoryService>,
) -> Result<reqwest::Client, HttpClientError> {
    factory.from_options(&HttpClientConfig::default())
}

impl From<HttpClientError> for rupal_service::ServiceError {
    fn from(e: HttpClientError) -> Self {
        rupal_service::ServiceError::Construct {
            service: "http_client",
            message: e.to_string(),
        }
    }
}
