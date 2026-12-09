//! "Insert selected" of the library:
//! `MediaLibrarySelectForm::updateWidget()` for the AJAX submission of the
//! `views_form_media_library_widget_<type>` form to `media_library.ui`, and
//! `MediaLibraryFieldWidgetOpener::getSelectionResponse()`.

use std::sync::Arc;

use rupal_page::controller::{ControllerRequest, ControllerResponse};
use rupal_page::{PageContext, PageError};
use rupal_php_compat::{PhpArray, Value};
use rupal_render::ajax::{AjaxCommand, AjaxResponse};

use crate::state::MediaLibraryState;

fn post(req: &ControllerRequest, key: &str) -> String {
    req.post
        .get(key)
        .and_then(rupal_typed_data::php::to_string)
        .unwrap_or_default()
}

/// The commands of "Insert selected": the selection for the widget's hidden
/// value, the mousedown on its update button, closing the dialog; or the
/// slot error message.
#[must_use]
pub fn selection_commands(state: &MediaLibraryState, selection: &str) -> AjaxResponse {
    let mut response = AjaxResponse::new();
    let selected: Vec<&str> = selection
        .split(',')
        .filter(|s| !s.is_empty() && *s != "0")
        .collect();
    let available = state.available_slots();
    let count = selection.split(',').count();
    let count = i64::try_from(count).unwrap_or(i64::MAX);
    if available > 0 && count > available {
        let over = count - available;
        let message = rupal_string_translation::format_plural(
            over as f64,
            "There are currently @total items selected. The maximum number of items for the field is @max. Remove @count item from the selection.",
            "There are currently @total items selected. The maximum number of items for the field is @max. Remove @count items from the selection.",
            "",
            None,
        )
        .replace("@total", &count.to_string())
        .replace("@max", &available.to_string())
        .replace("@count", &over.to_string());
        let mut options = PhpArray::new();
        options.insert("type", Value::str("error"));
        response.add_command(
            AjaxCommand::Message {
                message: rupal_component::html::escape(&message),
                wrapper_query_selector: Some("#media-library-messages".into()),
                options,
                clear_previous: true,
            },
            false,
        );
        return response;
    }
    let widget_id = state
        .opener_parameters()
        .get("field_widget_id")
        .and_then(rupal_typed_data::php::to_string)
        .unwrap_or_default();
    let mut ids = PhpArray::new();
    ids.push(Value::str(&selected.join(",")));
    response.add_command(
        AjaxCommand::Invoke {
            selector: format!("[data-media-library-widget-value=\"{widget_id}\"]"),
            method: "val".into(),
            args: ids,
        },
        false,
    );
    let mut trigger = PhpArray::new();
    trigger.push(Value::str("mousedown"));
    response.add_command(
        AjaxCommand::Invoke {
            selector: format!("[data-media-library-widget-update=\"{widget_id}\"]"),
            method: "trigger".into(),
            args: trigger,
        },
        false,
    );
    response.add_command(
        AjaxCommand::CloseDialog {
            selector: "#drupal-modal".into(),
            persist: false,
        },
        false,
    );
    response
}

/// The AJAX POST of the library's views form (`?ajax_form=1`): the form ID
/// of the widget display, its token, a checked item
/// (`viewsFormValidate()`), then [`selection_commands`].
///
/// # Errors
///
/// `NotImplemented` for other submissions (an exposed filter, a pager, the
/// upload form) and for a form without a checked item (the validation error
/// response is not ported).
pub async fn respond(
    _ctx: &PageContext,
    req: &Arc<ControllerRequest>,
    state: &MediaLibraryState,
) -> Result<ControllerResponse, PageError> {
    let form_id = post(req, "form_id");
    let expected = format!(
        "views_form_media_library_widget_{}",
        state.selected_type_id()
    );
    let table = format!(
        "views_form_media_library_widget_table_{}",
        state.selected_type_id()
    );
    if !req.query.contains_key("ajax_form") || (form_id != expected && form_id != table) {
        return Err(PageError::NotImplemented(format!(
            "media library POST of form {form_id}"
        )));
    }
    if post(req, "_triggering_element_name") != "op" {
        return Err(PageError::NotImplemented(
            "media library views form button other than Insert selected".into(),
        ));
    }
    // FormBuilder::validateForm(): the token of `#token`, the form token
    // placeholder of prepareForm().
    let placeholder = format!(
        "form_token_placeholder_{}",
        rupal_component::crypt::hash_base64(form_id.as_bytes())
    );
    let given = post(req, "form_token");
    let valid = !given.is_empty()
        && req
            .services
            .csrf
            .validate(req.services.session.as_ref(), &given, &placeholder)
            .await
            .map_err(|e| PageError::Setup(e.to_string()))?;
    if !valid {
        return Err(PageError::NotImplemented(
            "media library views form with an invalid token".into(),
        ));
    }
    let checked = matches!(
        req.post.get("media_library_select_form"),
        Some(Value::Array(a)) if a.iter().any(|(_, v)| rupal_typed_data::php::to_bool(v))
    );
    if !checked {
        return Err(PageError::NotImplemented(
            "media library views form without a selected item (No items selected.)".into(),
        ));
    }
    let selection = post(req, "media_library_select_form_selection");
    let mut response = selection_commands(state, &selection);
    // FormAjaxResponseBuilder: the views form is not cached, so its rebuild
    // has a new build ID (`update_build_id`, prepended).
    let old = post(req, "form_build_id");
    if !old.is_empty() {
        response.add_command(
            AjaxCommand::UpdateBuildId {
                old,
                new: format!("form-{}", rupal_component::crypt::random_bytes_base64(32)),
            },
            true,
        );
    }
    Ok(ControllerResponse::Ajax(Box::new(response)))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn state(remaining: i64) -> MediaLibraryState {
        let mut types = PhpArray::new();
        types.insert("image", Value::str("image"));
        let mut opener = PhpArray::new();
        opener.insert("field_widget_id", Value::str("field_media"));
        opener.insert("entity_type_id", Value::str("node"));
        opener.insert("bundle", Value::str("article"));
        opener.insert("field_name", Value::str("field_media"));
        MediaLibraryState::create(
            "media_library.opener.field_widget",
            types,
            "image",
            Value::Int(remaining),
            opener,
            "key",
        )
        .unwrap()
    }

    #[test]
    fn the_selection_updates_the_widget_and_closes_the_dialog() {
        let r = selection_commands(&state(-1), "2,3");
        let names: Vec<String> = r
            .commands()
            .iter()
            .map(|c| rupal_form::php::str_of(&c.render(), "command"))
            .collect();
        assert_eq!(names, ["invoke", "invoke", "closeDialog"]);
        let first = r.commands()[0].render();
        assert_eq!(
            rupal_form::php::str_of(&first, "selector"),
            "[data-media-library-widget-value=\"field_media\"]"
        );
    }

    #[test]
    fn too_many_items_answer_the_slot_error() {
        let r = selection_commands(&state(1), "2,3");
        assert_eq!(r.commands().len(), 1);
        let c = r.commands()[0].render();
        assert_eq!(rupal_form::php::str_of(&c, "command"), "message");
        assert!(
            rupal_form::php::str_of(&c, "message").contains("Remove 1 item from the selection.")
        );
    }
}
