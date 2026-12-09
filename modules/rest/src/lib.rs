//! Rupal port of the Drupal core module `rest`.
//!
//! - [`routes`]: `ResourceRoutes::alterRoutes()`: the routes of the
//!   `rest.resource.*` config entities whose plugin is a content entity
//!   resource (`entity:<type>`), `resource` and `method` granularity;
//! - [`resource`]: `RequestHandler::handle()` + `EntityResource` (GET, POST,
//!   PATCH, DELETE) as one [`rupal_page::api::ApiController`];
//! - [`normalize`]: serialization's `ContentEntityNormalizer` (`json` and `xml`,
//!   every field as a list of items, `target_type`/`target_uuid`/
//!   `url` on references, RFC 3339 timestamps with their `format`) and its
//!   denormalizer;
//! - [`views`]: the output of the Views `serializer` style with `data_entity`
//!   rows (the `rest_export` display is in `rupal-module-views`).
//!
//! The route access requirements (`_entity_access`,
//! `_entity_create_any_access`, `_csrf_request_header_token`) are checked by
//! the controller with PHP's reasons, like JSON:API's write routes; the routes carry `_access: TRUE`, `_format` and
//! `_content_type_format` for routing and `_auth` for the authentication
//! providers. Errors are `{"message": ...}` (`ExceptionJsonSubscriber`).

use std::borrow::Cow;

use rupal_page::api::{ApiController, ApiControllerDefinition, ApiFuture, ApiHandler, ApiRequest};
use rupal_plugin::{CreateArgs, CreatePlugin, PluginError, plugin};

rupal_hook::module!("rest");

pub mod normalize;
pub mod resource;
pub mod routes;
pub mod views;

/// `Drupal\rest\RequestHandler.handle`.
#[plugin(ApiController, id = "Drupal\\rest\\RequestHandler.handle", definition = ApiControllerDefinition {
    callable: Cow::Borrowed(routes::CONTROLLER),
})]
#[derive(Debug)]
pub struct RequestHandler;

impl CreatePlugin<ApiController> for RequestHandler {
    fn create(_args: CreateArgs<'_, ApiController>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

impl ApiHandler for RequestHandler {
    fn handle<'a>(&'a self, request: &'a ApiRequest) -> ApiFuture<'a> {
        Box::pin(resource::handle(request))
    }
}

// Config schema and default config of the module.
mod config_schema;
rupal_config::default_config!("rest", include_str!("../default_config/rest.yml"));

// Update registrations of the module.
pub mod help;
mod updates;
