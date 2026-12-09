//! `EditorController::filterXss()` (route `editor.filter_xss`,
//! `/editor/filter_xss/{filter_format}`, `_entity_access:
//! filter_format.use`): the POST value `value` filtered for the editor of
//! the format (and of `original_format_id` when the user switches formats)
//! as JSON, `false` when no filtering applies. Without `value`: 404.

use std::borrow::Cow;
use std::sync::Arc;

use rupal_page::controller::{Controller, ControllerDefinition, HtmlController};
use rupal_page::{ControllerFuture, ControllerRequest, MainContent, PageContext, PageError};
use rupal_php_compat::Value;
use rupal_plugin::{CreateArgs, CreatePlugin, PluginError, plugin};

/// `Drupal\editor\EditorController.filterXss`.
#[plugin(Controller, id = "Drupal\\editor\\EditorController.filterXss", definition = ControllerDefinition {
    callable: Cow::Borrowed("\\Drupal\\editor\\EditorController::filterXss"),
})]
#[derive(Debug)]
pub struct FilterXssController;

impl CreatePlugin<Controller> for FilterXssController {
    fn create(_args: CreateArgs<'_, Controller>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

fn format(ctx: &PageContext, id: &str) -> Option<rupal_module_filter::TextFormat> {
    ctx.config
        .get(&format!("filter.format.{id}"))
        .map(rupal_module_filter::TextFormat::from_config)
}

impl HtmlController for FilterXssController {
    fn main_content(&self, _ctx: &PageContext) -> Result<MainContent, PageError> {
        Err(PageError::NotImplemented(
            "EditorController::filterXss needs the request".into(),
        ))
    }

    fn handle<'a>(
        &'a self,
        ctx: &'a PageContext,
        request: &'a Arc<ControllerRequest>,
    ) -> ControllerFuture<'a> {
        Box::pin(async move {
            // $request->request->get('value'): the POST body only.
            let Some(value) = request
                .post
                .get("value")
                .filter(|v| !matches!(v, Value::Null))
            else {
                return Err(PageError::NotFound);
            };
            let value = rupal_page::context::php_text(value);
            let id = ctx
                .request
                .raw_parameter("filter_format")
                .unwrap_or_default()
                .to_owned();
            let current = format(ctx, &id).ok_or(PageError::NotFound)?;
            let original = request
                .post
                .get("original_format_id")
                .filter(|v| !matches!(v, Value::Null))
                .map(rupal_page::context::php_text)
                .and_then(|o| format(ctx, &o));
            let filtered = crate::xss::filter_xss(ctx, &value, Some(&current), original.as_ref())
                .map_err(|e| PageError::NotImplemented(e.to_string()))?;
            let data = match filtered {
                Some(text) => Value::str(&text),
                None => Value::Bool(false),
            };
            Ok(rupal_page::json::json_response(200, &data))
        })
    }
}
