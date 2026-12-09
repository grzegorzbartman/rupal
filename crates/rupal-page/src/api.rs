//! Controllers that return a complete non-HTML response: PHP controllers that return a `CacheableResponse` themselves
//! (JSON:API `EntityResource`, `EntryPoint`). rupal-http calls them instead
//! of the HTML page pipeline when a plugin exists for the route's
//! controller ID ([`crate::route_controller_id`]).

use std::borrow::Cow;
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use rupal_cache::CacheableMetadata;

use crate::controller::ControllerRequest;

/// The definition of an API controller plugin.
#[derive(Debug, Clone)]
pub struct ApiControllerDefinition {
    /// The PHP callable or service method (`jsonapi.entity_resource:getCollection`).
    pub callable: Cow<'static, str>,
}

/// What an API controller gets besides the request.
#[derive(Debug, Clone)]
pub struct ApiRequest {
    /// The matched route name.
    pub route_name: String,
    /// The matched route.
    pub route: rupal_routing::Route,
    /// The current user.
    pub account: rupal_session::UserSession,
    /// `getSchemeAndHttpHost()` (`http://example.com:8080`).
    pub scheme_and_http_host: String,
    /// The path info (`/jsonapi/node/article`).
    pub path: String,
    /// The raw query string (without `?`).
    pub raw_query: String,
    /// The request.
    pub request: Arc<ControllerRequest>,
    /// The router threw this exception for a path whose candidate routes
    /// all belong to this controller's module (JSON:API's
    /// `EarlyFormatSetter` + `DefaultExceptionSubscriber`: a GET on a POST
    /// route is a JSON:API 405 document). The handler answers the error.
    pub exception: Option<ApiException>,
    /// The site root that the relative file paths of the settings start
    /// from (the stream wrappers of a file upload; empty when the site has no files.
    pub site_root: std::path::PathBuf,
}

/// An HTTP exception of the router for an API path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApiException {
    /// The status code (405).
    pub status: u16,
    /// The exception message (Symfony `RouterListener` text).
    pub message: String,
    /// `HttpException::getHeaders()` (`Allow`).
    pub headers: Vec<(String, String)>,
}

/// A complete response with its cacheability (`CacheableResponseInterface`).
#[derive(Debug, Clone)]
pub struct ApiResponse {
    /// The status code.
    pub status: u16,
    /// Response headers (`Content-Type`, ...).
    pub headers: Vec<(String, String)>,
    /// The body.
    pub body: String,
    /// `getCacheableMetadata()`.
    pub cacheability: CacheableMetadata,
    /// PHP throws this response's exception while routing (a parameter
    /// converter: an unknown `{entity}` UUID is a 404 of the router), before
    /// `DynamicPageCacheSubscriber::onRequest()` ran: the dynamic page cache
    /// header is `UNCACHEABLE (<status>)` and nothing is stored.
    pub routing_exception: bool,
    /// The response is a `CacheableResponseInterface` (the page cache stores
    /// it). `false` for the plain `Response` of an exception without
    /// cacheability (serialization's exception subscriber: a REST 404 of the
    /// parameter converter, a 405, a 415).
    pub cacheable_response: bool,
}

/// The future of [`ApiHandler::handle`].
pub type ApiFuture<'a> = Pin<Box<dyn Future<Output = ApiResponse> + Send + 'a>>;

/// A controller that builds the whole response (exceptions included: the
/// handler answers its own errors, like JSON:API's exception subscriber).
pub trait ApiHandler: Send + Sync + std::fmt::Debug {
    /// Calls the controller.
    fn handle<'a>(&'a self, request: &'a ApiRequest) -> ApiFuture<'a>;
}

rupal_plugin::declare_plugin_type! {
    /// The API controllers, by the controller ID of their route
    /// ([`crate::route_controller_id`]).
    pub struct ApiController: "api_controller" {
        definition = ApiControllerDefinition;
        instance = dyn ApiHandler;
        configuration = ();
    }
}
