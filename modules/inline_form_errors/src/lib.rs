//! Rupal port of the Drupal core module `inline_form_errors` (Drupal
//! 12.0.0-rc1, `docs/guides/modules/inline_form_errors.md`):
//!
//! - `FormErrorHandler::displayErrorMessages()` as the module's
//!   [`rupal_form::error_handler::DisplayErrorMessages`] implementation (PHP:
//!   `InlineFormErrorsServiceProvider` replaces the `form_error_handler`
//!   class): one error summary message with a link to each visible,
//!   titled element with an ID, the other errors as plain messages;
//! - `RenderElementHelper::processElement()`: a form with
//!   `#disable_inline_form_errors` gets `#error_no_message` on its elements
//!   and the core messages;
//! - `InlineFormErrorsThemeHooks::preprocess*()`: the `errors` variable of
//!   `form_element`, `details`, `fieldset` and `datetime_wrapper`, printed by
//!   Rupal's templates (`themes/rupal_base`);
//! - `InlineFormErrorsHooks::help()`.
//!
//! The summary markup is built here, not by an `inline_form_errors_summary`
//! template: Rupal's form validation is synchronous and has no renderer.
//! It is the markup PHP prints with its default admin theme.

rupal_hook::module!("inline_form_errors");

use rupal_form::error_handler::{DisplayErrorMessages, FormErrorArgs, is_visible_element};
use rupal_form::php;
use rupal_page::help::{Help, HelpArgs, HelpOutput};
use rupal_page::hooks::{PreprocessRegistration, RegisterPreprocess};
use rupal_php_compat::{PhpArray, Value};
use rupal_render::markup::{markup_value, php_empty, value_as_markup};
use rupal_theme::hook_theme::ExtensionTheme;

/// A public item that keeps this crate linked (`link_modules!`).
pub const MODULE: &str = "inline_form_errors";

/// The theme hooks whose preprocess sets `errors`.
const PREPROCESSED: [&str; 4] = ["form_element", "details", "fieldset", "datetime_wrapper"];

rupal_theme::register_extension_theme!(module "inline_form_errors", registration);

/// What the module adds to the theme registry: its preprocess hooks.
#[must_use]
pub fn registration() -> ExtensionTheme {
    ExtensionTheme {
        hooks: Vec::new(),
        preprocess: PREPROCESSED
            .iter()
            .map(|h| format!("preprocess_{h}"))
            .collect(),
        registry_alter: None,
    }
}

/// `InlineFormErrorsThemeHooks::setErrors()`.
fn set_errors(v: &mut PhpArray) {
    let errors = match v.get("element") {
        Some(Value::Array(el)) => {
            let errors = el.get("#errors").filter(|e| !php_empty(e)).cloned();
            let suppressed = el.get("#error_no_message").is_some_and(|e| !php_empty(e));
            errors.filter(|_| !suppressed)
        }
        _ => None,
    };
    if let Some(errors) = errors {
        v.insert("errors", errors);
    }
}

/// Registers `inline_form_errors_preprocess_<hook>`.
#[rupal_hook::hook(RegisterPreprocess)]
pub fn register_preprocess(args: &mut PreprocessRegistration<'_>) {
    for hook in PREPROCESSED {
        args.registry
            .register(format!("inline_form_errors_preprocess_{hook}"), |v, _| {
                set_errors(v);
            });
    }
}

/// `FormElementHelper::getElementByName()`: the first element (depth first)
/// whose `#parents` imploded with `][` is `name`.
#[must_use]
pub fn element_by_name<'a>(name: &str, form: &'a PhpArray) -> Option<&'a PhpArray> {
    for key in php::children(form, false) {
        let Some(Value::Array(child)) = form.get(key) else {
            continue;
        };
        let parents: Vec<String> = php::arr(child, "#parents")
            .iter()
            .map(|(_, v)| rupal_page::context::php_text(v))
            .collect();
        if child.contains_key("#parents") && parents.join("][") == name {
            return Some(child);
        }
        if let Some(found) = element_by_name(name, child) {
            return Some(found);
        }
    }
    None
}

/// `FormElementHelper::getElementTitle()`: `#title`, or the first title of
/// the children.
#[must_use]
pub fn element_title(element: &PhpArray) -> Value {
    if let Some(title) = element.get("#title") {
        return title.clone();
    }
    for key in php::children(element, false) {
        if let Some(Value::Array(child)) = element.get(key) {
            let title = element_title(child);
            if !php_empty(&title) {
                return title;
            }
        }
    }
    Value::str("")
}

/// The HTML of a link text: markup as it is, other values escaped.
fn link_text(title: &Value) -> String {
    match value_as_markup(title) {
        Some(m) => m.to_owned(),
        None => rupal_component::html::escape(&rupal_page::context::php_text(title)),
    }
}

/// The error summary (`inline_form_errors_summary` with PHP's default admin
/// theme): `<span>N errors have been found:</span>` and a comma list of
/// links `(text HTML, element ID)`.
#[must_use]
pub fn summary_markup(links: &[(String, String)]) -> String {
    let count = links.len();
    let heading = rupal_string_translation::format_plural(
        count as f64,
        "<span>@count error has been found:</span>",
        "<span>@count errors have been found:</span>",
        "",
        None,
    )
    .replace("@count", &count.to_string());
    let mut out = heading;
    out.push_str(
        "<div class=\"item-list--comma-list item-list\"><ul class=\"item-list__comma-list\">",
    );
    for (text, id) in links {
        out.push_str(&format!(
            "<li><a href=\"#{}\">{text}</a></li>",
            rupal_component::html::escape(id)
        ));
    }
    out.push_str("</ul></div>");
    out
}

/// `RenderElementHelper::processElement()` for every element with a
/// `#type` of a form with `#disable_inline_form_errors`.
fn mark_error_no_message(elements: &mut PhpArray) {
    for key in php::children(elements, false) {
        if let Some(Value::Array(child)) = elements.get_mut(key) {
            if child.contains_key("#type") {
                child.insert("#error_no_message", Value::Bool(true));
            }
            mark_error_no_message(child);
        }
    }
}

/// `FormErrorHandler::displayErrorMessages()` of inline_form_errors.
#[rupal_hook::hook(DisplayErrorMessages)]
pub fn display_error_messages(args: &mut FormErrorArgs<'_>) {
    if args
        .form
        .get("#disable_inline_form_errors")
        .is_some_and(|v| !php_empty(v))
    {
        args.form.insert("#error_no_message", Value::Bool(true));
        mark_error_no_message(args.form);
        rupal_form::error_handler::display_error_messages(args.ctx, args.state);
        return;
    }
    let mut links: Vec<(String, String)> = Vec::new();
    let mut messages: Vec<Value> = Vec::new();
    for (name, error) in &args.state.errors {
        let empty = PhpArray::new();
        let element = element_by_name(name, args.form).unwrap_or(&empty);
        let title = element_title(element);
        let visible = is_visible_element(element);
        let id = element
            .get("#id")
            .filter(|v| !php_empty(v))
            .map(rupal_page::context::php_text);
        if element
            .get("#error_no_message")
            .is_some_and(|v| !php_empty(v))
        {
            continue;
        }
        match id {
            Some(id) if visible && !php_empty(&title) => links.push((link_text(&title), id)),
            _ => messages.push(error.clone()),
        }
    }
    for message in messages {
        args.ctx.messenger.add_message(message, "error");
    }
    if !links.is_empty() {
        args.ctx
            .messenger
            .add_message(markup_value(&summary_markup(&links)), "error");
    }
}

/// `InlineFormErrorsHooks::help()`.
#[rupal_hook::hook(Help)]
pub fn help(args: &mut HelpArgs<'_>) -> HelpOutput {
    use rupal_page::help::t;
    Ok(match args.route_name {
        "help.page.inline_form_errors" => {
            let mut o = format!("<h2>{}</h2>", t("About", &[]));
            o.push_str(&format!("<p>{}</p>", t(
                "The Inline Form Errors module makes it easier for users to identify which errors need to be resolved by providing a summary of all errors and by placing the individual error messages next to the form elements themselves. For more information, see the <a href=\":inline_form_error\">online documentation for the Inline Form Errors module</a>.",
                &[(":inline_form_error", Value::str("https://www.drupal.org/docs/8/core/modules/inline-form-errors"))],
            )));
            o.push_str(&format!("<h2>{}</h2>", t("Uses", &[])));
            o.push_str("<dl>");
            o.push_str(&format!("<dt>{}</dt>", t("Displaying error messages", &[])));
            o.push_str(&format!("<dd>{}</dd>", t(
                "When a form is not filled in correctly (for example, if a required field is left blank), a warning message is displayed at the top of the form. This message links to the affected form elements, and individual error messages are displayed next to each form element.",
                &[],
            )));
            o.push_str(&format!(
                "<dt>{}</dt>",
                t(
                    "Displaying error messages in browsers with HTML5 form validation",
                    &[]
                )
            ));
            o.push_str(&format!("<dd>{}</dd>", t(
                "In browsers that support HTML5 form validation, users will first see the error messages generated by their browser. In this case, the inline form error messages are only displayed after the HTML5 validation errors have been resolved.",
                &[],
            )));
            Some(o)
        }
        _ => None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use rupal_php_compat::ArrayKey;

    fn el(pairs: &[(&str, Value)]) -> PhpArray {
        let mut a = PhpArray::new();
        for (k, v) in pairs {
            a.insert(ArrayKey::php(k.as_bytes()), v.clone());
        }
        a
    }

    fn parents(p: &[&str]) -> Value {
        let mut a = PhpArray::new();
        for s in p {
            a.push(Value::str(s));
        }
        Value::Array(a)
    }

    #[test]
    fn summary_is_php_markup() {
        assert_eq!(
            summary_markup(&[("Title".into(), "edit-title-0-value".into())]),
            "<span>1 error has been found:</span><div class=\"item-list--comma-list item-list\"><ul class=\"item-list__comma-list\"><li><a href=\"#edit-title-0-value\">Title</a></li></ul></div>"
        );
        assert!(
            summary_markup(&[("A".into(), "a".into()), ("B".into(), "b".into())])
                .starts_with("<span>2 errors have been found:</span>")
        );
    }

    #[test]
    fn element_by_name_and_title() {
        let value = el(&[
            ("#type", Value::str("textfield")),
            ("#parents", parents(&["title", "0", "value"])),
            ("#title", Value::str("Title")),
            ("#id", Value::str("edit-title-0-value")),
        ]);
        let widget = el(&[
            ("#parents", parents(&["title", "0"])),
            ("value", Value::Array(value)),
        ]);
        let title = el(&[
            ("#parents", parents(&["title"])),
            ("0", Value::Array(widget)),
        ]);
        let form = el(&[("title", Value::Array(title))]);
        let found = element_by_name("title][0][value", &form).unwrap();
        assert_eq!(found.get("#id"), Some(&Value::str("edit-title-0-value")));
        // A parent without a title takes the first title of its children.
        let parent = element_by_name("title", &form).unwrap();
        assert_eq!(element_title(parent), Value::str("Title"));
        assert!(element_by_name("missing", &form).is_none());
    }

    #[test]
    fn preprocess_sets_errors_unless_suppressed() {
        let mut v = el(&[
            (
                "element",
                Value::Array(el(&[("#errors", Value::str("Bad."))])),
            ),
            ("errors", Value::Null),
        ]);
        set_errors(&mut v);
        assert_eq!(v.get("errors"), Some(&Value::str("Bad.")));
        let mut v = el(&[
            (
                "element",
                Value::Array(el(&[
                    ("#errors", Value::str("Bad.")),
                    ("#error_no_message", Value::Bool(true)),
                ])),
            ),
            ("errors", Value::Null),
        ]);
        set_errors(&mut v);
        assert_eq!(v.get("errors"), Some(&Value::Null));
    }
}
