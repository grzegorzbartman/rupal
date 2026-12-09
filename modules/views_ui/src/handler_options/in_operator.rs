//! The options form parts of the `boolean` filter (`BooleanOperator`) and
//! of the `in_operator` family `bundle` (`Bundle`) and `language`
//! (`LanguageFilter`), their operators,
//! `valueForm()` (as the options form builds it: not exposed),
//! `valueValidate()`, `valueSubmit()`, `defaultExposeOptions()` and
//! InOperator's `buildExposeForm()` element. The rest of the form is
//! `FilterPluginBase`'s ([`super::filter`]). Proven against PHP by
//! `tests/plugin_forms_golden.rs`.

use rupal_form::FormState;
use rupal_form::php::{key_str, str_of, t, to_str};
use rupal_php_compat::{ArrayKey, PhpArray, Value};

use super::{Cx, Handler, element, sub, truthy};
use crate::arr;

/// The filter plugins of this module.
pub const PLUGINS: &[&str] = &["boolean", "bundle", "language"];

/// Whether the filter is one of [`PLUGINS`].
#[must_use]
pub fn handles(h: &Handler) -> bool {
    h.plugin_type == "filter" && PLUGINS.contains(&h.plugin.as_str())
}

fn is_boolean(h: &Handler) -> bool {
    h.plugin == "boolean"
}

/// The views data filter definitions the boolean filter reads (`label`,
/// `type`), from the modules' `*ViewsData` classes (`NodeViewsData`,
/// `UserViewsData`, `CommentViewsData`, `TermViewsData`). A field without
/// an entry uses its views data title and the True/False options.
const BOOLEAN_DEFINITIONS: &[(&str, &str, &str)] = &[
    ("node_field_data.status", "Published status", "yes-no"),
    ("node_field_data.promote", "Promoted status", "yes-no"),
    ("node_field_data.sticky", "Sticky status", "yes-no"),
    ("node_field_revision.status", "Published", "yes-no"),
    ("users_field_data.status", "Active", "yes-no"),
    (
        "comment_field_data.status",
        "Approved comment status",
        "yes-no",
    ),
];

/// `(label, type)` of the boolean filter definition of the handler's field.
fn boolean_definition(h: &Handler) -> (Option<&'static str>, &'static str) {
    let key = format!("{}.{}", h.opt_str("table"), h.opt_str("field"));
    BOOLEAN_DEFINITIONS
        .iter()
        .find(|(k, ..)| *k == key)
        .map_or((None, ""), |(_, label, ty)| (Some(*label), *ty))
}

/// `BooleanOperator::$value_value`: the definition's `label`, else its
/// `title`.
fn value_value(h: &Handler) -> Value {
    // The views data's labels reach the handler as strings.
    Value::str(
        &boolean_definition(h)
            .0
            .map_or_else(|| h.title(), str::to_owned),
    )
}

/// `allow empty`: always for `boolean` (`init()`), for `language` (the
/// `langcode` base fields are not required: `EntityViewsData`), and for
/// every filter on a display with relationships
/// (`FilterPluginBase::init()`).
fn allow_empty(h: &Handler, cx: &Cx<'_>) -> bool {
    matches!(h.plugin.as_str(), "boolean" | "language")
        || !cx.display.handlers("relationship").is_empty()
}

/// `operators()` as `operatorOptions('title')`.
#[must_use]
pub fn operators(h: &Handler, cx: &Cx<'_>) -> PhpArray {
    let mut ops = PhpArray::new();
    if is_boolean(h) {
        ops.insert("=", t("Is equal to", &[]));
        ops.insert("!=", t("Is not equal to", &[]));
    } else {
        ops.insert("in", t("Is one of", &[]));
        ops.insert("not in", t("Is not one of", &[]));
    }
    if allow_empty(h, cx) {
        ops.insert("empty", t("Is empty (NULL)", &[]));
        ops.insert("not empty", t("Is not empty (NOT NULL)", &[]));
    }
    ops
}

/// `operatorValues(1)`.
#[must_use]
pub fn operator_values_1(h: &Handler) -> Vec<String> {
    if is_boolean(h) {
        vec!["=".into(), "!=".into()]
    } else {
        vec!["in".into(), "not in".into()]
    }
}

/// `$alwaysMultiple` of the plugin.
#[must_use]
pub fn always_multiple(h: &Handler) -> bool {
    is_boolean(h)
}

/// The entity type of a data table (`$this->getEntityType()`) and its
/// label.
fn entity_type_of(table: &str) -> (&'static str, &'static str) {
    match table {
        "media_field_data" | "media_field_revision" => ("media", "Media"),
        "block_content_field_data" | "block_content_field_revision" => {
            ("block_content", "Content block")
        }
        "taxonomy_term_field_data" | "taxonomy_term_field_revision" => {
            ("taxonomy_term", "Taxonomy term")
        }
        "comment_field_data" => ("comment", "Comment"),
        "users_field_data" => ("user", "User"),
        _ => ("node", "Content"),
    }
}

/// `getValueOptions()` with `$this->valueTitle`.
fn value_options(h: &Handler, cx: &Cx<'_>) -> (Value, PhpArray) {
    match h.plugin.as_str() {
        "boolean" => {
            let mut o = PhpArray::new();
            let (yes, no) = match boolean_definition(h).1 {
                "yes-no" => ("Yes", "No"),
                "on-off" => ("On", "Off"),
                "enabled-disabled" => ("Enabled", "Disabled"),
                _ => ("True", "False"),
            };
            o.insert(ArrayKey::Int(1), t(yes, &[]));
            o.insert(ArrayKey::Int(0), t(no, &[]));
            (value_value(h), o)
        }
        "bundle" => {
            // Bundle::getValueOptions(): the labels, asort().
            let (entity_type, label) = entity_type_of(&h.opt_str("table"));
            let mut bundles: Vec<(&str, &str)> = cx
                .site
                .bundles
                .iter()
                .filter(|(ty, ..)| ty == entity_type)
                .map(|(_, id, label)| (id.as_str(), label.as_str()))
                .collect();
            bundles.sort_by(|a, b| a.1.cmp(b.1));
            let mut o = PhpArray::new();
            for (id, label) in bundles {
                o.insert(id, Value::str(label));
            }
            let title = t("@entity types", &[("@entity", t(label, &[]))]);
            (title, o)
        }
        _ => (t("Language", &[]), language_options(h, cx)),
    }
}

/// `PluginBase::listLanguages(STATE_ALL | STATE_SITE_DEFAULT |
/// INCLUDE_NEGOTIATED, array_keys($this->value))` (`LanguageFilter`).
fn language_options(h: &Handler, cx: &Cx<'_>) -> PhpArray {
    // LanguageManager::getLanguages(): by weight, then name.
    let mut languages: Vec<(String, Value, i64)> = if cx.site.languages.is_empty() {
        vec![
            ("en".into(), Value::str("English"), 0),
            ("und".into(), t("Not specified", &[]), 1),
            ("zxx".into(), t("Not applicable", &[]), 2),
        ]
    } else {
        cx.site
            .languages
            .iter()
            .map(|(id, name, w)| (id.clone(), Value::str(name), *w))
            .collect()
    };
    languages.sort_by(|a, b| a.2.cmp(&b.2).then_with(|| to_str(&a.1).cmp(&to_str(&b.1))));
    let mut out = PhpArray::new();
    let default_name = languages
        .iter()
        .find(|(id, ..)| *id == cx.site.default_langcode)
        .map(|(_, n, _)| to_str(n))
        .unwrap_or_default();
    out.insert(
        "***LANGUAGE_site_default***",
        t(
            "Site's default language (@language)",
            &[("@language", Value::str(&default_name))],
        ),
    );
    // The configured types; without the language module
    // LanguageManager::getLanguageTypes() (interface, content, URL).
    let configured: Vec<String> = cx.site.language_types.clone().unwrap_or_else(|| {
        vec![
            "language_interface".into(),
            "language_content".into(),
            "language_url".into(),
        ]
    });
    let name = |id: &str| match id {
        "language_interface" => Some("Interface text"),
        "language_content" => Some("Content"),
        _ => None,
    };
    let selected = |name: &str| {
        t(
            "@type language selected for page",
            &[("@type", t(name, &[]))],
        )
    };
    for id in &configured {
        if let Some(n) = name(id) {
            out.insert(format!("***LANGUAGE_{id}***").as_str(), selected(n));
        }
    }
    let current: Vec<String> = match h.opt("value") {
        Some(Value::Array(v)) => v.iter().map(|(k, _)| key_str(k)).collect(),
        _ => Vec::new(),
    };
    for id in ["language_interface", "language_content", "language_url"] {
        let key = format!("***LANGUAGE_{id}***");
        if let Some(n) = name(id)
            && !out.contains_key(key.as_str())
            && current.contains(&key)
        {
            out.insert(key.as_str(), selected(n));
        }
    }
    for (id, name, _) in languages {
        out.insert(id.as_str(), name);
    }
    out
}

/// `count($options, COUNT_RECURSIVE)`.
fn count_recursive(a: &PhpArray) -> usize {
    a.iter()
        .map(|(_, v)| match v {
            Value::Array(c) => 1 + count_recursive(c),
            _ => 1,
        })
        .sum()
}

/// `valueForm()` of the options form (`$form_state->get('exposed')` is
/// unset there) wrapped by `showValueForm()`.
#[must_use]
pub fn value_form(h: &Handler, cx: &Cx<'_>) -> PhpArray {
    let (title, options) = value_options(h, cx);
    let mut visible = PhpArray::new();
    for op in operator_values_1(h) {
        let mut cond = PhpArray::new();
        cond.insert(
            ":input[name=\"options[operator]\"]",
            element(&[("value", Value::str(&op))]),
        );
        visible.push(Value::Array(cond));
    }
    let states = element(&[("visible", Value::Array(visible))]);
    let mut value = if is_boolean(h) {
        let mut all = arr(&[("All", t("- Any -", &[]))]);
        for (k, v) in options.iter() {
            all.insert(k.clone(), v.clone());
        }
        arr(&[
            ("#type", Value::str("radios")),
            ("#title", title),
            ("#options", Value::Array(all)),
            (
                "#default_value",
                h.opt("value").cloned().unwrap_or(Value::Bool(false)),
            ),
            ("#states", states),
        ])
    } else {
        let mut all = arr(&[("all", t("Select all", &[]))]);
        for (k, v) in options.iter() {
            all.insert(k.clone(), v.clone());
        }
        // `(array) $this->value`.
        let default = match h.opt("value") {
            Some(Value::Array(v)) => Value::Array(v.clone()),
            None | Some(Value::Null) => Value::Array(PhpArray::new()),
            Some(other) => {
                let mut l = PhpArray::new();
                l.push(other.clone());
                Value::Array(l)
            }
        };
        let size = count_recursive(&all).min(8);
        arr(&[
            ("#type", Value::str("checkboxes")),
            ("#title", title),
            ("#options", Value::Array(all)),
            ("#default_value", default),
            ("#multiple", Value::Bool(true)),
            ("#size", Value::Int(i64::try_from(size).unwrap_or(8))),
            (
                "#prefix",
                Value::str("<div id=\"edit-options-value-wrapper\">"),
            ),
            ("#suffix", Value::str("</div>")),
            ("#states", states),
        ])
    };
    // showValueForm().
    let prefix = value.get("#prefix").map(to_str).unwrap_or_default();
    let suffix = value.get("#suffix").map(to_str).unwrap_or_default();
    value.insert(
        "#prefix",
        Value::str(&format!(
            "<div class=\"views-group-box views-right-70\">{prefix}"
        )),
    );
    value.insert("#suffix", Value::str(&format!("{suffix}</div>")));
    value
}

/// InOperator::buildExposeForm()'s element after the parent's.
pub fn expose_form(h: &Handler, expose: &mut PhpArray) {
    if is_boolean(h) {
        return;
    }
    expose.insert(
        "reduce",
        element(&[
            ("#type", Value::str("checkbox")),
            ("#title", t("Limit list to selected items", &[])),
            (
                "#description",
                t(
                    "If checked, the only items presented to the user will be the ones selected here.",
                    &[],
                ),
            ),
            (
                "#default_value",
                Value::Bool(truthy(h.opt("expose.reduce"))),
            ),
        ]),
    );
}

/// `defaultExposeOptions()` after FilterPluginBase's.
pub fn default_expose_options(h: &Handler, expose: &mut PhpArray) {
    if is_boolean(h) {
        expose.insert("operator_id", Value::str(""));
        expose.insert("label", value_value(h));
        expose.insert("required", Value::Bool(true));
    } else {
        expose.insert("reduce", Value::Bool(false));
    }
}

/// `BooleanOperator::valueValidate()`.
pub fn validate(h: &Handler, state: &mut FormState) {
    if !is_boolean(h) {
        return;
    }
    let options = match state.get_value("options") {
        Some(Value::Array(o)) => o.clone(),
        _ => return,
    };
    let required = sub(&options, "expose")
        .and_then(|e| e.get("required"))
        .is_some_and(rupal_typed_data::php::to_bool);
    if str_of(&options, "value") == "All" && required {
        let _ = state.set_error_by_name(
            "value",
            t(
                "You must select a value unless this is an non-required exposed filter.",
                &[],
            ),
        );
    }
}

/// `InOperator::valueSubmit()`: the value is the checkboxes' `#value`, the
/// checked keys only (`[key => key]`).
pub fn submit(h: &Handler, options: &mut PhpArray) {
    if is_boolean(h) {
        return;
    }
    let Some(Value::Array(value)) = options.get("value").cloned() else {
        return;
    };
    let mut checked = PhpArray::new();
    for (k, v) in value.iter() {
        // An unchecked box submits 0 (Checkboxes::valueCallback()).
        let unchecked =
            matches!(v, Value::Null | Value::Bool(false) | Value::Int(0)) || to_str(v).is_empty();
        if !unchecked {
            checked.insert(k.clone(), Value::str(&key_str(k)));
        }
    }
    options.insert("value", Value::Array(checked));
}
