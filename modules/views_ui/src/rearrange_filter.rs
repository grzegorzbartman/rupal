//! `Form\Ajax\RearrangeFilter` (`views_ui.form_rearrange_filter`): the order, removal and filter groups of a
//! display's filters (the AND/OR operator of all groups and of each group,
//! "Create new filter group", "Remove group N"). While groups are added or
//! removed the form keeps its state in `ViewUI::$form_cache` (`key`,
//! `groups`, `handlers`) and puts itself on the form stack; "Apply" renumbers
//! the groups that have filters and stores `filters` and `filter_groups`.
//!
//! The form's HTML is Rupal's own (`views-ui-rearrange-filter-form.html.jinja`
//! of `rupal_base` with [`preprocess`]): one table per group, no tabledrag;
//! the group selects move a filter without JavaScript.

use async_trait::async_trait;
use rupal_form::php::{key_str, list, str_of, t, to_str};
use rupal_form::{FormContext, FormInterface, FormState};
use rupal_page::controller::{Controller, ControllerDefinition, HtmlController};
use rupal_page::{ControllerFuture, ControllerRequest, MainContent, PageContext, PageError};
use rupal_php_compat::{ArrayKey, PhpArray, Value};
use rupal_plugin::{CreateArgs, CreatePlugin, PluginError, plugin};
use std::borrow::Cow;
use std::sync::Arc;

use crate::display_form::{
    DisplayForm, set_option, set_override, standard_display_dropdown, submit_extenders,
};
use crate::form_base::{FormKey, ViewsForm, ViewsFormShared, standard_buttons};
use crate::handler_forms::form_controller;
use crate::summary::{Display, handler_labels};
use crate::{arr, needs_request};

fn element(pairs: &[(&str, Value)]) -> Value {
    Value::Array(arr(pairs))
}

/// `filter_groups` of a display (`DisplayPluginBase::defineOptions()`
/// default: one `AND` group).
fn filter_groups(d: &Display<'_>) -> PhpArray {
    match d.option("filter_groups") {
        Some(Value::Array(g)) => g.clone(),
        _ => {
            let mut groups = PhpArray::new();
            groups.insert(ArrayKey::Int(1), Value::str("AND"));
            arr(&[
                ("operator", Value::str("AND")),
                ("groups", Value::Array(groups)),
            ])
        }
    }
}

fn groups_of(filter_groups: &PhpArray) -> PhpArray {
    match filter_groups.get("groups") {
        Some(Value::Array(g)) => g.clone(),
        _ => PhpArray::new(),
    }
}

/// PHP's `empty()` of an array entry.
fn non_empty(a: &PhpArray, key: &ArrayKey) -> bool {
    a.get(key.clone())
        .is_some_and(rupal_typed_data::php::to_bool)
}

/// `RearrangeFilter::arrayKeyPlus()`: every key + 1, in key order.
#[must_use]
pub fn array_key_plus(a: &PhpArray) -> PhpArray {
    let mut items: Vec<(i64, Value)> = a
        .iter()
        .map(|(k, v)| {
            let n = match k {
                ArrayKey::Int(i) => *i,
                ArrayKey::Str(s) => String::from_utf8_lossy(s).parse().unwrap_or(0),
            };
            (n + 1, v.clone())
        })
        .collect();
    items.sort_by_key(|(k, _)| *k);
    let mut out = PhpArray::new();
    for (k, v) in items {
        out.insert(ArrayKey::Int(k), v);
    }
    out
}

/// PHP's `$a <=> $b` of two weights (numeric strings as numbers).
fn compare_weights(a: &str, b: &str) -> std::cmp::Ordering {
    match (a.trim().parse::<f64>(), b.trim().parse::<f64>()) {
        (Ok(x), Ok(y)) => x.partial_cmp(&y).unwrap_or(std::cmp::Ordering::Equal),
        _ => a.cmp(b),
    }
}

/// The group key of a submitted select value (`"2"` → `2`, like a PHP
/// array key).
fn group_key(v: &Value) -> ArrayKey {
    ArrayKey::php(to_str(v).as_bytes())
}

/// What the button changed: the submitted filters and groups.
#[derive(Debug, Clone, PartialEq)]
pub struct Rearranged {
    /// The filters in their new order (`$new_fields`).
    pub filters: PhpArray,
    /// `filter_groups` (`operator`, `groups`).
    pub groups: PhpArray,
}

/// `RearrangeFilter::submitForm()` without the storage: `old` are the
/// filters before (form cache or display), `values` the submitted
/// `filters` values (field → `weight`, `group`, `removed`), `groups` the
/// submitted `filter_groups`; `button_group` the `#group` of the clicked
/// button (`add`, a group ID to remove, or `None` for Apply).
#[must_use]
pub fn rearrange(
    old: &PhpArray,
    values: &PhpArray,
    groups: &PhpArray,
    button_group: Option<&Value>,
) -> Rearranged {
    let mut old = old.clone();
    let mut groups = groups.clone();
    let mut order: Vec<(ArrayKey, String)> = Vec::new();
    let mut remember: Vec<(ArrayKey, Vec<ArrayKey>)> = Vec::new();
    for (field, info) in values.iter() {
        let Value::Array(info) = info else { continue };
        if rupal_form::php::truthy(info, "removed") {
            continue;
        }
        if let Some(w) = info.get("weight") {
            order.push((field.clone(), to_str(w)));
        }
        if let Some(g) = info.get("group") {
            if let Some(Value::Array(f)) = old.get_mut(field.clone()) {
                f.insert("group", g.clone());
            }
            let gk = group_key(g);
            match remember.iter_mut().find(|(k, _)| *k == gk) {
                Some((_, l)) => l.push(field.clone()),
                None => remember.push((gk, vec![field.clone()])),
            }
        }
    }
    order.sort_by(|a, b| compare_weights(&a.1, &b.1));
    let mut new_fields = PhpArray::new();
    for (field, _) in &order {
        new_fields.insert(
            field.clone(),
            old.get(field.clone()).cloned().unwrap_or(Value::Null),
        );
    }
    let button_group = button_group.filter(|g| rupal_typed_data::php::to_bool(g));
    let mut group_list = groups_of(&groups);
    match button_group {
        Some(g) if to_str(g) == "add" => {
            group_list.push(Value::str("AND"));
        }
        Some(g) => {
            let removed: i64 = to_str(g).parse().unwrap_or(0);
            let ids: Vec<i64> = group_list
                .iter()
                .filter_map(|(k, _)| match k {
                    ArrayKey::Int(i) => Some(*i),
                    ArrayKey::Str(s) => String::from_utf8_lossy(s).parse().ok(),
                })
                .collect();
            for id in ids {
                if id < removed {
                    continue;
                }
                let next = ArrayKey::Int(id + 1);
                if let Some(op) = group_list.get(next.clone()).cloned() {
                    group_list.insert(ArrayKey::Int(id), op);
                    if let Some((_, fields)) = remember.iter().find(|(k, _)| *k == next) {
                        for f in fields {
                            if let Some(Value::Array(item)) = new_fields.get_mut(f.clone()) {
                                item.insert("group", Value::Int(id));
                            }
                        }
                    }
                } else {
                    group_list.remove(ArrayKey::Int(id));
                }
            }
        }
        None => {
            // ksort($remember_groups): the groups with filters, renumbered.
            remember.sort_by(|a, b| match (&a.0, &b.0) {
                (ArrayKey::Int(x), ArrayKey::Int(y)) => x.cmp(y),
                (ArrayKey::Int(_), ArrayKey::Str(_)) => std::cmp::Ordering::Less,
                (ArrayKey::Str(_), ArrayKey::Int(_)) => std::cmp::Ordering::Greater,
                (ArrayKey::Str(x), ArrayKey::Str(y)) => x.cmp(y),
            });
            let mut kept = PhpArray::new();
            for (k, v) in group_list.iter() {
                if remember.iter().any(|(r, _)| r == k) {
                    kept.push(v.clone());
                }
            }
            group_list = array_key_plus(&kept);
            for (_, item) in new_fields.iter_mut() {
                let Value::Array(item) = item else { continue };
                let old_group = item.get("group").map(group_key);
                let new = old_group
                    .and_then(|g| remember.iter().position(|(r, _)| *r == g))
                    .map_or(Value::Null, |p| {
                        Value::Int(i64::try_from(p).unwrap_or(0) + 1)
                    });
                item.insert("group", new);
            }
        }
    }
    groups.insert("groups", Value::Array(group_list));
    Rearranged {
        filters: new_fields,
        groups,
    }
}

/// `Form\Ajax\RearrangeFilter` (`views_ui_rearrange_filter_form`).
#[derive(Debug)]
pub struct RearrangeFilterForm {
    shared: ViewsFormShared,
    key: FormKey,
}

impl ViewsForm for RearrangeFilterForm {
    fn shared(&self) -> &ViewsFormShared {
        &self.shared
    }

    fn form_key(&self) -> &FormKey {
        &self.key
    }
}

impl RearrangeFilterForm {
    /// The form of a route.
    ///
    /// # Errors
    ///
    /// An invalid display.
    pub fn make(
        mut key: FormKey,
        shared: ViewsFormShared,
        _ctx: &PageContext,
    ) -> Result<Box<dyn ViewsForm>, PageError> {
        let view = shared.view();
        if Display::new(&view.storage, &key.display_id).is_none() {
            return Err(PageError::NotImplemented(format!(
                "views_ui rearrange filter: invalid display {}",
                key.display_id
            )));
        }
        // getFormKey() 'rearrange-filter'; the stack entry of a group
        // change carries the type `filter`.
        key.kind.clear();
        Ok(Box::new(Self { shared, key }))
    }

    /// The filters and groups the form shows: the form cache, else the
    /// display's options.
    fn current(&self) -> (PhpArray, PhpArray) {
        let view = self.shared.view();
        if let Some(Value::Array(cache)) = &view.form_cache {
            let get = |k: &str| match cache.get(k) {
                Some(Value::Array(a)) => a.clone(),
                _ => PhpArray::new(),
            };
            return (get("groups"), get("handlers"));
        }
        let Some(d) = Display::new(&view.storage, &self.key.display_id) else {
            return (PhpArray::new(), PhpArray::new());
        };
        (filter_groups(&d), d.handlers("filter"))
    }

    /// `ViewUI::standardSubmit()` with `RearrangeFilter::submitForm()`.
    async fn standard_submit(
        &self,
        form: &PhpArray,
        state: &FormState,
        ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        let display_id = self.key.display_id.clone();
        let (was, is, revert) = DisplayForm::override_values(form, state);
        if revert {
            self.shared
                .update(|v| set_override(&mut v.storage, &display_id, "filters"));
            return self.shared.cache_set(ctx, &display_id).await;
        }
        if was != is {
            self.shared.update(|v| {
                set_override(&mut v.storage, &display_id, "filters");
                submit_extenders(&mut v.storage, &display_id);
            });
        }
        self.rearrange_submit(state, ctx).await
    }

    /// `RearrangeFilter::submitForm()` (the form's own submit handler: the
    /// group buttons have no `#submit`).
    async fn rearrange_submit(
        &self,
        state: &FormState,
        ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        let display_id = self.key.display_id.clone();
        let (_, old) = self.current();
        let values = match state.get_value("filters") {
            Some(Value::Array(v)) => v.clone(),
            _ => PhpArray::new(),
        };
        let groups = match state.get_value("filter_groups") {
            Some(Value::Array(g)) => g.clone(),
            _ => PhpArray::new(),
        };
        let button_group = state
            .triggering_element
            .as_ref()
            .and_then(|b| b.get("#group").cloned());
        let out = rearrange(&old, &values, &groups, button_group.as_ref());
        let is_group_button = button_group
            .as_ref()
            .is_some_and(rupal_typed_data::php::to_bool);
        if is_group_button {
            let cache = arr(&[
                ("key", Value::str("rearrange-filter")),
                ("groups", Value::Array(out.groups)),
                ("handlers", Value::Array(out.filters)),
            ]);
            self.shared
                .update(|v| v.form_cache = Some(Value::Array(cache)));
            // addFormToStack('rearrange-filter', $display_id, 'filter').
            self.shared.add_form_to_stack(&FormKey::new(
                "rearrange-filter",
                &display_id,
                "filter",
                "",
            ));
        } else {
            self.shared.update(|v| {
                set_option(
                    &mut v.storage,
                    &display_id,
                    "filters",
                    Value::Array(out.filters),
                );
                set_option(
                    &mut v.storage,
                    &display_id,
                    "filter_groups",
                    Value::Array(out.groups),
                );
                v.form_cache = None;
            });
        }
        self.shared.cache_set(ctx, &display_id).await
    }
}

#[async_trait]
impl FormInterface for RearrangeFilterForm {
    fn form_id(&self) -> String {
        "views_ui_rearrange_filter_form".into()
    }

    async fn build_form(
        &self,
        mut form: PhpArray,
        state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<PhpArray> {
        let view = self.shared.view();
        let display_id = self.key.display_id.as_str();
        let Some(d) = Display::new(&view.storage, display_id) else {
            return Err(rupal_form::FormError::NotImplemented(format!(
                "views_ui rearrange filter: invalid display {display_id}"
            )));
        };
        form.insert("#theme", Value::str("views_ui_rearrange_filter_form"));
        form.insert(
            "#title",
            Value::str(&format!(
                "{}: {}",
                rupal_component::html::escape(&d.title()),
                to_str(&t(
                    "Rearrange @type",
                    &[("@type", t("filter criteria", &[]))]
                ))
            )),
        );
        form.insert(
            "#section",
            Value::str(&format!("{display_id}rearrange-item")),
        );
        if d.defaultable_section("filters") {
            state.set("section", Value::str("filters"));
            if let Some(el) = standard_display_dropdown(&self.shared, &d, display_id, "filters") {
                form.insert("override", Value::Array(el));
            }
        }
        let (groups, handlers) = self.current();
        let group_list = groups_of(&groups);
        let grouping = group_list.len() > 1;
        let mut relationships = PhpArray::new();
        for (id, item) in d.handlers("relationship").iter() {
            if let Value::Array(item) = item {
                relationships.insert(
                    id.clone(),
                    Value::str(&handler_labels(&d, "relationship", item, false).label),
                );
            }
        }
        let and_or = || element(&[("AND", t("And", &[])), ("OR", t("Or", &[]))]);
        let mut filter_groups_el = arr(&[
            ("#tree", Value::Bool(true)),
            (
                "operator",
                element(&[
                    ("#type", Value::str("select")),
                    ("#options", and_or()),
                    (
                        "#default_value",
                        groups.get("operator").cloned().unwrap_or(Value::str("AND")),
                    ),
                    (
                        "#attributes",
                        element(&[("class", list(&["warning-on-change"]))]),
                    ),
                    ("#title", t("Operator to use on all groups", &[])),
                    (
                        "#description",
                        t(
                            "Either \"group 0 AND group 1 AND group 2\" or \"group 0 OR group 1 OR group 2\", etc",
                            &[],
                        ),
                    ),
                    ("#access", Value::Bool(grouping)),
                ]),
            ),
        ]);
        let mut group_els = PhpArray::new();
        let mut remove_groups = arr(&[("#tree", Value::Bool(true))]);
        let mut group_options = PhpArray::new();
        let mut group_renders = PhpArray::new();
        for (id, op) in group_list.iter() {
            group_els.insert(
                id.clone(),
                element(&[
                    ("#title", t("Operator", &[])),
                    ("#type", Value::str("select")),
                    ("#options", and_or()),
                    ("#default_value", op.clone()),
                    (
                        "#attributes",
                        element(&[("class", list(&["warning-on-change"]))]),
                    ),
                ]),
            );
            let n = key_str(id);
            if n != "1" {
                remove_groups.insert(
                    id.clone(),
                    element(&[
                        ("#type", Value::str("submit")),
                        (
                            "#value",
                            t("Remove group @group", &[("@group", Value::str(&n))]),
                        ),
                        ("#id", Value::str(&format!("views-remove-group-{n}"))),
                        (
                            "#attributes",
                            element(&[("class", list(&["views-remove-group"]))]),
                        ),
                        ("#group", Value::str(&n)),
                    ]),
                );
            } else {
                remove_groups.insert(id.clone(), Value::Array(PhpArray::new()));
            }
            group_options.insert(
                id.clone(),
                if n == "1" {
                    t("Default group", &[])
                } else {
                    t("Group @group", &[("@group", Value::str(&n))])
                },
            );
            group_renders.insert(id.clone(), Value::Array(PhpArray::new()));
        }
        filter_groups_el.insert("groups", Value::Array(group_els));
        form.insert("filter_groups", Value::Array(filter_groups_el));
        form.insert("remove_groups", Value::Array(remove_groups));
        let mut filters = arr(&[("#tree", Value::Bool(true))]);
        let mut count = 0i64;
        for (id, field) in handlers.iter() {
            let empty = PhpArray::new();
            let field = field.as_array().unwrap_or(&empty);
            let mut group = field.get("group").map(group_key);
            if !group.as_ref().is_some_and(|g| {
                non_empty(field, &ArrayKey::php(b"group")) && non_empty(&group_list, g)
            }) {
                group = Some(ArrayKey::Int(1));
            }
            let ungroupable = grouping
                && crate::handler_options::aggregation_plugin("filter", field, d.use_group_by())
                    .is_some();
            let group = if ungroupable {
                ArrayKey::php(b"ungroupable")
            } else {
                group.unwrap_or(ArrayKey::Int(1))
            };
            match group_renders.get_mut(group.clone()) {
                Some(Value::Array(l)) => {
                    l.push(Value::str(&key_str(id)));
                }
                _ => {
                    let mut l = PhpArray::new();
                    l.push(Value::str(&key_str(id)));
                    group_renders.insert(group.clone(), Value::Array(l));
                }
            }
            count += 1;
            let sid = key_str(id);
            let labels = handler_labels(&d, "filter", field, false);
            let mut name = format!("{} {}", labels.label, labels.summary);
            let rel = str_of(field, "relationship");
            if !rel.is_empty()
                && let Some(r) = relationships.get(rel.as_str()).map(to_str)
                && !r.is_empty()
            {
                name = format!("({r}) {name}");
            }
            let row = arr(&[
                (
                    "weight",
                    element(&[
                        ("#title", t("Weight for @id", &[("@id", Value::str(&sid))])),
                        ("#title_display", Value::str("invisible")),
                        ("#type", Value::str("textfield")),
                        ("#default_value", Value::Int(count)),
                        ("#size", Value::Int(8)),
                    ]),
                ),
                (
                    "group",
                    element(&[
                        ("#title", t("Group for @id", &[("@id", Value::str(&sid))])),
                        ("#title_display", Value::str("invisible")),
                        ("#type", Value::str("select")),
                        ("#options", Value::Array(group_options.clone())),
                        (
                            "#default_value",
                            match &group {
                                ArrayKey::Int(i) => Value::Int(*i),
                                ArrayKey::Str(s) => Value::str(&String::from_utf8_lossy(s)),
                            },
                        ),
                        (
                            "#attributes",
                            element(&[(
                                "class",
                                list(&["views-region-select", &format!("views-region-{sid}")]),
                            )]),
                        ),
                        ("#access", Value::Bool(!ungroupable)),
                    ]),
                ),
                ("name", element(&[("#markup", Value::str(&name))])),
                (
                    "removed",
                    element(&[
                        ("#title", t("Remove @id", &[("@id", Value::str(&sid))])),
                        ("#title_display", Value::str("invisible")),
                        ("#type", Value::str("checkbox")),
                        ("#id", Value::str(&format!("views-removed-{sid}"))),
                        (
                            "#attributes",
                            element(&[("class", list(&["views-remove-checkbox"]))]),
                        ),
                        ("#default_value", Value::Int(0)),
                    ]),
                ),
            ]);
            filters.insert(id.clone(), Value::Array(row));
        }
        form.insert("#group_options", Value::Array(group_options));
        form.insert("#groups", Value::Array(groups));
        form.insert("#group_renders", Value::Array(group_renders));
        form.insert("filters", Value::Array(filters));
        standard_buttons(
            &mut form,
            "views_ui_rearrange_filter_form",
            &self.shared,
            None,
            false,
        );
        if let Some(Value::Array(actions)) = form.get_mut("actions") {
            actions.insert(
                "add_group",
                element(&[
                    ("#type", Value::str("submit")),
                    ("#value", t("Create new filter group", &[])),
                    ("#id", Value::str("views-add-group")),
                    ("#group", Value::str("add")),
                    (
                        "#attributes",
                        element(&[("class", list(&["views-add-group"]))]),
                    ),
                ]),
            );
        }
        if let Some(title) = form.get("#title") {
            state.set("title", title.clone());
        }
        if let Some(section) = form.get("#section") {
            state.set("#section", section.clone());
        }
        Ok(form)
    }

    async fn submit_form(
        &self,
        _form: &mut PhpArray,
        _state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        Ok(())
    }

    async fn call_method(
        &self,
        method: &str,
        form: &mut PhpArray,
        state: &mut FormState,
        ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        match method {
            "validateForm" => Ok(()),
            "standardSubmit" => self.standard_submit(form, state, ctx).await,
            "submitForm" => self.rearrange_submit(state, ctx).await,
            "standardCancel" => {
                self.shared
                    .standard_cancel(ctx, Some(&self.key.display_id))
                    .await
            }
            other => Err(rupal_form::FormError::UnknownCallback(format!(
                "::{other} (views_ui rearrange filter form)"
            ))),
        }
    }
}

/// The variables of Rupal's `views-ui-rearrange-filter-form` template (the
/// part of `ViewsUiThemeHooks::preprocessRearrangeFilterForm()` that Rupal's
/// HTML needs): `grouping`, `groups` (per group: `id`, `label`,
/// `operator`, `remove`, `rows` of `name`, `weight`, `group`, `removed`)
/// and `ungroupable` rows.
pub fn preprocess(v: &mut PhpArray) {
    let form = match v.get("form") {
        Some(Value::Array(f)) => f.clone(),
        _ => return,
    };
    let sub = |a: &PhpArray, k: &str| match a.get(k) {
        Some(Value::Array(x)) => x.clone(),
        _ => PhpArray::new(),
    };
    let group_options = sub(&form, "#group_options");
    let renders = sub(&form, "#group_renders");
    let filters = sub(&form, "filters");
    let groups_el = sub(&sub(&form, "filter_groups"), "groups");
    let remove = sub(&form, "remove_groups");
    let row_of = |id: &Value| -> Option<Value> {
        let row = match filters.get(ArrayKey::php(to_str(id).as_bytes())) {
            Some(Value::Array(r)) => r.clone(),
            _ => return None,
        };
        let mut out = PhpArray::new();
        for k in ["name", "weight", "group", "removed"] {
            out.insert(k, row.get(k).cloned().unwrap_or(Value::Null));
        }
        out.insert("id", Value::str(&to_str(id)));
        Some(Value::Array(out))
    };
    let mut groups = PhpArray::new();
    let mut ungroupable = PhpArray::new();
    for (gid, contents) in renders.iter() {
        let contents = contents.as_array().cloned().unwrap_or_default();
        let rows: Vec<Value> = contents.iter().filter_map(|(_, id)| row_of(id)).collect();
        if key_str(gid) == "ungroupable" {
            for r in rows {
                ungroupable.push(r);
            }
            continue;
        }
        let mut list_rows = PhpArray::new();
        for r in rows {
            list_rows.push(r);
        }
        let mut g = PhpArray::new();
        g.insert("id", Value::str(&key_str(gid)));
        g.insert(
            "label",
            group_options
                .get(gid.clone())
                .cloned()
                .unwrap_or(Value::Null),
        );
        g.insert(
            "operator",
            groups_el.get(gid.clone()).cloned().unwrap_or(Value::Null),
        );
        g.insert(
            "remove",
            remove.get(gid.clone()).cloned().unwrap_or(Value::Null),
        );
        g.insert("empty", Value::Bool(list_rows.is_empty()));
        g.insert("rows", Value::Array(list_rows));
        groups.push(Value::Array(g));
    }
    v.insert("grouping", Value::Bool(group_options.len() > 1));
    v.insert("groups", Value::Array(groups));
    v.insert("ungroupable", Value::Array(ungroupable));
}

form_controller!(
    RearrangeFilterController,
    "Drupal\\views_ui\\Form\\Ajax\\RearrangeFilter.getForm",
    "\\Drupal\\views_ui\\Form\\Ajax\\RearrangeFilter::getForm",
    "rearrange-filter"
);

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn filters(names: &[(&str, i64)]) -> PhpArray {
        let mut out = PhpArray::new();
        for (n, g) in names {
            out.insert(
                *n,
                element(&[("id", Value::str(n)), ("group", Value::Int(*g))]),
            );
        }
        out
    }

    fn values(rows: &[(&str, &str, &str, bool)]) -> PhpArray {
        let mut out = PhpArray::new();
        for (n, w, g, removed) in rows {
            out.insert(
                *n,
                element(&[
                    ("weight", Value::str(w)),
                    ("group", Value::str(g)),
                    ("removed", Value::Int(i64::from(*removed))),
                ]),
            );
        }
        out
    }

    fn groups(ops: &[(i64, &str)]) -> PhpArray {
        let mut g = PhpArray::new();
        for (k, op) in ops {
            g.insert(ArrayKey::Int(*k), Value::str(op));
        }
        arr(&[("operator", Value::str("AND")), ("groups", Value::Array(g))])
    }

    #[test]
    fn key_plus() {
        let mut a = PhpArray::new();
        a.push(Value::str("a"));
        a.push(Value::str("b"));
        let out = array_key_plus(&a);
        assert_eq!(out.get(ArrayKey::Int(1)), Some(&Value::str("a")));
        assert_eq!(out.get(ArrayKey::Int(2)), Some(&Value::str("b")));
    }

    #[test]
    fn add_group_keeps_the_handlers_in_the_cache() {
        let out = rearrange(
            &filters(&[("status", 1), ("type", 1)]),
            &values(&[("status", "2", "1", false), ("type", "1", "1", false)]),
            &groups(&[(1, "AND")]),
            Some(&Value::str("add")),
        );
        let g = groups_of(&out.groups);
        assert_eq!(g.len(), 2);
        assert_eq!(g.get(ArrayKey::Int(2)), Some(&Value::str("AND")));
        let order: Vec<String> = out.filters.iter().map(|(k, _)| key_str(k)).collect();
        assert_eq!(order, vec!["type", "status"]);
        // The submitted group string stays (no renumbering).
        let status = out.filters.get("status").and_then(Value::as_array).unwrap();
        assert_eq!(status.get("group"), Some(&Value::str("1")));
    }

    #[test]
    fn apply_renumbers_the_groups_with_filters() {
        let out = rearrange(
            &filters(&[("status", 1), ("type", 2), ("title", 3)]),
            &values(&[
                ("status", "1", "1", false),
                ("type", "2", "3", false),
                ("title", "3", "3", true),
            ]),
            &groups(&[(1, "AND"), (2, "OR"), (3, "OR")]),
            None,
        );
        let g = groups_of(&out.groups);
        assert_eq!(g.len(), 2);
        assert_eq!(g.get(ArrayKey::Int(2)), Some(&Value::str("OR")));
        let ty = out.filters.get("type").and_then(Value::as_array).unwrap();
        assert_eq!(ty.get("group"), Some(&Value::Int(2)));
        assert!(!out.filters.contains_key("title"));
    }

    #[test]
    fn remove_group_moves_the_next_group_down() {
        let out = rearrange(
            &filters(&[("status", 1), ("type", 2), ("title", 3)]),
            &values(&[
                ("status", "1", "1", false),
                ("type", "2", "2", false),
                ("title", "3", "3", false),
            ]),
            &groups(&[(1, "AND"), (2, "AND"), (3, "OR")]),
            Some(&Value::str("2")),
        );
        let g = groups_of(&out.groups);
        assert_eq!(g.len(), 2);
        assert_eq!(g.get(ArrayKey::Int(2)), Some(&Value::str("OR")));
        let title = out.filters.get("title").and_then(Value::as_array).unwrap();
        assert_eq!(title.get("group"), Some(&Value::Int(2)));
        let ty = out.filters.get("type").and_then(Value::as_array).unwrap();
        assert_eq!(ty.get("group"), Some(&Value::str("2")));
    }
}
