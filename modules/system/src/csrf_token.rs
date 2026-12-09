//! `CsrfTokenController::csrfToken()` (route `system.csrftoken`,
//! `/session/token`): the CSRF token of the `X-CSRF-Token` request header
//! (`CsrfRequestHeaderAccessCheck::TOKEN_KEY`) for the current session, as
//! `text/plain`. Clients of cookie-authenticated write requests (JSON:API,
//! REST) send it back.

use std::borrow::Cow;

use rupal_cache::{CacheableMetadata, MaxAge};
use rupal_page::api::{
    ApiController, ApiControllerDefinition, ApiFuture, ApiHandler, ApiRequest, ApiResponse,
};
use rupal_plugin::{CreateArgs, CreatePlugin, PluginError, plugin};

/// `CsrfRequestHeaderAccessCheck::TOKEN_KEY`.
pub const TOKEN_KEY: &str = "X-CSRF-Token";

/// `Drupal\system\Controller\CsrfTokenController.csrfToken`.
#[plugin(ApiController, id = "Drupal\\system\\Controller\\CsrfTokenController.csrfToken", definition = ApiControllerDefinition {
    callable: Cow::Borrowed("\\Drupal\\system\\Controller\\CsrfTokenController::csrfToken"),
})]
#[derive(Debug)]
pub struct CsrfToken;

impl CreatePlugin<ApiController> for CsrfToken {
    fn create(_args: CreateArgs<'_, ApiController>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

impl ApiHandler for CsrfToken {
    fn handle<'a>(&'a self, request: &'a ApiRequest) -> ApiFuture<'a> {
        Box::pin(async move {
            let services = &request.request.services;
            // A plain `Response`: neither the page cache nor the dynamic
            // page cache may keep a per-session token.
            let mut cacheability = CacheableMetadata::new();
            cacheability.max_age = MaxAge::Seconds(0);
            let (status, body) = match services
                .csrf
                .get(services.session.as_ref(), TOKEN_KEY)
                .await
            {
                Ok(token) => (200, token),
                Err(e) => (500, format!("CSRF token: {e}")),
            };
            ApiResponse {
                status,
                headers: vec![("content-type".into(), "text/plain; charset=UTF-8".into())],
                body,
                cacheability,
                routing_exception: false,
                cacheable_response: true,
            }
        })
    }
}
