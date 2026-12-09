//! `AnnounceController::getAnnouncements()` (`announcements_feed.announcement`,
//! `/admin/announcements_feed`) and `AnnounceRenderer::render()`.

use std::borrow::Cow;
use std::sync::Arc;

use rupal_page::controller::{
    Controller, ControllerDefinition, ControllerFuture, ControllerRequest, ControllerResponse,
    HtmlController, MainContent,
};
use rupal_page::{PageContext, PageError};
use rupal_php_compat::{PhpArray, Value};
use rupal_plugin::{CreateArgs, CreatePlugin, PluginError, plugin};
use rupal_render::Element;

use crate::fetcher::{Fetcher, LogContext};

fn strs(items: &[&str]) -> Value {
    let mut a = PhpArray::new();
    for i in items {
        a.push(Value::str(i));
    }
    Value::Array(a)
}

/// The fetcher of a request: the site's `http_client` options, the feed
/// URL ([`crate::feed_json_url`]) and the log context of the request.
///
/// # Errors
///
/// An HTTP client that cannot be built.
pub fn request_fetcher(
    page: &PageContext,
    request: &ControllerRequest,
) -> Result<Fetcher, PageError> {
    let client =
        rupal_http_client::ClientFactory::new(request.services.settings.http_client_config.clone())
            .from_options(&Default::default())
            .map_err(|e| PageError::Setup(e.to_string()))?;
    let referer = request
        .headers
        .iter()
        .find(|(k, _)| k == "referer")
        .map(|(_, v)| v.clone())
        .unwrap_or_default();
    Ok(Fetcher {
        conn: Arc::clone(&request.services.conn),
        client,
        feed_url: crate::feed_json_url(),
        request_time: request.services.time.request_time(),
        log: LogContext {
            uid: i64::try_from(page.account.uid).unwrap_or(0),
            request_uri: format!(
                "http://{}{}",
                rupal_page::form::http_host(page),
                request.request_uri
            ),
            referer,
            ip: request.client_ip.clone(),
        },
    })
}

/// `AnnounceRenderer::render()`: the announcements (`#featured`,
/// `#standard`) for the `announcements_feed` theme hook, or PHP's error
/// message array when the fetch failed.
pub async fn render(fetcher: &Fetcher) -> PhpArray {
    let Ok(announcements) = fetcher.fetch(false).await else {
        let mut list = PhpArray::new();
        list.insert(
            "error",
            strs(&[
                "An error occurred while parsing the announcements feed, check the logs for more information.",
            ]),
        );
        let mut headings = PhpArray::new();
        headings.insert("error", Value::str("Error Message"));
        let mut build = PhpArray::new();
        build.insert("#theme", Value::str("status_messages"));
        build.insert("#message_list", Value::Array(list));
        build.insert("#status_headings", Value::Array(headings));
        return build;
    };
    let mut build = PhpArray::new();
    for a in &announcements {
        let key = if a.featured { "#featured" } else { "#standard" };
        let mut list = match build.get(key) {
            Some(Value::Array(l)) => l.clone(),
            _ => PhpArray::new(),
        };
        list.push(a.twig_value());
        build.insert(key, Value::Array(list));
    }
    build.insert("#theme", Value::str("announcements_feed"));
    build.insert(
        "#count",
        Value::Int(i64::try_from(announcements.len()).unwrap_or(0)),
    );
    build.insert("#feed_link", Value::str(crate::FEED_LINK));
    let mut cache = PhpArray::new();
    cache.insert("contexts", strs(&["url.query_args:_wrapper_format"]));
    cache.insert("tags", strs(&["announcements_feed:feed"]));
    build.insert("#cache", Value::Array(cache));
    let mut libraries = PhpArray::new();
    libraries.insert(
        "library",
        strs(&["announcements_feed/drupal.announcements_feed.dialog"]),
    );
    build.insert("#attached", Value::Array(libraries));
    build
}

/// `AnnounceController::getAnnouncements()`.
#[plugin(Controller, id = "Drupal\\announcements_feed\\Controller\\AnnounceController.getAnnouncements", definition = ControllerDefinition {
    callable: Cow::Borrowed("\\Drupal\\announcements_feed\\Controller\\AnnounceController::getAnnouncements"),
})]
#[derive(Debug)]
pub struct GetAnnouncements;

impl CreatePlugin<Controller> for GetAnnouncements {
    fn create(_args: CreateArgs<'_, Controller>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

impl HtmlController for GetAnnouncements {
    fn main_content(&self, _ctx: &PageContext) -> Result<MainContent, PageError> {
        Err(PageError::NotImplemented(
            "AnnounceController::getAnnouncements() needs the request".into(),
        ))
    }

    fn handle<'a>(
        &'a self,
        ctx: &'a PageContext,
        request: &'a Arc<ControllerRequest>,
    ) -> ControllerFuture<'a> {
        Box::pin(async move {
            let fetcher = request_fetcher(ctx, request)?;
            let mut build = render(&fetcher).await;
            let wrapper = request
                .query
                .get("_wrapper_format")
                .and_then(Value::as_str)
                .unwrap_or_default();
            if wrapper != "drupal_dialog.off_canvas" {
                build.insert("#theme", Value::str("announcements_feed_admin"));
                build.insert("#attached", Value::Array(PhpArray::new()));
            }
            Ok(ControllerResponse::Page(Box::new(MainContent {
                element: Element::from_php(&build)?,
                title: None,
                parameters: Vec::new(),
            })))
        })
    }
}
