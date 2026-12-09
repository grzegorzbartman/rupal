//! HTML controllers: the `_controller` of a route that returns a render
//! array (the main content), registered as plugins by their PHP callable.

use std::borrow::Cow;
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use rupal_php_compat::{PhpArray, Value};
use rupal_render::Element;

use crate::context::PageContext;
use crate::error::PageError;

/// The definition of a controller plugin.
#[derive(Debug, Clone)]
pub struct ControllerDefinition {
    /// The PHP callable (`\Drupal\system\Controller\Http4xxController::on404`),
    /// the same string as the route's `_controller` default. The plugin ID
    /// is [`controller_id`] of it.
    pub callable: Cow<'static, str>,
}

/// The main content and its title.
#[derive(Debug, Clone, Default)]
pub struct MainContent {
    /// The render array the controller returns.
    pub element: Element,
    /// `#title` of the main content, if the controller sets one (else the
    /// route `_title` is used by the title resolver).
    pub title: Option<Value>,
    /// The upcast route parameters the controller loaded (put into
    /// [`crate::PageRequest::parameters`] before the page is rendered).
    pub parameters: Vec<(String, Value)>,
}

/// The future of [`HtmlController::main_content_async`].
pub type MainContentFuture<'a> =
    Pin<Box<dyn Future<Output = Result<MainContent, PageError>> + Send + 'a>>;

/// A controller that returns a render array.
pub trait HtmlController: Send + Sync + std::fmt::Debug {
    /// Calls the controller.
    ///
    /// # Errors
    ///
    /// [`PageError::NotImplemented`] for parts that are not ported.
    fn main_content(&self, ctx: &PageContext) -> Result<MainContent, PageError>;

    /// Calls the controller with the database: controllers that load
    /// entities or config (the entity view controller) override this; the
    /// default calls [`HtmlController::main_content`]. The default
    /// [`HtmlController::handle`] calls this method.
    fn main_content_async<'a>(
        &'a self,
        ctx: &'a PageContext,
        _conn: &'a rupal_database::Connection,
    ) -> MainContentFuture<'a> {
        Box::pin(async move { self.main_content(ctx) })
    }

    /// Calls the controller with the request and its services: forms (POST, session, CSRF) and redirects. The page
    /// pipeline calls this method; the default calls
    /// [`HtmlController::main_content_async`].
    fn handle<'a>(
        &'a self,
        ctx: &'a PageContext,
        request: &'a Arc<ControllerRequest>,
    ) -> ControllerFuture<'a> {
        Box::pin(async move {
            self.main_content_async(ctx, &request.services.conn)
                .await
                .map(|c| ControllerResponse::Page(Box::new(c)))
        })
    }
}

rupal_plugin::declare_plugin_type! {
    /// The HTML controllers (Drupal resolves `_controller` with the
    /// controller resolver; Rupal looks the callable up here).
    pub struct Controller: "controller" {
        definition = ControllerDefinition;
        instance = dyn HtmlController;
        configuration = ();
    }
}

/// The plugin ID of a `_controller` value (`Class::method`, with or
/// without a leading backslash): plugin IDs cannot hold `:`, so the ID is
/// `Class.method` without the leading backslash
/// (`Drupal\system\Controller\Http4xxController.on404`).
pub fn controller_id(callable: &str) -> String {
    callable
        .trim_start_matches('\\')
        .replace("::", ".")
        .replace(':', ".")
}

/// The plugin ID of the controller of a route:
/// `_controller` (`Class.method`), `_form` (the form class without the
/// leading backslash), `_entity_view` (`entity_view.<entity type>`: the view
/// controller of one entity type, if a module has one; rupal-http falls back
/// to the generic `EntityViewController`) or `_entity_form`
/// (`entity_form.<type>.<operation>`).
pub fn route_controller_id(route: &rupal_routing::Route) -> Option<String> {
    let text = |key: &str| {
        route
            .default(key)
            .and_then(Value::as_str)
            .map(str::to_owned)
    };
    if let Some(c) = text("_controller") {
        return Some(controller_id(&c));
    }
    if let Some(f) = text("_form") {
        return Some(controller_id(&f));
    }
    if let Some(v) = text("_entity_view") {
        let entity_type = v.split_once('.').map_or(v.as_str(), |(t, _)| t);
        return Some(format!("entity_view.{entity_type}"));
    }
    if let Some(t) = text("_entity_list") {
        return Some(format!("entity_list.{t}"));
    }
    text("_entity_form").map(|f| format!("entity_form.{f}"))
}

/// The services of one request for controllers that read or write the
/// database, the session or CSRF tokens (forms, entity views).
#[derive(Clone)]
pub struct RequestServices {
    /// `database`.
    pub conn: Arc<rupal_database::Connection>,
    /// `session` of the request.
    pub session: Arc<rupal_session::Session>,
    /// `session_manager`.
    pub sessions: Arc<rupal_session::SessionManager>,
    /// `csrf_token`.
    pub csrf: Arc<rupal_keyvalue::CsrfTokenGenerator>,
    /// `datetime.time` (the request time).
    pub time: Arc<dyn rupal_kernel::TimeInterface>,
    /// The host facts of the request (session cookie options).
    pub request_info: rupal_session::RequestInfo,
    /// The routes (`url_generator`).
    pub routes: Arc<rupal_routing::RouteProvider>,
    /// `settings` (file paths, upload limits).
    pub settings: Arc<rupal_kernel::Settings>,
    /// After a module install or uninstall in this request (the
    /// `/admin/modules` forms): swaps in a site for the new
    /// `core.extension`, rebuilds the menu links and empties the caches.
    /// `None` when the server does not swap (tests).
    pub site_reload: Option<SiteReload>,
    /// The path aliases of the outbound `AliasPathProcessor` of the request
    /// (`None` without the `path_alias` module): a form that saves or
    /// deletes an alias reloads them, so its redirect is the new alias
    /// (PHP: `AliasManager::cacheClear()`).
    pub aliases: Option<crate::path_alias::AliasCell>,
}

impl RequestServices {
    /// `AliasManager::cacheClear()`: reads the request's aliases again after
    /// a `path_alias` write (a failed read keeps the old ones).
    pub async fn path_aliases_changed(&self) {
        if let Some(cell) = &self.aliases {
            let _ = cell.reload(&self.conn).await;
        }
    }
}

/// See [`RequestServices::site_reload`].
pub type SiteReload =
    Arc<dyn Fn() -> std::pin::Pin<Box<dyn std::future::Future<Output = ()> + Send>> + Send + Sync>;

impl std::fmt::Debug for RequestServices {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RequestServices")
            .field("request_info", &self.request_info)
            .finish_non_exhaustive()
    }
}

/// The request of a controller call: what `Request` gives a PHP controller.
#[derive(Debug, Clone)]
pub struct ControllerRequest {
    /// The HTTP method (`GET`, `POST`).
    pub method: String,
    /// The request URI of the main request (path and query string).
    pub request_uri: String,
    /// `$request->query->all()` (PHP `parse_str()` shape).
    pub query: PhpArray,
    /// `$request->request->all()` (the form-urlencoded or multipart POST body).
    pub post: PhpArray,
    /// `$request->files` (multipart uploads).
    pub files: std::sync::Arc<rupal_file::uploaded::UploadedFiles>,
    /// `getClientIp()`.
    pub client_ip: String,
    /// The raw route parameters (`_raw_variables`: `user` => `1`).
    pub raw_parameters: PhpArray,
    /// `$request->headers`: the request headers, names in lower case, in
    /// request order (`Content-Type`,
    /// `X-CSRF-Token`, `Authorization`).
    pub headers: Vec<(String, String)>,
    /// `$request->getContent()`: the raw body of a request whose body is
    /// not a form (`application/vnd.api+json`, `application/json`,
    /// `application/octet-stream`); empty for form bodies and safe methods.
    pub content: Arc<Vec<u8>>,
    /// The services.
    pub services: RequestServices,
    /// The response of an `EnforcedResponseException` thrown while the page
    /// renders: a form built outside the main content (the login form of
    /// `user_login_block` on another page) that a submit handler redirected.
    /// The HTTP layer sends it in place of the page
    /// (`EnforcedFormResponseSubscriber`).
    pub enforced_response: Arc<std::sync::Mutex<Option<ControllerResponse>>>,
}

impl ControllerRequest {
    /// Throws `EnforcedResponseException` for the page: `response` replaces
    /// the page (the first one wins).
    pub fn enforce_response(&self, response: ControllerResponse) {
        if let Ok(mut slot) = self.enforced_response.lock()
            && slot.is_none()
        {
            *slot = Some(response);
        }
    }

    /// The enforced response, if a render step set one.
    pub fn take_enforced_response(&self) -> Option<ControllerResponse> {
        self.enforced_response
            .lock()
            .ok()
            .and_then(|mut s| s.take())
    }

    /// `$request->headers->get($name)`: the first value of a header
    /// (`name` in any case).
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(n, _)| n.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }
}

/// What a controller answers.
#[derive(Debug, Clone)]
pub enum ControllerResponse {
    /// A render array: rendered as a full HTML page.
    Page(Box<MainContent>),
    /// A redirect (`RedirectResponse`): status (302, 303) and absolute URL.
    Redirect {
        /// The status code.
        status: u16,
        /// The `Location` header.
        location: String,
    },
    /// Another response (a form handler's `setResponse()`).
    Response {
        /// The status code.
        status: u16,
        /// The body.
        body: String,
    },
    /// An `AjaxResponse` (`_wrapper_format=drupal_ajax`, an `#ajax`
    /// callback): the attachments processor adds the asset and settings
    /// commands before it is sent.
    Ajax(Box<rupal_render::ajax::AjaxResponse>),
    /// A render array rendered on its own (`Renderer::renderRoot()`), not
    /// as an HTML page: a `CacheableResponse` with its content type (the
    /// views `feed` display, `Feed::buildResponse()`).
    Root {
        /// The status code.
        status: u16,
        /// The `Content-Type` header (`#attached` `http_header`).
        content_type: String,
        /// The render array.
        element: Box<rupal_render::Element>,
    },
    /// A response that is not HTML and not cacheable by Drupal (a
    /// `BinaryFileResponse` or a plain `Response` with its own headers): sent as it is, with the headers of
    /// `FinishResponseSubscriber` for responses that are not
    /// `CacheableResponseInterface` (a `Cache-Control` given here is kept).
    Binary {
        /// The status code.
        status: u16,
        /// The headers (lower-case names), in order.
        headers: Vec<(String, String)>,
        /// The body.
        body: Vec<u8>,
    },
}

/// A boxed future of a controller call.
pub type ControllerFuture<'a> =
    Pin<Box<dyn Future<Output = Result<ControllerResponse, PageError>> + Send + 'a>>;

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn route(defaults: &[(&str, &str)]) -> rupal_routing::Route {
        let mut d = PhpArray::new();
        for (k, v) in defaults {
            d.insert(*k, Value::str(v));
        }
        rupal_routing::Route::new(rupal_routing::RouteDefinition {
            path: "/x".into(),
            defaults: d,
            ..Default::default()
        })
        .unwrap()
    }

    #[test]
    fn route_defaults_map_to_controller_ids() {
        let id = |d: &[(&str, &str)]| route_controller_id(&route(d));
        assert_eq!(
            id(&[(
                "_controller",
                "\\Drupal\\user\\Controller\\UserController::logout"
            )])
            .as_deref(),
            Some("Drupal\\user\\Controller\\UserController.logout")
        );
        assert_eq!(
            id(&[("_form", "Drupal\\user\\Form\\UserLoginForm")]).as_deref(),
            Some("Drupal\\user\\Form\\UserLoginForm")
        );
        assert_eq!(
            id(&[("_entity_view", "user.full"), ("_title_callback", "x")]).as_deref(),
            Some("entity_view.user")
        );
        assert_eq!(
            id(&[("_entity_form", "user.register")]).as_deref(),
            Some("entity_form.user.register")
        );
        // FormRouteEnhancer only applies without `_controller`.
        assert_eq!(
            id(&[("_form", "F"), ("_controller", "C::m")]).as_deref(),
            Some("C.m")
        );
        assert_eq!(id(&[("_title", "T")]), None);
    }
}
