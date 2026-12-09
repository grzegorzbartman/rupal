//! Element types of admin listings: `table` (`Table`:
//! `preRenderTable()` with `#tabledrag`), `dropbutton` and `operations`
//! (`Dropbutton::preRenderDropbutton()`), and default_admin's operations
//! pre-render (`ThemeHooks::operations()`: `#dropbutton_type` extrasmall).
//!
//! `tableselect` (`Tableselect`: checkboxes in the first column, the
//! multiple variant).
//!
//! Not ported: `#tableselect` of `table` (`processTable()` only keeps the
//! element), `validateTable()`, the radios of a `tableselect` without
//! `#multiple`.

use std::sync::Arc;
use std::sync::atomic::{AtomicI64, Ordering};

use rupal_php_compat::{PhpArray, Value};
use rupal_render::ElementInfoManager;

use crate::php::{self, children};

/// `Table::preRenderTable`.
pub const PRE_RENDER_TABLE: &str = "Drupal\\Core\\Render\\Element\\Table::preRenderTable";
/// `Table::processTable`.
pub const PROCESS_TABLE: &str = "Drupal\\Core\\Render\\Element\\Table::processTable";
/// `Dropbutton::preRenderDropbutton`.
pub const PRE_RENDER_DROPBUTTON: &str =
    "Drupal\\Core\\Render\\Element\\Dropbutton::preRenderDropbutton";
/// `Operations::preRenderDropbutton` (inherited).
pub const PRE_RENDER_OPERATIONS: &str =
    "Drupal\\Core\\Render\\Element\\Operations::preRenderDropbutton";
/// default_admin's `ThemeHooks::operations`.
pub const DEFAULT_ADMIN_OPERATIONS: &str = "Drupal\\default_admin\\Hook\\ThemeHooks::operations";

fn list(items: &[&str]) -> Value {
    php::list(items)
}

/// Registers `table`, `dropbutton` and `operations` (PHP `getInfo()`).
pub fn register_info(info: &mut ElementInfoManager) {
    let mut table = PhpArray::new();
    table.insert("#header", Value::Array(PhpArray::new()));
    table.insert("#rows", Value::Array(PhpArray::new()));
    table.insert("#empty", Value::str(""));
    table.insert("#input", Value::Bool(true));
    table.insert("#tree", Value::Bool(true));
    table.insert("#tableselect", Value::Bool(false));
    table.insert("#sticky", Value::Bool(false));
    table.insert("#responsive", Value::Bool(true));
    table.insert("#multiple", Value::Bool(true));
    table.insert("#js_select", Value::Bool(true));
    table.insert("#process", list(&[PROCESS_TABLE]));
    table.insert("#tabledrag", Value::Array(PhpArray::new()));
    table.insert("#pre_render", list(&[PRE_RENDER_TABLE]));
    table.insert("#theme", Value::str("table"));
    table.insert("#defaults_loaded", Value::Bool(true));
    info.register("table", table);
    let mut dropbutton = PhpArray::new();
    dropbutton.insert("#pre_render", list(&[PRE_RENDER_DROPBUTTON]));
    dropbutton.insert("#theme", Value::str("links__dropbutton"));
    dropbutton.insert("#defaults_loaded", Value::Bool(true));
    info.register("dropbutton", dropbutton);
    let mut operations = PhpArray::new();
    operations.insert("#theme", Value::str("links__dropbutton__operations"));
    operations.insert("#pre_render", list(&[PRE_RENDER_OPERATIONS]));
    operations.insert("#defaults_loaded", Value::Bool(true));
    info.register("operations", operations);
    // Tableselect::getInfo() (+ the `#value_callback` of the manager).
    let ts = "Drupal\\Core\\Render\\Element\\Tableselect::";
    let mut tableselect = PhpArray::new();
    tableselect.insert("#input", Value::Bool(true));
    tableselect.insert("#js_select", Value::Bool(true));
    tableselect.insert("#multiple", Value::Bool(true));
    tableselect.insert("#responsive", Value::Bool(true));
    tableselect.insert("#sticky", Value::Bool(false));
    tableselect.insert(
        "#pre_render",
        list(&[
            &format!("{ts}preRenderTable"),
            &format!("{ts}preRenderTableselect"),
        ]),
    );
    tableselect.insert("#process", list(&[&format!("{ts}processTableselect")]));
    tableselect.insert("#options", Value::Array(PhpArray::new()));
    tableselect.insert("#empty", Value::str(""));
    tableselect.insert("#theme", Value::str("table__tableselect"));
    tableselect.insert("#value_callback", Value::str(&format!("{ts}valueCallback")));
    tableselect.insert("#defaults_loaded", Value::Bool(true));
    info.register("tableselect", tableselect);
    // Label::getInfo().
    let mut label = PhpArray::new();
    label.insert("#theme", Value::str("form_element_label"));
    info.register("label", label);
}

/// default_admin's `hook_element_info_alter()` for `operations`: its
/// pre-render first, and `core/drupal.dialog.ajax`.
pub fn default_admin_alter(info: &mut ElementInfoManager) {
    info.alter(|types| {
        if let Some(op) = types.get_mut("operations") {
            let mut l = PhpArray::new();
            l.push(Value::str(DEFAULT_ADMIN_OPERATIONS));
            if let Some(Value::Array(old)) = op.get("#pre_render") {
                for (_, v) in old.iter() {
                    l.push(v.clone());
                }
            }
            op.insert("#pre_render", Value::Array(l));
            php::push(
                php::arr_mut(op, "#attached"),
                "library",
                Value::str(rupal_template::library_map::core::DRUPAL_DIALOG_AJAX),
            );
        }
    });
}

/// `ThemeHooks::operations()`.
pub fn default_admin_operations(mut el: PhpArray) -> PhpArray {
    if php::get(&el, "#dropbutton_type").is_none_or(|v| php::to_str(v).is_empty()) {
        el.insert("#dropbutton_type", Value::str("extrasmall"));
    }
    el
}

/// `Tableselect::processTableselect()` (multiple): a checkbox child for
/// each option.
pub fn process_tableselect(mut el: PhpArray) -> PhpArray {
    let value = php::arr(&el, "#value");
    el.insert("#tree", Value::Bool(true));
    let options = php::arr(&el, "#options");
    if options.is_empty() {
        el.insert("#value", Value::Array(PhpArray::new()));
        return el;
    }
    if php::get(&el, "#default_value").is_none_or(|d| matches!(d, Value::Null | Value::Int(0))) {
        el.insert("#default_value", Value::Array(PhpArray::new()));
    }
    let attributes = php::get(&el, "#attributes").cloned().unwrap_or(Value::Null);
    let ajax = php::get(&el, "#ajax").cloned().unwrap_or(Value::Null);
    for (key, option) in options.iter() {
        if el.contains_key(key.clone()) {
            continue;
        }
        let title = option
            .as_array()
            .and_then(|o| o.get("title"))
            .and_then(Value::as_array)
            .and_then(|t| t.get("data"))
            .and_then(Value::as_array)
            .and_then(|d| d.get("#title"))
            .filter(|t| !crate::php::to_str(t).is_empty())
            .map_or(Value::str(""), |t| {
                php::t("Update @title", &[("@title", t.clone())])
            });
        let key_v = php::key_value(key);
        let mut child = PhpArray::new();
        child.insert("#type", Value::str("checkbox"));
        child.insert("#title", title);
        child.insert("#title_display", Value::str("invisible"));
        child.insert("#return_value", key_v.clone());
        child.insert(
            "#default_value",
            if value.contains_key(key.clone()) {
                key_v
            } else {
                Value::Null
            },
        );
        child.insert("#attributes", attributes.clone());
        child.insert("#ajax", ajax.clone());
        if let Some(w) = option.as_array().and_then(|o| o.get("#weight")) {
            child.insert("#weight", w.clone());
        }
        el.insert(key.clone(), Value::Array(child));
    }
    el
}

/// `Tableselect::preRenderTableselect()`: a row for each option, the
/// (processed) checkbox in the first cell. PHP renders the checkbox to a
/// string here; the cell holds the element, which the table template
/// renders in the same place.
pub fn pre_render_tableselect(mut el: PhpArray) -> PhpArray {
    let header = php::arr(&el, "#header");
    let options = php::arr(&el, "#options");
    let mut rows = PhpArray::new();
    let mut new_header = PhpArray::new();
    if !options.is_empty() {
        for key in children(&el, false) {
            let Some(Value::Array(child)) = el.get(key.clone()) else {
                continue;
            };
            let option = options.get(key.clone()).and_then(Value::as_array);
            let mut row = PhpArray::new();
            let mut data = PhpArray::new();
            let mut cell = PhpArray::new();
            cell.insert("data", Value::Array(child.clone()));
            data.push(Value::Array(cell));
            for (field, _) in header.iter() {
                let Some(v) = option.and_then(|o| o.get(field.clone())) else {
                    continue;
                };
                match v {
                    Value::Array(cells) if !cells.contains_key("data") => {
                        for (_, c) in cells.iter() {
                            data.push(c.clone());
                        }
                    }
                    other => {
                        data.push(other.clone());
                    }
                }
            }
            row.insert("data", Value::Array(data));
            if let Some(Value::Array(attrs)) = option.and_then(|o| o.get("#attributes")) {
                for (k, v) in attrs.iter() {
                    if !row.contains_key(k.clone()) {
                        row.insert(k.clone(), v.clone());
                    }
                }
            }
            rows.push(Value::Array(row));
        }
        if php::truthy(&el, "#js_select") {
            php::push(
                php::arr_mut(&mut el, "#attached"),
                "library",
                Value::str(rupal_template::library_map::core::DRUPAL_TABLESELECT),
            );
            let mut all = PhpArray::new();
            all.insert("class", list(&["select-all"]));
            new_header.push(Value::Array(all));
        } else {
            new_header.push(Value::str(""));
        }
    }
    for (k, v) in header.iter() {
        match k {
            rupal_php_compat::ArrayKey::Int(_) => {
                new_header.push(v.clone());
            }
            rupal_php_compat::ArrayKey::Str(_) => {
                new_header.insert(k.clone(), v.clone());
            }
        }
    }
    el.insert("#header", Value::Array(new_header));
    el.insert("#rows", Value::Array(rows));
    el
}

/// `Dropbutton::preRenderDropbutton()`.
pub fn pre_render_dropbutton(mut el: PhpArray) -> PhpArray {
    php::push(
        php::arr_mut(&mut el, "#attached"),
        "library",
        Value::str(rupal_template::library_map::core::DRUPAL_DROPBUTTON),
    );
    php::push(
        php::arr_mut(&mut el, "#attributes"),
        "class",
        Value::str("dropbutton"),
    );
    let t = php::str_of(&el, "#dropbutton_type");
    if !t.is_empty() {
        php::push(
            php::arr_mut(&mut el, "#attributes"),
            "class",
            Value::str(&format!("dropbutton--{t}")),
        );
    }
    let mut wrappers = PhpArray::new();
    wrappers.push(Value::str("dropbutton_wrapper"));
    // `array_unshift()`: string keys (`hook => overrides`) stay.
    if let Some(Value::Array(old)) = el.get("#theme_wrappers") {
        for (k, v) in old.iter() {
            match k {
                rupal_php_compat::ArrayKey::Str(_) => {
                    wrappers.insert(k.clone(), v.clone());
                }
                rupal_php_compat::ArrayKey::Int(_) => {
                    wrappers.push(v.clone());
                }
            }
        }
    }
    el.insert("#theme_wrappers", Value::Array(wrappers));
    let sub = php::str_of(&el, "#subtype");
    if !sub.is_empty() {
        let theme = php::str_of(&el, "#theme");
        el.insert("#theme", Value::str(&format!("{theme}__{sub}")));
    }
    el
}

/// The element info of the form element types for a theme (with
/// default_admin's `hook_element_info_alter()` when the theme is
/// `default_admin`). Built once per process.
pub fn theme_element_info(theme: &str) -> &'static ElementInfoManager {
    static PLAIN: std::sync::OnceLock<ElementInfoManager> = std::sync::OnceLock::new();
    static DEFAULT_ADMIN: std::sync::OnceLock<ElementInfoManager> = std::sync::OnceLock::new();
    if theme == "default_admin" {
        DEFAULT_ADMIN.get_or_init(|| {
            let mut i = ElementInfoManager::with_core();
            crate::element_info::register(&mut i);
            crate::element_info::default_admin_alter(&mut i);
            i
        })
    } else {
        PLAIN.get_or_init(|| {
            let mut i = ElementInfoManager::with_core();
            crate::element_info::register(&mut i);
            i
        })
    }
}

/// Adds the element info defaults of `type_name` that `el` does not set
/// (`RendererInterface::render()` → `ElementInfoManager::getInfo()`), for
/// render arrays outside a form: list builders put `#type table`,
/// `operations`, `dropbutton` into pages that the form builder never sees.
pub fn with_element_info(el: &mut PhpArray, type_name: &str, theme: &str) {
    if el.get("#type").is_none() {
        el.insert("#type", Value::str(type_name));
    }
    for (k, v) in theme_element_info(theme).get_info(type_name).iter() {
        if el.get(k.clone()).is_none() {
            el.insert(k.clone(), v.clone());
        }
    }
}

/// A list builder's `#type table` (`EntityListBuilder::render()`): header,
/// rows, empty text and attributes, with the element info defaults.
#[must_use]
pub fn table_element(
    header: PhpArray,
    rows: PhpArray,
    empty: Value,
    attributes: PhpArray,
    theme: &str,
) -> PhpArray {
    let mut el = PhpArray::new();
    el.insert("#type", Value::str("table"));
    el.insert("#header", Value::Array(header));
    el.insert("#rows", Value::Array(rows));
    el.insert("#empty", empty);
    if !attributes.is_empty() {
        el.insert("#attributes", Value::Array(attributes));
    }
    with_element_info(&mut el, "table", theme);
    el
}

/// A list builder's `#type operations` (`EntityListBuilder::buildOperations()`)
/// with the element info defaults.
#[must_use]
pub fn operations_element(links: PhpArray, theme: &str) -> PhpArray {
    let mut el = PhpArray::new();
    el.insert("#type", Value::str("operations"));
    el.insert("#links", Value::Array(links));
    with_element_info(&mut el, "operations", theme);
    el
}

/// The `tabledrag:instance_counter` of `Table::attachTabledrag()` (PHP: a
/// `drupal_static`, so one per request; it numbers the drupalSettings
/// entries of each tabledrag group). One value per request: the page
/// context holds it and the page's renderers share it (a process-wide static was shared by concurrent requests).
#[derive(Debug, Clone, Default)]
pub struct TabledragCounter(Arc<AtomicI64>);

impl TabledragCounter {
    /// The next instance number (0, 1, ...).
    pub fn next(&self) -> i64 {
        self.0.fetch_add(1, Ordering::SeqCst)
    }
}

/// `Table::preRenderTable()` with a counter of its own (one table; tests
/// and renderers without a request).
pub fn pre_render_table(el: PhpArray) -> PhpArray {
    pre_render_table_with(el, &TabledragCounter::default())
}

/// `Table::preRenderTable()` with the request's tabledrag counter.
pub fn pre_render_table_with(mut el: PhpArray, counter: &TabledragCounter) -> PhpArray {
    let mut rows = php::arr(&el, "#rows");
    // A `tableselect`: preRenderTableselect() (next) builds the rows from
    // the checkbox children and replaces these.
    let tableselect = php::get(&el, "#type").is_some_and(|t| php::to_str(t) == "tableselect");
    for first in children(&el, false).into_iter().filter(|_| !tableselect) {
        let Some(Value::Array(row_el)) = el.get(first.clone()) else {
            continue;
        };
        let mut row = PhpArray::new();
        row.insert("data", Value::Array(PhpArray::new()));
        if let Some(Value::Array(attrs)) = row_el.get("#attributes") {
            for (k, v) in attrs.iter() {
                if row.get(k.clone()).is_none() {
                    row.insert(k.clone(), v.clone());
                }
            }
        }
        let mut data = PhpArray::new();
        for second in children(row_el, false) {
            let Some(Value::Array(cell)) = row_el.get(second.clone()) else {
                continue;
            };
            let mut column = PhpArray::new();
            column.insert("data", Value::Array(cell.clone()));
            if let Some(Value::Array(wa)) = cell.get("#wrapper_attributes") {
                for (k, v) in wa.iter() {
                    if column.get(k.clone()).is_none() {
                        column.insert(k.clone(), v.clone());
                    }
                }
            }
            data.push(Value::Array(column));
        }
        row.insert("data", Value::Array(data));
        rows.push(Value::Array(row));
    }
    // The rows hold the rendered children: drop them from the element so
    // they do not render twice (PHP: `#rows` hold references, the children
    // are marked printed when rendered as cells).
    if !tableselect {
        for k in children(&el, false) {
            el.remove(k);
        }
    }
    el.insert("#rows", Value::Array(rows));
    // Element::setAttributes(['id']) does not overwrite an attribute.
    if let Some(id) = el.get("#id").cloned()
        && php::get(&php::arr(&el, "#attributes"), "id").is_none()
    {
        php::arr_mut(&mut el, "#attributes").insert("id", id);
    }
    let header_count = php::arr(&el, "#header").len();
    if header_count > 0 && php::truthy(&el, "#sticky") {
        php::push(
            php::arr_mut(&mut el, "#attached"),
            "library",
            Value::str(rupal_template::library_map::core::DRUPAL_TABLEHEADER),
        );
        php::push(
            php::arr_mut(&mut el, "#attributes"),
            "class",
            Value::str("sticky-header"),
        );
    }
    if header_count > 0 && php::truthy(&el, "#responsive") {
        php::push(
            php::arr_mut(&mut el, "#attached"),
            "library",
            Value::str(rupal_template::library_map::core::DRUPAL_TABLERESPONSIVE),
        );
        php::push(
            php::arr_mut(&mut el, "#attributes"),
            "class",
            Value::str("responsive-enabled"),
        );
    }
    let tabledrag = php::arr(&el, "#tabledrag");
    let table_id = php::get(&php::arr(&el, "#attributes"), "id").map(php::to_str);
    if !tabledrag.is_empty()
        && let Some(table_id) = table_id
    {
        php::push(
            php::arr_mut(&mut el, "#attributes"),
            "class",
            Value::str("tabledrag-enabled"),
        );
        php::arr_mut(&mut el, "#attributes").insert("data-drupal-tabledrag", Value::str(&table_id));
        for (_, options) in tabledrag.iter() {
            let Value::Array(o) = options else { continue };
            attach_tabledrag(&mut el, o, &table_id, counter);
        }
    }
    el
}

/// `Table::attachTabledrag()`.
pub(crate) fn attach_tabledrag(
    el: &mut PhpArray,
    o: &PhpArray,
    table_id: &str,
    counter: &TabledragCounter,
) {
    let group = php::str_of(o, "group");
    let id = counter.next();
    let target = match o.get("subgroup") {
        Some(v) if !matches!(v, Value::Null) => v.clone(),
        _ => Value::str(&group),
    };
    let source = match o.get("source") {
        Some(v) if !matches!(v, Value::Null) => v.clone(),
        _ => target.clone(),
    };
    let mut setting = PhpArray::new();
    setting.insert("target", target);
    setting.insert("source", source);
    setting.insert(
        "relationship",
        o.get("relationship").cloned().unwrap_or(Value::Null),
    );
    setting.insert("action", o.get("action").cloned().unwrap_or(Value::Null));
    setting.insert(
        "hidden",
        o.get("hidden").cloned().unwrap_or(Value::Bool(true)),
    );
    setting.insert("limit", o.get("limit").cloned().unwrap_or(Value::Int(0)));
    let attached = php::arr_mut(el, "#attached");
    let settings = php::arr_mut(attached, "drupalSettings");
    let drag = php::arr_mut(settings, "tableDrag");
    let table = php::arr_mut(drag, table_id);
    let g = php::arr_mut(table, &group);
    g.insert(id, Value::Array(setting));
    php::push(
        attached,
        "library",
        Value::str(rupal_template::library_map::core::DRUPAL_TABLEDRAG),
    );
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

    fn classes(el: &PhpArray) -> Vec<String> {
        php::arr(&php::arr(el, "#attributes"), "class")
            .iter()
            .map(|(_, v)| php::to_str(v))
            .collect()
    }

    #[test]
    fn table_keeps_its_id_attribute_and_attaches_tabledrag() {
        let mut drag = PhpArray::new();
        drag.push(Value::Array(arr(&[
            ("action", Value::str("order")),
            ("relationship", Value::str("sibling")),
            ("group", Value::str("w")),
        ])));
        let mut row = arr(&[(
            "#attributes",
            Value::Array(arr(&[("class", list(&["draggable"]))])),
        )]);
        row.insert(
            "cell",
            Value::Array(arr(&[
                ("#markup", Value::str("x")),
                (
                    "#wrapper_attributes",
                    Value::Array(arr(&[("colspan", Value::Int(2))])),
                ),
            ])),
        );
        let el = arr(&[
            ("#id", Value::str("edit-blocks")),
            ("#header", list(&["A"])),
            ("#responsive", Value::Bool(true)),
            (
                "#attributes",
                Value::Array(arr(&[("id", Value::str("blocks"))])),
            ),
            ("#tabledrag", Value::Array(drag)),
            ("r1", Value::Array(row)),
        ]);
        let out = pre_render_table(el);
        let attrs = php::arr(&out, "#attributes");
        assert_eq!(php::str_of(&attrs, "id"), "blocks");
        assert_eq!(php::str_of(&attrs, "data-drupal-tabledrag"), "blocks");
        assert_eq!(classes(&out), ["responsive-enabled", "tabledrag-enabled"]);
        let rows = php::arr(&out, "#rows");
        let first = rows.iter().next().unwrap().1.as_array().unwrap().clone();
        let cells = php::arr(&first, "data");
        let c0 = cells.iter().next().unwrap().1.as_array().unwrap().clone();
        assert_eq!(c0.get("colspan"), Some(&Value::Int(2)));
        assert!(out.get("r1").is_none());
        let settings = php::arr(&php::arr(&out, "#attached"), "drupalSettings");
        let w = php::arr(&php::arr(&php::arr(&settings, "tableDrag"), "blocks"), "w");
        assert_eq!(w.len(), 1);
    }

    /// the setting keys are numbered per request; two requests (two
    /// counters, also running at the same time) both start at 0.
    #[test]
    fn tabledrag_settings_are_numbered_per_request() {
        let table = || {
            let mut drag = PhpArray::new();
            for group in ["a", "b"] {
                drag.push(Value::Array(arr(&[
                    ("action", Value::str("order")),
                    ("group", Value::str(group)),
                ])));
            }
            arr(&[
                ("#attributes", Value::Array(arr(&[("id", Value::str("t"))]))),
                ("#tabledrag", Value::Array(drag)),
            ])
        };
        let keys = |out: &PhpArray, group: &str| -> Vec<String> {
            let settings = php::arr(&php::arr(out, "#attached"), "drupalSettings");
            php::arr(&php::arr(&php::arr(&settings, "tableDrag"), "t"), group)
                .iter()
                .map(|(k, _)| match k {
                    rupal_php_compat::ArrayKey::Int(i) => i.to_string(),
                    rupal_php_compat::ArrayKey::Str(s) => String::from_utf8_lossy(s).into_owned(),
                })
                .collect()
        };
        let first = TabledragCounter::default();
        let second = TabledragCounter::default();
        let a = pre_render_table_with(table(), &first);
        // Another request renders a table in between.
        let other = pre_render_table_with(table(), &second);
        let b = pre_render_table_with(table(), &first);
        assert_eq!(
            (keys(&a, "a"), keys(&a, "b")),
            (vec!["0".into()], vec!["1".into()])
        );
        assert_eq!(keys(&other, "a"), ["0"]);
        assert_eq!(
            (keys(&b, "a"), keys(&b, "b")),
            (vec!["2".into()], vec!["3".into()])
        );
    }

    #[test]
    fn operations_get_the_extrasmall_dropbutton_in_default_admin() {
        let el = default_admin_operations(arr(&[(
            "#theme",
            Value::str("links__dropbutton__operations"),
        )]));
        let el = pre_render_dropbutton(el);
        assert_eq!(classes(&el), ["dropbutton", "dropbutton--extrasmall"]);
        assert_eq!(
            php::arr(&el, "#theme_wrappers")
                .iter()
                .next()
                .map(|(_, v)| php::to_str(v)),
            Some("dropbutton_wrapper".to_owned())
        );
    }

    /// `array_unshift()` keeps a `hook => overrides` wrapper (default_admin's
    /// views_ui extra actions: `container => ['#attributes' => ...]`).
    #[test]
    fn dropbutton_keeps_keyed_theme_wrappers() {
        let mut wrappers = PhpArray::new();
        wrappers.insert(
            "container",
            Value::Array(arr(&[("#weight", Value::Int(1))])),
        );
        let el = pre_render_dropbutton(arr(&[("#theme_wrappers", Value::Array(wrappers))]));
        let w = php::arr(&el, "#theme_wrappers");
        let keys: Vec<String> = w.iter().map(|(k, _)| php::key_str(k)).collect();
        assert_eq!(keys, ["0", "container"]);
        assert!(matches!(w.get("container"), Some(Value::Array(_))));
    }
}
