//! The client side of Rupal themes: the facts that a render array gives to Drupal's JS through
//! `drupalSettings` become HTML attributes that Rupal's plain JS modules and
//! htmx read.
//!
//! A Rupal theme loads no `drupalSettings`. The form
//! API still attaches its settings to the element that owns them
//! (`#attached['drupalSettings']`); after preprocess, [`enhance`] copies
//! them onto the attributes of the element's own markup:
//!
//! | Setting | Hook | Attributes |
//! |---|---|---|
//! | `ajax[<#id>]` (`#ajax`) | `input`, `select`, `textarea` | `hx-post`/`hx-get`, `hx-trigger`, `hx-target`, `hx-swap`, `hx-vals`, `data-r-ajax-progress` |
//! | `tableDrag[<table id>]` (`#tabledrag`) | `table`, `field_ui_table` | `data-r-tabledrag` (JSON of the groups) |
//! | `machineName[<source selector>]` | `input` | `data-r-machine-name` (JSON, with `source`) |
//! | `password` (`password_confirm`) | `form_element` | `data-r-password` (JSON of the texts) |
//!
//! `#states` (`data-drupal-states`) and autocomplete
//! (`data-autocomplete-path`) are attributes already.

use rupal_php_compat::{PhpArray, Value};
use rupal_render::php_json::value_to_json;

use crate::values::{attribute_array, attribute_value};

/// The query parameter and value that select the AJAX main content
/// renderer (`MainContentViewSubscriber::WRAPPER_FORMAT`).
const WRAPPER_FORMAT: &str = "_wrapper_format";

fn text(v: &Value) -> String {
    match v {
        Value::String(s) => String::from_utf8_lossy(s).into_owned(),
        Value::Int(i) => i.to_string(),
        Value::Float(f) => f.to_string(),
        Value::Bool(true) => "1".to_owned(),
        _ => String::new(),
    }
}

fn settings<'a>(el: &'a PhpArray, key: &str) -> Option<&'a PhpArray> {
    el.get("#attached")?
        .as_array()?
        .get("drupalSettings")?
        .as_array()?
        .get(key)?
        .as_array()
}

/// The htmx swap style of a Drupal insert method (`#ajax['method']`).
#[must_use]
pub fn swap_style(method: Option<&str>) -> &'static str {
    match method {
        Some("html") => "innerHTML",
        Some("append") => "beforeend",
        Some("prepend") => "afterbegin",
        Some("before") => "beforebegin",
        Some("after") => "afterend",
        // `replaceWith` (the default) and unknown jQuery methods.
        _ => "outerHTML",
    }
}

/// The htmx trigger of a Drupal AJAX event (`#ajax['event']`). Buttons
/// use `mousedown` in Drupal (to run before a `blur`); htmx listens to
/// `click`, which a keyboard activation fires too.
fn trigger(event: &str, ty: &str) -> String {
    match event {
        "mousedown" | "click" => "click".to_owned(),
        // A text field's `blur`: only when the value changed.
        "blur"
            if matches!(
                ty,
                "text" | "number" | "tel" | "email" | "password" | "search"
            ) =>
        {
            "change".to_owned()
        }
        "keyup" => "keyup changed delay:500ms".to_owned(),
        other => other.to_owned(),
    }
}

/// The URL of an AJAX request with its wrapper format
/// (`Drupal.ajax`: `_wrapper_format=drupal_<dialogType>`).
fn with_wrapper_format(url: &str, dialog_type: &str, renderer: Option<&str>) -> String {
    if url.contains(&format!("{WRAPPER_FORMAT}=")) {
        return url.to_owned();
    }
    let mut format = format!("drupal_{dialog_type}");
    if let Some(r) = renderer.filter(|r| !r.is_empty()) {
        format.push('.');
        format.push_str(r);
    }
    let sep = if url.contains('?') { '&' } else { '?' };
    format!("{url}{sep}{WRAPPER_FORMAT}={format}")
}

/// The htmx attributes of an element with processed `#ajax` settings
/// (`drupalSettings.ajax[<id>]`): the request goes to the same server
/// pipeline as Drupal's AJAX (the form is rebuilt, the callback runs), and
/// the response is HTML (`rupal_page::htmx`).
#[must_use]
pub fn ajax_attributes(settings: &PhpArray, input_type: &str) -> Vec<(&'static str, String)> {
    let mut out: Vec<(&'static str, String)> = Vec::new();
    let Some(url) = settings.get("url").map(text).filter(|u| !u.is_empty()) else {
        return out;
    };
    let dialog_type = settings
        .get("dialogType")
        .map(text)
        .filter(|d| !d.is_empty())
        .unwrap_or_else(|| "ajax".to_owned());
    let renderer = settings.get("dialogRenderer").map(text);
    let url = with_wrapper_format(&url, &dialog_type, renderer.as_deref());
    let get = settings
        .get("httpMethod")
        .map(text)
        .is_some_and(|m| m.eq_ignore_ascii_case("GET"));
    out.push((if get { "hx-get" } else { "hx-post" }, url));
    let event = settings.get("event").map(text).unwrap_or_default();
    if !event.is_empty() {
        out.push(("hx-trigger", trigger(&event, input_type)));
    }
    match settings.get("wrapper").map(text).filter(|w| !w.is_empty()) {
        Some(wrapper) => {
            out.push(("hx-target", format!("#{wrapper}")));
            let method = settings.get("method").map(text);
            out.push(("hx-swap", swap_style(method.as_deref()).to_owned()));
        }
        // No wrapper: the commands of the response name their selectors
        // (out-of-band swaps only).
        None => out.push(("hx-swap", "none".to_owned())),
    }
    let mut vals = serde_json::Map::new();
    vals.insert("_drupal_ajax".into(), serde_json::Value::String("1".into()));
    if let Some(Value::Array(submit)) = settings.get("submit") {
        for (k, v) in submit.iter() {
            let k = String::from_utf8_lossy(&k.to_php_string()).into_owned();
            let v = match plain(value_to_json(v)) {
                serde_json::Value::String(s) => serde_json::Value::String(s),
                serde_json::Value::Number(n) => serde_json::Value::String(n.to_string()),
                other => other,
            };
            vals.insert(k, v);
        }
    }
    if let Some(Value::Array(dialog)) = settings.get("dialog") {
        vals.insert(
            "dialogOptions".into(),
            plain(value_to_json(&Value::Array(dialog.clone()))),
        );
    }
    out.push(("hx-vals", serde_json::Value::Object(vals).to_string()));
    let progress = settings
        .get("progress")
        .and_then(Value::as_array)
        .and_then(|p| p.get("type"))
        .map(text)
        .unwrap_or_else(|| "throbber".to_owned());
    out.push(("data-r-ajax-progress", progress));
    if let Some(message) = settings
        .get("progress")
        .and_then(Value::as_array)
        .and_then(|p| p.get("message"))
        .map(text)
        .filter(|m| !m.is_empty())
    {
        out.push(("data-r-ajax-message", message));
    }
    out
}

fn set_attributes(variables: &mut PhpArray, key: &str, attrs: Vec<(&'static str, String)>) {
    if attrs.is_empty() {
        return;
    }
    let mut a = variables
        .get(key)
        .and_then(attribute_array)
        .unwrap_or_default();
    for (name, value) in attrs {
        a.insert(name, Value::str(&value));
    }
    variables.insert(key, attribute_value(a));
}

/// JSON for the client: markup objects (`{"__markup": ...}`, translated
/// strings) become their string.
fn plain(v: serde_json::Value) -> serde_json::Value {
    match v {
        serde_json::Value::Object(mut o) => {
            if o.len() == 1
                && let Some(serde_json::Value::String(s)) = o.get("__markup")
            {
                return serde_json::Value::String(s.clone());
            }
            for (_, x) in o.iter_mut() {
                *x = plain(std::mem::take(x));
            }
            serde_json::Value::Object(o)
        }
        serde_json::Value::Array(a) => serde_json::Value::Array(a.into_iter().map(plain).collect()),
        other => other,
    }
}

fn json(v: &Value) -> String {
    plain(value_to_json(v)).to_string()
}

/// Rupal's settings icon (a cog: teeth as a dashed ring) for image buttons
/// whose `#src` is one of Drupal's icons, or this icon itself (Field UI's
/// settings button without the `drupal-themes` feature): a data URI, so the browser requests nothing.
pub const IMAGE_BUTTON_ICON: &str = "data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 16 16' fill='none' stroke='%23545560'%3E%3Ccircle cx='8' cy='8' r='5.75' stroke-width='2.5' stroke-dasharray='2.26 2.26'/%3E%3Ccircle cx='8' cy='8' r='4' stroke-width='1.5'/%3E%3Ccircle cx='8' cy='8' r='1.5' stroke-width='1.5'/%3E%3C/svg%3E";

/// Adds the client attributes of the render element of `hook` to its
/// variables (after preprocess, before the template). Only Rupal themes
/// call this.
pub fn enhance(hook: &str, el: &PhpArray, variables: &mut PhpArray) {
    let base = hook.split("__").next().unwrap_or(hook);
    let id = el.get("#id").map(text).unwrap_or_default();
    match base {
        "input" | "select" | "textarea" => {
            let mut attrs = Vec::new();
            if let Some(ajax) = settings(el, "ajax")
                && !id.is_empty()
                && let Some(Value::Array(s)) = ajax.get(id.as_str())
            {
                let ty = el
                    .get("#attributes")
                    .and_then(Value::as_array)
                    .and_then(|a| a.get("type"))
                    .map(text)
                    .unwrap_or_else(|| base.to_owned());
                attrs.extend(ajax_attributes(s, &ty));
            }
            if let Some(machine) = settings(el, "machineName")
                && let Some((source, Value::Array(s))) = machine.iter().next()
            {
                let mut s = s.clone();
                s.insert(
                    "source",
                    Value::str(&String::from_utf8_lossy(&source.to_php_string())),
                );
                attrs.push(("data-r-machine-name", json(&Value::Array(s))));
            }
            // An image button with one of Drupal's icons below `core/`
            // (Field UI's settings cog): a Rupal theme loads no Drupal file,
            // so the button shows Rupal's own drawing.
            if let Some(src) = el.get("#src").map(text)
                && (src.trim_start_matches('/').starts_with("core/") || src == IMAGE_BUTTON_ICON)
            {
                attrs.push(("src", IMAGE_BUTTON_ICON.to_owned()));
            }
            set_attributes(variables, "attributes", attrs);
        }
        "table" | "field_ui_table" => {
            let table_id = variables
                .get("attributes")
                .and_then(attribute_array)
                .and_then(|a| a.get("id").map(text));
            if let Some(drag) = settings(el, "tableDrag")
                && let Some(table_id) = table_id
                && let Some(groups) = drag.get(table_id.as_str())
            {
                set_attributes(
                    variables,
                    "attributes",
                    vec![("data-r-tabledrag", json(groups))],
                );
            }
        }
        "form_element" => {
            let ty = el.get("#type").map(text).unwrap_or_default();
            if ty == "password_confirm"
                && let Some(password) = settings(el, "password")
            {
                set_attributes(
                    variables,
                    "attributes",
                    vec![("data-r-password", json(&Value::Array(password.clone())))],
                );
            }
        }
        _ => {}
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn arr(pairs: &[(&str, Value)]) -> PhpArray {
        let mut a = PhpArray::new();
        for (k, v) in pairs {
            a.insert(*k, v.clone());
        }
        a
    }

    #[test]
    fn ajax_settings_become_htmx_attributes() {
        let submit = arr(&[
            (
                "_triggering_element_name",
                Value::str("field_notes_add_more"),
            ),
            ("_triggering_element_value", Value::str("Add another item")),
        ]);
        let s = arr(&[
            ("callback", Value::str("::addMoreAjax")),
            ("wrapper", Value::str("field-notes-add-more-wrapper")),
            ("effect", Value::str("fade")),
            ("event", Value::str("mousedown")),
            ("url", Value::str("/node/add/article?ajax_form=1")),
            ("dialogType", Value::str("ajax")),
            ("submit", Value::Array(submit)),
        ]);
        let a = ajax_attributes(&s, "submit");
        let get = |n: &str| a.iter().find(|(k, _)| *k == n).map(|(_, v)| v.clone());
        assert_eq!(
            get("hx-post").unwrap(),
            "/node/add/article?ajax_form=1&_wrapper_format=drupal_ajax"
        );
        assert_eq!(get("hx-trigger").unwrap(), "click");
        assert_eq!(get("hx-target").unwrap(), "#field-notes-add-more-wrapper");
        assert_eq!(get("hx-swap").unwrap(), "outerHTML");
        assert_eq!(
            get("hx-vals").unwrap(),
            r#"{"_drupal_ajax":"1","_triggering_element_name":"field_notes_add_more","_triggering_element_value":"Add another item"}"#
        );
        assert_eq!(get("data-r-ajax-progress").unwrap(), "throbber");
    }

    #[test]
    fn no_url_no_attributes_and_methods_map_to_swaps() {
        assert!(ajax_attributes(&PhpArray::new(), "submit").is_empty());
        assert_eq!(swap_style(Some("append")), "beforeend");
        assert_eq!(swap_style(None), "outerHTML");
        assert_eq!(
            with_wrapper_format("/a?x=1", "dialog", Some("off_canvas")),
            "/a?x=1&_wrapper_format=drupal_dialog.off_canvas"
        );
    }

    #[test]
    fn tabledrag_and_machine_name_settings_become_data_attributes() {
        let mut group = PhpArray::new();
        group.insert(
            0,
            Value::Array(arr(&[
                ("target", Value::str("weight")),
                ("action", Value::str("order")),
            ])),
        );
        let mut table = PhpArray::new();
        table.insert("weight", Value::Array(group));
        let mut drag = PhpArray::new();
        drag.insert("blocks", Value::Array(table));
        let ds = arr(&[("tableDrag", Value::Array(drag))]);
        let el = arr(&[(
            "#attached",
            Value::Array(arr(&[("drupalSettings", Value::Array(ds))])),
        )]);
        let mut vars = arr(&[(
            "attributes",
            attribute_value(arr(&[("id", Value::str("blocks"))])),
        )]);
        enhance("table", &el, &mut vars);
        let attrs = attribute_array(vars.get("attributes").unwrap()).unwrap();
        assert_eq!(
            text(attrs.get("data-r-tabledrag").unwrap()),
            r#"{"weight":[{"target":"weight","action":"order"}]}"#
        );

        let machine = arr(&[(
            "#edit-label",
            Value::Array(arr(&[("target", Value::str("#edit-id"))])),
        )]);
        let el = arr(&[
            ("#id", Value::str("edit-id")),
            (
                "#attached",
                Value::Array(arr(&[(
                    "drupalSettings",
                    Value::Array(arr(&[("machineName", Value::Array(machine))])),
                )])),
            ),
        ]);
        let mut vars = PhpArray::new();
        enhance("input__textfield", &el, &mut vars);
        let attrs = attribute_array(vars.get("attributes").unwrap()).unwrap();
        assert_eq!(
            text(attrs.get("data-r-machine-name").unwrap()),
            r##"{"target":"#edit-id","source":"#edit-label"}"##
        );
    }

    #[test]
    fn field_ui_table_gets_tabledrag_and_core_icons_are_replaced() {
        let mut table = PhpArray::new();
        table.insert("field-weight", Value::Array(PhpArray::new()));
        let mut drag = PhpArray::new();
        drag.insert("field-display-overview", Value::Array(table));
        let el = arr(&[(
            "#attached",
            Value::Array(arr(&[(
                "drupalSettings",
                Value::Array(arr(&[("tableDrag", Value::Array(drag))])),
            )])),
        )]);
        let mut vars = arr(&[(
            "attributes",
            attribute_value(arr(&[("id", Value::str("field-display-overview"))])),
        )]);
        enhance("field_ui_table", &el, &mut vars);
        let attrs = attribute_array(vars.get("attributes").unwrap()).unwrap();
        assert!(attrs.get("data-r-tabledrag").is_some());

        let el = arr(&[("#src", Value::str("core/misc/icons/787878/cog.svg"))]);
        let mut vars = arr(&[(
            "attributes",
            attribute_value(arr(&[(
                "src",
                Value::str("/core/misc/icons/787878/cog.svg"),
            )])),
        )]);
        enhance("input__image_button", &el, &mut vars);
        let attrs = attribute_array(vars.get("attributes").unwrap()).unwrap();
        assert!(text(attrs.get("src").unwrap()).starts_with("data:image/svg+xml,"));
    }
}
