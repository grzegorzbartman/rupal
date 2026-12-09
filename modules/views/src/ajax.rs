//! `ViewAjaxController::ajaxView()` (the `views.ajax` route, `/views/ajax`): an AJAX view rendered again with the
//! posted exposed input, in the media library dialog and elsewhere.
//!
//! The request's query and body (minus the views parameters, PHP's
//! `FILTERED_QUERY_PARAMETERS`) are the view's request query; the current
//! path is `view_path`; the view keeps its DOM ID. The answer:
//! `scrollTop` (with `pager_element`), `setBrowserUrl` (the view path with
//! the query), `insert` replaceWith of the view, `insert` prepend of the
//! status messages, with the view's attachments.
//!
//! Not ported: `getUrlIfValid()` (a non-empty `view_path` counts as valid),
//! the `redirect.destination` of the request.

use std::borrow::Cow;
use std::sync::Arc;

use rupal_page::controller::{Controller, ControllerDefinition, HtmlController};
use rupal_page::{
    ControllerFuture, ControllerRequest, ControllerResponse, MainContent, PageContext, PageError,
};
use rupal_php_compat::{PhpArray, Value};
use rupal_plugin::{CreateArgs, CreatePlugin, PluginError, plugin};
use rupal_render::ajax::{AjaxCommand, AjaxResponse, InsertMethod};

use crate::ViewConfig;
use crate::controller::{Built, build_display_dom};

/// `ViewAjaxController::FILTERED_QUERY_PARAMETERS`.
const FILTERED: &[&str] = &[
    "view_name",
    "view_display_id",
    "view_args",
    "view_path",
    "view_dom_id",
    "pager_element",
    "view_base_path",
    "ajax_page_state",
    "_drupal_ajax",
    "ajax_form",
    "_wrapper_format",
];

/// `\Drupal\views\Controller\ViewAjaxController::ajaxView()`.
#[plugin(Controller, id = "Drupal\\views\\Controller\\ViewAjaxController.ajaxView", definition = ControllerDefinition {
    callable: Cow::Borrowed("\\Drupal\\views\\Controller\\ViewAjaxController::ajaxView"),
})]
#[derive(Debug)]
pub struct ViewAjaxController;

impl CreatePlugin<Controller> for ViewAjaxController {
    fn create(_args: CreateArgs<'_, Controller>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

/// `$request->query->get($key, $request->request->get($key))`.
fn param(req: &ControllerRequest, key: &str) -> Option<String> {
    req.query
        .get(key)
        .or_else(|| req.post.get(key))
        .map(rupal_form::php::to_str)
}

/// `ViewExecutable::access()` for the `perm` and `none` access plugins.
fn display_access(ctx: &PageContext, config: &ViewConfig, display_id: &str) -> bool {
    let Some(display) = config.display(display_id) else {
        return false;
    };
    let access = display.option_array("access");
    match access
        .get("type")
        .and_then(rupal_typed_data::php::to_string)
        .as_deref()
    {
        Some("perm") => {
            let perm = match access.get("options") {
                Some(Value::Array(o)) => o
                    .get("perm")
                    .and_then(rupal_typed_data::php::to_string)
                    .unwrap_or_default(),
                _ => String::new(),
            };
            ctx.account.has_permission(&perm)
        }
        _ => true,
    }
}

impl HtmlController for ViewAjaxController {
    fn main_content(&self, _ctx: &PageContext) -> Result<MainContent, PageError> {
        Err(PageError::NotImplemented(
            "views AJAX needs the request".into(),
        ))
    }

    fn handle<'a>(
        &'a self,
        ctx: &'a PageContext,
        request: &'a Arc<ControllerRequest>,
    ) -> ControllerFuture<'a> {
        Box::pin(async move {
            let (Some(name), Some(display_id)) = (
                param(request, "view_name"),
                param(request, "view_display_id"),
            ) else {
                return Err(PageError::NotFound);
            };
            let args: Vec<String> = match param(request, "view_args").unwrap_or_default() {
                a if a.is_empty() => Vec::new(),
                a => rupal_component::html::decode_entities(&a)
                    .split('/')
                    .map(str::to_owned)
                    .collect(),
            };
            let path = param(request, "view_path").unwrap_or_default();
            // preg_replace('/[^a-zA-Z0-9_-]+/', '-', $dom_id).
            let dom_id = param(request, "view_dom_id").map(|d| {
                let mut out = String::with_capacity(d.len());
                let mut run = false;
                for c in d.chars() {
                    if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                        out.push(c);
                        run = false;
                    } else if !run {
                        out.push('-');
                        run = true;
                    }
                }
                out
            });
            let pager_element = param(request, "pager_element");
            let storage = rupal_config::DatabaseStorage::cached(&request.services.conn);
            let Some(config) = storage
                .read("", &format!("views.view.{name}"))
                .await
                .map_err(|e| PageError::Setup(e.to_string()))?
                .and_then(|d| match d {
                    Value::Array(a) => ViewConfig::from_php(&a).ok(),
                    _ => None,
                })
            else {
                return Err(PageError::NotFound);
            };
            let ajax_enabled = config
                .display(&display_id)
                .and_then(|d| d.option("use_ajax").map(rupal_typed_data::php::to_bool))
                .unwrap_or(false);
            if !display_access(ctx, &config, &display_id) || !ajax_enabled {
                return Err(PageError::AccessDenied);
            }
            // `$request->request->all() + $request->query->all()` without the
            // views parameters.
            let mut query = PhpArray::new();
            for (k, v) in request.post.iter().chain(request.query.iter()) {
                let key = rupal_form::php::key_str(k);
                if FILTERED.contains(&key.as_str()) || query.contains_key(k.clone()) {
                    continue;
                }
                query.insert(k.clone(), v.clone());
            }
            let view_path = format!("/{}", path.trim_start_matches('/'));
            let query_string = rupal_component::url_helper::build_query(&query);
            let mut view_req = (**request).clone();
            view_req.query = query;
            // The view is rendered like a GET of its path; `_drupal_ajax`
            // stays (`Html::setIsAjax()`: the random ID suffixes).
            let mut post = PhpArray::new();
            for key in [rupal_form::ajax::AJAX_REQUEST_PARAMETER] {
                if let Some(v) = request.post.get(key).or_else(|| request.query.get(key)) {
                    post.insert(key, v.clone());
                }
            }
            view_req.post = post;
            view_req.method = "GET".into();
            // The target URL with the used query (`setBrowserUrl`).
            let browser_url = if query_string.is_empty() {
                view_path.clone()
            } else {
                format!("{view_path}?{query_string}")
            };
            view_req.request_uri = browser_url.clone();
            let mut view_ctx = ctx.clone();
            if !path.is_empty() {
                view_ctx.request.path = view_path.clone();
            }
            let built = build_display_dom(
                &view_ctx,
                &Arc::new(view_req),
                &name,
                &display_id,
                args,
                dom_id.clone(),
            )
            .await?;
            let Built::Display(build) = built else {
                return Err(PageError::NotImplemented(format!(
                    "views AJAX of {name}.{display_id} that answers with a response"
                )));
            };
            let selector = format!(".js-view-dom-id-{}", dom_id.unwrap_or_default());
            let mut response = AjaxResponse::new();
            if pager_element.is_some() {
                response.add_command(
                    AjaxCommand::ScrollTop {
                        selector: selector.clone(),
                    },
                    false,
                );
            }
            if !path.is_empty() {
                response.add_command(
                    AjaxCommand::Custom {
                        command: "setBrowserUrl".into(),
                        fields: {
                            let mut f = PhpArray::new();
                            f.insert("url", Value::str(&browser_url));
                            f
                        },
                    },
                    false,
                );
            }
            response.add_insert_element(
                InsertMethod::ReplaceWith,
                Some(&selector),
                rupal_render::Element::from_php(&build.element)?,
            );
            let mut messages = PhpArray::new();
            messages.insert("#type", Value::str("status_messages"));
            response.add_insert_element(
                InsertMethod::Prepend,
                Some(&selector),
                rupal_render::Element::from_php(&messages)?,
            );
            Ok(ControllerResponse::Ajax(Box::new(response)))
        })
    }
}
