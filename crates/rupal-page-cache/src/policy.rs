//! Request and response policies (`Drupal\Core\PageCache`): the chains of
//! the services `page_cache_request_policy`, `page_cache_response_policy`,
//! `dynamic_page_cache_request_policy` and
//! `dynamic_page_cache_response_policy` with the core policies.
//!
//! A policy returns `Some(Allow)`, `Some(Deny)` or `None` (PHP `NULL`: no
//! opinion). A chain returns `Deny` when one policy denies, else `Allow`
//! when one allows, else `None` (`ChainRequestPolicy`,
//! `ChainResponsePolicy`).

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

/// `RequestPolicyInterface::ALLOW`/`DENY` and the same constants of
/// `ResponsePolicyInterface`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Policy {
    /// `ALLOW`.
    Allow,
    /// `DENY`.
    Deny,
}

/// What the request policies read.
#[derive(Debug, Clone, Copy)]
pub struct RequestFacts<'a> {
    /// The HTTP method.
    pub method: &'a str,
    /// `PHP_SAPI === 'cli'`: Rupal serves HTTP only, so this is `false`
    /// except in tests.
    pub cli: bool,
    /// `SessionConfiguration::hasSession()`: the request has the session
    /// cookie.
    pub has_session: bool,
}

impl RequestFacts<'_> {
    /// `Request::isMethodCacheable()`: `GET` or `HEAD`.
    pub fn is_method_cacheable(&self) -> bool {
        matches!(self.method, "GET" | "HEAD")
    }
}

/// `CommandLineOrUnsafeMethod`: deny on the command line and for methods
/// that are not cacheable.
pub fn command_line_or_unsafe_method(r: &RequestFacts<'_>) -> Option<Policy> {
    (r.cli || !r.is_method_cacheable()).then_some(Policy::Deny)
}

/// `NoSessionOpen`: allow when the request has no session cookie.
pub fn no_session_open(r: &RequestFacts<'_>) -> Option<Policy> {
    (!r.has_session).then_some(Policy::Allow)
}

fn chain(results: impl IntoIterator<Item = Option<Policy>>) -> Option<Policy> {
    let mut out = None;
    for r in results {
        match r {
            Some(Policy::Deny) => return Some(Policy::Deny),
            Some(Policy::Allow) => out = Some(Policy::Allow),
            None => {}
        }
    }
    out
}

/// `page_cache_request_policy` (`DefaultRequestPolicy`):
/// `CommandLineOrUnsafeMethod` and `NoSessionOpen`. Basic auth's
/// `DisallowBasicAuthRequests` is not added (no basic_auth port).
pub fn page_cache_request_policy(r: &RequestFacts<'_>) -> Option<Policy> {
    chain([command_line_or_unsafe_method(r), no_session_open(r)])
}

/// `dynamic_page_cache_request_policy`: `CommandLineOrUnsafeMethod` only.
pub fn dynamic_page_cache_request_policy(r: &RequestFacts<'_>) -> Option<Policy> {
    chain([command_line_or_unsafe_method(r)])
}

/// `page_cache_kill_switch` (`KillSwitch`): code that makes a response
/// uncacheable triggers it (PHP: `\Drupal::service('page_cache_kill_switch')
/// ->trigger()`). One switch per request; clones share the state.
#[derive(Debug, Clone, Default)]
pub struct KillSwitch(Arc<AtomicBool>);

impl KillSwitch {
    /// `trigger()`.
    pub fn trigger(&self) {
        self.0.store(true, Ordering::SeqCst);
    }

    /// Whether `trigger()` was called.
    pub fn is_triggered(&self) -> bool {
        self.0.load(Ordering::SeqCst)
    }
}

/// What the response policies read.
#[derive(Debug, Clone, Copy)]
pub struct ResponseFacts {
    /// The status code.
    pub status: u16,
    /// The matched route has the option `no_cache` (not empty).
    pub route_no_cache: bool,
    /// The matched route has the option `_admin_route` (not empty).
    pub route_admin: bool,
    /// The kill switch was triggered.
    pub kill_switch: bool,
}

/// `KillSwitch::check()`.
pub fn kill_switch(r: &ResponseFacts) -> Option<Policy> {
    r.kill_switch.then_some(Policy::Deny)
}

/// `DenyNoCacheRoutes`: routes with the option `no_cache`.
pub fn deny_no_cache_routes(r: &ResponseFacts) -> Option<Policy> {
    r.route_no_cache.then_some(Policy::Deny)
}

/// `NoServerError`: `$response->isServerError()` (5xx).
pub fn no_server_error(r: &ResponseFacts) -> Option<Policy> {
    (500..600).contains(&r.status).then_some(Policy::Deny)
}

/// `DenyAdminRoutes` (dynamic_page_cache): routes with `_admin_route`.
pub fn deny_admin_routes(r: &ResponseFacts) -> Option<Policy> {
    r.route_admin.then_some(Policy::Deny)
}

/// `page_cache_response_policy`: kill switch, no-cache routes, server errors.
pub fn page_cache_response_policy(r: &ResponseFacts) -> Option<Policy> {
    chain([kill_switch(r), deny_no_cache_routes(r), no_server_error(r)])
}

/// `dynamic_page_cache_response_policy`: the same three plus
/// `DenyAdminRoutes`.
pub fn dynamic_page_cache_response_policy(r: &ResponseFacts) -> Option<Policy> {
    chain([
        kill_switch(r),
        deny_no_cache_routes(r),
        no_server_error(r),
        deny_admin_routes(r),
    ])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn req(method: &str, has_session: bool) -> RequestFacts<'_> {
        RequestFacts {
            method,
            cli: false,
            has_session,
        }
    }

    fn resp(status: u16) -> ResponseFacts {
        ResponseFacts {
            status,
            route_no_cache: false,
            route_admin: false,
            kill_switch: false,
        }
    }

    #[test]
    fn request_policies_like_php() {
        assert_eq!(
            page_cache_request_policy(&req("GET", false)),
            Some(Policy::Allow)
        );
        assert_eq!(
            page_cache_request_policy(&req("HEAD", false)),
            Some(Policy::Allow)
        );
        // A session cookie: NULL (not ALLOW), so the page cache passes.
        assert_eq!(page_cache_request_policy(&req("GET", true)), None);
        assert_eq!(
            page_cache_request_policy(&req("POST", false)),
            Some(Policy::Deny)
        );
        let cli = RequestFacts {
            cli: true,
            ..req("GET", false)
        };
        assert_eq!(page_cache_request_policy(&cli), Some(Policy::Deny));
        assert_eq!(dynamic_page_cache_request_policy(&req("GET", true)), None);
        assert_eq!(
            dynamic_page_cache_request_policy(&req("POST", true)),
            Some(Policy::Deny)
        );
    }

    #[test]
    fn response_policies_like_php() {
        assert_eq!(page_cache_response_policy(&resp(200)), None);
        assert_eq!(page_cache_response_policy(&resp(404)), None);
        assert_eq!(page_cache_response_policy(&resp(503)), Some(Policy::Deny));
        let admin = ResponseFacts {
            route_admin: true,
            ..resp(200)
        };
        assert_eq!(page_cache_response_policy(&admin), None);
        assert_eq!(
            dynamic_page_cache_response_policy(&admin),
            Some(Policy::Deny)
        );
        let no_cache = ResponseFacts {
            route_no_cache: true,
            ..resp(200)
        };
        assert_eq!(page_cache_response_policy(&no_cache), Some(Policy::Deny));
        let ks = KillSwitch::default();
        let ks2 = ks.clone();
        ks2.trigger();
        let killed = ResponseFacts {
            kill_switch: ks.is_triggered(),
            ..resp(200)
        };
        assert_eq!(page_cache_response_policy(&killed), Some(Policy::Deny));
    }
}
