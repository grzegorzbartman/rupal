//! Authentication providers (`authentication_provider` services). The cookie provider (the session) is rupal-http's own;
//! modules register other providers with `inventory::submit!`
//! (`basic_auth`). `AuthenticationManager`: the provider of the highest
//! priority that applies to the request authenticates it; a provider that
//! is not global is accepted only on routes whose `_auth` option names it.

use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

/// What a provider gets of the request.
#[derive(Clone, Copy)]
pub struct AuthenticationRequest<'a> {
    /// The database.
    pub conn: &'a Arc<rupal_database::Connection>,
    /// `datetime.time` (flood events).
    pub time: &'a Arc<dyn rupal_kernel::TimeInterface>,
    /// The request headers (lower-case names).
    pub headers: &'a [(String, String)],
    /// `getClientIp()`.
    pub client_ip: &'a str,
}

impl std::fmt::Debug for AuthenticationRequest<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AuthenticationRequest")
            .field("client_ip", &self.client_ip)
            .finish_non_exhaustive()
    }
}

/// The future of [`AuthenticationProvider::authenticate`]: the account, or
/// `None` (the request stays anonymous).
pub type AuthFuture<'a> =
    Pin<Box<dyn Future<Output = Result<Option<rupal_session::UserSession>, String>> + Send + 'a>>;

/// An `AuthenticationProviderInterface` service.
#[derive(Debug)]
pub struct AuthenticationProvider {
    /// `provider_id` (`basic_auth`).
    pub id: &'static str,
    /// The module that provides it (enabled modules only).
    pub module: &'static str,
    /// The tag priority (higher first; the cookie provider is 0).
    pub priority: i32,
    /// `global`: accepted on every route.
    pub global: bool,
    /// `applies($request)`.
    pub applies: fn(&[(String, String)]) -> bool,
    /// `authenticate($request)`.
    pub authenticate: for<'a> fn(AuthenticationRequest<'a>) -> AuthFuture<'a>,
    /// `AuthenticationProviderChallengeInterface::challengeException()`:
    /// the `WWW-Authenticate` value for a site name.
    pub challenge: Option<fn(&str) -> String>,
}

inventory::collect!(AuthenticationProvider);

/// The providers of the enabled modules, highest priority first.
pub fn providers(module_enabled: impl Fn(&str) -> bool) -> Vec<&'static AuthenticationProvider> {
    let mut list: Vec<&'static AuthenticationProvider> = inventory::iter::<AuthenticationProvider>
        .into_iter()
        .filter(|p| module_enabled(p.module))
        .collect();
    list.sort_by(|a, b| b.priority.cmp(&a.priority).then(a.id.cmp(b.id)));
    list
}

/// The provider IDs a route accepts: its `_auth` option, else the global
/// providers (`cookie`).
#[must_use]
pub fn route_providers(route: &rupal_routing::Route) -> Option<Vec<String>> {
    match route.option("_auth") {
        Some(rupal_php_compat::Value::Array(a)) => Some(
            a.iter()
                .filter_map(|(_, v)| v.as_str().map(str::to_owned))
                .collect(),
        ),
        _ => None,
    }
}

/// `AuthenticationSubscriber::onExceptionSendChallenge()` for a route
/// access denial: when no provider applies to the request (no credentials,
/// no session cookie) and an enabled challenge provider is accepted by the
/// route, the `WWW-Authenticate` value of its 401 (realm: the site name).
///
/// # Errors
///
/// A database error (reading `core.extension` and `system.site`).
pub async fn challenge(
    conn: &rupal_database::Connection,
    headers: &[(String, String)],
    route: &rupal_routing::Route,
) -> Result<Option<String>, String> {
    let has_session_cookie = headers
        .iter()
        .filter(|(n, _)| n.eq_ignore_ascii_case("cookie"))
        .flat_map(|(_, v)| v.split(';'))
        .any(|c| {
            let c = c.trim_start();
            c.starts_with("SESS") || c.starts_with("SSESS")
        });
    if has_session_cookie {
        return Ok(None);
    }
    let storage = rupal_config::DatabaseStorage::cached(conn);
    let extension = storage
        .read("", "core.extension")
        .await
        .map_err(|e| e.to_string())?;
    let enabled = |m: &str| {
        extension
            .as_ref()
            .and_then(|c| c.get("module"))
            .and_then(|l| l.get(m))
            .is_some()
    };
    let providers = providers(enabled);
    if providers.iter().any(|p| (p.applies)(headers)) {
        return Ok(None);
    }
    let Some(make) = providers
        .iter()
        .filter(|p| route_accepts(route, p))
        .find_map(|p| p.challenge)
    else {
        return Ok(None);
    };
    let site_name = storage
        .read("", "system.site")
        .await
        .map_err(|e| e.to_string())?
        .as_ref()
        .and_then(|s| s.get("name"))
        .and_then(rupal_php_compat::Value::as_str)
        .unwrap_or_default()
        .to_owned();
    Ok(Some(make(&site_name)))
}

/// `AuthenticationProviderFilterInterface::appliesToRoutedRequest()`.
#[must_use]
pub fn route_accepts(route: &rupal_routing::Route, provider: &AuthenticationProvider) -> bool {
    if provider.global {
        return true;
    }
    route_providers(route).is_some_and(|ids| ids.iter().any(|i| i == provider.id))
}
