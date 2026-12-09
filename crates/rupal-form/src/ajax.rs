//! `#ajax` on form elements:
//! `RenderElementBase::preRenderAjaxForm()` (run by `processAjaxForm()`),
//! which turns `#ajax` into `drupalSettings.ajax[<id>]`, marks the URL as
//! trusted (`ajaxTrustedUrl`) and attaches `core/drupal.ajax`, and the
//! request facts of an AJAX form submission (`FormBuilder::buildForm()`'s
//! `FormAjaxException`, `FormAjaxResponseBuilder`).

use rupal_component::url_helper::build_query;
use rupal_php_compat::{PhpArray, Value};
use rupal_render::markup::php_empty;

use crate::builder::FormRequest;
use crate::php::{self, get, set, to_str};

/// The key of a `Url` object in `#ajax['url']`: `["url_path" => "/path"]`
/// (the generated path of a routed URL; `options.query` is its query).
pub const URL_PATH: &str = "url_path";

/// `FormBuilderInterface::AJAX_FORM_REQUEST`.
pub const AJAX_FORM_REQUEST: &str = "ajax_form";
/// `MainContentViewSubscriber::WRAPPER_FORMAT`.
pub const WRAPPER_FORMAT: &str = "_wrapper_format";
/// `AjaxResponseSubscriber::AJAX_REQUEST_PARAMETER`.
pub const AJAX_REQUEST_PARAMETER: &str = "_drupal_ajax";

/// `AjaxResponseSubscriber::onRequest()`: `Html::setIsAjax(TRUE)` when the
/// query or the POST body has `_drupal_ajax` (truthy).
#[must_use]
pub fn is_ajax_request(request: &FormRequest) -> bool {
    [&request.query, &request.post].iter().any(|a| {
        a.get(AJAX_REQUEST_PARAMETER)
            .is_some_and(|v| !php_empty(v) && to_str(v) != "0")
    })
}

/// `AjaxHelperTrait::isAjax()`: the `_wrapper_format` of the query names an
/// AJAX, dialog or modal renderer.
#[must_use]
pub fn is_ajax_wrapper_format(query: &PhpArray) -> bool {
    query.get(WRAPPER_FORMAT).map(to_str).is_some_and(|f| {
        f.contains("drupal_ajax") || f.contains("drupal_modal") || f.contains("drupal_dialog")
    })
}

/// `$request->query->has(FormBuilderInterface::AJAX_FORM_REQUEST)`.
#[must_use]
pub fn is_ajax_form_request(request: &FormRequest) -> bool {
    request.query.contains_key(AJAX_FORM_REQUEST)
}

/// The path of `Url::fromRoute('<current>')` (the request URI without the
/// query string).
fn current_path(request: &FormRequest) -> &str {
    request
        .request_uri
        .split_once('?')
        .map_or(request.request_uri.as_str(), |(p, _)| p)
}

/// `RenderElementBase::preRenderAjaxForm()`.
pub fn pre_render_ajax_form(el: &mut PhpArray, request: &FormRequest) {
    pre_render_ajax_form_with(el, request, None);
}

/// [`pre_render_ajax_form`] with the URL generator of the request: a
/// `#ajax['url']` that is a `Url` object (`url_value()`) becomes its
/// generated string (`$settings['url']->setOptions($settings['options'])
/// ->toString()`), the trusted URL of ajax.js.
pub fn pre_render_ajax_form_with(
    el: &mut PhpArray,
    request: &FormRequest,
    generator: Option<&crate::builder::BuildUrl>,
) {
    if el.contains_key("#ajax_processed") {
        return;
    }
    set(el, "#ajax_processed", Value::Bool(false));
    let Some(Value::Array(mut ajax)) = get(el, "#ajax").cloned() else {
        return;
    };
    if ajax.is_empty() {
        return;
    }
    if ajax.get("disable-refocus").is_some_and(|v| !php_empty(v)) {
        php::arr_mut(el, "#attributes").insert("data-disable-refocus", Value::str("true"));
    }
    if ajax.get("refocus-blur").is_some_and(|v| !php_empty(v)) {
        php::arr_mut(el, "#attributes").insert("data-refocus-blur", Value::str("true"));
    }
    let ty = php::str_of(el, "#type");
    if ajax.get("event").is_none() {
        match ty.as_str() {
            "submit" | "button" | "image_button" => {
                ajax.insert("event", Value::str("mousedown"));
                ajax.insert("keypress", Value::Bool(true));
                if ajax.get("prevent").is_none() {
                    ajax.insert("prevent", Value::str("click"));
                }
            }
            "password" | "textfield" | "number" | "tel" | "textarea" | "email" => {
                ajax.insert("event", Value::str("blur"));
            }
            "radio" | "checkbox" | "select" | "date" => {
                ajax.insert("event", Value::str("change"));
            }
            "link" => {
                ajax.insert("event", Value::str("click"));
            }
            _ => {
                set(el, "#ajax", Value::Array(ajax));
                return;
            }
        }
    }
    let Some(event) = ajax.get("event").map(to_str) else {
        set(el, "#ajax", Value::Array(ajax));
        return;
    };
    let text = matches!(
        ty.as_str(),
        "password" | "textfield" | "number" | "tel" | "textarea" | "machine_name"
    );
    if ajax.get("refocus-blur").is_none() && (event == "blur" || (event == "change" && text)) {
        php::arr_mut(el, "#attributes").insert("data-refocus-blur", Value::str("true"));
    }
    let attached = php::arr_mut(el, "#attached");
    php::push(
        attached,
        "library",
        Value::str(rupal_template::library_map::core::INTERNAL_JQUERY_FORM),
    );
    php::push(
        attached,
        "library",
        Value::str(rupal_template::library_map::core::DRUPAL_AJAX),
    );

    let mut settings = ajax.clone();
    // $settings += [...]: missing keys are added at the end.
    let mut query_default = PhpArray::new();
    query_default.insert("query", Value::Array(PhpArray::new()));
    for (k, v) in [
        ("url", Value::Null),
        ("httpMethod", Value::str("POST")),
        ("options", Value::Array(query_default)),
        ("dialogType", Value::str("ajax")),
    ] {
        if !settings.contains_key(k) {
            settings.insert(k, v);
        }
    }
    let url_is_null = settings.get("url").is_none_or(|v| matches!(v, Value::Null));
    let mut url = None;
    if settings.contains_key("callback") && url_is_null {
        let mut options = match settings.get("options") {
            Some(Value::Array(o)) => o.clone(),
            _ => PhpArray::new(),
        };
        let mut query = match options.get("query") {
            Some(Value::Array(q)) => q.clone(),
            _ => PhpArray::new(),
        };
        for (k, v) in request.query.iter() {
            if !query.contains_key(k.clone()) {
                query.insert(k.clone(), v.clone());
            }
        }
        query.insert(AJAX_FORM_REQUEST, Value::Bool(true));
        options.insert("query", Value::Array(query.clone()));
        settings.insert("options", Value::Array(options));
        let qs = build_query(&query);
        // `Url::fromRoute('<current>', [], $settings['options'])`.
        let path = request
            .current_url
            .as_deref()
            .unwrap_or_else(|| current_path(request));
        url = Some(if qs.is_empty() {
            path.to_owned()
        } else {
            format!("{path}?{qs}")
        });
    }
    // A `Url` object of an element: `["url_path" => "/path"]` (the path of
    // a routed URL), with the query of `options` (`setOptions()`).
    if url.is_none()
        && let Some(Value::Array(u)) = settings.get("url")
        && let Some(path) = u.get(URL_PATH).map(to_str)
    {
        let query = match settings.get("options") {
            Some(Value::Array(o)) => match o.get("query") {
                Some(Value::Array(q)) => q.clone(),
                _ => PhpArray::new(),
            },
            _ => PhpArray::new(),
        };
        let qs = build_query(&query);
        url = Some(if qs.is_empty() {
            path
        } else {
            format!("{path}?{qs}")
        });
    }
    // A `Url` object value (`url_value()`) becomes its generated URL (with
    // the `options` of the settings); any other value is NULL like PHP's
    // else branch.
    if url.is_none()
        && let Some(object) = settings.get("url")
        && let Some(mut u) = rupal_theme::values::url_from_value(object)
    {
        if let Some(Value::Array(options)) = settings.get("options") {
            u.options = options.clone();
        }
        url = generator.and_then(|g| g.generate(&u));
    }
    match &url {
        Some(u) => {
            settings.insert("url", Value::str(u));
            let attached = php::arr_mut(el, "#attached");
            let ds = php::arr_mut(attached, "drupalSettings");
            php::arr_mut(ds, "ajaxTrustedUrl").insert(
                rupal_php_compat::ArrayKey::php(u.as_bytes()),
                Value::Bool(true),
            );
        }
        None => settings.insert("url", Value::Null),
    }
    settings.remove("options");
    if let Some(Value::Array(trigger)) = settings.get("trigger_as").cloned() {
        let submit = submit_of(&mut settings);
        if let Some(n) = trigger.get("name") {
            submit.insert("_triggering_element_name", n.clone());
        }
        if let Some(v) = trigger.get("value") {
            submit.insert("_triggering_element_value", v.clone());
        }
        settings.remove("trigger_as");
    } else if let Some(name) = get(el, "#name").cloned() {
        let is_button = php::truthy(el, "#is_button");
        let garbage = php::truthy(el, "#has_garbage_value");
        let value = get(el, "#value").cloned().unwrap_or(Value::Null);
        let submit = submit_of(&mut settings);
        submit.insert("_triggering_element_name", name);
        if is_button && !garbage {
            submit.insert("_triggering_element_value", value);
        }
    }
    if let Some(Value::String(p)) = settings.get("progress").cloned() {
        let mut progress = PhpArray::new();
        progress.insert("type", Value::String(p));
        settings.insert("progress", Value::Array(progress));
    }
    let id = php::str_of(el, "#id");
    let attached = php::arr_mut(el, "#attached");
    let ds = php::arr_mut(attached, "drupalSettings");
    php::arr_mut(ds, "ajax").insert(
        rupal_php_compat::ArrayKey::php(id.as_bytes()),
        Value::Array(settings),
    );
    set(el, "#ajax", Value::Array(ajax));
    set(el, "#ajax_processed", Value::Bool(true));
}

/// The widget element of a multiple-value widget's button (`addMoreSubmit`,
/// `addMoreAjax`): the parent of the button in the built form
/// (`NestedArray::getValue($form, array_slice($button['#array_parents'],
/// 0, -1))`).
#[must_use]
pub fn widget_of_button(form: &PhpArray, state: &crate::FormState) -> Option<PhpArray> {
    widget_above_button(form, state, 1)
}

/// The element `levels` levels above the triggering button in the built
/// form: 1 for "Add another item", 3 for an item's Remove button
/// (`<widget>[<delta>][_actions][delete]`).
#[must_use]
pub fn widget_above_button(
    form: &PhpArray,
    state: &crate::FormState,
    levels: usize,
) -> Option<PhpArray> {
    let button = state.triggering_element.as_ref()?;
    let mut parents: Vec<rupal_php_compat::ArrayKey> = php::arr(button, "#array_parents")
        .iter()
        .map(|(_, v)| php::value_key(v))
        .collect();
    for _ in 0..levels {
        parents.pop()?;
    }
    let root = Value::Array(form.clone());
    rupal_component::nested_array::get_value(&root, &parents)
        .and_then(Value::as_array)
        .cloned()
}

/// The path of a widget state below `$form_state->getStorage()`
/// (`WidgetBase::getWidgetStatePath()`).
fn widget_state_path(field_parents: &[String], field_name: &str) -> Vec<String> {
    let mut path = vec!["field_storage".to_owned(), "#parents".to_owned()];
    path.extend(field_parents.iter().cloned());
    path.push("#fields".to_owned());
    path.push(field_name.to_owned());
    path
}

/// `WidgetBase::getWidgetState()['items_count']` of a field (`None` when
/// no button changed it).
#[must_use]
pub fn widget_items_count(
    state: &crate::FormState,
    field_parents: &[String],
    field_name: &str,
) -> Option<usize> {
    let mut a = &state.storage;
    for key in widget_state_path(field_parents, field_name) {
        a = match a.get(key.as_str()) {
            Some(Value::Array(next)) => next,
            _ => return None,
        };
    }
    a.get("items_count")
        .map(to_str)
        .and_then(|c| c.parse::<usize>().ok())
}

/// `WidgetBase::addMoreSubmit()`: one more item in the widget state of the
/// field (its `items_count` is the `#max_delta` of the widget element plus
/// one), then a rebuild. Registered for every widget class
/// (`core::addMoreSubmit`).
///
/// # Errors
///
/// None; a button outside a widget changes nothing but the rebuild.
pub fn add_more_submit(form: &mut PhpArray, state: &mut crate::FormState) -> crate::Result<()> {
    if let Some(element) = widget_of_button(form, state) {
        let field_name = php::str_of(&element, "#field_name");
        let field_parents: Vec<String> = php::arr(&element, "#field_parents")
            .iter()
            .map(|(_, v)| to_str(v))
            .collect();
        let max_delta = php::get(&element, "#max_delta")
            .map(to_str)
            .and_then(|m| m.parse::<i64>().ok())
            .unwrap_or(0);
        if !field_name.is_empty() {
            let path = widget_state_path(&field_parents, &field_name);
            let mut cursor = &mut state.storage;
            for key in &path {
                cursor = php::arr_mut(cursor, key);
            }
            cursor.insert(
                "items_count",
                Value::Int(max_delta.saturating_add(1).max(1)),
            );
        }
    }
    state.rebuild = true;
    Ok(())
}

/// `WidgetBase::deleteSubmit()`: the item of the Remove button leaves the
/// user input (the items after it move up one delta), the widget state has
/// one item less, then a rebuild. Registered for every widget class
/// (`core::deleteSubmit`).
///
/// # Errors
///
/// None; a button outside a widget changes nothing but the rebuild.
pub fn delete_submit(form: &mut PhpArray, state: &mut crate::FormState) -> crate::Result<()> {
    let delta = state
        .triggering_element
        .as_ref()
        .and_then(|b| php::get(b, "#delta"))
        .map(to_str)
        .and_then(|d| d.parse::<i64>().ok());
    if let (Some(element), Some(delta)) = (widget_above_button(form, state, 3), delta) {
        let field_name = php::str_of(&element, "#field_name");
        let field_parents: Vec<String> = php::arr(&element, "#field_parents")
            .iter()
            .map(|(_, v)| to_str(v))
            .collect();
        let max_delta = php::get(&element, "#max_delta")
            .map(to_str)
            .and_then(|m| m.parse::<i64>().ok())
            .unwrap_or(0);
        // The user input of the widget: `#parents` of the widget element.
        let parents: Vec<String> = php::arr(&element, "#parents")
            .iter()
            .map(|(_, v)| to_str(v))
            .collect();
        if let Some(input) = state.input.as_mut() {
            let mut cursor = Some(input);
            for p in &parents {
                cursor = match cursor {
                    Some(a) => match a.get_mut(p.as_str()) {
                        Some(Value::Array(next)) => Some(next),
                        _ => None,
                    },
                    None => None,
                };
            }
            if let Some(items) = cursor {
                for i in delta..max_delta {
                    match items.get(i + 1).cloned() {
                        Some(next) => {
                            items.insert(i, next);
                        }
                        None => {
                            items.remove(i);
                        }
                    }
                }
                items.remove(max_delta);
            }
        }
        if !field_name.is_empty() {
            let mut cursor = &mut state.storage;
            for key in widget_state_path(&field_parents, &field_name) {
                cursor = php::arr_mut(cursor, &key);
            }
            cursor.insert("items_count", Value::Int((max_delta - 1).max(0)));
        }
    }
    state.rebuild = true;
    Ok(())
}

fn submit_of(settings: &mut PhpArray) -> &mut PhpArray {
    if !matches!(settings.get("submit"), Some(Value::Array(_))) {
        settings.insert("submit", Value::Array(PhpArray::new()));
    }
    php::arr_mut(settings, "submit")
}

/// The AJAX callback of the triggering element (`#ajax['callback']`): a
/// callable name (`::method`, `Class::method`) or `[class, method]`.
#[must_use]
pub fn triggering_callback(state: &crate::FormState) -> Option<String> {
    let te = state.triggering_element.as_ref()?;
    let ajax = get(te, "#ajax")?.as_array()?;
    let cb = ajax.get("callback")?;
    match cb {
        Value::Array(parts) => {
            let parts: Vec<String> = parts.iter().map(|(_, v)| to_str(v)).collect();
            Some(parts.join("::"))
        }
        v if !php_empty(v) => Some(to_str(v)),
        _ => None,
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::php::arr;

    fn request(uri: &str, query: &[(&str, &str)]) -> FormRequest {
        let mut q = PhpArray::new();
        for (k, v) in query {
            q.insert(*k, Value::str(v));
        }
        FormRequest {
            method: "GET".into(),
            request_uri: uri.into(),
            query: q,
            ..FormRequest::default()
        }
    }

    fn upload_button() -> PhpArray {
        let mut query = PhpArray::new();
        query.insert("element_parents", Value::str("user_picture/widget/0"));
        let mut options = PhpArray::new();
        options.insert("query", Value::Array(query));
        let mut progress = PhpArray::new();
        progress.insert("type", Value::str("throbber"));
        progress.insert("message", Value::Null);
        let mut ajax = PhpArray::new();
        ajax.insert(
            "callback",
            php::list(&["Drupal\\file\\Element\\ManagedFile", "uploadAjaxCallback"]),
        );
        ajax.insert("options", Value::Array(options));
        ajax.insert("wrapper", Value::str("ajax-wrapper"));
        ajax.insert("effect", Value::str("fade"));
        ajax.insert("progress", Value::Array(progress));
        let mut el = PhpArray::new();
        el.insert("#type", Value::str("submit"));
        el.insert("#name", Value::str("user_picture_0_upload_button"));
        el.insert("#value", Value::str("Upload"));
        el.insert("#is_button", Value::Bool(true));
        el.insert("#id", Value::str("edit-user-picture-0-upload-button"));
        el.insert("#ajax", Value::Array(ajax));
        el
    }

    /// PHP's `drupalSettings.ajax` of the user picture upload button
    /// (`parity/journeys/file/ajax.js` on the reference site).
    #[test]
    fn managed_file_upload_button_settings_like_php() {
        let mut el = upload_button();
        pre_render_ajax_form(&mut el, &request("/user/1/edit", &[]));
        let ds = arr(&arr(&el, "#attached"), "drupalSettings");
        let json = rupal_render::php_json::array_to_json(&ds).to_string();
        assert_eq!(
            json,
            r#"{"ajaxTrustedUrl":{"/user/1/edit?element_parents=user_picture/widget/0&ajax_form=1":true},"ajax":{"edit-user-picture-0-upload-button":{"callback":["Drupal\\file\\Element\\ManagedFile","uploadAjaxCallback"],"wrapper":"ajax-wrapper","effect":"fade","progress":{"type":"throbber","message":null},"event":"mousedown","keypress":true,"prevent":"click","url":"/user/1/edit?element_parents=user_picture/widget/0&ajax_form=1","httpMethod":"POST","dialogType":"ajax","submit":{"_triggering_element_name":"user_picture_0_upload_button","_triggering_element_value":"Upload"}}}}"#
        );
        let libs = arr(&arr(&el, "#attached"), "library");
        assert_eq!(libs.len(), 2);
    }

    /// In the AJAX request the current query (`ajax_form`,
    /// `_wrapper_format`) is kept in the URL.
    #[test]
    fn ajax_request_url_keeps_the_current_query() {
        let mut el = upload_button();
        let req = request(
            "/user/1/edit?element_parents=user_picture/widget/0&ajax_form=1&_wrapper_format=drupal_ajax",
            &[
                ("element_parents", "user_picture/widget/0"),
                ("ajax_form", "1"),
                ("_wrapper_format", "drupal_ajax"),
            ],
        );
        pre_render_ajax_form(&mut el, &req);
        let ds = arr(&arr(&el, "#attached"), "drupalSettings");
        assert!(arr(&ds, "ajaxTrustedUrl").contains_key(
            "/user/1/edit?element_parents=user_picture/widget/0&ajax_form=1&_wrapper_format=drupal_ajax"
        ));
    }

    #[test]
    fn trigger_as_and_text_fields() {
        let mut trigger = PhpArray::new();
        trigger.insert("name", Value::str("field_storage_submit"));
        let mut ajax = PhpArray::new();
        ajax.insert("trigger_as", Value::Array(trigger));
        ajax.insert("wrapper", Value::str("field-combined"));
        ajax.insert("event", Value::str("change"));
        let mut el = PhpArray::new();
        el.insert("#type", Value::str("textfield"));
        el.insert("#name", Value::str("x"));
        el.insert("#id", Value::str("edit-x"));
        el.insert("#ajax", Value::Array(ajax));
        pre_render_ajax_form(&mut el, &request("/a", &[]));
        let ds = arr(&arr(&el, "#attached"), "drupalSettings");
        let s = arr(&arr(&ds, "ajax"), "edit-x");
        assert_eq!(s.get("url"), Some(&Value::Null));
        assert_eq!(
            arr(&s, "submit").get("_triggering_element_name"),
            Some(&Value::str("field_storage_submit"))
        );
        assert!(!ds.contains_key("ajaxTrustedUrl"));
        assert_eq!(
            arr(&el, "#attributes").get("data-refocus-blur"),
            Some(&Value::str("true"))
        );
    }

    /// `ViewPreviewForm`'s "Update preview" button: a `Url` object in
    /// `#ajax['url']` is generated and trusted (PHP `instanceof Url`).
    #[test]
    fn url_object_is_generated_and_trusted() {
        let url = rupal_routing::Url::from_route(
            "entity.view.preview_form",
            PhpArray::new(),
            PhpArray::new(),
        );
        let mut ajax = PhpArray::new();
        ajax.insert("url", rupal_theme::values::url_value(&url));
        ajax.insert("wrapper", Value::str("views-preview-wrapper"));
        let mut el = PhpArray::new();
        el.insert("#type", Value::str("submit"));
        el.insert("#name", Value::str("op"));
        el.insert("#id", Value::str("preview-submit"));
        el.insert("#ajax", Value::Array(ajax));
        let generator = crate::builder::BuildUrl(Some(std::sync::Arc::new(|u| {
            matches!(&u.target, rupal_routing::UrlTarget::Route { name, .. } if name == "entity.view.preview_form")
                .then(|| "/admin/structure/views/view/content/preview/page_1".to_owned())
        })));
        pre_render_ajax_form_with(&mut el, &request("/a", &[]), Some(&generator));
        let ds = arr(&arr(&el, "#attached"), "drupalSettings");
        let s = arr(&arr(&ds, "ajax"), "preview-submit");
        assert_eq!(
            s.get("url"),
            Some(&Value::str(
                "/admin/structure/views/view/content/preview/page_1"
            ))
        );
        assert!(
            arr(&ds, "ajaxTrustedUrl")
                .contains_key("/admin/structure/views/view/content/preview/page_1")
        );
        // Without a generator: NULL, as before.
        let mut el2 = el.clone();
        el2.remove("#ajax_processed");
        el2.remove("#attached");
        let mut ajax = PhpArray::new();
        ajax.insert("url", rupal_theme::values::url_value(&url));
        el2.insert("#ajax", Value::Array(ajax));
        pre_render_ajax_form(&mut el2, &request("/a", &[]));
        let s = arr(
            &arr(&arr(&arr(&el2, "#attached"), "drupalSettings"), "ajax"),
            "preview-submit",
        );
        assert_eq!(s.get("url"), Some(&Value::Null));
    }

    fn map(pairs: &[(&str, Value)]) -> PhpArray {
        let mut a = PhpArray::new();
        for (k, v) in pairs {
            a.insert(*k, v.clone());
        }
        a
    }

    /// `addMoreSubmit()` and `deleteSubmit()`: the widget
    /// state's `items_count` follows the buttons, and a removed item leaves
    /// the user input (the next items move up).
    #[test]
    fn add_more_and_delete_change_the_widget_state() {
        let item = |v: &str| Value::Array(map(&[("value", Value::str(v))]));
        let widget = map(&[
            ("#field_name", Value::str("field_notes")),
            ("#field_parents", Value::Array(PhpArray::new())),
            ("#parents", php::list(&["field_notes"])),
            ("#max_delta", Value::Int(2)),
        ]);
        let mut form = map(&[(
            "field_notes",
            Value::Array(map(&[("widget", Value::Array(widget))])),
        )]);
        let mut state = crate::FormState::new();
        state.triggering_element = Some(map(&[(
            "#array_parents",
            php::list(&["field_notes", "widget", "add_more"]),
        )]));
        add_more_submit(&mut form, &mut state).unwrap();
        assert!(state.rebuild);
        assert_eq!(widget_items_count(&state, &[], "field_notes"), Some(3));

        let mut notes = PhpArray::new();
        notes.insert(0, item("a"));
        notes.insert(1, item("b"));
        notes.insert(2, item("c"));
        state.input = Some(map(&[("field_notes", Value::Array(notes))]));
        state.triggering_element = Some(map(&[
            ("#delta", Value::Int(1)),
            (
                "#array_parents",
                php::list(&["field_notes", "widget", "1", "_actions", "delete"]),
            ),
        ]));
        delete_submit(&mut form, &mut state).unwrap();
        assert_eq!(widget_items_count(&state, &[], "field_notes"), Some(1));
        let input = arr(state.input.as_ref().unwrap(), "field_notes");
        let values: Vec<String> = input
            .iter()
            .map(|(_, v)| php::str_of(v.as_array().unwrap(), "value"))
            .collect();
        assert_eq!(values, ["a", "c"]);
    }
}
