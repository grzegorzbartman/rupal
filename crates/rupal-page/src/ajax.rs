//! `AjaxResponseAttachmentsProcessor` and the AJAX response of a request.
//!
//! PHP: `core/lib/Drupal/Core/Ajax/AjaxResponseAttachmentsProcessor.php`,
//! `StackMiddleware/AjaxPageState.php`, `EventSubscriber/AjaxResponseSubscriber.php`.
//! The libraries that the page already loaded (`ajax_page_state[libraries]`)
//! are not sent again; the new ones come as `add_css`/`add_js` commands
//! (aggregated like the page when `system.performance` says so) and the
//! settings as one `settings` command, all before the response's own
//! commands.

use rupal_php_compat::{PhpArray, Value};
use rupal_render::ajax::{AjaxCommand, AjaxResponse};

use crate::context::{PageContext, php_text};
use crate::error::PageError;

/// `AjaxPageState::parseAjaxPageState()`: the already loaded libraries of
/// `ajax_page_state[libraries]` (compressed by the client, a list of names
/// separated by `,`). Query and POST values are merged like PHP.
#[must_use]
pub fn already_loaded_libraries(query: &PhpArray, post: &PhpArray) -> Vec<String> {
    let parse = |a: &PhpArray| -> Vec<String> {
        let Some(Value::Array(state)) = a.get("ajax_page_state") else {
            return Vec::new();
        };
        let Some(libraries) = state.get("libraries").map(php_text) else {
            return Vec::new();
        };
        if libraries.is_empty() {
            return Vec::new();
        }
        let raw = rupal_component::url_helper::uncompress_query_parameter(&libraries);
        String::from_utf8_lossy(&raw)
            .split(',')
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .collect()
    };
    let mut out = parse(post);
    for l in parse(query) {
        if !out.contains(&l) {
            out.push(l);
        }
    }
    out
}

#[cfg(feature = "drupal-themes")]
pub use crate::legacy_theme::ajax_assets::AjaxAssets;

/// A `_wrapper_format` whose main content renderer answers with an
/// `AjaxResponse` (`main_content_renderer` services `drupal_ajax`,
/// `drupal_dialog`, `drupal_modal`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AjaxWrapper {
    /// `AjaxRenderer`: an insert command with the content.
    Ajax,
    /// `DialogRenderer`: `openDialog`.
    Dialog,
    /// `ModalRenderer`: `openDialog` on `#drupal-modal`.
    Modal,
}

impl AjaxWrapper {
    /// The renderer of a `_wrapper_format` value (`None`: `html` or no
    /// value, the page).
    ///
    /// # Errors
    ///
    /// [`PageError::NotImplemented`] for the off-canvas dialogs, htmx and
    /// unknown formats (PHP answers 406 for an unknown one).
    pub fn from_wrapper_format(format: Option<&str>) -> Result<Option<Self>, PageError> {
        match format {
            None | Some("html") => Ok(None),
            Some("drupal_ajax") => Ok(Some(Self::Ajax)),
            Some("drupal_dialog") => Ok(Some(Self::Dialog)),
            Some("drupal_modal") => Ok(Some(Self::Modal)),
            Some(other) => Err(PageError::NotImplemented(format!(
                "main content renderer {other}"
            ))),
        }
    }
}

/// `PlainTextOutput::renderFromHtml()`: tags removed, entities decoded.
fn plain_text(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut in_tag = false;
    for c in html.chars() {
        match c {
            '<' => in_tag = true,
            '>' if in_tag => in_tag = false,
            c if !in_tag => out.push(c),
            _ => {}
        }
    }
    rupal_component::html::decode_entities(&out)
}

impl crate::site::PageSite {
    /// Renders the insert elements of `response`
    /// ([`AjaxResponse::add_insert_element`]): each one with
    /// `Renderer::renderRoot()` into its command's `data`, its attachments
    /// merged into the response (`CommandWithAttachedAssetsTrait`).
    ///
    /// # Errors
    ///
    /// Render errors.
    pub async fn render_ajax_elements(
        &self,
        snapshot: &rupal_kernel::RegistrySnapshot,
        ctx: &PageContext,
        response: &mut AjaxResponse,
        request: Option<std::sync::Arc<crate::controller::ControllerRequest>>,
    ) -> Result<(), PageError> {
        for (index, element) in response.take_pending() {
            let (html, attached) = self
                .render_root_attached(snapshot, ctx.clone(), element, request.clone())
                .await?;
            response.set_insert_data(index, html);
            response.add_attachments(&attached);
        }
        Ok(())
    }

    /// `AjaxRenderer`, `DialogRenderer` and `ModalRenderer::renderResponse()`
    /// for the main content of a controller. `post`
    /// is the request body (`dialogOptions`); `route_name` names the target
    /// of a non-modal dialog.
    ///
    /// # Errors
    ///
    /// Render errors; a title that is a render array.
    #[allow(clippy::too_many_arguments)]
    pub async fn main_content_ajax(
        &self,
        snapshot: &rupal_kernel::RegistrySnapshot,
        ctx: PageContext,
        content: crate::controller::MainContent,
        route_title: Option<Value>,
        route_name: &str,
        request: Option<std::sync::Arc<crate::controller::ControllerRequest>>,
        wrapper: AjaxWrapper,
    ) -> Result<AjaxResponse, PageError> {
        let post = request.as_ref().map(|r| r.post.clone()).unwrap_or_default();
        let is_ajax = request.as_ref().is_some_and(|r| {
            [&r.query, &r.post].iter().any(|a| {
                a.get("_drupal_ajax")
                    .is_some_and(|v| !rupal_render::markup::php_empty(v))
            })
        });
        let (html, mut attached) = self
            .render_root_attached(snapshot, ctx, content.element, request)
            .await?;
        let mut response = AjaxResponse::new();
        if wrapper == AjaxWrapper::Ajax {
            response.attachments = attached;
            response.add_command(
                AjaxCommand::Insert {
                    method: rupal_render::ajax::InsertMethod::Default,
                    selector: None,
                    data: html,
                    settings: None,
                },
                false,
            );
            return Ok(response);
        }
        let mut libraries = match attached.remove("library") {
            Some(Value::Array(l)) => l,
            _ => PhpArray::new(),
        };
        libraries.push(Value::str(
            rupal_template::library_map::core::DRUPAL_DIALOG_AJAX,
        ));
        attached.insert("library", Value::Array(libraries));
        response.attachments = attached;
        let title = match content.title.or(route_title) {
            None => String::new(),
            Some(v @ (Value::String(_) | Value::Object(_) | Value::Int(_))) => php_text(&v),
            Some(Value::Null) => String::new(),
            Some(_) => {
                return Err(PageError::NotImplemented(
                    "a dialog title that is a render array".into(),
                ));
            }
        };
        let title = plain_text(&title);
        let mut options = match post.get("dialogOptions") {
            Some(Value::Array(o)) => o.clone(),
            _ => PhpArray::new(),
        };
        let selector = if wrapper == AjaxWrapper::Modal {
            // OpenModalDialogCommand: `modal` before OpenDialogCommand adds
            // the title.
            options.insert("modal", Value::Bool(true));
            "#drupal-modal".to_owned()
        } else if let Some(target) = options.remove("target") {
            let target = php_text(&target);
            if target.starts_with('#') {
                target
            } else {
                format!("#{target}")
            }
        } else {
            let mut ids = rupal_component::html::HtmlIds::new();
            ids.set_is_ajax(is_ajax);
            format!(
                "#{}",
                ids.get_unique_id(&format!("drupal-dialog-{route_name}"))
            )
        };
        if !options.contains_key("title") {
            options.insert("title", Value::str(&title));
        }
        response.add_command(
            AjaxCommand::OpenDialog {
                selector,
                settings: None,
                data: html,
                dialog_options: options,
                off_canvas: false,
            },
            false,
        );
        Ok(response)
    }
}

/// The JSON body of an AJAX response (`JsonResponse` with Drupal's
/// encoding flags).
#[must_use]
pub fn encode(response: &AjaxResponse) -> String {
    crate::json::encode(&response.to_value())
}

/// The headers of an AJAX response (`AjaxResponseSubscriber::onResponse()`
/// for a client that accepts JSON).
#[must_use]
pub fn headers() -> [(&'static str, &'static str); 2] {
    [
        ("Content-Type", "application/json"),
        ("X-Drupal-Ajax-Token", "1"),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn already_loaded_libraries_from_the_post_body() {
        let compressed = rupal_component::url_helper::compress_query_parameter(
            b"core/drupal.ajax,file/drupal.file",
        );
        let mut state = PhpArray::new();
        state.insert("theme", Value::str("default_admin"));
        state.insert("libraries", Value::str(&compressed));
        let mut post = PhpArray::new();
        post.insert("ajax_page_state", Value::Array(state));
        assert_eq!(
            already_loaded_libraries(&PhpArray::new(), &post),
            ["core/drupal.ajax", "file/drupal.file"]
        );
        assert!(already_loaded_libraries(&PhpArray::new(), &PhpArray::new()).is_empty());
    }
}
