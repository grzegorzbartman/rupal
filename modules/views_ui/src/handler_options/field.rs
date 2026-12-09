//! `FieldPluginBase::buildOptionsForm()`/`submitOptionsForm()` and the
//! `EntityField` (`field`) options with the formatter settings forms of
//! [`super::PORTED_FORMATTERS`].

use rupal_form::FormState;
use rupal_form::php::{str_of, t, to_str};
use rupal_php_compat::{PhpArray, Value};

use super::{Cx, Handler, PORTED_FORMATTERS, element, not_ported, sub, templates, truthy};
use crate::arr;
use crate::summary::handler_labels;

/// `!empty($v) || (string) $v == '0'`.
fn set(v: Option<&Value>) -> bool {
    truthy(v) || v.is_some_and(|v| to_str(v) == "0")
}

/// `substr(strrchr($label, ":"), 2)`.
fn after_colon(label: &str) -> String {
    label
        .rfind(':')
        .map(|i| label[i..].chars().skip(2).collect())
        .unwrap_or_default()
}

/// The entity type label of a base table (`@entity_label`).
fn entity_label(table: &str) -> &'static str {
    match table {
        "users_field_data" => "User",
        "taxonomy_term_field_data" => "Taxonomy term",
        "media_field_data" => "Media",
        "comment_field_data" => "Comment",
        _ => "Content",
    }
}

/// `getPreviousFieldLabels()`: `getFieldLabels()` (the label, else the
/// administrative label) of the display's fields before this one; none
/// when the field is not on the display (`array_slice(..., FALSE)`).
pub(crate) fn previous_field_labels(h: &Handler, cx: &Cx<'_>) -> Vec<(String, String)> {
    let id = h.id();
    let table_style = cx.display.plugin_of("style").0 == "table";
    let handlers = cx.display.handlers("field");
    if !handlers.contains_key(id.as_str()) {
        return Vec::new();
    }
    let mut out = Vec::new();
    for (fid, item) in handlers.iter() {
        let fid = rupal_form::php::key_str(fid);
        if fid == id {
            break;
        }
        let Value::Array(item) = item else { continue };
        let label = match item.get("label") {
            Some(v) => to_str(v),
            None if table_style => crate::summary::Labels::get()
                .field(&str_of(item, "table"), &str_of(item, "field"))
                .and_then(|f| f.handler("field", "title"))
                .unwrap_or_default(),
            None => String::new(),
        };
        let label = if label.is_empty() {
            handler_labels(cx.display, "field", item, false).label
        } else {
            label
        };
        out.push((fid, label));
    }
    out
}

/// The token help of the rewrite section (`$form['alter']['help']['#value']`).
fn token_help(h: &Handler, cx: &Cx<'_>) -> Value {
    let id = h.id();
    let mut fields: Vec<(String, String)> = previous_field_labels(h, cx)
        .into_iter()
        .map(|(fid, label)| (format!("{{{{ {fid} }}}}"), after_colon(&label)))
        .collect();
    fields.push((
        format!("{{{{ {id} }}}}"),
        after_colon(&h.admin_label(cx.display)),
    ));
    let mut arguments: Vec<(String, String)> = Vec::new();
    for (aid, item) in cx.display.handlers("argument").iter() {
        let aid = rupal_form::php::key_str(aid);
        let Value::Array(item) = item else { continue };
        let label = handler_labels(cx.display, "argument", item, false).label;
        arguments.push((
            format!("{{{{ arguments.{aid} }}}}"),
            to_str(&t("@argument title", &[("@argument", Value::str(&label))])),
        ));
        arguments.push((
            format!("{{{{ raw_arguments.{aid} }}}}"),
            to_str(&t("@argument input", &[("@argument", Value::str(&label))])),
        ));
    }
    // EntityField::documentSelfTokens().
    for column in columns(h).into_iter().filter(|_| h.plugin == "field") {
        fields.push((
            format!("{{{{ {id}__{column} }}}}"),
            to_str(&t("Raw @column", &[("@column", Value::str(&column))])),
        ));
    }
    let mut output = PhpArray::new();
    output.push(element(&[(
        "#markup",
        Value::str(&format!(
            "<p>{}</p>",
            to_str(&t(
                "You must add some additional fields to this display before using this field. These fields may be marked as <em>Exclude from display</em> if you prefer. Note that due to rendering order, you cannot use fields that come after this field; if you need a field not listed here, rearrange your fields.",
                &[]
            ))
        )),
    )]));
    output.push(element(&[(
        "#markup",
        Value::str(&format!(
            "<p>{}</p>",
            to_str(&t(
                "The following replacement tokens are available for this field. Note that due to rendering order, you cannot use fields that come after this field; if you need a field not listed here, rearrange your fields.",
                &[]
            ))
        )),
    )]));
    for group in [fields, arguments] {
        if group.is_empty() {
            continue;
        }
        let mut items = PhpArray::new();
        for (k, v) in group {
            items.push(Value::str(&format!("{k} == {v}")));
        }
        output.push(element(&[
            ("#theme", Value::str("item_list")),
            ("#items", Value::Array(items)),
        ]));
    }
    Value::Array(output)
}

fn columns(h: &Handler) -> Vec<String> {
    match h.facts.get("columns") {
        Some(Value::Array(c)) => c.iter().map(|(_, v)| to_str(v)).collect(),
        _ => Vec::new(),
    }
}

/// `FieldPluginBase::getElements()`.
fn elements(cx: &Cx<'_>) -> Value {
    let mut out = arr(&[("", t("- Use default -", &[])), ("0", t("- None -", &[]))]);
    for (k, v) in &cx.site.rewrite_elements {
        out.insert(k.as_str(), Value::str(v));
    }
    Value::Array(out)
}

/// The field plugins other than `field` whose options form Rupal builds:
/// `FieldPluginBase`'s form with the plugin's own elements
/// ([`super::plugins`]).
pub const PLUGINS: &[&str] = &[
    "standard",
    "custom",
    "counter",
    "dropbutton",
    "entity_link",
    "entity_link_edit",
    "entity_link_delete",
    "entity_operations",
    "boolean",
    "markup",
    "url",
    "date",
    "numeric",
    // revision 17.
    "bulk_form",
    "node_bulk_form",
    "user_bulk_form",
    "rendered_entity",
    "comment_bulk_form",
];

/// `buildOptionsForm()` of a field handler: `EntityField` (`field`) or a
/// plugin of [`PLUGINS`].
///
/// # Errors
///
/// A plugin outside these, a multiple value field, a formatter without a
/// ported settings form.
pub fn build(
    h: &Handler,
    form: &mut PhpArray,
    state: &mut FormState,
    cx: &Cx<'_>,
) -> rupal_form::Result<()> {
    if h.plugin == "field" {
        return entity_field(h, form, state, cx);
    }
    if !PLUGINS.contains(&h.plugin.as_str()) {
        return Err(not_ported(&format!("field plugin {}", h.plugin)));
    }
    // The elements a plugin sets before `parent::buildOptionsForm()` come
    // before HandlerBase's (`#pre_render`, `fieldsets`, ...).
    let mut out = super::plugins::before(h, cx);
    crate::form_tpl::merge(&mut out, std::mem::take(form));
    field_base(&mut out, h, cx, &base_vars(h, cx));
    super::plugins::after(h, &mut out, cx);
    *form = out;
    Ok(())
}

/// `FieldPluginBase::buildOptionsForm()` after `HandlerBase`'s: the
/// template.
fn field_base(form: &mut PhpArray, _h: &Handler, _cx: &Cx<'_>, vars: &PhpArray) {
    crate::form_tpl::merge(form, templates().build("field_base", vars));
}

/// The variables of the `field_base` template (`FieldPluginBase`).
fn base_vars(h: &Handler, cx: &Cx<'_>) -> PhpArray {
    let label = h.opt_str("label");
    let mut enable = PhpArray::new();
    for (k, a, b) in [
        ("element_type", "element_type", Some("element_class")),
        ("element_class", "element_class", None),
        (
            "element_label_type",
            "element_label_type",
            Some("element_label_class"),
        ),
        ("element_label_class", "element_label_class", None),
        (
            "element_wrapper_type",
            "element_wrapper_type",
            Some("element_wrapper_class"),
        ),
        ("element_wrapper_class", "element_wrapper_class", None),
    ] {
        let on = set(h.opt(a)) || b.is_some_and(|b| set(h.opt(b)));
        enable.insert(k, Value::Bool(on));
    }
    let admin_tags = format!("<{}>", rupal_component::xss::ADMIN_TAGS.join("> <"));
    arr(&[
        ("opt", Value::Array(h.options.clone())),
        ("label", Value::str(&label)),
        ("has_label", Value::Bool(!label.is_empty())),
        ("enable", Value::Array(enable)),
        ("elements", elements(cx)),
        ("admin_tags", Value::str(&admin_tags)),
        ("token_help", token_help(h, cx)),
        ("form_url", cx.form_url()),
    ])
}

/// `EntityField::multiple_options_form()`: the
/// "Multiple field settings" of a multiple value field (all values in the
/// same row, display type, separator, how many values from which delta).
fn multiple_options_form(h: &Handler, form: &mut PhpArray) {
    let checked = |name: &str| {
        let mut c = PhpArray::new();
        c.insert(
            format!(":input[name=\"options[{name}]\"]").as_str(),
            element(&[("checked", Value::Bool(true))]),
        );
        c
    };
    let group_rows_visible = || element(&[("visible", Value::Array(checked("group_rows")))]);
    let split = |text: &str| {
        let s = to_str(&t(text, &[]));
        let mut parts = s.splitn(2, "@count");
        (
            parts.next().unwrap_or_default().to_owned(),
            parts.next().unwrap_or_default().to_owned(),
        )
    };
    form.insert(
        "multiple_field_settings",
        element(&[
            ("#type", Value::str("details")),
            ("#title", t("Multiple field settings", &[])),
            ("#weight", Value::Int(5)),
        ]),
    );
    form.insert(
        "group_rows",
        element(&[
            ("#title", t("Display all values in the same row", &[])),
            ("#type", Value::str("checkbox")),
            ("#default_value", h.opt("group_rows").cloned().unwrap_or(Value::Null)),
            (
                "#description",
                t(
                    "If checked, multiple values for this field will be shown in the same row. If not checked, each value in this field will create a new row. If using group by, make sure to group by \"Entity ID\" for this setting to have any effect.",
                    &[],
                ),
            ),
            ("#fieldset", Value::str("multiple_field_settings")),
        ]),
    );
    let (prefix, suffix) = split("Display @count value(s)");
    let cardinality = h
        .facts
        .get("cardinality")
        .map_or(-1, rupal_typed_data::php::to_int);
    let mut delta_limit = arr(&[]);
    if cardinality == -1 {
        delta_limit.insert("#type", Value::str("textfield"));
        delta_limit.insert("#size", Value::Int(5));
        delta_limit.insert("#options", Value::Null);
    } else {
        let mut options = PhpArray::new();
        for i in 1..=cardinality.max(1) {
            options.insert(rupal_php_compat::ArrayKey::Int(i), Value::Int(i));
        }
        delta_limit.insert("#type", Value::str("select"));
        delta_limit.insert("#size", Value::Int(1));
        delta_limit.insert("#options", Value::Array(options));
    }
    form.insert(
        "multi_type",
        element(&[
            ("#type", Value::str("radios")),
            ("#title", t("Display type", &[])),
            (
                "#options",
                element(&[
                    ("ul", t("Unordered list", &[])),
                    ("ol", t("Ordered list", &[])),
                    ("separator", t("Simple separator", &[])),
                ]),
            ),
            ("#states", group_rows_visible()),
            (
                "#default_value",
                h.opt("multi_type").cloned().unwrap_or(Value::Null),
            ),
            ("#fieldset", Value::str("multiple_field_settings")),
        ]),
    );
    let mut separator_visible = checked("group_rows");
    separator_visible.insert(
        ":input[name=\"options[multi_type]\"]",
        element(&[("value", Value::str("separator"))]),
    );
    form.insert(
        "separator",
        element(&[
            ("#type", Value::str("textfield")),
            ("#title", t("Separator", &[])),
            (
                "#default_value",
                h.opt("separator").cloned().unwrap_or(Value::Null),
            ),
            (
                "#states",
                element(&[("visible", Value::Array(separator_visible))]),
            ),
            ("#fieldset", Value::str("multiple_field_settings")),
        ]),
    );
    for (k, v) in [
        ("#field_prefix", Value::str(&prefix)),
        ("#field_suffix", Value::str(&suffix)),
        (
            "#default_value",
            h.opt("delta_limit").cloned().unwrap_or(Value::Null),
        ),
        ("#prefix", Value::str("<div class=\"container-inline\">")),
        ("#states", group_rows_visible()),
        ("#fieldset", Value::str("multiple_field_settings")),
        // Rupal's own HTML: the textfield has a label for assistive
        // technology (PHP's has only the prefix and suffix).
        ("#title", t("Number of values", &[])),
        ("#title_display", Value::str("invisible")),
    ] {
        delta_limit.insert(k, v);
    }
    form.insert("delta_limit", Value::Array(delta_limit));
    let (prefix, suffix) = split("starting from @count");
    form.insert(
        "delta_offset",
        element(&[
            ("#type", Value::str("textfield")),
            ("#size", Value::Int(5)),
            ("#field_prefix", Value::str(&prefix)),
            ("#field_suffix", Value::str(&suffix)),
            (
                "#default_value",
                h.opt("delta_offset").cloned().unwrap_or(Value::Null),
            ),
            ("#states", group_rows_visible()),
            ("#description", t("(first item is 0)", &[])),
            ("#fieldset", Value::str("multiple_field_settings")),
            ("#title", t("First value", &[])),
            ("#title_display", Value::str("invisible")),
        ]),
    );
    form.insert(
        "delta_reversed",
        element(&[
            ("#title", t("Reversed", &[])),
            ("#type", Value::str("checkbox")),
            (
                "#default_value",
                h.opt("delta_reversed").cloned().unwrap_or(Value::Null),
            ),
            ("#suffix", Value::str(&suffix)),
            ("#states", group_rows_visible()),
            ("#description", t("(start from last values)", &[])),
            ("#fieldset", Value::str("multiple_field_settings")),
        ]),
    );
    form.insert(
        "delta_first_last",
        element(&[
            ("#title", t("First and last only", &[])),
            ("#type", Value::str("checkbox")),
            (
                "#default_value",
                h.opt("delta_first_last").cloned().unwrap_or(Value::Null),
            ),
            ("#suffix", Value::str("</div>")),
            ("#states", group_rows_visible()),
            ("#fieldset", Value::str("multiple_field_settings")),
        ]),
    );
}

/// `EntityField::buildOptionsForm()`.
fn entity_field(
    h: &Handler,
    form: &mut PhpArray,
    state: &mut FormState,
    cx: &Cx<'_>,
) -> rupal_form::Result<()> {
    let multiple = truthy(h.facts.get("multiple"));
    let field_type = str_of(&h.facts, "field_type");
    let formatters = sub(super::info(), "formatters")
        .and_then(|f| sub(f, &field_type))
        .cloned()
        .unwrap_or_default();
    let cols = columns(h);
    let mut column_options = PhpArray::new();
    for c in &cols {
        column_options.insert(c.as_str(), Value::str(c));
    }
    let mut vars = base_vars(h, cx);
    vars.insert("formatters", Value::Array(formatters));
    vars.insert("columns", Value::Array(column_options));
    let tpl = templates();
    field_base(form, h, cx, &vars);
    if multiple {
        multiple_options_form(h, form);
    }
    crate::form_tpl::merge(form, tpl.build("entity_field", &vars));
    if multiple && let Some(Value::Array(classes)) = form.get_mut("field_api_classes") {
        let description = classes.get("#description").map(to_str).unwrap_or_default();
        classes.insert(
            "#description",
            Value::str(&format!(
                "{description} {}",
                to_str(&t(
                    "Checking this option will cause the group Display Type and Separator values to be ignored.",
                    &[]
                ))
            )),
        );
    }
    if cols.len() == 1 {
        form.insert(
            "click_sort_column",
            element(&[
                ("#type", Value::str("value")),
                ("#value", Value::str(&cols[0])),
            ]),
        );
    }
    // The formatter settings of the selected (or submitted) formatter.
    let format = state
        .input
        .as_ref()
        .and_then(|i| sub(i, "options"))
        .and_then(|o| o.get("type"))
        .map_or_else(|| h.opt_str("type"), to_str);
    let mut settings = match h.opt("settings") {
        Some(Value::Array(s)) => s.clone(),
        _ => PhpArray::new(),
    };
    if let Some(defaults) = sub(super::info(), "formatter_settings").and_then(|f| sub(f, &format)) {
        for (k, v) in defaults.iter() {
            if !settings.contains_key(k.clone()) {
                settings.insert(k.clone(), v.clone());
            }
        }
    }
    if !PORTED_FORMATTERS.contains(&format.as_str()) {
        return Err(not_ported(&format!(
            "the settings form of formatter {format}"
        )));
    }
    let table = str_of(&h.options, "table");
    let svars = arr(&[
        ("settings", Value::Array(settings)),
        ("entity_label", Value::str(entity_label(&table))),
    ]);
    let settings_form = tpl.build(&format!("formatter_{format}"), &svars);
    form.insert("settings", Value::Array(settings_form));
    Ok(())
}

/// `validateOptionsForm()` of a field plugin: `BulkForm`'s list of the
/// selected actions (`array_values(array_filter())`).
pub fn validate(h: &Handler, state: &mut FormState) {
    super::plugins::validate(h, state);
}

/// `FieldPluginBase::submitOptionsForm()`: the disabled element options
/// and the label are emptied.
pub fn submit(h: &Handler, state: &mut FormState) {
    let Some(Value::Array(mut options)) = state.get_value("options").cloned() else {
        return;
    };
    super::plugins::submit(h, &mut options);
    let types = ["element_type", "element_label_type", "element_wrapper_type"];
    let classes = [
        "element_class",
        "element_label_class",
        "element_wrapper_class",
    ];
    for ty in types {
        if !truthy(options.get(format!("{ty}_enable").as_str())) {
            options.insert(ty, Value::str(""));
        }
    }
    for (class, ty) in classes.iter().zip(types) {
        if !truthy(options.get(format!("{class}_enable").as_str()))
            || !truthy(options.get(format!("{ty}_enable").as_str()))
        {
            options.insert(*class, Value::str(""));
        }
    }
    if !truthy(options.get("custom_label")) {
        options.insert("label", Value::str(""));
        options.insert("element_label_colon", Value::Bool(false));
    }
    state.set_value("options", Value::Array(options));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn after_colon_like_php() {
        assert_eq!(after_colon("Content: Title"), "Title");
        assert_eq!(after_colon("Title"), "");
        assert_eq!(after_colon("a: b: c"), "c");
    }
}
