//! Grouped filters: the options form of
//! an exposed filter with `is_grouped` (`FilterPluginBase::
//! buildExposedFiltersGroupForm()`: identifier, label, description,
//! optional, multiple, widget, remember, the group items with their
//! operator and value, the default group), `buildGroupValidate()`,
//! `buildGroupSubmit()`, the "Grouped filters"/"Single filter" button
//! (`buildGroupForm()` with `buildGroupOptions()`) and "Add another item"
//! (`addGroupForm()`), for the `string`, `numeric` and `date` filters.

use rupal_form::FormState;
use rupal_form::php::{key_str, str_of, t, to_str};
use rupal_php_compat::{ArrayKey, PhpArray, Value};

use super::{Cx, Handler, PRE_RENDER_FLATTEN_DATA, element, sub, truthy};
use crate::arr;

/// `operators()[$op]['values']` of the string and numeric filters.
#[must_use]
pub fn operator_values(op: &str) -> i64 {
    match op {
        "empty" | "not empty" => 0,
        "between" | "not between" => 2,
        _ => 1,
    }
}

/// `FormHelper::rewriteStatesSelector()`: every `#states` condition on
/// `old` reads `new`, recursively.
pub fn rewrite_states_selector(el: &mut PhpArray, old: &str, new: &str) {
    if let Some(Value::Array(states)) = el.get_mut("#states") {
        for (_, conditions) in states.iter_mut() {
            let Value::Array(conditions) = conditions else {
                continue;
            };
            rewrite_conditions(conditions, old, new);
        }
    }
    let keys: Vec<ArrayKey> = el
        .iter()
        .filter(|(k, v)| !key_str(k).starts_with('#') && matches!(v, Value::Array(_)))
        .map(|(k, _)| k.clone())
        .collect();
    for k in keys {
        if let Some(Value::Array(child)) = el.get_mut(k) {
            rewrite_states_selector(child, old, new);
        }
    }
}

fn rewrite_conditions(conditions: &mut PhpArray, old: &str, new: &str) {
    let renamed: Vec<(ArrayKey, Value)> = conditions
        .iter()
        .map(|(k, v)| {
            let mut v = v.clone();
            if let (ArrayKey::Int(_), Value::Array(inner)) = (k, &mut v) {
                rewrite_conditions(inner, old, new);
            }
            let k = if key_str(k) == old {
                ArrayKey::php(new.as_bytes())
            } else {
                k.clone()
            };
            (k, v)
        })
        .collect();
    let mut out = PhpArray::new();
    for (k, v) in renamed {
        out.insert(k, v);
    }
    *conditions = out;
}

/// `buildGroupOptions()`: the `group_info` of a filter that becomes
/// grouped.
#[must_use]
pub fn group_options(h: &Handler) -> PhpArray {
    arr(&[
        ("label", Value::str(&h.title())),
        ("description", Value::Null),
        ("identifier", Value::str(&h.id())),
        ("optional", Value::Bool(true)),
        ("widget", Value::str("select")),
        ("multiple", Value::Bool(false)),
        ("remember", Value::Bool(false)),
        ("default_group", Value::str("All")),
        ("default_group_multiple", Value::Array(PhpArray::new())),
        ("group_items", Value::Array(PhpArray::new())),
    ])
}

/// The group items the form shows: the stored ones, or three empty items
/// (`array_fill(1, 3, [])`) for a new group.
#[must_use]
pub fn group_items(h: &Handler) -> PhpArray {
    let items = h
        .opt("group_info.group_items")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    if !items.is_empty() {
        return items;
    }
    let mut out = PhpArray::new();
    for i in 1..=3 {
        out.insert(ArrayKey::Int(i), Value::Array(PhpArray::new()));
    }
    out
}

/// The operator select and the value element of one group item row
/// (`operatorForm()`, `valueForm()` with the rewritten `#states`).
fn row_widgets(
    h: &Handler,
    id: &str,
    item: &PhpArray,
    ops: &PhpArray,
    one_value: &[String],
) -> (PhpArray, PhpArray) {
    let selector = format!(":input[name=\"options[group_info][group_items][{id}][operator]\"]");
    // PHP's select has an empty title; Rupal's HTML labels it for
    // assistive technology (axe `select-name`).
    let mut operator = arr(&[
        ("#type", Value::str("select")),
        ("#title", t("Operator", &[])),
        ("#title_display", Value::str("invisible")),
        ("#options", Value::Array(ops.clone())),
        (
            "#default_value",
            h.opt("operator").cloned().unwrap_or(Value::Null),
        ),
    ]);
    let mut value = if h.plugin == "string" {
        let mut visible = PhpArray::new();
        for op in one_value {
            let mut cond = PhpArray::new();
            cond.insert(
                ":input[name=\"options[operator]\"]",
                element(&[("value", Value::str(op))]),
            );
            visible.push(Value::Array(cond));
        }
        arr(&[
            ("#type", Value::str("textfield")),
            ("#title", t("Value", &[])),
            ("#title_display", Value::str("invisible")),
            ("#size", Value::Int(30)),
            (
                "#default_value",
                h.opt("value").cloned().unwrap_or(Value::Null),
            ),
            ("#states", element(&[("visible", Value::Array(visible))])),
        ])
    } else {
        let mut v = super::filter::numeric_value_form(h);
        v.remove("#prefix");
        v.remove("#suffix");
        v
    };
    rewrite_states_selector(&mut value, ":input[name=\"options[operator]\"]", &selector);
    let stored_value = item.get("value");
    let children: Vec<ArrayKey> = value
        .iter()
        .filter(|(k, _)| !key_str(k).starts_with('#'))
        .map(|(k, _)| k.clone())
        .collect();
    if children.is_empty() {
        if let Some(v) = stored_value
            && !to_str(v).is_empty()
        {
            value.insert("#default_value", v.clone());
        }
    } else {
        for child in children {
            let Some(Value::Array(el)) = value.get_mut(child.clone()) else {
                continue;
            };
            let on_row = el
                .get("#states")
                .and_then(Value::as_array)
                .and_then(|s| s.get("visible"))
                .and_then(Value::as_array)
                .is_some_and(|visible| {
                    visible.iter().any(|(_, c)| {
                        c.as_array()
                            .is_some_and(|c| c.contains_key(selector.as_str()))
                    })
                });
            if on_row {
                // PHP empties the title; Rupal keeps it for assistive
                // technology, not shown.
                el.insert("#title_display", Value::str("invisible"));
            }
            if let Some(Value::Array(stored)) = stored_value
                && let Some(v) = stored.get(child.clone())
            {
                el.insert("#default_value", v.clone());
            }
        }
    }
    if truthy(item.get("operator")) {
        operator.insert(
            "#default_value",
            item.get("operator").cloned().unwrap_or(Value::Null),
        );
    }
    (operator, value)
}

/// `buildExposedFiltersGroupForm()` into the options form (`group_info`,
/// flattened before rendering).
pub fn build(
    h: &Handler,
    form: &mut PhpArray,
    state: &FormState,
    ops: &PhpArray,
    one_value: &[String],
) {
    form.insert("#theme", Value::str("views_ui_build_group_filter_form"));
    let pre = rupal_form::php::arr_mut(form, "#pre_render");
    let mut list = PhpArray::new();
    list.push(Value::str(PRE_RENDER_FLATTEN_DATA));
    for (_, v) in pre.iter() {
        list.push(v.clone());
    }
    *pre = list;
    let opt = |k: &str| {
        h.opt(&format!("group_info.{k}"))
            .cloned()
            .unwrap_or(Value::Null)
    };
    let identifier = {
        let stored = h.opt_str("group_info.identifier");
        if stored.is_empty() {
            format!("group_{}", h.opt_str("expose.identifier"))
        } else {
            stored
        }
    };
    let restricted =
        "\"value\", \"q\", \"destination\", \"_format\", \"_wrapper_format\", \"token\"";
    let mut info = arr(&[
        ("#flatten", Value::Bool(true)),
        (
            "identifier",
            element(&[
                ("#type", Value::str("textfield")),
                ("#default_value", Value::str(&identifier)),
                ("#title", t("Filter identifier", &[])),
                ("#size", Value::Int(40)),
                (
                    "#description",
                    t(
                        "This will appear in the URL after the ? to identify this filter. Cannot be blank. Only letters, digits and the dot (\".\"), hyphen (\"-\"), underscore (\"_\"), and tilde (\"~\") characters are allowed. @reserved_identifiers are reserved words and cannot be used.",
                        &[("@reserved_identifiers", Value::str(restricted))],
                    ),
                ),
            ]),
        ),
        (
            "label",
            element(&[
                ("#type", Value::str("textfield")),
                ("#default_value", opt("label")),
                ("#title", t("Label", &[])),
                ("#size", Value::Int(40)),
            ]),
        ),
        (
            "description",
            element(&[
                ("#type", Value::str("textfield")),
                ("#default_value", opt("description")),
                ("#title", t("Description", &[])),
                ("#size", Value::Int(60)),
            ]),
        ),
        (
            "optional",
            element(&[
                ("#type", Value::str("checkbox")),
                ("#title", t("Optional", &[])),
                (
                    "#description",
                    t(
                        "This exposed filter is optional and will have added options to allow it not to be set.",
                        &[],
                    ),
                ),
                ("#default_value", opt("optional")),
            ]),
        ),
        (
            "multiple",
            element(&[
                ("#type", Value::str("checkbox")),
                ("#title", t("Allow multiple selections", &[])),
                (
                    "#description",
                    t("Enable to allow users to select multiple items.", &[]),
                ),
                ("#default_value", opt("multiple")),
            ]),
        ),
        (
            "widget",
            element(&[
                ("#type", Value::str("radios")),
                ("#default_value", opt("widget")),
                ("#title", t("Widget type", &[])),
                (
                    "#options",
                    element(&[("radios", t("Radios", &[])), ("select", t("Select", &[]))]),
                ),
                (
                    "#description",
                    t(
                        "Select which kind of widget will be used to render the group of filters",
                        &[],
                    ),
                ),
            ]),
        ),
        (
            "remember",
            element(&[
                ("#type", Value::str("checkbox")),
                ("#title", t("Remember", &[])),
                (
                    "#description",
                    t("Remember the last setting the user gave this filter.", &[]),
                ),
                ("#default_value", opt("remember")),
            ]),
        ),
    ]);
    let mut groups = arr(&[("All", t("- Any -", &[]))]);
    let items = group_items(h);
    let count = i64::try_from(items.len()).unwrap_or(0);
    let mut rows = PhpArray::new();
    let submitted_items = state
        .get_value("options")
        .and_then(Value::as_array)
        .and_then(|o| sub(o, "group_info"))
        .and_then(|g| sub(g, "group_items"))
        .cloned()
        .unwrap_or_default();
    let mut weight = 0i64;
    for (item_id, item) in items.iter() {
        let removed = submitted_items
            .get(item_id.clone())
            .and_then(Value::as_array)
            .is_some_and(|r| truthy(r.get("remove")));
        if removed {
            continue;
        }
        let empty = PhpArray::new();
        let item = item.as_array().unwrap_or(&empty);
        let id = key_str(item_id);
        groups.insert(
            item_id.clone(),
            t("Grouping @id", &[("@id", Value::str(&id))]),
        );
        let (operator, value) = row_widgets(h, &id, item, ops, one_value);
        let title = str_of(item, "title");
        rows.insert(
            item_id.clone(),
            element(&[
                (
                    "title",
                    element(&[
                        ("#title", t("Label", &[])),
                        ("#title_display", Value::str("invisible")),
                        ("#type", Value::str("textfield")),
                        ("#size", Value::Int(20)),
                        ("#default_value", Value::str(&title)),
                    ]),
                ),
                ("operator", Value::Array(operator)),
                ("value", Value::Array(value)),
                (
                    "remove",
                    element(&[
                        ("#type", Value::str("checkbox")),
                        ("#id", Value::str(&format!("views-removed-{id}"))),
                        (
                            "#attributes",
                            element(&[(
                                "class",
                                rupal_form::php::list(&["views-remove-checkbox"]),
                            )]),
                        ),
                        ("#default_value", Value::Int(0)),
                        // Rupal's form has no JavaScript remove link: the
                        // checkbox is labelled.
                        ("#title", t("Remove", &[])),
                    ]),
                ),
                (
                    "weight",
                    element(&[
                        ("#title", t("Weight", &[])),
                        ("#title_display", Value::str("invisible")),
                        ("#type", Value::str("weight")),
                        ("#delta", Value::Int(count)),
                        ("#default_value", Value::Int(weight)),
                        (
                            "#attributes",
                            element(&[("class", rupal_form::php::list(&["weight"]))]),
                        ),
                    ]),
                ),
            ]),
        );
        weight += 1;
    }
    info.insert("group_items", Value::Array(rows));
    info.insert(
        "default_group",
        element(&[
            ("#type", Value::str("radios")),
            ("#options", Value::Array(groups.clone())),
            ("#default_value", opt("default_group")),
            ("#required", Value::Bool(true)),
            ("#title", t("Default", &[])),
            (
                "#attributes",
                element(&[("class", rupal_form::php::list(&["default-radios"]))]),
            ),
        ]),
    );
    info.insert(
        "default_group_multiple",
        element(&[
            ("#type", Value::str("checkboxes")),
            ("#options", Value::Array(groups)),
            ("#default_value", {
                let v = opt("default_group_multiple");
                if matches!(v, Value::Array(_)) {
                    v
                } else {
                    Value::Array(PhpArray::new())
                }
            }),
            ("#title", t("Default (multiple selections)", &[])),
            (
                "#attributes",
                element(&[("class", rupal_form::php::list(&["default-checkboxes"]))]),
            ),
        ]),
    );
    info.insert(
        "add_group",
        element(&[
            (
                "#prefix",
                Value::str("<div class=\"views-build-group clear-block\">"),
            ),
            ("#suffix", Value::str("</div>")),
            ("#type", Value::str("submit")),
            ("#value", t("Add another item", &[])),
            ("#submit", rupal_form::php::list(&["::addGroupForm"])),
        ]),
    );
    form.insert("group_info", Value::Array(info));
}

/// The "Single filter" variant of the group button of a grouped filter.
pub fn single_filter_button(form: &mut PhpArray) {
    let Some(Value::Array(button)) = form.get_mut("group_button") else {
        return;
    };
    button.remove("markup");
    if let Some(Value::Array(b)) = button.get_mut("button") {
        b.insert("#value", t("Single filter", &[]));
    }
    if let Some(Value::Array(radios)) = button.get_mut("radios")
        && let Some(Value::Array(r)) = radios.get_mut("radios")
    {
        r.insert("#default_value", Value::Int(1));
    }
}

/// The variables of Rupal's `views-ui-build-group-filter-form` template:
/// `rows` (per group item: `id`, `title`, `operator`, `value`, `remove`,
/// `weight`), the part of `preprocessBuildGroupFilterForm()` Rupal's HTML
/// needs.
pub fn preprocess(v: &mut PhpArray) {
    let form = match v.get("form") {
        Some(Value::Array(f)) => f.clone(),
        _ => return,
    };
    // The options form is flattened (`group_info` moved up) before render;
    // read both places.
    let items = sub(&form, "group_items")
        .or_else(|| sub(&form, "group_info").and_then(|g| sub(g, "group_items")))
        .cloned()
        .unwrap_or_default();
    let mut rows = PhpArray::new();
    for (id, item) in items.iter() {
        if key_str(id).starts_with('#') {
            continue;
        }
        let Value::Array(item) = item else { continue };
        let mut row = PhpArray::new();
        row.insert("id", Value::str(&key_str(id)));
        for k in ["title", "operator", "value", "remove", "weight"] {
            row.insert(k, item.get(k).cloned().unwrap_or(Value::Null));
        }
        rows.push(Value::Array(row));
    }
    v.insert("rows", Value::Array(rows));
}

/// `hasValidGroupedValue()`.
fn has_valid_value(group: &PhpArray) -> bool {
    let need = operator_values(&str_of(group, "operator"));
    if need == 0 {
        return true;
    }
    match group.get("value") {
        Some(Value::Array(values)) => {
            let n = values
                .iter()
                .filter(|(_, v)| {
                    // arrayFilterZero(): non-empty values and '0'.
                    rupal_typed_data::php::to_bool(v) || to_str(v) == "0"
                })
                .count();
            i64::try_from(n).unwrap_or(0) >= need
        }
        Some(v @ Value::String(_)) => !to_str(v).trim().is_empty(),
        _ => false,
    }
}

/// `buildGroupValidate()`: the identifier and each item's label and value.
pub fn validate(h: &Handler, state: &mut FormState, cx: &Cx<'_>) {
    let info = state
        .get_value("options")
        .and_then(Value::as_array)
        .and_then(|o| sub(o, "group_info"))
        .cloned()
        .unwrap_or_default();
    if !info.is_empty() {
        let identifier = str_of(&info, "identifier");
        if let Some(error) = super::filter::identifier_error(h, &identifier, cx) {
            let _ = state.set_error_by_name("options][group_info][identifier", error);
        }
    }
    let Some(items) = sub(&info, "group_items") else {
        return;
    };
    for (id, group) in items.iter() {
        let Value::Array(group) = group else { continue };
        if truthy(group.get("remove")) {
            continue;
        }
        let valid = has_valid_value(group);
        let title = str_of(group, "title");
        let id = key_str(id);
        if valid && title.is_empty() {
            let message = if operator_values(&str_of(group, "operator")) == 0 {
                "A label is required for the specified operator."
            } else {
                "A label is required if the value for this item is defined."
            };
            let _ = state.set_error_by_name(
                &format!("options][group_info][group_items][{id}][title"),
                t(message, &[]),
            );
        }
        if !valid && !title.is_empty() {
            let _ = state.set_error_by_name(
                &format!("options][group_info][group_items][{id}][value"),
                t(
                    "A value is required if the label for this item is defined.",
                    &[],
                ),
            );
        }
    }
}

/// `buildGroupSubmit()` on the submitted `options` values: the items in
/// weight order without `remove`/`weight`, renumbered from 1 (removed items
/// keep their number), the default group renumbered,
/// `default_group_multiple` filtered.
pub fn submit(options: &mut PhpArray) {
    let info = rupal_form::php::arr_mut(options, "group_info");
    let items = match info.get("group_items") {
        Some(Value::Array(i)) => i.clone(),
        _ => PhpArray::new(),
    };
    // uasort() with SortArray::sortByWeightElement() (stable).
    let mut sorted: Vec<(ArrayKey, Value)> =
        items.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
    let weight = |v: &Value| {
        v.as_array()
            .and_then(|a| a.get("weight"))
            .map_or(0.0, |w| to_str(w).parse::<f64>().unwrap_or(0.0))
    };
    sorted.sort_by(|a, b| {
        weight(&a.1)
            .partial_cmp(&weight(&b.1))
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    let default = info.get("default_group").map(to_str).unwrap_or_default();
    let mut groups = PhpArray::new();
    let mut new_default: Option<i64> = None;
    for (new_id, (id, group)) in (1i64..).zip(sorted) {
        let mut group = group.as_array().cloned().unwrap_or_default();
        if !truthy(group.get("remove")) {
            group.remove("remove");
            group.remove("weight");
            groups.insert(ArrayKey::Int(new_id), Value::Array(group));
            if default == key_str(&id) {
                new_default = Some(new_id);
            }
        }
    }
    if let Some(d) = new_default {
        info.insert("default_group", Value::Int(d));
    }
    let mut multiple = PhpArray::new();
    if let Some(Value::Array(m)) = info.get("default_group_multiple") {
        for (k, v) in m.iter() {
            if rupal_typed_data::php::to_bool(v) {
                multiple.insert(k.clone(), v.clone());
            }
        }
    }
    info.insert("default_group_multiple", Value::Array(multiple));
    info.insert("group_items", Value::Array(groups));
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn submit_renumbers_by_weight() {
        let mut items = PhpArray::new();
        items.insert(
            ArrayKey::Int(1),
            element(&[
                ("title", Value::str("A")),
                ("operator", Value::str("contains")),
                ("value", Value::str("a")),
                ("remove", Value::Int(0)),
                ("weight", Value::str("1")),
            ]),
        );
        items.insert(
            ArrayKey::Int(2),
            element(&[
                ("title", Value::str("B")),
                ("operator", Value::str("=")),
                ("value", Value::str("b")),
                ("remove", Value::Int(0)),
                ("weight", Value::str("0")),
            ]),
        );
        let mut options = arr(&[(
            "group_info",
            element(&[
                ("default_group", Value::str("1")),
                ("default_group_multiple", element(&[("1", Value::Int(0))])),
                ("group_items", Value::Array(items)),
            ]),
        )]);
        submit(&mut options);
        let info = sub(&options, "group_info").unwrap();
        let items = sub(info, "group_items").unwrap();
        assert_eq!(str_of(sub(items, "1").unwrap(), "title"), "B");
        assert!(!sub(items, "1").unwrap().contains_key("weight"));
        assert_eq!(info.get("default_group"), Some(&Value::Int(2)));
        assert!(sub(info, "default_group_multiple").unwrap().is_empty());
    }

    #[test]
    fn valid_values() {
        let g = |op: &str, v: Value| arr(&[("operator", Value::str(op)), ("value", v)]);
        assert!(has_valid_value(&g("empty", Value::str(""))));
        assert!(!has_valid_value(&g("contains", Value::str(" "))));
        assert!(has_valid_value(&g(
            "between",
            element(&[("min", Value::str("0")), ("max", Value::str("3"))])
        )));
    }

    #[test]
    fn selector_rewrite() {
        let mut cond = PhpArray::new();
        cond.insert(
            ":input[name=\"options[operator]\"]",
            element(&[("value", Value::str("="))]),
        );
        let mut visible = PhpArray::new();
        visible.push(Value::Array(cond));
        let mut el = arr(&[("#states", element(&[("visible", Value::Array(visible))]))]);
        rewrite_states_selector(&mut el, ":input[name=\"options[operator]\"]", "X");
        let cond = sub(sub(&el, "#states").unwrap(), "visible")
            .and_then(|v| v.get(ArrayKey::Int(0)))
            .and_then(Value::as_array)
            .unwrap();
        assert!(cond.contains_key("X") && !cond.contains_key(":input[name=\"options[operator]\"]"));
    }
}
