//! Rupal port of the Drupal core module `basic_auth`:
//! `BasicAuth` as an [`rupal_page::auth::AuthenticationProvider`].
//!
//! - `applies()`: the request has HTTP Basic credentials (`PHP_AUTH_USER`
//!   and `PHP_AUTH_PW`, which Symfony's `ServerBag` takes from an
//!   `Authorization: Basic` header);
//! - `authenticate()`: the flood checks of `UserLoginForm` under the
//!   `basic_auth.failed_login_ip` / `basic_auth.failed_login_user` events,
//!   an active user, the password; `None` (anonymous) otherwise;
//! - `challengeException()`: `WWW-Authenticate: Basic realm="<site name>"`.
//!
//! The provider is not global: only routes whose `_auth` option names
//! `basic_auth` accept it (JSON:API and REST routes); rupal-http answers
//! other routes with PHP's 403 "The used authentication method is not
//! allowed on this route.". `DisallowBasicAuthRequests`: rupal-http never
//! serves or stores a page cache entry for a request with credentials.

use std::sync::Arc;

use base64::Engine;
use rupal_page::auth::{AuthFuture, AuthenticationProvider, AuthenticationRequest};

rupal_hook::module!("basic_auth");

pub mod help;

/// The provider ID (`provider_id` of the `authentication_provider` tag).
pub const PROVIDER_ID: &str = "basic_auth";

/// `PHP_AUTH_USER` and `PHP_AUTH_PW` of an `Authorization` header
/// (`ServerBag::getHeaders()`: `basic ` in any case, `base64_decode()`,
/// split at the first `:`).
#[must_use]
pub fn credentials(authorization: &str) -> Option<(String, String)> {
    let prefix = authorization.get(..6)?;
    if !prefix.eq_ignore_ascii_case("basic ") {
        return None;
    }
    let encoded: String = authorization
        .get(6..)?
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '/'))
        .collect();
    let decoded = base64::engine::general_purpose::STANDARD_NO_PAD
        .decode(encoded.as_bytes())
        .ok()?;
    let text = String::from_utf8_lossy(&decoded).into_owned();
    let (user, pass) = text.split_once(':')?;
    Some((user.to_owned(), pass.to_owned()))
}

fn header<'h>(headers: &'h [(String, String)], name: &str) -> Option<&'h str> {
    headers
        .iter()
        .find(|(n, _)| n.eq_ignore_ascii_case(name))
        .map(|(_, v)| v.as_str())
}

/// `BasicAuth::applies()`.
#[must_use]
pub fn applies(headers: &[(String, String)]) -> bool {
    header(headers, "authorization")
        .and_then(credentials)
        .is_some()
}

/// `BasicAuth::authenticate()`.
///
/// # Errors
///
/// A database error.
pub async fn authenticate(
    request: AuthenticationRequest<'_>,
) -> Result<Option<rupal_session::UserSession>, String> {
    let Some((name, password)) = header(request.headers, "authorization").and_then(credentials)
    else {
        return Ok(None);
    };
    let conn = request.conn;
    let config = rupal_session::FloodConfig::load(conn)
        .await
        .map_err(|e| e.to_string())?;
    let flood = rupal_keyvalue::DatabaseFlood::new(Arc::clone(conn), Arc::clone(request.time));
    let ip = request.client_ip;
    if flood
        .is_allowed(
            "basic_auth.failed_login_ip",
            config.ip_limit,
            config.ip_window,
            ip,
        )
        .await
        .map_err(|e| e.to_string())?
    {
        let auth = rupal_session::UserAuthentication::new(
            Arc::clone(conn),
            Arc::new(rupal_password::PhpPassword::default()),
        );
        let account = auth
            .lookup_account(&name)
            .await
            .map_err(|e| e.to_string())?
            .filter(|a| a.status);
        if let Some(account) = account {
            let identifier = if config.uid_only {
                account.uid.to_string()
            } else {
                format!("{}-{ip}", account.uid)
            };
            if flood
                .is_allowed(
                    "basic_auth.failed_login_user",
                    config.user_limit,
                    config.user_window,
                    &identifier,
                )
                .await
                .map_err(|e| e.to_string())?
            {
                if auth
                    .authenticate_account(&account, password.as_bytes())
                    .await
                    .map_err(|e| e.to_string())?
                {
                    flood
                        .clear("basic_auth.failed_login_user", &identifier)
                        .await
                        .map_err(|e| e.to_string())?;
                    return rupal_session::auth::user_session(conn, account)
                        .await
                        .map(Some)
                        .map_err(|e| e.to_string());
                }
                flood
                    .register(
                        "basic_auth.failed_login_user",
                        config.user_window,
                        &identifier,
                    )
                    .await
                    .map_err(|e| e.to_string())?;
            }
        }
    }
    flood
        .register("basic_auth.failed_login_ip", config.ip_window, ip)
        .await
        .map_err(|e| e.to_string())?;
    Ok(None)
}

fn authenticate_boxed(request: AuthenticationRequest<'_>) -> AuthFuture<'_> {
    Box::pin(authenticate(request))
}

/// `challengeException()`: the `WWW-Authenticate` header value.
#[must_use]
pub fn challenge(site_name: &str) -> String {
    let realm = if site_name.is_empty() {
        "Access restricted"
    } else {
        site_name
    };
    format!("Basic realm=\"{}\"", rupal_component::html::escape(realm))
}

inventory::submit! {
    AuthenticationProvider {
        id: PROVIDER_ID,
        module: "basic_auth",
        priority: 100,
        global: false,
        applies,
        authenticate: authenticate_boxed,
        challenge: Some(challenge),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn credentials_follow_symfony_server_bag() {
        // base64("admin:admin")
        assert_eq!(
            credentials("Basic YWRtaW46YWRtaW4="),
            Some(("admin".into(), "admin".into()))
        );
        assert_eq!(
            credentials("basic YWRtaW46YTpi"),
            Some(("admin".into(), "a:b".into()))
        );
        // No colon: no credentials.
        assert_eq!(credentials("Basic YWRtaW4="), None);
        assert_eq!(credentials("Bearer abc"), None);
        assert!(!applies(&[("authorization".into(), "Bearer x".into())]));
        assert!(applies(&[(
            "Authorization".into(),
            "Basic YWRtaW46YWRtaW4=".into()
        )]));
    }

    #[test]
    fn the_realm_is_the_site_name() {
        assert_eq!(challenge("Rupal"), "Basic realm=\"Rupal\"");
        assert_eq!(challenge(""), "Basic realm=\"Access restricted\"");
    }
}
