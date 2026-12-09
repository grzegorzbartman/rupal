//! `FilterPluginBase::buildOptionsForm()` for a single (not grouped)
//! filter: the expose button, the "Grouped filters" button, the operator
//! and value forms of `StringFilter` (`string`), `buildExposeForm()`
//! (`views_ui_expose_filter_form`), `validateExposeForm()` and the submit.
//! Grouped filters (`group_info`) are in [`super::group`].

use rupal_form::FormState;
use rupal_form::php::{key_str, str_of, t, to_str};
use rupal_php_compat::{PhpArray, Value};

use super::{Cx, Handler, PRE_RENDER_FLATTEN_DATA, element, not_ported, sub, templates, truthy};
use crate::arr;

/// `FilterPluginBase::RESTRICTED_IDENTIFIERS`.
const RESTRICTED_IDENTIFIERS: &[&str] = &[
    "value",
    "q",
    "destination",
    "_format",
    "_wrapper_format",
    "token",
];

/// The operators of the filter (`operatorOptions()`), dumped on a display
/// with relationships. "empty"/"not empty" need `allow empty`, which
/// `FilterPluginBase::init()` sets when the display has relationships (the
/// dumped string filters are of required fields; `EntityViewsData` also
/// sets it for non-required fields: not dumped).
fn operators(h: &Handler, cx: &Cx<'_>) -> PhpArray {
    if super::in_operator::handles(h) {
        return super::in_operator::operators(h, cx);
    }
    let mut ops = sub(&h.facts, "operators").cloned().unwrap_or_default();
    if cx.display.handlers("relationship").is_empty() {
        ops.remove("empty");
        ops.remove("not empty");
    }
    ops
}

/// `StringFilter::operatorValues(1)`: the operators with one value.
fn operator_values_1(h: &Handler, cx: &Cx<'_>) -> Vec<String> {
    if super::in_operator::handles(h) {
        return super::in_operator::operator_values_1(h);
    }
    operators(h, cx)
        .iter()
        .map(|(k, _)| key_str(k))
        .filter(|k| h.plugin != "string" || !matches!(k.as_str(), "empty" | "not empty"))
        .collect()
}

/// `defaultExposeOptions()` of the filter plugins on `options` (the
/// handler's options with `exposed` already set).
pub fn default_expose_options(h: &Handler, options: &mut PhpArray) {
    let id = str_of(options, "id");
    let mut expose = arr(&[
        ("use_operator", Value::Bool(false)),
        ("operator", Value::str(&format!("{id}_op"))),
        ("operator_limit_selection", Value::Bool(false)),
        ("operator_list", Value::Array(PhpArray::new())),
        ("identifier", Value::str(&id)),
        ("label", Value::str(&h.title())),
        ("description", Value::Null),
        ("remember", Value::Bool(false)),
        ("multiple", Value::Bool(false)),
        ("required", Value::Bool(false)),
    ]);
    if super::in_operator::handles(h) {
        super::in_operator::default_expose_options(h, &mut expose);
    }
    if h.plugin == "string" {
        expose.insert("placeholder", Value::Null);
    }
    // NumericFilter::defaultExposeOptions() and Date's labels.
    if matches!(h.plugin.as_str(), "numeric" | "date") {
        let (min, max) = if h.plugin == "date" {
            ("Start date", "End date")
        } else {
            ("Minimum", "Maximum")
        };
        for key in ["min_placeholder", "max_placeholder", "placeholder"] {
            expose.insert(key, Value::Null);
        }
        expose.insert(
            "min_label",
            Value::str(&rupal_string_translation::translate(min, "")),
        );
        expose.insert(
            "max_label",
            Value::str(&rupal_string_translation::translate(max, "")),
        );
    }
    options.insert("expose", Value::Array(expose));
}

/// `NumericFilter::buildExposeForm()`'s elements after the parent's: the
/// placeholders and labels of the minimum and maximum (visible with
/// `use_operator` or a two-value operator) and the placeholder (with
/// `use_operator` or a one-value operator).
fn numeric_expose_form(h: &Handler, expose: &mut PhpArray) {
    let use_operator = || {
        let mut c = PhpArray::new();
        c.insert(
            ":input[name=\"options[expose][use_operator]\"]",
            element(&[("checked", Value::Bool(true))]),
        );
        Value::Array(c)
    };
    let states = |operators: &[&str]| {
        let mut visible = PhpArray::new();
        visible.push(use_operator());
        for op in operators {
            let mut c = PhpArray::new();
            c.insert(
                ":input[name=\"options[operator]\"]",
                element(&[("value", Value::str(op))]),
            );
            visible.push(Value::Array(c));
        }
        element(&[("visible", Value::Array(visible))])
    };
    let textfield = |key: &str, title: &str, description: Option<&str>, operators: &[&str]| {
        let mut el = arr(&[
            ("#type", Value::str("textfield")),
            (
                "#default_value",
                h.opt(&format!("expose.{key}"))
                    .cloned()
                    .unwrap_or(Value::Null),
            ),
            ("#title", t(title, &[])),
            ("#size", Value::Int(40)),
        ]);
        if let Some(d) = description {
            el.insert("#description", t(d, &[]));
        }
        el.insert("#states", states(operators));
        Value::Array(el)
    };
    expose.insert(
        "min_placeholder",
        textfield(
            "min_placeholder",
            "Min placeholder",
            Some("Hint text that appears inside the Min field when empty."),
            NUMERIC_TWO_VALUES,
        ),
    );
    expose.insert(
        "max_placeholder",
        textfield(
            "max_placeholder",
            "Max placeholder",
            Some("Hint text that appears inside the Max field when empty."),
            NUMERIC_TWO_VALUES,
        ),
    );
    expose.insert(
        "min_label",
        textfield("min_label", "Minimum value label", None, NUMERIC_TWO_VALUES),
    );
    expose.insert(
        "max_label",
        textfield("max_label", "Maximum value label", None, NUMERIC_TWO_VALUES),
    );
    expose.insert(
        "placeholder",
        textfield(
            "placeholder",
            "Placeholder",
            Some("Hint text that appears inside the field when empty."),
            NUMERIC_ONE_VALUE,
        ),
    );
}

/// `buildOptionsForm()` of a filter handler.
///
/// # Errors
///
/// A plugin other than `string`, a grouped filter.
pub fn build(
    h: &Handler,
    form: &mut PhpArray,
    state: &mut FormState,
    cx: &Cx<'_>,
) -> rupal_form::Result<()> {
    if matches!(h.plugin.as_str(), "node_status" | "media_status") {
        status_form(form);
        return Ok(());
    }
    let in_family = super::in_operator::handles(h);
    if !matches!(h.plugin.as_str(), "string" | "numeric" | "date") && !in_family {
        return Err(not_ported(&format!("filter plugin {}", h.plugin)));
    }
    let exposed = truthy(h.opt("exposed"));
    if in_family && exposed && truthy(h.opt("is_grouped")) {
        return Err(not_ported(&format!(
            "grouped filter of plugin {}",
            h.plugin
        )));
    }
    // The options form builds the value form with `$form_state->get('exposed')`
    // unset: an exposed `numeric`/`date` filter has the same value form as
    // one that is not exposed.
    let grouped = exposed && truthy(h.opt("is_grouped"));
    let ops = operators(h, cx);
    let mut value_states = PhpArray::new();
    let mut visible = PhpArray::new();
    for op in operator_values_1(h, cx) {
        let mut cond = PhpArray::new();
        cond.insert(
            ":input[name=\"options[operator]\"]",
            element(&[("value", Value::str(&op))]),
        );
        visible.push(Value::Array(cond));
    }
    value_states.insert("visible", Value::Array(visible));
    let mut roles = PhpArray::new();
    for (id, label) in &cx.site.roles {
        roles.insert(
            id.as_str(),
            Value::str(&rupal_component::html::escape(label)),
        );
    }
    let vars = arr(&[
        ("opt", Value::Array(h.options.clone())),
        ("exposed_int", Value::Int(i64::from(exposed))),
        (
            "expose_button_label",
            t(
                if exposed {
                    "Hide filter"
                } else {
                    "Expose filter"
                },
                &[],
            ),
        ),
        (
            "operator_type",
            Value::str(if ops.len() < 10 { "radios" } else { "select" }),
        ),
        ("operators", Value::Array(ops.clone())),
        ("value_states", Value::Array(value_states)),
        (
            "always_required",
            h.facts
                .get("always_required")
                .cloned()
                .unwrap_or(Value::Bool(false)),
        ),
        (
            "always_multiple",
            if in_family {
                Value::Bool(super::in_operator::always_multiple(h))
            } else {
                h.facts
                    .get("always_multiple")
                    .cloned()
                    .unwrap_or(Value::Bool(false))
            },
        ),
        ("has_operator", Value::Bool(!ops.is_empty())),
        ("many_operators", Value::Bool(ops.len() > 1)),
        (
            "use_operator",
            Value::Bool(truthy(h.opt("expose.use_operator"))),
        ),
        (
            "operator_limit_selection",
            Value::Bool(truthy(h.opt("expose.operator_limit_selection"))),
        ),
        ("roles", Value::Array(roles)),
        ("is_string", Value::Bool(h.plugin == "string")),
    ]);
    let tpl = templates();
    crate::form_tpl::merge(form, tpl.build("filter_expose_button", &vars));
    if exposed && !ops.is_empty() {
        crate::form_tpl::merge(form, tpl.build("filter_group_button", &vars));
        if grouped {
            super::group::single_filter_button(form);
        }
    }
    form.insert(
        "clear_markup_start",
        element(&[("#markup", Value::str("<div class=\"clearfix\">"))]),
    );
    if grouped {
        // showBuildGroupForm(): no operator, value or expose form.
        super::group::build(h, form, state, &ops, &operator_values_1(h, cx));
        form.insert(
            "clear_markup_end",
            element(&[("#markup", Value::str("</div>"))]),
        );
        return Ok(());
    }
    if !ops.is_empty() {
        crate::form_tpl::merge(form, tpl.build("filter_operator", &vars));
    }
    if h.plugin == "string" {
        crate::form_tpl::merge(form, tpl.build("filter_value_string", &vars));
    } else if in_family {
        form.insert("value", Value::Array(super::in_operator::value_form(h, cx)));
    } else {
        form.insert("value", Value::Array(numeric_value_form(h)));
    }
    form.insert(
        "clear_markup_end",
        element(&[("#markup", Value::str("</div>"))]),
    );
    if exposed {
        // buildExposeForm().
        form.insert("#theme", Value::str("views_ui_expose_filter_form"));
        let pre = rupal_form::php::arr_mut(form, "#pre_render");
        let mut list = PhpArray::new();
        list.push(Value::str(PRE_RENDER_FLATTEN_DATA));
        for (_, v) in pre.iter() {
            list.push(v.clone());
        }
        *pre = list;
        crate::form_tpl::merge(form, tpl.build("filter_expose", &vars));
        if in_family {
            super::in_operator::expose_form(h, rupal_form::php::arr_mut(form, "expose"));
        } else if h.plugin != "string" {
            numeric_expose_form(h, rupal_form::php::arr_mut(form, "expose"));
        }
        if !ops.is_empty() {
            for (key, class) in [("operator", "views-left-40"), ("value", "views-right-60")] {
                let el = rupal_form::php::arr_mut(form, key);
                el.insert(
                    "#prefix",
                    Value::str(&format!("<div class=\"views-group-box {class}\">")),
                );
                el.insert("#suffix", Value::str("</div>"));
            }
        }
        // showExposeForm(): the defaults survive the rebuild after "Expose
        // filter" (no POST data for the new elements).
        if state
            .get("force_expose_options")
            .is_some_and(rupal_typed_data::php::to_bool)
            && let Some(Value::Array(expose)) = form.get_mut("expose")
        {
            let keys: Vec<_> = expose
                .iter()
                .map(|(k, _)| k.clone())
                .filter(|k| !key_str(k).starts_with('#'))
                .collect();
            for k in keys {
                if let Some(Value::Array(el)) = expose.get_mut(k)
                    && let Some(d) = el.get("#default_value").cloned()
                    && !matches!(d, Value::Null)
                    && !el.contains_key("#value")
                {
                    el.insert("#value", d);
                }
            }
        }
    }
    Ok(())
}

/// The `Status` filters of node and media (`node_status`, `media_status`): `canExpose()` is FALSE, `operatorForm()` and
/// `valueForm()` are empty, so the form has the wrappers of
/// `showOperatorForm()` and `showValueForm()` only.
fn status_form(form: &mut PhpArray) {
    form.insert(
        "clear_markup_start",
        element(&[("#markup", Value::str("<div class=\"clearfix\">"))]),
    );
    form.insert(
        "operator",
        element(&[
            (
                "#prefix",
                Value::str("<div class=\"views-group-box views-left-30\">"),
            ),
            ("#suffix", Value::str("</div>")),
        ]),
    );
    form.insert(
        "value",
        element(&[
            (
                "#prefix",
                Value::str("<div class=\"views-group-box views-right-70\">"),
            ),
            ("#suffix", Value::str("</div>")),
        ]),
    );
    form.insert(
        "clear_markup_end",
        element(&[("#markup", Value::str("</div>"))]),
    );
}

/// `NumericFilter::operatorValues(1)` and `(2)`.
const NUMERIC_ONE_VALUE: &[&str] = &[
    "<",
    "<=",
    "=",
    "!=",
    ">=",
    ">",
    "regular_expression",
    "not_regular_expression",
];
const NUMERIC_TWO_VALUES: &[&str] = &["between", "not between"];

/// `#states` `visible` for the operator radios of `operators`.
fn visible_for(operators: &[&str]) -> Value {
    let mut visible = PhpArray::new();
    for op in operators {
        let mut cond = PhpArray::new();
        cond.insert(
            ":input[name=\"options[operator]\"]",
            element(&[("value", Value::str(op))]),
        );
        visible.push(Value::Array(cond));
    }
    element(&[("visible", Value::Array(visible))])
}

/// `NumericFilter::valueForm()` (`$which = 'all'`, not exposed) with
/// `Date::valueForm()`'s value type, wrapped by `showValueForm()`.
pub(crate) fn numeric_value_form(h: &Handler) -> PhpArray {
    let mut value = PhpArray::new();
    if h.plugin == "date" {
        let mut options = PhpArray::new();
        options.insert(
            "date",
            t(
                "A date in any machine readable format. CCYY-MM-DD HH:MM:SS is preferred.",
                &[],
            ),
        );
        options.insert(
            "offset",
            t(
                "An offset from the current time such as \"@example1\" or \"@example2\"",
                &[
                    ("@example1", Value::str("+1 day")),
                    ("@example2", Value::str("-2 hours -30 minutes")),
                ],
            ),
        );
        let current = h.opt_str("value.type");
        value.insert(
            "type",
            element(&[
                ("#type", Value::str("radios")),
                ("#title", t("Value type", &[])),
                ("#options", Value::Array(options)),
                (
                    "#default_value",
                    Value::str(if current.is_empty() { "date" } else { &current }),
                ),
            ]),
        );
    }
    value.insert("#tree", Value::Bool(true));
    value.insert(
        "value",
        element(&[
            ("#type", Value::str("textfield")),
            ("#title", t("Value", &[])),
            ("#size", Value::Int(30)),
            (
                "#default_value",
                h.opt("value.value").cloned().unwrap_or(Value::Null),
            ),
            ("#states", visible_for(NUMERIC_ONE_VALUE)),
        ]),
    );
    for (key, label) in [("min", "expose.min_label"), ("max", "expose.max_label")] {
        value.insert(
            key,
            element(&[
                ("#type", Value::str("textfield")),
                ("#title", Value::str(&h.opt_str(label))),
                ("#size", Value::Int(30)),
                (
                    "#default_value",
                    h.opt(&format!("value.{key}"))
                        .cloned()
                        .unwrap_or(Value::Null),
                ),
                ("#states", visible_for(NUMERIC_TWO_VALUES)),
            ]),
        );
    }
    value.insert(
        "#prefix",
        Value::str("<div class=\"views-group-box views-right-70\">"),
    );
    value.insert("#suffix", Value::str("</div>"));
    value
}

/// `Date::validateValidTime()` of a filter that is not exposed: each value
/// the operator uses must parse (`strtotime()`).
fn validate_valid_time(h: &Handler, state: &mut FormState) {
    if h.plugin != "date" {
        return;
    }
    let options = state
        .get_value("options")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let operator = str_of(&options, "operator");
    let value = sub(&options, "value").cloned().unwrap_or_default();
    let keys: &[&str] = if NUMERIC_ONE_VALUE.contains(&operator.as_str()) {
        &["value"]
    } else if NUMERIC_TWO_VALUES.contains(&operator.as_str()) {
        &["min", "max"]
    } else {
        &[]
    };
    for key in keys {
        let v = str_of(&value, key);
        if rupal_module_views::date_sql::strtotime(&v, 0).is_none() {
            let _ = state.set_error_by_name(
                &format!("options][value][{key}"),
                t("Invalid date format.", &[]),
            );
        }
    }
}

/// `FilterPluginBase::validateIdentifier()`.
pub(crate) fn identifier_error(h: &Handler, identifier: &str, cx: &Cx<'_>) -> Option<Value> {
    let mut error = None;
    if identifier.is_empty() || identifier == "0" {
        error = Some(t(
            "The identifier is required if the filter is exposed.",
            &[],
        ));
    } else if RESTRICTED_IDENTIFIERS.contains(&identifier) {
        error = Some(t("This identifier is not allowed.", &[]));
    } else if identifier
        .chars()
        .any(|c| !(c.is_ascii_alphanumeric() || matches!(c, '_' | '~' | '.' | '-')))
    {
        error = Some(t("This identifier has invalid characters.", &[]));
    }
    // DisplayPluginBase::isIdentifierUnique().
    let id = h.id();
    for (kind, ..) in crate::summary::HANDLER_TYPES {
        for (key, item) in cx.display.handlers(kind).iter() {
            let Value::Array(item) = item else { continue };
            if key_str(key) == id || !truthy(item.get("exposed")) {
                continue;
            }
            let other = if truthy(item.get("is_grouped")) {
                sub(item, "group_info").map(|g| str_of(g, "identifier"))
            } else {
                sub(item, "expose")
                    .and_then(|e| e.get("identifier"))
                    .map(to_str)
            };
            if other.as_deref() == Some(identifier) {
                error = Some(t("This identifier is used by another handler.", &[]));
            }
        }
    }
    error
}

/// `validateOptionsForm()`: `validateExposeForm()` of an exposed filter.
pub fn validate(h: &Handler, _form: &PhpArray, state: &mut FormState, cx: &Cx<'_>) {
    if truthy(h.opt("exposed")) && truthy(h.opt("is_grouped")) {
        super::group::validate(h, state, cx);
        return;
    }
    // valueValidate().
    super::in_operator::validate(h, state);
    if !truthy(h.opt("exposed")) {
        validate_valid_time(h, state);
        return;
    }
    let get = |state: &FormState, key: &str| {
        state
            .get_value("options")
            .and_then(Value::as_array)
            .and_then(|o| sub(o, "expose"))
            .and_then(|e| e.get(key))
            .cloned()
    };
    if let Some(Value::Array(roles)) = get(state, "remember_roles") {
        let mut filtered = PhpArray::new();
        for (k, v) in roles.iter() {
            if rupal_typed_data::php::to_bool(v) {
                filtered.insert(k.clone(), v.clone());
            }
        }
        let mut options = state
            .get_value("options")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        rupal_form::php::arr_mut(&mut options, "expose")
            .insert("remember_roles", Value::Array(filtered));
        state.set_value("options", Value::Array(options));
    }
    let identifier = get(state, "identifier")
        .map(|v| to_str(&v))
        .unwrap_or_default();
    if let Some(error) = identifier_error(h, &identifier, cx) {
        let _ = state.set_error_by_name("options][expose][identifier", error);
    }
    let limit =
        get(state, "operator_limit_selection").is_some_and(|v| rupal_typed_data::php::to_bool(&v));
    if limit {
        let selected = state
            .get_value("options")
            .and_then(Value::as_array)
            .map(|o| str_of(o, "operator"))
            .unwrap_or_default();
        let listed = match get(state, "operator_list") {
            Some(Value::Array(l)) => l.iter().any(|(_, v)| to_str(v) == selected),
            _ => false,
        };
        if !listed {
            let label = operators(h, cx)
                .get(selected.as_str())
                .map(to_str)
                .unwrap_or_default();
            let _ = state.set_error_by_name(
                "options][expose][operator_list",
                t(
                    "You selected the \"@operator\" operator as the default value but is not included in the list of limited operators.",
                    &[("@operator", Value::str(&label))],
                ),
            );
        }
    }
    // Date::validateOptionsForm(): an exposed filter that is required
    // checks its value too.
    if get(state, "required").is_some_and(|v| rupal_typed_data::php::to_bool(&v)) {
        validate_valid_time(h, state);
    }
}

/// `submitOptionsForm()`: the buttons are not stored.
pub fn submit(h: &Handler, state: &mut FormState) {
    let Some(Value::Array(mut options)) = state.get_value("options").cloned() else {
        return;
    };
    options.remove("expose_button");
    options.remove("group_button");
    // valueSubmit().
    if super::in_operator::handles(h) && !truthy(h.opt("is_grouped")) {
        super::in_operator::submit(h, &mut options);
    }
    if truthy(h.opt("exposed")) && truthy(h.opt("is_grouped")) {
        super::group::submit(&mut options);
    }
    state.set_value("options", Value::Array(options));
}

/// default_admin's `formViewsUiConfigItemFormAlter()` on `$form['options']`
/// of a filter (no clearfix markup, `views-group-box--operator`/`--value`
/// in a `views-config-group-region`).
pub fn default_admin_alter(options: &mut PhpArray) {
    options.remove("clear_markup_start");
    options.remove("clear_markup_end");
    for key in ["expose_button", "group_button"] {
        if let Some(Value::Array(el)) = options.get_mut(key)
            && let Some(prefix) = el.get("#prefix").map(to_str)
        {
            el.insert("#prefix", Value::str(&prefix.replace("clearfix", "")));
        }
    }
    let prefix_of = |options: &PhpArray, key: &str| {
        sub(options, key).and_then(|e| e.get("#prefix")).map(to_str)
    };
    if let Some(prefix) = prefix_of(options, "operator") {
        for left in ["views-left-30", "views-left-40"] {
            if prefix.contains(left) {
                let new = format!(
                    "<div class=\"views-config-group-region\">{}",
                    prefix.replace(left, "views-group-box--operator")
                );
                rupal_form::php::arr_mut(options, "operator").insert("#prefix", Value::str(&new));
                let value = rupal_form::php::arr_mut(options, "value");
                let suffix = value.get("#suffix").map(to_str).unwrap_or_default();
                value.insert("#suffix", Value::str(&format!("{suffix}</div>")));
            }
        }
    }
    let wrapper = "<div id=\"edit-options-value-wrapper\">";
    if let Some(prefix) = prefix_of(options, "value")
        && prefix.contains(wrapper)
    {
        let value = rupal_form::php::arr_mut(options, "value");
        value.insert("#prefix", Value::str(&prefix.replace(wrapper, "")));
        let suffix = value.get("#suffix").map(to_str).unwrap_or_default();
        value.insert("#suffix", Value::str(&suffix.replacen("</div>", "", 1)));
    }
    if let Some(prefix) = prefix_of(options, "value") {
        for right in ["views-right-70", "views-right-60"] {
            if prefix.contains(right) {
                rupal_form::php::arr_mut(options, "value").insert(
                    "#prefix",
                    Value::str(&prefix.replace(right, "views-group-box--value")),
                );
            }
        }
    }
    if !prefix_of(options, "value").is_some_and(|p| p.contains("views-group-box--value")) {
        let value = rupal_form::php::arr_mut(options, "value");
        let prefix = value.get("#prefix").map(to_str).unwrap_or_default();
        let suffix = value.get("#suffix").map(to_str).unwrap_or_default();
        value.insert(
            "#prefix",
            Value::str(&format!(
                "<div class=\"views-group-box views-group-box--value\">{prefix}"
            )),
        );
        value.insert("#suffix", Value::str(&format!("{suffix}</div>")));
    }
    for key in ["operator", "value"] {
        if let Some(el) = sub(options, key)
            && el.contains_key("#prefix")
            && el.len() == 2
            && truthy(el.get("#suffix"))
        {
            options.remove(key);
        }
    }
}
