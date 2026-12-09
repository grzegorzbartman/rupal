//! `MediaFilterController` (`media.filter.preview`,
//! `/media/{filter_format}/preview`): the `_custom_access` callable
//! `formatUsesMediaEmbedFilter()` and the CSRF header check of `preview()`.
//! A request without the `X-Drupal-MediaPreview-CSRF-Token` header is
//! denied (403) like PHP; the preview itself (`processed_text` of the
//! `text` query with the media embed filter) is not ported (501).

use std::borrow::Cow;
use std::sync::Arc;

use rupal_page::controller::{
    Controller, ControllerDefinition, ControllerFuture, ControllerRequest, HtmlController,
};
use rupal_page::custom_access::{AccessFuture, CustomAccess, CustomAccessArgs, CustomAccessCheck};
use rupal_page::{MainContent, PageContext, PageError};
use rupal_php_compat::Value;
use rupal_plugin::{CreateArgs, CreatePlugin, PluginError, plugin};

/// The callable of the route's `_custom_access`.
pub const FORMAT_USES_MEDIA_EMBED: &str =
    "\\Drupal\\media\\Controller\\MediaFilterController::formatUsesMediaEmbedFilter";

/// `$filters->has('media_embed') && $filters->get('media_embed')->status`
/// of a `filter.format.*` config object.
#[must_use]
pub fn uses_media_embed(format: &Value) -> bool {
    format
        .get("filters")
        .and_then(|f| f.get("media_embed"))
        .and_then(|m| m.get("status"))
        .is_some_and(|s| !rupal_render::markup::php_empty(s))
}

fn format_uses_media_embed<'a>(args: &'a CustomAccessArgs<'a>) -> AccessFuture<'a> {
    Box::pin(async move {
        let id = args
            .raw_parameters
            .get("filter_format")
            .map(rupal_form::php::to_str)
            .unwrap_or_default();
        let data = rupal_config::DatabaseStorage::cached(args.conn)
            .read("", &format!("filter.format.{id}"))
            .await
            .map_err(|e| e.to_string())?;
        Ok(CustomAccess::allowed_if(
            data.as_ref().is_some_and(uses_media_embed),
        ))
    })
}

inventory::submit! {
    CustomAccessCheck {
        callable: FORMAT_USES_MEDIA_EMBED,
        module: "media",
        check: format_uses_media_embed,
    }
}

/// `MediaFilterController::preview()`.
#[plugin(Controller, id = "Drupal\\media\\Controller\\MediaFilterController.preview", definition = ControllerDefinition {
    callable: Cow::Borrowed("\\Drupal\\media\\Controller\\MediaFilterController::preview"),
})]
#[derive(Debug)]
pub struct MediaFilterPreviewController;

impl CreatePlugin<Controller> for MediaFilterPreviewController {
    fn create(_args: CreateArgs<'_, Controller>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

impl HtmlController for MediaFilterPreviewController {
    fn main_content(&self, _ctx: &PageContext) -> Result<MainContent, PageError> {
        Err(PageError::NotImplemented(
            "MediaFilterController::preview() needs the request".into(),
        ))
    }

    fn handle<'a>(
        &'a self,
        _ctx: &'a PageContext,
        request: &'a Arc<ControllerRequest>,
    ) -> ControllerFuture<'a> {
        Box::pin(async move {
            // checkCsrf(): the header is required (anonymous users need
            // only the header; the token of other users is not checked by
            // Rupal yet).
            if request.header("X-Drupal-MediaPreview-CSRF-Token").is_none() {
                return Err(PageError::AccessDenied);
            }
            Err(PageError::NotImplemented(
                "the media embed preview (MediaFilterController::preview())".into(),
            ))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn format(filter: &str, status: Value) -> Value {
        let mut f = rupal_php_compat::PhpArray::new();
        f.insert("status", status);
        let mut filters = rupal_php_compat::PhpArray::new();
        filters.insert(filter, Value::Array(f));
        let mut format = rupal_php_compat::PhpArray::new();
        format.insert("filters", Value::Array(filters));
        Value::Array(format)
    }

    #[test]
    fn media_embed_filter_status() {
        assert!(uses_media_embed(&format("media_embed", Value::Bool(true))));
        assert!(!uses_media_embed(&format(
            "media_embed",
            Value::Bool(false)
        )));
        assert!(!uses_media_embed(&format("filter_html", Value::Bool(true))));
    }
}
