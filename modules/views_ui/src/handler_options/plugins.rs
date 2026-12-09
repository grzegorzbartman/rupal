//! The options form elements of the field plugins on top of `FieldPluginBase::buildOptionsForm()`: `Custom`,
//! `Counter`, `Links` (`dropbutton`), `LinkBase`/`EntityLink` (and its
//! edit/delete links), `EntityOperations`, `Boolean`, `Url`, `Date` and
//! `NumericField` (`Markup` and `Standard` add nothing). Proven against
//! PHP's forms by `tests/field_forms_golden.rs`.
//!
//! [`before`] holds the elements a plugin sets before it calls
//! `parent::buildOptionsForm()` (they come first in the form), [`after`]
//! the changes it makes after.

use rupal_form::php::{t, to_str};
use rupal_php_compat::{PhpArray, Value};

use super::{Cx, Handler, element, sub, truthy};
use crate::arr;

/// `Custom::preRenderCustomForm` (the name in the form).
pub const PRE_RENDER_CUSTOM_FORM: &str =
    "Drupal\\views\\Plugin\\views\\field\\Custom::preRenderCustomForm";

/// `PoItem::DELIMITER`: the plural variants of `format_plural_string`.
const PLURAL_DELIMITER: char = '\u{3}';

fn opt(h: &Handler, key: &str) -> Value {
    h.opt(key).cloned().unwrap_or(Value::Null)
}

fn checkbox(title: &str, default: Value, description: Option<&str>) -> Value {
    let mut e = arr(&[("#type", Value::str("checkbox")), ("#title", t(title, &[]))]);
    if let Some(d) = description {
        e.insert("#description", t(d, &[]));
    }
    e.insert("#default_value", default);
    Value::Array(e)
}

fn states_visible(selector: &str, condition: (&str, Value)) -> Value {
    element(&[("visible", element(&[(selector, element(&[condition]))]))])
}

/// The elements set before `parent::buildOptionsForm()`.
#[must_use]
pub fn before(h: &Handler, cx: &Cx<'_>) -> PhpArray {
    let mut form = PhpArray::new();
    match h.plugin.as_str() {
        "counter" => {
            form.insert(
                "counter_start",
                element(&[
                    ("#type", Value::str("textfield")),
                    ("#title", t("Starting value", &[])),
                    ("#default_value", opt(h, "counter_start")),
                    (
                        "#description",
                        t("Specify the number the counter should start at.", &[]),
                    ),
                    ("#size", Value::Int(2)),
                ]),
            );
        }
        "entity_link" | "entity_link_edit" | "entity_link_delete" => {
            form.insert(
                "output_url_as_text",
                checkbox("Output the URL as text", opt(h, "output_url_as_text"), None),
            );
            form.insert(
                "absolute",
                element(&[
                    ("#type", Value::str("checkbox")),
                    (
                        "#title",
                        t("Use absolute link (begins with \"http://\")", &[]),
                    ),
                    ("#default_value", opt(h, "absolute")),
                    (
                        "#description",
                        t(
                            "Enable this option to output an absolute link. Required if you want to use the path as a link destination.",
                            &[],
                        ),
                    ),
                ]),
            );
            // LinkBase::buildOptionsForm().
            form.insert(
                "text",
                element(&[
                    ("#type", Value::str("textfield")),
                    ("#title", t("Text to display", &[])),
                    ("#default_value", opt(h, "text")),
                ]),
            );
        }
        "boolean" => boolean(h, &mut form),
        "url" => {
            form.insert(
                "display_as_link",
                element(&[
                    ("#title", t("Display as link", &[])),
                    ("#type", Value::str("checkbox")),
                    (
                        "#default_value",
                        Value::Bool(truthy(h.opt("display_as_link"))),
                    ),
                ]),
            );
        }
        "date" => date(h, cx, &mut form),
        "numeric" => numeric(h, &mut form),
        "bulk_form" | "node_bulk_form" | "user_bulk_form" | "comment_bulk_form" => {
            bulk_form(h, cx, &mut form);
        }
        _ => {}
    }
    form
}

/// The entity type of a field's table (`getEntityType()` of the bulk
/// form and rendered entity fields).
fn entity_type_of(table: &str) -> &str {
    match table {
        "users" | "users_field_data" => "user",
        "node_field_data" => "node",
        "media_field_data" => "media",
        "comment_field_data" => "comment",
        "taxonomy_term_field_data" => "taxonomy_term",
        "block_content_field_data" => "block_content",
        other => other,
    }
}

/// `BulkForm::buildOptionsForm()` before the parent's: the action title,
/// include/exclude and the actions of the entity type
/// (`getBulkOptions(FALSE)`).
fn bulk_form(h: &Handler, cx: &Cx<'_>, form: &mut PhpArray) {
    form.insert(
        "action_title",
        element(&[
            ("#type", Value::str("textfield")),
            ("#title", t("Action title", &[])),
            ("#default_value", opt(h, "action_title")),
            (
                "#description",
                t("The title shown above the actions dropdown.", &[]),
            ),
        ]),
    );
    let mut include = PhpArray::new();
    include.insert("exclude", t("All actions, except selected", &[]));
    include.insert("include", t("Only selected actions", &[]));
    form.insert(
        "include_exclude",
        element(&[
            ("#type", Value::str("radios")),
            ("#title", t("Available actions", &[])),
            ("#options", Value::Array(include)),
            ("#default_value", opt(h, "include_exclude")),
        ]),
    );
    let table = h.opt_str("table");
    let entity_type = entity_type_of(&table);
    let mut actions = PhpArray::new();
    for (id, label, ty) in &cx.site.actions {
        if ty == entity_type {
            actions.insert(id.as_str(), Value::str(label));
        }
    }
    form.insert(
        "selected_actions",
        element(&[
            ("#type", Value::str("checkboxes")),
            ("#title", t("Selected actions", &[])),
            ("#options", Value::Array(actions)),
            ("#default_value", opt(h, "selected_actions")),
        ]),
    );
}

/// `BulkForm::validateOptionsForm()`: the selected actions as a list of
/// the checked ones.
pub fn validate(h: &Handler, state: &mut rupal_form::FormState) {
    if !matches!(
        h.plugin.as_str(),
        "bulk_form" | "node_bulk_form" | "user_bulk_form" | "comment_bulk_form"
    ) {
        return;
    }
    let Some(Value::Array(mut options)) = state.get_value("options").cloned() else {
        return;
    };
    let mut list = PhpArray::new();
    if let Some(Value::Array(selected)) = options.get("selected_actions") {
        for (_, v) in selected.iter() {
            if rupal_typed_data::php::to_bool(v) {
                list.push(v.clone());
            }
        }
    }
    options.insert("selected_actions", Value::Array(list));
    state.set_value("options", Value::Array(options));
}

/// The changes after `parent::buildOptionsForm()`.
pub fn after(h: &Handler, form: &mut PhpArray, cx: &Cx<'_>) {
    match h.plugin.as_str() {
        "rendered_entity" => {
            // RenderedEntity: getViewModeOptions() (`default`, then the
            // view modes of the entity type in config name order).
            let table = h.opt_str("table");
            let entity_type = entity_type_of(&table);
            let mut modes: Vec<(&String, &String)> = cx
                .site
                .view_modes
                .iter()
                .filter(|(k, _)| k.split_once('.').is_some_and(|(ty, _)| ty == entity_type))
                .collect();
            modes.sort();
            let mut options = arr(&[("default", t("Default", &[]))]);
            for (k, label) in modes {
                if let Some((_, mode)) = k.split_once('.') {
                    options.insert(mode, Value::str(label));
                }
            }
            form.insert(
                "view_mode",
                element(&[
                    ("#type", Value::str("select")),
                    ("#options", Value::Array(options)),
                    ("#title", t("View mode", &[])),
                    ("#default_value", opt(h, "view_mode")),
                ]),
            );
        }
        "custom" => {
            if let Some(Value::Array(alter)) = form.get_mut("alter") {
                alter.remove("alter_text");
                for key in ["text", "help"] {
                    if let Some(Value::Array(e)) = alter.get_mut(key) {
                        e.remove("#states");
                    }
                }
            }
            rupal_form::php::arr_mut(form, "#pre_render").push(Value::str(PRE_RENDER_CUSTOM_FORM));
        }
        "dropbutton" => {
            // Links::buildOptionsForm().
            let mut options = PhpArray::new();
            for (id, label) in super::field::previous_field_labels(h, cx) {
                options.insert(id.as_str(), Value::str(&label));
            }
            form.insert(
                "fields",
                element(&[
                    ("#type", Value::str("checkboxes")),
                    ("#title", t("Fields", &[])),
                    ("#description", t("Fields to be included as links.", &[])),
                    ("#options", Value::Array(options)),
                    ("#default_value", opt(h, "fields")),
                ]),
            );
            form.insert(
                "destination",
                checkbox(
                    "Include destination",
                    opt(h, "destination"),
                    Some(
                        "Include a \"destination\" parameter in the link to return the user to the original view upon completing the link action.",
                    ),
                ),
            );
        }
        "entity_link" | "entity_link_edit" | "entity_link_delete" => {
            // LinkBase: the path is set by renderLink().
            let alter = rupal_form::php::arr_mut(form, "alter");
            for key in ["path", "query", "external"] {
                let e = rupal_form::php::arr_mut(alter, key);
                if !e.contains_key("#access") {
                    e.insert("#access", Value::Bool(false));
                }
            }
            // EntityLink: the text only when the URL is not output as text.
            if let Some(Value::Array(text)) = form.get_mut("text") {
                text.insert(
                    "#states",
                    states_visible(
                        ":input[name=\"options[output_url_as_text]\"]",
                        ("checked", Value::Bool(false)),
                    ),
                );
            }
        }
        "entity_operations" => {
            form.insert(
                "destination",
                checkbox(
                    "Include destination",
                    opt(h, "destination"),
                    Some(
                        "Enforce a <code>destination</code> parameter in the link to return the user to the original view upon completing the link action. Most operations include a destination by default and this setting is no longer needed.",
                    ),
                ),
            );
        }
        _ => {}
    }
}

/// `Custom::preRenderCustomForm()`: the text and its help move to the top
/// of the form.
#[must_use]
pub fn pre_render_custom_form(mut form: PhpArray) -> PhpArray {
    let Some(Value::Array(mut alter)) = form.get("alter").cloned() else {
        return form;
    };
    for key in ["text", "help"] {
        let v = alter.get(key).cloned().unwrap_or(Value::Null);
        form.insert(key, v);
        alter.remove(key);
    }
    form.insert("alter", Value::Array(alter));
    form
}

/// `Boolean::buildOptionsForm()` (before the parent).
fn boolean(h: &Handler, form: &mut PhpArray) {
    // Boolean::init(): the default formats, the views data's
    // `output formats`, then `custom`.
    let mut formats: Vec<(String, String)> = [
        ("yes-no", "Yes", "No"),
        ("true-false", "True", "False"),
        ("on-off", "On", "Off"),
        ("enabled-disabled", "Enabled", "Disabled"),
    ]
    .iter()
    .map(|(k, a, b)| {
        (
            (*k).to_owned(),
            format!("{}/{}", to_str(&t(a, &[])), to_str(&t(b, &[]))),
        )
    })
    .collect();
    formats.push(("boolean".into(), "1/0".into()));
    formats.push(("unicode-yes-no".into(), "\u{2714}/\u{2716}".into()));
    if let Some(output) = sub(&h.facts, "output formats") {
        for (k, v) in output.iter() {
            let text = match v {
                Value::Array(parts) => parts
                    .iter()
                    .map(|(_, p)| to_str(p))
                    .collect::<Vec<_>>()
                    .join("/"),
                other => to_str(other),
            };
            let key = rupal_form::php::key_str(k);
            match formats.iter_mut().find(|(f, _)| *f == key) {
                Some(entry) => entry.1 = text,
                None => formats.push((key, text)),
            }
        }
    }
    formats.push(("custom".into(), to_str(&t("Custom", &[]))));
    let mut options = PhpArray::new();
    for (k, v) in &formats {
        options.insert(k.as_str(), Value::str(v));
    }
    form.insert(
        "type",
        element(&[
            ("#type", Value::str("select")),
            ("#title", t("Output format", &[])),
            ("#options", Value::Array(options)),
            ("#default_value", opt(h, "type")),
        ]),
    );
    for (key, title) in [
        ("type_custom_true", "Custom output for TRUE"),
        ("type_custom_false", "Custom output for FALSE"),
    ] {
        form.insert(
            key,
            element(&[
                ("#type", Value::str("textfield")),
                ("#title", t(title, &[])),
                ("#default_value", opt(h, key)),
                (
                    "#states",
                    states_visible(
                        "select[name=\"options[type]\"]",
                        ("value", Value::str("custom")),
                    ),
                ),
            ]),
        );
    }
    form.insert(
        "not",
        checkbox(
            "Reverse",
            opt(h, "not"),
            Some("If checked, true will be displayed as false."),
        ),
    );
}

/// The `date_format` values whose `custom_date_format` is shown
/// (`Date::buildOptionsForm()`, with PHP's repeated entries).
const CUSTOM_DATE_FORMATS: [&str; 10] = [
    "custom",
    "raw time ago",
    "time ago",
    "raw time hence",
    "time hence",
    "raw time span",
    "time span",
    "raw time span",
    "inverse time span",
    "time span",
];

/// `DateFormatter::format($request_time, $id)` of a date format pattern in
/// the site's time zone.
fn format_request_time(cx: &Cx<'_>, pattern: &str) -> String {
    use rupal_component::datetime::{DateTimePlus, Settings};
    let tz = if cx.site.timezone.is_empty() {
        "UTC"
    } else {
        cx.site.timezone.as_str()
    };
    DateTimePlus::create_from_timestamp(cx.site.request_time, Some(tz), &Settings::default())
        .ok()
        .and_then(|d| rupal_string_translation::format_date(&d, pattern, None))
        .unwrap_or_default()
}

/// `Date::buildOptionsForm()` (before the parent).
fn date(h: &Handler, cx: &Cx<'_>, form: &mut PhpArray) {
    let mut options = PhpArray::new();
    for (id, label, pattern) in &cx.site.date_formats {
        options.insert(
            id.as_str(),
            t(
                "@name format: @date",
                &[
                    ("@name", Value::str(label)),
                    ("@date", Value::str(&format_request_time(cx, pattern))),
                ],
            ),
        );
    }
    for (k, v) in [
        ("custom", "Custom"),
        ("raw time ago", "Time ago"),
        ("time ago", "Time ago (with \"ago\" appended)"),
        ("raw time hence", "Time hence"),
        ("time hence", "Time hence (with \"hence\" appended)"),
        (
            "raw time span",
            "Time span (future dates have \"-\" prepended)",
        ),
        (
            "inverse time span",
            "Time span (past dates have \"-\" prepended)",
        ),
        ("time span", "Time span (with \"ago/hence\" appended)"),
    ] {
        options.insert(k, t(v, &[]));
    }
    let date_format = match h.opt("date_format") {
        Some(Value::Null) | None => Value::str("small"),
        Some(v) => v.clone(),
    };
    form.insert(
        "date_format",
        element(&[
            ("#type", Value::str("select")),
            ("#title", t("Date format", &[])),
            ("#options", Value::Array(options)),
            ("#default_value", date_format),
        ]),
    );
    let visible = |values: &[&str]| -> Value {
        let mut list = PhpArray::new();
        for v in values {
            list.push(element(&[(
                ":input[name=\"options[date_format]\"]",
                element(&[("value", Value::str(v))]),
            )]));
        }
        element(&[("visible", Value::Array(list))])
    };
    form.insert(
        "custom_date_format",
        element(&[
            ("#type", Value::str("textfield")),
            ("#title", t("Custom date format", &[])),
            (
                "#description",
                t(
                    "If \"Custom\", see <a href=\"https://www.php.net/manual/datetime.format.php#refsect1-datetime.format-parameters\" target=\"_blank\">the PHP docs</a> for date formats. Otherwise, enter the number of different time units to display, which defaults to 2.",
                    &[],
                ),
            ),
            (
                "#default_value",
                match h.opt("custom_date_format") {
                    Some(Value::Null) | None => Value::str(""),
                    Some(v) => v.clone(),
                },
            ),
            ("#states", visible(&CUSTOM_DATE_FORMATS)),
        ]),
    );
    let mut zones = arr(&[("", t("- Default site/user timezone -", &[]))]);
    for (k, v) in rupal_form::timezone::options_list_by_region(false).iter() {
        zones.insert(k.clone(), v.clone());
    }
    let mut with_zone: Vec<&str> = vec!["custom"];
    with_zone.extend(cx.site.date_formats.iter().map(|(id, _, _)| id.as_str()));
    form.insert(
        "timezone",
        element(&[
            ("#type", Value::str("select")),
            ("#title", t("Timezone", &[])),
            (
                "#description",
                t("Timezone to be used for date output.", &[]),
            ),
            ("#options", Value::Array(zones)),
            ("#default_value", opt(h, "timezone")),
            ("#states", visible(&with_zone)),
        ]),
    );
}

/// `NumericField::buildOptionsForm()` (before the parent). The plural
/// variants are those of a language with two forms (`getNumberOfPlurals()`
/// without locale's formulas).
fn numeric(h: &Handler, form: &mut PhpArray) {
    if truthy(h.facts.get("float")) {
        form.insert(
            "set_precision",
            checkbox(
                "Round",
                opt(h, "set_precision"),
                Some("If checked, the number will be rounded."),
            ),
        );
        form.insert(
            "precision",
            element(&[
                ("#type", Value::str("textfield")),
                ("#title", t("Precision", &[])),
                ("#default_value", opt(h, "precision")),
                (
                    "#description",
                    t(
                        "Specify how many digits to print after the decimal point.",
                        &[],
                    ),
                ),
                (
                    "#states",
                    states_visible(
                        ":input[name=\"options[set_precision]\"]",
                        ("checked", Value::Bool(true)),
                    ),
                ),
                ("#size", Value::Int(2)),
            ]),
        );
        form.insert(
            "decimal",
            element(&[
                ("#type", Value::str("textfield")),
                ("#title", t("Decimal point", &[])),
                ("#default_value", opt(h, "decimal")),
                (
                    "#description",
                    t("What single character to use as a decimal point.", &[]),
                ),
                ("#size", Value::Int(2)),
            ]),
        );
    }
    form.insert(
        "separator",
        element(&[
            ("#type", Value::str("select")),
            ("#title", t("Thousands marker", &[])),
            (
                "#options",
                element(&[
                    ("", t("- None -", &[])),
                    (",", t("Comma", &[])),
                    (" ", t("Space", &[])),
                    (".", t("Decimal", &[])),
                    ("'", t("Apostrophe", &[])),
                ]),
            ),
            ("#default_value", opt(h, "separator")),
            (
                "#description",
                t(
                    "What single character to use as the thousands separator.",
                    &[],
                ),
            ),
            ("#size", Value::Int(2)),
        ]),
    );
    form.insert(
        "format_plural",
        checkbox(
            "Format plural",
            opt(h, "format_plural"),
            Some("If checked, special handling will be used for plurality."),
        ),
    );
    form.insert(
        "format_plural_string",
        element(&[
            ("#type", Value::str("value")),
            ("#default_value", opt(h, "format_plural_string")),
        ]),
    );
    let plural_string = h.opt_str("format_plural_string");
    let variants: Vec<&str> = plural_string.split(PLURAL_DELIMITER).collect();
    let visible = || {
        states_visible(
            ":input[name=\"options[format_plural]\"]",
            ("checked", Value::Bool(true)),
        )
    };
    let mut values = PhpArray::new();
    for (i, (title, description)) in [
        (
            "Singular form",
            "Text to use for the singular form, @count will be replaced with the value.",
        ),
        (
            "Plural form",
            "Text to use for the plural form, @count will be replaced with the value.",
        ),
    ]
    .iter()
    .enumerate()
    {
        values.push(element(&[
            ("#type", Value::str("textfield")),
            ("#title", t(title, &[])),
            (
                "#default_value",
                Value::str(variants.get(i).copied().unwrap_or_default()),
            ),
            ("#description", t(description, &[])),
            ("#states", visible()),
        ]));
    }
    form.insert("format_plural_values", Value::Array(values));
    for (key, title, description) in [
        (
            "prefix",
            "Prefix",
            "Text to put before the number, such as currency symbol.",
        ),
        (
            "suffix",
            "Suffix",
            "Text to put after the number, such as currency symbol.",
        ),
    ] {
        form.insert(
            key,
            element(&[
                ("#type", Value::str("textfield")),
                ("#title", t(title, &[])),
                ("#default_value", opt(h, key)),
                ("#description", t(description, &[])),
            ]),
        );
    }
}

/// The plugin part of `submitOptionsForm()` (before `FieldPluginBase`'s):
/// `NumericField` joins the plural variants into `format_plural_string`.
pub fn submit(h: &Handler, options: &mut PhpArray) {
    if h.plugin == "numeric" {
        let joined = match options.get("format_plural_values") {
            Some(Value::Array(values)) => values
                .iter()
                .map(|(_, v)| to_str(v))
                .collect::<Vec<_>>()
                .join(&PLURAL_DELIMITER.to_string()),
            _ => String::new(),
        };
        options.insert("format_plural_string", Value::str(&joined));
        options.remove("format_plural_values");
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn custom_form_moves_text_and_help_up() {
        let form = arr(&[(
            "alter",
            element(&[
                ("text", element(&[("#type", Value::str("textarea"))])),
                ("help", element(&[("#type", Value::str("details"))])),
                ("trim", element(&[("#type", Value::str("checkbox"))])),
            ]),
        )]);
        let out = pre_render_custom_form(form);
        let keys: Vec<String> = out
            .iter()
            .map(|(k, _)| rupal_form::php::key_str(k))
            .collect();
        assert_eq!(keys, ["alter", "text", "help"]);
        let alter = out.get("alter").and_then(Value::as_array).unwrap();
        assert!(!alter.contains_key("text") && alter.contains_key("trim"));
    }
}
