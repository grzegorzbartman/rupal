//! What token implementations read: config, URLs, the clock, the current
//! user. Loaded before replacement so that the hooks stay synchronous.

use crate::{TokenError, TokenUser};
use rupal_php_compat::{PhpArray, Value};
use rupal_routing::RouteProvider;
use rupal_routing::{GeneratedUrl, Url, UrlContext, UrlGenerator};
use std::collections::BTreeMap;
use std::sync::Arc;

/// The site facts of one token replacement.
pub trait TokenEnvironment: Send + Sync {
    /// A config object (`\Drupal::config($name)->getRawData()`), `None`
    /// when missing.
    fn config(&self, name: &str) -> Option<&PhpArray>;

    /// A string value at a key path of a config object.
    fn config_string(&self, name: &str, path: &[&str]) -> Option<String> {
        let mut v = self.config(name)?.get(*path.first()?)?;
        for k in &path[1..] {
            v = v.as_array()?.get(*k)?;
        }
        match v {
            Value::String(s) => Some(String::from_utf8_lossy(s).into_owned()),
            Value::Int(i) => Some(i.to_string()),
            _ => None,
        }
    }

    /// `router.request_context` `getCompleteBaseUrl()`
    /// (`http://example.com/sub`).
    fn complete_base_url(&self) -> String;

    /// `Request::getBasePath()` (`""` or `/sub`).
    fn base_path(&self) -> String;

    /// `Url::fromRoute($route, $params, ['absolute' => $absolute])->toString(TRUE)`.
    ///
    /// # Errors
    ///
    /// [`TokenError::Url`].
    fn url(
        &self,
        route: &str,
        params: &[(&str, String)],
        absolute: bool,
    ) -> Result<GeneratedUrl, TokenError>;

    /// `datetime.time` `getRequestTime()`.
    fn request_time(&self) -> i64;

    /// `$request->server->get('REQUEST_TIME')` (`formatTimeDiffSince()`;
    /// not the `datetime.time` service).
    fn server_request_time(&self) -> i64 {
        self.request_time()
    }

    /// `date_default_timezone_get()` (the current user's or the site's).
    fn timezone(&self) -> String;

    /// `User::load(\Drupal::currentUser()->id())` (anonymous: user 0).
    fn current_user(&self) -> Option<Arc<TokenUser>>;

    /// `Settings::getHashSalt()`.
    fn hash_salt(&self) -> &str {
        ""
    }
}

/// How [`SiteTokenEnvironment`] generates URLs.
#[derive(Debug, Clone)]
pub enum UrlBuilder {
    /// The site's routes and the request context (`url_generator`).
    Routes(Arc<RouteProvider>, UrlContext),
    /// The paths of the routes that core tokens use, under the complete base
    /// URL (no outbound path processing): for tests and for code without
    /// the route collection.
    CoreTable,
}

/// A [`TokenEnvironment`] from loaded values.
#[derive(Debug, Clone)]
pub struct SiteTokenEnvironment {
    /// Config objects by name.
    pub config: BTreeMap<String, PhpArray>,
    /// `getCompleteBaseUrl()`.
    pub complete_base_url: String,
    /// `getBasePath()`.
    pub base_path: String,
    /// The URL generator.
    pub urls: UrlBuilder,
    /// `getRequestTime()`.
    pub request_time: i64,
    /// `REQUEST_TIME` of the request.
    pub server_request_time: i64,
    /// The default time zone.
    pub timezone: String,
    /// The current user (loaded).
    pub current_user: Option<Arc<TokenUser>>,
    /// The hash salt.
    pub hash_salt: String,
}

/// The core token routes and their paths (`CoreTable`).
const CORE_ROUTES: &[(&str, &str)] = &[
    ("<front>", "/"),
    ("user.page", "/user"),
    ("entity.node.canonical", "/node/{node}"),
    ("entity.node.edit_form", "/node/{node}/edit"),
    ("entity.user.canonical", "/user/{user}"),
    ("entity.user.edit_form", "/user/{user}/edit"),
    ("user.reset", "/user/reset/{uid}/{timestamp}/{hash}"),
    (
        "user.reset.login",
        "/user/reset/{uid}/{timestamp}/{hash}/login",
    ),
    (
        "user.cancel_confirm",
        "/user/{user}/cancel/confirm/{timestamp}/{hashed_pass}",
    ),
];

impl TokenEnvironment for SiteTokenEnvironment {
    fn config(&self, name: &str) -> Option<&PhpArray> {
        self.config.get(name)
    }

    fn complete_base_url(&self) -> String {
        self.complete_base_url.clone()
    }

    fn base_path(&self) -> String {
        self.base_path.clone()
    }

    fn url(
        &self,
        route: &str,
        params: &[(&str, String)],
        absolute: bool,
    ) -> Result<GeneratedUrl, TokenError> {
        let err = |message: String| TokenError::Url {
            route: route.to_owned(),
            message,
        };
        match &self.urls {
            UrlBuilder::Routes(provider, context) => {
                let mut p = PhpArray::new();
                for (k, v) in params {
                    p.insert(*k, Value::str(v));
                }
                let mut options = PhpArray::new();
                options.insert("absolute", Value::Bool(absolute));
                UrlGenerator::new(provider, context.clone())
                    .to_string(&Url::from_route(route, p, options))
                    .map_err(|e| err(e.to_string()))
            }
            UrlBuilder::CoreTable => {
                let pattern = CORE_ROUTES
                    .iter()
                    .find(|(r, _)| *r == route)
                    .map(|(_, p)| *p)
                    .ok_or_else(|| err("route not found".into()))?;
                let mut path = pattern.to_owned();
                for (k, v) in params {
                    let encoded = rupal_component::php::rawurlencode(v.as_bytes());
                    path = path.replace(&format!("{{{k}}}"), &encoded);
                }
                if path.contains('{') {
                    return Err(err("missing parameters".into()));
                }
                let mut url = GeneratedUrl::default();
                if absolute {
                    url.url = format!("{}{path}", self.complete_base_url);
                    url.cache_contexts.push("url.site".into());
                } else {
                    url.url = format!("{}{path}", self.base_path);
                }
                Ok(url)
            }
        }
    }

    fn request_time(&self) -> i64 {
        self.request_time
    }

    fn server_request_time(&self) -> i64 {
        self.server_request_time
    }

    fn timezone(&self) -> String {
        self.timezone.clone()
    }

    fn current_user(&self) -> Option<Arc<TokenUser>> {
        self.current_user.clone()
    }

    fn hash_salt(&self) -> &str {
        &self.hash_salt
    }
}
