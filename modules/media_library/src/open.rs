//! `MediaLibraryWidget::openMediaLibrary()`: the "Add media" button of the
//! widget opens the library in a modal dialog. The node form answers its AJAX submission through
//! [`rupal_page::form::FormAjaxCallback`].

use std::sync::Arc;

use rupal_page::controller::{ControllerRequest, ControllerResponse};
use rupal_page::form::{FormAjaxCallback, FormAjaxFuture};
use rupal_page::{PageContext, PageError};
use rupal_php_compat::{PhpArray, Value};
use rupal_render::ajax::AjaxResponse;

use crate::state::MediaLibraryState;

/// The `#ajax['callback']` of the open button.
pub const OPEN_MEDIA_LIBRARY: &str =
    "Drupal\\media_library\\Plugin\\Field\\FieldWidget\\MediaLibraryWidget::openMediaLibrary";

fn open_media_library<'a>(
    ctx: &'a PageContext,
    req: &'a Arc<ControllerRequest>,
    _form: &'a PhpArray,
    state: &'a rupal_form::FormState,
) -> FormAjaxFuture<'a> {
    Box::pin(async move {
        // `$triggering_element['#media_library_state']`.
        let params = match state
            .triggering_element
            .as_ref()
            .and_then(|t| t.get("#media_library_state"))
        {
            Some(Value::Array(a)) => a.clone(),
            _ => {
                return Err(PageError::NotImplemented(
                    "openMediaLibrary without #media_library_state".into(),
                ));
            }
        };
        let key = crate::ui::hash_key(&req.services.conn, &ctx.config.hash_salt)
            .await
            .map_err(PageError::Setup)?;
        let library_state =
            MediaLibraryState::from_array(&params, &key).map_err(|e| PageError::Setup(e.0))?;
        let ui = crate::ui::build_ui(ctx, req, &library_state, &key).await?;
        let element = rupal_render::Element::from_php(&ui)
            .map_err(|e| PageError::Setup(format!("media library UI: {e}")))?;
        let mut response = AjaxResponse::new();
        let title = rupal_form::php::to_str(&rupal_form::php::t("Add or select media", &[]));
        response.add_open_modal_dialog_element(&title, crate::ui::dialog_options(), element);
        Ok(ControllerResponse::Ajax(Box::new(response)))
    })
}

inventory::submit! {
    FormAjaxCallback {
        callback: OPEN_MEDIA_LIBRARY,
        module: "media_library",
        respond: open_media_library,
    }
}

/// The `#ajax['callback']` of the "Update widget" and remove buttons.
pub const UPDATE_WIDGET: &str =
    "Drupal\\media_library\\Plugin\\Field\\FieldWidget\\MediaLibraryWidget::updateWidget";

/// The label of a media item (`$media->label()`), `None` without one.
async fn media_label(req: &ControllerRequest, mid: &str) -> Result<Option<String>, PageError> {
    let mut args = rupal_database::Args::new();
    args.add(":mid", mid.to_owned());
    let rows = req
        .services
        .conn
        .fetch_all(
            "SELECT [name] FROM {media_field_data} WHERE [mid] = :mid AND [default_langcode] = 1",
            &args,
        )
        .await
        .map_err(|e| PageError::Setup(e.to_string()))?;
    Ok(rows.first().map(|r| {
        r.get("name")
            .and_then(rupal_database::Value::to_php_string)
            .unwrap_or_default()
    }))
}

fn weight(v: Option<&Value>) -> f64 {
    v.and_then(rupal_typed_data::php::to_string)
        .and_then(|s| s.trim().parse::<f64>().ok())
        .unwrap_or(0.0)
}

/// `MediaLibraryWidget::updateWidget()`: the rebuilt widget replaces its
/// wrapper, an announcement, and the focus (the next item after a removal,
/// else the open button).
fn update_widget<'a>(
    _ctx: &'a PageContext,
    req: &'a Arc<ControllerRequest>,
    form: &'a PhpArray,
    state: &'a rupal_form::FormState,
) -> FormAjaxFuture<'a> {
    Box::pin(async move {
        use rupal_form::php;
        use rupal_render::ajax::{AjaxCommand, InsertMethod};
        let Some(te) = state.triggering_element.as_ref() else {
            return Err(PageError::NotImplemented(
                "updateWidget without a triggering element".into(),
            ));
        };
        let wrapper_id = php::str_of(&php::arr(te, "#ajax"), "wrapper");
        let parents: Vec<String> = php::parents(te).iter().map(php::key_str).collect();
        let is_remove = parents.last().is_some_and(|p| p == "remove_button");
        let length = if is_remove { 3 } else { 1 };
        let array_parents: Vec<String> = php::arr(te, "#array_parents")
            .iter()
            .map(|(_, v)| php::to_str(v))
            .collect();
        if array_parents.len() < length {
            return Err(PageError::Setup(format!(
                "The element that triggered the widget update was at an unexpected depth. Triggering element parents were: {}",
                array_parents.join(",")
            )));
        }
        let mut element = form.clone();
        for p in &array_parents[..array_parents.len() - length] {
            element = php::arr(&element, p);
        }
        // Always clear the textfield selection.
        let mut selection = php::arr(&element, "media_library_selection");
        selection.insert("#value", Value::str(""));
        element.insert("media_library_selection", Value::Array(selection));
        let field = php::str_of(&element, "#field_name");
        let field_state = crate::widget::widget_state(state, &field);
        let announcement = if is_remove {
            let id = php::str_of(&field_state, "removed_item_id");
            match media_label(req, &id).await? {
                Some(label) => php::to_str(&php::t(
                    "@label has been removed.",
                    &[("@label", Value::str(&label))],
                )),
                None => php::to_str(&php::t("Media has been removed.", &[])),
            }
        } else {
            // getNewMediaItems(): the media items of the hidden value.
            let mut element_parents = parents.clone();
            element_parents.pop();
            let mut input = state.input.clone().unwrap_or_default();
            for p in &element_parents {
                input = php::arr(&input, p);
            }
            let raw = php::str_of(&input, "media_library_selection");
            let mut ids: Vec<&str> = Vec::new();
            for id in raw.split(',').map(str::trim) {
                if !id.is_empty() && id.parse::<f64>().is_ok() && !ids.contains(&id) {
                    ids.push(id);
                }
            }
            let mut count = 0usize;
            for id in ids {
                if media_label(req, id).await?.is_some() {
                    count += 1;
                }
            }
            #[allow(clippy::cast_precision_loss)]
            let n = count as f64;
            rupal_string_translation::format_plural(
                n,
                "Added @count media item.",
                "Added @count media items.",
                "",
                None,
            )
            .replace("@count", &count.to_string())
        };
        let widget = rupal_render::Element::from_php(&element)
            .map_err(|e| PageError::Setup(format!("media library widget: {e}")))?;
        let mut response = AjaxResponse::new();
        response.add_insert_element(
            InsertMethod::ReplaceWith,
            Some(&format!("#{wrapper_id}")),
            widget,
        );
        response.add_command(
            AjaxCommand::Announce {
                text: announcement,
                priority: None,
            },
            false,
        );
        let items = php::arr(&field_state, "items");
        let removed_last = is_remove && items.is_empty();
        let has_disabled_focus = php::arr(&php::arr(&element, "open_button"), "#attributes")
            .contains_key("data-disabled-focus");
        if is_remove && !removed_last {
            let removed_weight = weight(field_state.get("removed_item_weight"));
            let mut delta_to_focus: i64 = 0;
            for (delta, item) in items.iter() {
                delta_to_focus = php::key_str(delta).parse().unwrap_or(0);
                let w = match item {
                    Value::Array(a) => weight(a.get("weight")),
                    _ => 0.0,
                };
                if w > removed_weight {
                    delta_to_focus -= 1;
                    break;
                }
            }
            response.add_command(
                AjaxCommand::Invoke {
                    selector: format!(
                        "#{wrapper_id} [data-media-library-item-delta={delta_to_focus}]"
                    ),
                    method: "focus".into(),
                    args: PhpArray::new(),
                },
                false,
            );
        } else if removed_last || (!is_remove && !has_disabled_focus) {
            response.add_command(
                AjaxCommand::Invoke {
                    selector: format!("#{wrapper_id} .js-media-library-open-button"),
                    method: "focus".into(),
                    args: PhpArray::new(),
                },
                false,
            );
        }
        Ok(ControllerResponse::Ajax(Box::new(response)))
    })
}

inventory::submit! {
    FormAjaxCallback {
        callback: UPDATE_WIDGET,
        module: "media_library",
        respond: update_widget,
    }
}
