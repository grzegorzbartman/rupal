//! The area handler options forms (`text_custom`, `result`) from the
//! declared template `OPTIONS_FORMS` (`src/data/options_forms.rs`) (`handlers.area.<plugin>`), with
//! `TokenizeAreaPluginBase::tokenForm()`'s token lists of the display's
//! fields and arguments and the site's base URL in the global tokens.

use rupal_form::FormState;
use rupal_form::php::{key_str, t, to_str};
use rupal_php_compat::{PhpArray, Value};

use super::argument::forms;
use super::{Cx, Handler, element, not_ported};
use crate::summary::handler_labels;

/// The base URL of the site the template was generated on.
const GENERATED_BASE_URL: &str = "http://vu4-scratch";

/// `buildOptionsForm()` of an area handler.
///
/// # Errors
///
/// A plugin without a generated form.
pub fn build(
    h: &Handler,
    form: &mut PhpArray,
    _state: &mut FormState,
    cx: &Cx<'_>,
) -> rupal_form::Result<()> {
    if forms().raw(&["handlers", "area", &h.plugin]).is_none() {
        return Err(not_ported(&format!("area plugin {}", h.plugin)));
    }
    let vars = crate::arr(&[("opt", Value::Array(h.options.clone()))]);
    let mut part = forms().build_path(&["handlers", "area", &h.plugin, "form"], &vars);
    for key in ["#pre_render", "fieldsets", "admin_label", "more"] {
        part.remove(key);
    }
    if part.contains_key("tokens") {
        match token_groups(cx) {
            Some(groups) => {
                if let Some(Value::Array(tokens)) = part.get_mut("tokens") {
                    let html_help = tokens.remove("html_help");
                    for group in ["Fields", "Arguments"] {
                        tokens.remove(group);
                    }
                    for (group, items) in groups {
                        let mut list = PhpArray::new();
                        list.insert(
                            "tokens",
                            element(&[
                                ("#theme", Value::str("item_list")),
                                ("#items", Value::Array(items)),
                            ]),
                        );
                        tokens.insert(group.as_str(), Value::Array(list));
                    }
                    if let Some(help) = html_help {
                        tokens.insert("html_help", help);
                    }
                }
            }
            None => {
                part.remove("tokens");
            }
        }
    }
    if let Some(Value::Array(global)) = part.get_mut("global_tokens") {
        replace_strings(global, GENERATED_BASE_URL, &cx.site.base_url);
    }
    crate::form_tpl::merge(form, part);
    Ok(())
}

/// The token groups of `tokenForm()` (`None`: no fields, no arguments).
fn token_groups(cx: &Cx<'_>) -> Option<Vec<(String, PhpArray)>> {
    let mut groups = Vec::new();
    let mut fields = PhpArray::new();
    for (key, item) in cx.display.handlers("field").iter() {
        let Value::Array(item) = item else { continue };
        let label = handler_labels(cx.display, "field", item, false).label;
        fields.push(Value::str(&format!(
            "{{{{ {} }}}} == {label}",
            key_str(key)
        )));
    }
    let mut arguments = PhpArray::new();
    for (key, item) in cx.display.handlers("argument").iter() {
        let Value::Array(item) = item else { continue };
        let arg = key_str(key);
        let label = handler_labels(cx.display, "argument", item, false).label;
        for (token, text) in [
            (format!("{{{{ arguments.{arg} }}}}"), "@argument title"),
            (format!("{{{{ raw_arguments.{arg} }}}}"), "@argument input"),
        ] {
            let text = to_str(&t(text, &[("@argument", Value::str(&label))]));
            arguments.push(Value::str(&format!("{token} == {text}")));
        }
    }
    if !fields.is_empty() {
        groups.push((to_str(&t("Fields", &[])), fields));
    }
    if !arguments.is_empty() {
        groups.push((to_str(&t("Arguments", &[])), arguments));
    }
    (!groups.is_empty()).then_some(groups)
}

/// Replaces `from` in every string of a form array.
fn replace_strings(a: &mut PhpArray, from: &str, to: &str) {
    let keys: Vec<_> = a.iter().map(|(k, _)| k.clone()).collect();
    for k in keys {
        match a.get_mut(k.clone()) {
            Some(Value::Array(child)) => replace_strings(child, from, to),
            Some(v @ Value::String(_)) => {
                let s = to_str(v);
                if s.contains(from) {
                    *v = Value::str(&s.replace(from, to));
                }
            }
            _ => {}
        }
    }
}
