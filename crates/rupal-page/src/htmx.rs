//! The AJAX response of a Rupal theme as HTML for htmx.
//!
//! The server side of an AJAX request does not change: the form is rebuilt,
//! the `#ajax` callback runs, controllers return an [`AjaxResponse`]. A
//! request from htmx (`HX-Request: true`) gets HTML instead of Drupal's JSON
//! command list:
//!
//! - the content of the inserts without a selector is the main content,
//!   which htmx swaps into the requesting element's `hx-target` with its
//!   `hx-swap` (from `#ajax['wrapper']` and `#ajax['method']`, see
//!   `rupal_theme::client`); the status messages that `AjaxRenderer` prepends
//!   come first, marked `data-r-ajax-messages`;
//! - every other command is an out-of-band swap: a `<template>` with
//!   `hx-swap-oob="<style>:<selector>"`. Inserts with a selector, `remove`,
//!   dialogs, the form build ID, messages, focus and module commands use the
//!   swap styles `r-*` of the theme's htmx extension `rupal`
//!   (`themes/rupal_base/files/js/ajax.js`), so content of any kind (table
//!   rows too) keeps its markup;
//! - `redirect` is the `HX-Redirect` header.
//!
//! Asset commands (`settings`, `add_css`, `add_js`) are not sent: a Rupal
//! theme loads only its own CSS and JS, which the page has already.

use rupal_component::html::escape;
use rupal_php_compat::{PhpArray, Value};
use rupal_render::ajax::{AjaxCommand, AjaxResponse, InsertMethod};

use crate::context::php_text;

/// The request header that htmx sends with each request.
pub const REQUEST_HEADER: &str = "HX-Request";

/// Whether a request comes from htmx.
#[must_use]
pub fn is_htmx(headers: &[(String, String)]) -> bool {
    headers
        .iter()
        .any(|(k, v)| k.eq_ignore_ascii_case(REQUEST_HEADER) && v == "true")
}

/// An HTML response for htmx.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HtmxResponse {
    /// The body: main content, then the out-of-band templates.
    pub body: String,
    /// Response headers (`HX-Redirect`).
    pub headers: Vec<(String, String)>,
}

fn method_style(method: InsertMethod) -> &'static str {
    match method {
        InsertMethod::Default | InsertMethod::ReplaceWith => "r-replace",
        InsertMethod::Html => "r-html",
        InsertMethod::Before => "r-before",
        InsertMethod::After => "r-after",
        InsertMethod::Append => "r-append",
        InsertMethod::Prepend => "r-prepend",
    }
}

fn oob(out: &mut String, style: &str, selector: &str, attrs: &[(&str, String)], content: &str) {
    out.push_str("<template hx-swap-oob=\"");
    out.push_str(&escape(&format!("{style}:{selector}")));
    out.push('"');
    for (name, value) in attrs {
        out.push(' ');
        out.push_str(name);
        out.push_str("=\"");
        out.push_str(&escape(value));
        out.push('"');
    }
    out.push('>');
    out.push_str(content);
    out.push_str("</template>\n");
}

fn json(v: &Value) -> String {
    rupal_render::php_json::value_to_json(v).to_string()
}

/// The dialog of an `openDialog` command (`<dialog>`), opened by the
/// `r-dialog` swap: modal (`showModal()`), non-modal or off-canvas.
fn dialog_markup(selector: &str, data: &str, options: &PhpArray, off_canvas: bool) -> String {
    let id = selector.trim_start_matches('#');
    let title = options.get("title").map(php_text).unwrap_or_default();
    let modal = options
        .get("modal")
        .is_some_and(|v| !rupal_render::markup::php_empty(v));
    let kind = if off_canvas {
        "off-canvas"
    } else if modal {
        "modal"
    } else {
        "dialog"
    };
    let width = options
        .get("width")
        .map(php_text)
        .filter(|w| !w.is_empty() && w != "auto");
    let style = width.map_or_else(String::new, |w| {
        let w = if w.chars().all(|c| c.is_ascii_digit()) {
            format!("{w}px")
        } else {
            w
        };
        format!(" style=\"--r-dialog-width: {}\"", escape(&w))
    });
    format!(
        "<dialog id=\"{id}\" class=\"r-dialog r-dialog--{kind}\" data-r-dialog=\"{kind}\" aria-labelledby=\"{id}-title\"{style}>\
<div class=\"r-dialog__header\"><h2 id=\"{id}-title\" class=\"r-dialog__title\">{title}</h2>\
<button type=\"button\" class=\"r-dialog__close\" data-r-dialog-close>\
<span class=\"r-visually-hidden\">{close}</span><span aria-hidden=\"true\">\u{00d7}</span></button></div>\
<div class=\"r-dialog__content\">{data}</div></dialog>",
        id = escape(id),
        title = escape(&title),
        close = escape(&rupal_string_translation::translate("Close", "")),
    )
}

/// The HTML of `response` for htmx.
#[must_use]
pub fn render(response: &AjaxResponse) -> HtmxResponse {
    let mut main = String::new();
    let mut messages = String::new();
    let mut oobs = String::new();
    let mut headers: Vec<(String, String)> = Vec::new();
    for command in response.commands() {
        match command {
            AjaxCommand::Insert {
                method,
                selector: None,
                data,
                ..
            } => match method {
                // AjaxRenderer: the status messages after the content.
                InsertMethod::Prepend | InsertMethod::Before if !main.is_empty() => {
                    if !data.trim().is_empty() {
                        messages.push_str(data);
                    }
                }
                _ => main.push_str(data),
            },
            AjaxCommand::Insert {
                method,
                selector: Some(selector),
                data,
                ..
            } => oob(&mut oobs, method_style(*method), selector, &[], data),
            AjaxCommand::Remove { selector } => oob(&mut oobs, "delete", selector, &[], ""),
            AjaxCommand::Redirect { url } => headers.push(("HX-Redirect".into(), url.clone())),
            AjaxCommand::OpenDialog {
                selector,
                data,
                dialog_options,
                off_canvas,
                ..
            } => oob(
                &mut oobs,
                "r-dialog",
                "body",
                &[],
                &dialog_markup(selector, data, dialog_options, *off_canvas),
            ),
            AjaxCommand::CloseDialog { selector, persist } => oob(
                &mut oobs,
                "r-dialog-close",
                selector,
                &[("data-persist", if *persist { "1" } else { "0" }.into())],
                "",
            ),
            AjaxCommand::SetDialogOption {
                selector,
                option_name,
                option_value,
            } => {
                if option_name == "title" {
                    oob(
                        &mut oobs,
                        "r-dialog-title",
                        selector,
                        &[],
                        &escape(&php_text(option_value)),
                    );
                }
            }
            AjaxCommand::UpdateBuildId { old, new } => oob(
                &mut oobs,
                "r-value",
                &format!("input[name=\"form_build_id\"][value=\"{old}\"]"),
                &[],
                &escape(new),
            ),
            AjaxCommand::Message {
                message,
                wrapper_query_selector,
                options,
                clear_previous,
            } => {
                let ty = options
                    .get("type")
                    .map(php_text)
                    .filter(|t| !t.is_empty())
                    .unwrap_or_else(|| "status".into());
                oob(
                    &mut oobs,
                    "r-message",
                    wrapper_query_selector.as_deref().unwrap_or("body"),
                    &[
                        ("data-type", ty),
                        ("data-clear", if *clear_previous { "1" } else { "0" }.into()),
                    ],
                    message,
                );
            }
            AjaxCommand::Announce { text, priority } => oob(
                &mut oobs,
                "r-announce",
                "body",
                &[(
                    "data-priority",
                    priority.clone().unwrap_or_else(|| "polite".into()),
                )],
                &escape(text),
            ),
            AjaxCommand::Alert { text } => {
                oob(&mut oobs, "r-announce", "body", &[], &escape(text));
            }
            AjaxCommand::FocusFirst { selector } => {
                oob(&mut oobs, "r-focus-first", selector, &[], "");
            }
            AjaxCommand::ScrollTop { selector } => {
                oob(&mut oobs, "r-scroll-top", selector, &[], "");
            }
            AjaxCommand::Changed { selector, asterisk } => oob(
                &mut oobs,
                "r-changed",
                selector,
                &[("data-asterisk", asterisk.clone())],
                "",
            ),
            AjaxCommand::Invoke {
                selector,
                method,
                args,
            } => oob(
                &mut oobs,
                "r-invoke",
                selector,
                &[
                    ("data-method", method.clone()),
                    ("data-args", json(&Value::Array(args.clone()))),
                ],
                "",
            ),
            AjaxCommand::Css { selector, argument } => oob(
                &mut oobs,
                "r-css",
                selector,
                &[("data-css", json(&Value::Array(argument.clone())))],
                "",
            ),
            AjaxCommand::Base { command, data } => oob(
                &mut oobs,
                "r-command",
                "body",
                &[("data-command", command.clone())],
                &escape(&json(data)),
            ),
            AjaxCommand::Custom { command, fields } => oob(
                &mut oobs,
                "r-command",
                "body",
                &[("data-command", command.clone())],
                &escape(&json(&Value::Array(fields.clone()))),
            ),
            // Drupal's assets and settings: a Rupal theme has its own;
            // table stripes are CSS.
            AjaxCommand::Settings { .. }
            | AjaxCommand::AddCss { .. }
            | AjaxCommand::AddJs { .. }
            | AjaxCommand::Data { .. }
            | AjaxCommand::Restripe { .. }
            | AjaxCommand::TabledragWarning { .. } => {}
        }
    }
    let mut body = String::new();
    if !messages.is_empty() {
        body.push_str("<div class=\"r-ajax-messages\" data-r-ajax-messages>");
        body.push_str(&messages);
        body.push_str("</div>\n");
    }
    body.push_str(&main);
    if !main.is_empty() && !main.ends_with('\n') {
        body.push('\n');
    }
    body.push_str(&oobs);
    HtmxResponse { body, headers }
}

/// The headers of every htmx response.
#[must_use]
pub fn headers() -> [(&'static str, &'static str); 2] {
    [
        ("Content-Type", "text/html; charset=utf-8"),
        // The same URL answers a page and a fragment.
        ("Vary", "HX-Request"),
    ]
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn main_content_messages_and_out_of_band_commands() {
        let mut r = AjaxResponse::new();
        r.add_command(AjaxCommand::replace(None, "<div id=\"w\">new</div>"), false);
        r.add_command(
            AjaxCommand::Insert {
                method: InsertMethod::Prepend,
                selector: None,
                data: "<div class=\"msg\">Saved</div>".into(),
                settings: None,
            },
            false,
        );
        r.add_command(
            AjaxCommand::UpdateBuildId {
                old: "form-a".into(),
                new: "form-b".into(),
            },
            false,
        );
        r.add_command(
            AjaxCommand::Insert {
                method: InsertMethod::Append,
                selector: Some("#table tbody".into()),
                data: "<tr><td>x</td></tr>".into(),
                settings: None,
            },
            false,
        );
        r.add_command(
            AjaxCommand::Redirect {
                url: "/admin".into(),
            },
            false,
        );
        let h = render(&r);
        assert_eq!(
            h.body,
            "<div class=\"r-ajax-messages\" data-r-ajax-messages><div class=\"msg\">Saved</div></div>\n\
<div id=\"w\">new</div>\n\
<template hx-swap-oob=\"r-value:input[name=&quot;form_build_id&quot;][value=&quot;form-a&quot;]\">form-b</template>\n\
<template hx-swap-oob=\"r-append:#table tbody\"><tr><td>x</td></tr></template>\n"
        );
        assert_eq!(h.headers, [("HX-Redirect".to_owned(), "/admin".to_owned())]);
    }

    #[test]
    fn dialogs_are_dialog_elements() {
        let mut options = PhpArray::new();
        options.insert("title", Value::str("Add fields"));
        options.insert("modal", Value::Bool(true));
        options.insert("width", Value::str("75%"));
        let mut r = AjaxResponse::new();
        r.add_command(
            AjaxCommand::OpenDialog {
                selector: "#drupal-modal".into(),
                settings: None,
                data: "<form></form>".into(),
                dialog_options: options,
                off_canvas: false,
            },
            false,
        );
        let body = render(&r).body;
        assert!(body.starts_with("<template hx-swap-oob=\"r-dialog:body\"><dialog id=\"drupal-modal\" class=\"r-dialog r-dialog--modal\" data-r-dialog=\"modal\" aria-labelledby=\"drupal-modal-title\" style=\"--r-dialog-width: 75%\">"));
        assert!(
            body.contains(
                "<h2 id=\"drupal-modal-title\" class=\"r-dialog__title\">Add fields</h2>"
            )
        );
        assert!(is_htmx(&[("hx-request".into(), "true".into())]));
        assert!(!is_htmx(&[]));
    }
}
