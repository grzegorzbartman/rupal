//! The handler forms of the Views UI:
//! `Form\Ajax\Rearrange` (`views_ui.form_rearrange`, the order and removal of
//! the fields, sorts, contextual filters, relationships and areas of a
//! display) and `Form\Ajax\AddHandler` (`views_ui.form_add_handler`, the
//! "Add fields" dialog: `ViewsDataHelper::fetchFields()` over the views data
//! labels, `ViewUI::submitItemAdd()` with `ViewExecutable::addHandler()` and
//! the form stack). Both run through [`crate::form_base::get_form`].
//!
//! Not ported (501): the forms of the stack after "Add and configure"
//! (`handler`, `handler-extra`, `handler-group`: the options forms of the
//! handler plugins), `rearrange-filter` (filter groups).

use std::borrow::Cow;
use std::collections::HashSet;
use std::sync::Arc;

use async_trait::async_trait;
use rupal_form::php::{key_str, list, str_of, t, to_str};
use rupal_form::{FormContext, FormInterface, FormState};
use rupal_page::controller::{Controller, ControllerDefinition, HtmlController};
use rupal_page::{ControllerFuture, ControllerRequest, MainContent, PageContext, PageError};
use rupal_php_compat::{PhpArray, Value};
use rupal_plugin::{CreateArgs, CreatePlugin, PluginError, plugin};
// The views data strings are translated markup (`t()`): printed as they are.
use rupal_render::markup::markup_value;

use crate::display_form::{
    DisplayForm, set_option, set_override, standard_display_dropdown, submit_extenders,
};
use crate::form_base::{FormKey, ViewsForm, ViewsFormShared, standard_buttons};
use crate::handler_options::{Cx, Handler};
use crate::summary::{Display, Labels, handler_labels, handler_type};
use crate::{arr, form_err, needs_request};

fn element(pairs: &[(&str, Value)]) -> Value {
    Value::Array(arr(pairs))
}

fn truthy(v: Option<&Value>) -> bool {
    v.is_some_and(rupal_typed_data::php::to_bool)
}

/// `$types[$type]['type']`: the handler plugin type of the areas.
fn plugin_type(kind: &str) -> &str {
    match kind {
        "header" | "footer" | "empty" => "area",
        other => other,
    }
}

/// `getTitle`/`#section`/buttons bookkeeping of `getStandardButtons()`:
/// `$form_state->set('title')` and `set('#section')`.
fn standard_state(form: &PhpArray, state: &mut FormState) {
    if let Some(title) = form.get("#title") {
        state.set("title", title.clone());
    }
    if let Some(section) = form.get("#section") {
        state.set("#section", section.clone());
    }
}

/// The checks of `make()`: a known handler type and an existing display.
fn checked(key: &FormKey, shared: &ViewsFormShared, form: &str) -> Result<(), PageError> {
    if handler_type(&key.kind).is_none() {
        return Err(PageError::NotImplemented(format!(
            "views_ui {form}: handler type {}",
            key.kind
        )));
    }
    let view = shared.view();
    if Display::new(&view.storage, &key.display_id).is_none() {
        return Err(PageError::NotImplemented(format!(
            "views_ui {form}: invalid display {}",
            key.display_id
        )));
    }
    Ok(())
}

/// PHP's `$a <=> $b` of two weights (numeric strings compare as numbers).
fn compare_weights(a: &str, b: &str) -> std::cmp::Ordering {
    match (a.trim().parse::<f64>(), b.trim().parse::<f64>()) {
        (Ok(x), Ok(y)) => x.partial_cmp(&y).unwrap_or(std::cmp::Ordering::Equal),
        _ => a.cmp(b),
    }
}

// ---------------------------------------------------------------------------
// Rearrange
// ---------------------------------------------------------------------------

/// `Form\Ajax\Rearrange` (`views_ui_rearrange_form`).
#[derive(Debug)]
pub struct RearrangeForm {
    shared: ViewsFormShared,
    key: FormKey,
}

impl ViewsForm for RearrangeForm {
    fn shared(&self) -> &ViewsFormShared {
        &self.shared
    }

    fn form_key(&self) -> &FormKey {
        &self.key
    }
}

impl RearrangeForm {
    /// The form of a route (`make` of [`crate::form_base::make_form`]).
    ///
    /// # Errors
    ///
    /// An unknown handler type or display.
    pub fn make(
        key: FormKey,
        shared: ViewsFormShared,
        _ctx: &PageContext,
    ) -> Result<Box<dyn ViewsForm>, PageError> {
        checked(&key, &shared, "rearrange")?;
        Ok(Box::new(Self { shared, key }))
    }

    fn plural(&self) -> &'static str {
        handler_type(&self.key.kind).map_or("", |(p, ..)| p)
    }

    /// `ViewUI::standardSubmit()` with the section of the handler type.
    async fn standard_submit(
        &self,
        form: &PhpArray,
        state: &FormState,
        ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        let (was, is, revert) = DisplayForm::override_values(form, state);
        let section = self.plural();
        let display_id = self.key.display_id.clone();
        if revert {
            self.shared
                .update(|v| set_override(&mut v.storage, &display_id, section));
            return self.shared.cache_set(ctx, &display_id).await;
        }
        if was != is {
            // optionsOverride(), then submitOptionsForm() (no case for the
            // handler sections: the display extenders only).
            self.shared.update(|v| {
                set_override(&mut v.storage, &display_id, section);
                submit_extenders(&mut v.storage, &display_id);
            });
        }
        self.rearrange(state, ctx).await
    }

    /// `Rearrange::submitForm()`: the kept items in the order of their
    /// weights (`asort()`), then `cacheSet()`.
    async fn rearrange(&self, state: &FormState, ctx: &FormContext) -> rupal_form::Result<()> {
        let kind = self.key.kind.clone();
        let display_id = self.key.display_id.clone();
        let section = self.plural();
        let mut order: Vec<(String, String)> = Vec::new();
        if let Some(Value::Array(fields)) = state.get_value("fields") {
            for (k, info) in fields.iter() {
                let Value::Array(info) = info else { continue };
                let Some(weight) = info.get("weight") else {
                    continue;
                };
                if truthy(info.get("removed")) {
                    continue;
                }
                order.push((key_str(k), to_str(weight)));
            }
        }
        order.sort_by(|a, b| compare_weights(&a.1, &b.1));
        self.shared.update(|v| {
            let old = Display::new(&v.storage, &display_id)
                .map(|d| d.handlers(&kind))
                .unwrap_or_default();
            let mut new = PhpArray::new();
            for (id, _) in &order {
                new.insert(
                    id.as_str(),
                    old.get(id.as_str()).cloned().unwrap_or(Value::Null),
                );
            }
            set_option(&mut v.storage, &display_id, section, Value::Array(new));
        });
        self.shared.cache_set(ctx, &display_id).await
    }
}

#[async_trait]
impl FormInterface for RearrangeForm {
    fn form_id(&self) -> String {
        "views_ui_rearrange_form".into()
    }

    async fn build_form(
        &self,
        mut form: PhpArray,
        state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<PhpArray> {
        let view = self.shared.view();
        let display_id = self.key.display_id.as_str();
        let kind = self.key.kind.as_str();
        let d = Display::new(&view.storage, display_id)
            .ok_or_else(|| form_err(format!("no display {display_id}")))?;
        let (plural, _, ltitle) = handler_type(kind).unwrap_or(("", "", ""));
        form.insert(
            "#title",
            t("Rearrange @type", &[("@type", Value::str(ltitle))]),
        );
        form.insert(
            "#section",
            Value::str(&format!("{display_id}rearrange-item")),
        );
        if d.defaultable_section(plural) {
            state.set("section", Value::str(plural));
            if let Some(el) = standard_display_dropdown(&self.shared, &d, display_id, plural) {
                form.insert("override", Value::Array(el));
            }
        }
        let mut relationships = PhpArray::new();
        for (id, item) in d.handlers("relationship").iter() {
            if let Value::Array(item) = item {
                relationships.insert(
                    key_str(id).as_str(),
                    Value::str(&handler_labels(&d, "relationship", item, false).label),
                );
            }
        }
        let mut table = arr(&[
            ("#type", Value::str("table")),
            (
                "#header",
                Value::Array({
                    let mut h = PhpArray::new();
                    h.push(Value::str(""));
                    h.push(t("Weight", &[]));
                    h.push(t("Remove", &[]));
                    h
                }),
            ),
            ("#empty", t("No fields available.", &[])),
            (
                "#tabledrag",
                Value::Array({
                    let mut l = PhpArray::new();
                    l.push(element(&[
                        ("action", Value::str("order")),
                        ("relationship", Value::str("sibling")),
                        ("group", Value::str("weight")),
                    ]));
                    l
                }),
            ),
            ("#tree", Value::Bool(true)),
            (
                "#prefix",
                Value::str("<div class=\"scroll\" data-drupal-views-scroll>"),
            ),
            ("#suffix", Value::str("</div>")),
        ]);
        for (count, (id, field)) in d.handlers(kind).iter().enumerate() {
            let id = key_str(id);
            let empty = PhpArray::new();
            let field = field.as_array().unwrap_or(&empty);
            let labels = handler_labels(&d, kind, field, false);
            let mut name = format!("{} {}", labels.label, labels.summary);
            let rel = str_of(field, "relationship");
            if !rel.is_empty()
                && let Some(r) = relationships.get(rel.as_str()).map(to_str)
                && !r.is_empty()
            {
                name = format!("({r}) {name}");
            }
            let escaped = rupal_component::html::escape(&id);
            let remove_link = format!(
                "</div><a href=\"\" id=\"views-remove-link-{escaped}\" class=\"views-hidden views-button-remove views-remove-link\" alt=\"{alt}\" title=\"{alt}\"><span>{text}</span></a>",
                alt = rupal_component::html::escape(&to_str(&t("Remove this item", &[]))),
                text = rupal_component::html::escape(&to_str(&t("Remove", &[]))),
            );
            let row = arr(&[
                (
                    "#attributes",
                    element(&[
                        ("class", list(&["draggable"])),
                        ("id", Value::str(&format!("views-row-{id}"))),
                    ]),
                ),
                ("name", element(&[("#markup", Value::str(&name))])),
                (
                    "weight",
                    element(&[
                        ("#type", Value::str("textfield")),
                        (
                            "#default_value",
                            Value::Int(i64::try_from(count).unwrap_or(0) + 1),
                        ),
                        ("#attributes", element(&[("class", list(&["weight"]))])),
                        (
                            "#title",
                            t("Weight for @title", &[("@title", Value::str(&name))]),
                        ),
                        ("#title_display", Value::str("invisible")),
                    ]),
                ),
                (
                    "removed",
                    element(&[
                        ("#type", Value::str("checkbox")),
                        (
                            "#title",
                            t("Remove @title", &[("@title", Value::str(&name))]),
                        ),
                        ("#title_display", Value::str("invisible")),
                        ("#id", Value::str(&format!("views-removed-{id}"))),
                        (
                            "#attributes",
                            element(&[("class", list(&["views-remove-checkbox"]))]),
                        ),
                        ("#default_value", Value::Int(0)),
                        ("#prefix", Value::str("<div class=\"js-hide\">")),
                        ("#suffix", Value::str(&remove_link)),
                    ]),
                ),
            ]);
            table.insert(id.as_str(), Value::Array(row));
        }
        form.insert("fields", Value::Array(table));
        standard_buttons(
            &mut form,
            "views_ui_rearrange_form",
            &self.shared,
            None,
            false,
        );
        standard_state(&form, state);
        Ok(form)
    }

    async fn validate_form(
        &self,
        _form: &mut PhpArray,
        _state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        Ok(())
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
            "standardCancel" => Ok(()),
            other => Err(rupal_form::FormError::UnknownCallback(format!(
                "::{other} (views_ui rearrange form)"
            ))),
        }
    }
}

// ---------------------------------------------------------------------------
// AddHandler
// ---------------------------------------------------------------------------

/// One option of `ViewsDataHelper::fetchFields()`.
#[derive(Debug, Clone)]
pub struct FetchedField {
    /// `table.field`.
    pub key: String,
    /// The title.
    pub title: String,
    /// The group.
    pub group: String,
    /// The help text.
    pub help: String,
    /// `aliases`.
    pub aliases: Option<PhpArray>,
}

fn non_empty(v: Option<&Value>) -> Option<&Value> {
    v.filter(|v| rupal_typed_data::php::to_bool(v))
}

fn string_list(v: &Value) -> Vec<String> {
    match v {
        Value::Array(a) => a.iter().map(|(_, x)| to_str(x)).collect(),
        other => vec![to_str(other)],
    }
}

/// `ViewsDataHelper::fetchFields($base, $type, $grouping, $sub_type)` over
/// the views data labels: the options of the base tables (first one wins),
/// sorted by group and title (`fetchedFieldSort()`, stable).
#[must_use]
pub fn fetch_fields(
    bases: &[String],
    kind: &str,
    grouping: bool,
    sub_type: &str,
) -> Vec<FetchedField> {
    let labels = Labels::get();
    // $this->fields[$base][$type] in insertion order.
    let mut per_base: Vec<(String, Vec<FetchedField>)> = Vec::new();
    for table in labels.tables() {
        let Some(t) = labels.table(&table) else {
            continue;
        };
        let mut table_bases: Vec<String> = match t.get("join") {
            Some(Value::Array(j)) => j.iter().map(|(_, v)| to_str(v)).collect(),
            _ => Vec::new(),
        };
        table_bases.push(table.clone());
        let Some(Value::Array(fields)) = t.get("fields") else {
            continue;
        };
        for (field, info) in fields.iter() {
            let Value::Array(info) = info else { continue };
            let field = key_str(field);
            let has_type = matches!(info.get("types"), Some(Value::Array(types))
                if types.iter().any(|(_, v)| to_str(v) == kind));
            if !has_type {
                continue;
            }
            let typed = |k: &str| info.get(format!("{kind} {k}").as_str());
            if grouping && truthy(typed("no group by")) {
                continue;
            }
            if !sub_type.is_empty()
                && let Some(sub) = typed("sub_type")
                && !string_list(sub).iter().any(|s| s == sub_type)
            {
                continue;
            }
            let skip: Vec<String> = non_empty(typed("skip base"))
                .or_else(|| non_empty(info.get("skip base")))
                .map(string_list)
                .unwrap_or_default();
            let string = |s: &str| -> Option<Value> {
                non_empty(typed(s))
                    .or_else(|| non_empty(info.get(s)))
                    .or_else(|| match s {
                        "group" => non_empty(t.get("group")),
                        "title" => non_empty(t.get("table title")),
                        "help" => non_empty(t.get("table help")),
                        _ => None,
                    })
                    .cloned()
            };
            let missing = |s: &str| format!("Error: missing {s}");
            let fetched = FetchedField {
                key: format!("{table}.{field}"),
                title: string("title").map_or_else(|| missing("title"), |v| to_str(&v)),
                group: string("group").map_or_else(|| missing("group"), |v| to_str(&v)),
                help: string("help").map(|v| to_str(&v)).unwrap_or_default(),
                aliases: match string("aliases") {
                    Some(Value::Array(a)) => Some(a),
                    _ => None,
                },
            };
            for base in &table_bases {
                if skip.contains(base) {
                    continue;
                }
                match per_base.iter_mut().find(|(b, _)| b == base) {
                    Some((_, list)) => list.push(fetched.clone()),
                    None => per_base.push((base.clone(), vec![fetched.clone()])),
                }
            }
        }
    }
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for base in bases {
        if let Some((_, list)) = per_base.iter().find(|(b, _)| b == base) {
            for f in list {
                if seen.insert(f.key.clone()) {
                    out.push(f.clone());
                }
            }
        }
    }
    out.sort_by(|a, b| {
        a.group
            .to_lowercase()
            .cmp(&b.group.to_lowercase())
            .then_with(|| a.title.to_lowercase().cmp(&b.title.to_lowercase()))
    });
    out
}

/// `preg_replace('/[^a-z0-9]/', '-', strtolower($group))`.
fn group_class(group: &str) -> String {
    group
        .to_ascii_lowercase()
        .bytes()
        .map(|b| {
            if b.is_ascii_lowercase() || b.is_ascii_digit() {
                b as char
            } else {
                '-'
            }
        })
        .collect()
}

/// `ViewExecutable::getBaseTables()`: the view's base table, `#global` and
/// the bases of the display's relationships.
fn base_tables(view_base: &str, d: &Display<'_>) -> Vec<String> {
    let mut bases = vec![view_base.to_owned(), "#global".to_owned()];
    for (_, item) in d.handlers("relationship").iter() {
        let Value::Array(item) = item else { continue };
        if let Some(base) = Labels::get()
            .field(&str_of(item, "table"), &str_of(item, "field"))
            .and_then(|f| f.handler("relationship", "base"))
            && !bases.contains(&base)
        {
            bases.push(base);
        }
    }
    bases
}

/// `HandlerBase::hasExtraOptions()`: the filters with an extra options form.
pub(crate) fn has_extra_options(plugin_type: &str, plugin: &str) -> bool {
    plugin_type == "filter"
        && matches!(
            plugin,
            "entity_reference" | "taxonomy_index_tid" | "taxonomy_index_tid_depth"
        )
}

/// `ViewExecutable::addHandler($display_id, $type, $table, $field)`: the new
/// item (`id`, `table`, `field`, `entity_type`, `entity_field`,
/// `plugin_id`) with `generateHandlerId()`; returns the ID and the plugin.
pub(crate) fn add_handler(
    storage: &mut PhpArray,
    display_id: &str,
    kind: &str,
    table: &str,
    field: &str,
) -> (String, String) {
    let Some((plural, ..)) = handler_type(kind) else {
        return (String::new(), String::new());
    };
    let mut fields = Display::new(storage, display_id)
        .map(|d| d.handlers(kind))
        .unwrap_or_default();
    let mut id = field.to_owned();
    let mut count = 0;
    while truthy(fields.get(id.as_str())) {
        count += 1;
        id = format!("{field}_{count}");
    }
    let labels = Labels::get();
    let mut item = arr(&[
        ("id", Value::str(&id)),
        ("table", Value::str(table)),
        ("field", Value::str(field)),
    ]);
    if let Some(t) = labels.table(table)
        && let Some(entity_type) = t.get("table entity type")
    {
        item.insert("entity_type", entity_type.clone());
    }
    let f = labels.field(table, field);
    let mut plugin = String::new();
    if let Some(f) = &f {
        if let Some(entity_field) = f.get("entity field") {
            item.insert("entity_field", Value::str(&entity_field));
        }
        if let Some(id) = f.get(&format!("{} id", plugin_type(kind))) {
            plugin.clone_from(&id);
            item.insert("plugin_id", Value::str(&id));
        }
    }
    fields.insert(id.as_str(), Value::Array(item));
    set_option(storage, display_id, plural, Value::Array(fields));
    (id, plugin)
}

/// `Form\Ajax\AddHandler` (`views_ui_add_handler_form`).
#[derive(Debug)]
pub struct AddHandlerForm {
    shared: ViewsFormShared,
    key: FormKey,
}

impl ViewsForm for AddHandlerForm {
    fn shared(&self) -> &ViewsFormShared {
        &self.shared
    }

    fn form_key(&self) -> &FormKey {
        &self.key
    }
}

impl AddHandlerForm {
    /// The form of a route (`make` of [`crate::form_base::make_form`]).
    ///
    /// # Errors
    ///
    /// An unknown handler type or display.
    pub fn make(
        key: FormKey,
        shared: ViewsFormShared,
        _ctx: &PageContext,
    ) -> Result<Box<dyn ViewsForm>, PageError> {
        checked(&key, &shared, "add handler")?;
        Ok(Box::new(Self { shared, key }))
    }

    /// `ViewUI::submitItemAdd()`.
    async fn submit_item_add(
        &self,
        form: &PhpArray,
        state: &FormState,
        ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        let kind = self.key.kind.clone();
        let display_id = self.key.display_id.clone();
        let (plural, ..) = handler_type(&kind).unwrap_or(("", "", ""));
        let (was, is, _) = DisplayForm::override_values(form, state);
        if was != is {
            self.shared
                .update(|v| set_override(&mut v.storage, &display_id, plural));
        }
        let names: Vec<String> = match state.get_value("name") {
            Some(Value::Array(names)) => names
                .iter()
                .filter(|(_, v)| rupal_typed_data::php::to_bool(v))
                .map(|(k, _)| key_str(k))
                .collect(),
            _ => Vec::new(),
        };
        for name in names {
            let Some((table, field)) = name.split_once('.') else {
                continue;
            };
            let field = match field.find('$') {
                Some(cut) if cut > 0 => &field[..cut],
                _ => field,
            };
            let (id, plugin) = self
                .shared
                .update(|v| add_handler(&mut v.storage, &display_id, &kind, table, field));
            let view = self.shared.view();
            let group_by = Display::new(&view.storage, "default").is_some_and(|d| d.use_group_by());
            let ptype = plugin_type(&kind);
            if group_by && crate::edit::uses_group_by(ptype, &plugin) {
                self.shared.add_form_to_stack(&FormKey::new(
                    "handler-group",
                    &display_id,
                    &kind,
                    &id,
                ));
            }
            if has_extra_options(ptype, &plugin) {
                self.shared.add_form_to_stack(&FormKey::new(
                    "handler-extra",
                    &display_id,
                    &kind,
                    &id,
                ));
            }
            self.shared
                .add_form_to_stack(&FormKey::new("handler", &display_id, &kind, &id));
        }
        self.shared.cache_set(ctx, &display_id).await
    }
}

#[async_trait]
impl FormInterface for AddHandlerForm {
    fn form_id(&self) -> String {
        "views_ui_add_handler_form".into()
    }

    async fn build_form(
        &self,
        _form: PhpArray,
        state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<PhpArray> {
        let view = self.shared.view();
        let display_id = self.key.display_id.as_str();
        let kind = self.key.kind.as_str();
        let d = Display::new(&view.storage, display_id)
            .ok_or_else(|| form_err(format!("no display {display_id}")))?;
        let mut form = PhpArray::new();
        let mut options = arr(&[
            ("#theme_wrappers", list(&["container"])),
            (
                "#attributes",
                element(&[
                    ("class", list(&["scroll"])),
                    ("data-drupal-views-scroll", Value::Bool(true)),
                ]),
            ),
        ]);
        let (plural, _, ltitle) = handler_type(kind).unwrap_or(("", "", ""));
        form.insert("#title", t("Add @type", &[("@type", Value::str(ltitle))]));
        form.insert("#section", Value::str(&format!("{display_id}add-handler")));
        let mut override_el = standard_display_dropdown(&self.shared, &d, display_id, plural)
            .unwrap_or_else(|| {
                arr(&[
                    (
                        "#prefix",
                        Value::str(
                            "<div class=\"views-override clearfix form--flex views-offset-top\" data-drupal-views-offset=\"top\">",
                        ),
                    ),
                    ("#suffix", Value::str("</div>")),
                    ("#weight", Value::Int(-1000)),
                    ("#tree", Value::Bool(true)),
                ])
            });
        let bases = base_tables(&str_of(&view.storage, "base_table"), &d);
        let fetched = fetch_fields(&bases, plugin_type(kind), d.use_group_by(), kind);
        if fetched.is_empty() {
            options.insert(
                "markup",
                element(&[(
                    "#markup",
                    Value::str(&format!(
                        "<div class=\"js-form-item form-item\">{}</div>",
                        to_str(&t(
                            "There are no @types available to add.",
                            &[("@types", Value::str(ltitle))]
                        ))
                    )),
                )]),
            );
        } else {
            // default_admin's form_views_ui_add_handler_form_alter: the
            // controls move to `override` as `controls_<key>` with `js-show`.
            override_el.insert(
                "controls_options_search",
                element(&[
                    ("#type", Value::str("textfield")),
                    ("#title", t("Search", &[])),
                    (
                        "#wrapper_attributes",
                        element(&[("class", list(&["js-show"]))]),
                    ),
                ]),
            );
            let mut groups = arr(&[("all", t("- All -", &[]))]);
            let mut grouped: Vec<(String, Vec<(String, FetchedField)>)> = Vec::new();
            let mut push = |group: String, key: String, option: FetchedField| match grouped
                .iter_mut()
                .find(|(g, _)| *g == group)
            {
                Some((_, list)) => list.push((key, option)),
                None => grouped.push((group, vec![(key, option)])),
            };
            for option in &fetched {
                let group = group_class(&option.group);
                groups.insert(group.as_str(), Value::str(&option.group));
                push(group, option.key.clone(), option.clone());
                if let Some(aliases) = &option.aliases {
                    for (id, alias) in aliases.iter() {
                        let Value::Array(alias) = alias else { continue };
                        let base = str_of(alias, "base");
                        if !base.is_empty() && !bases.contains(&base) {
                            continue;
                        }
                        let mut copy = option.clone();
                        copy.group = str_of(alias, "group");
                        copy.title = str_of(alias, "title");
                        if alias.contains_key("help") {
                            copy.help = str_of(alias, "help");
                        }
                        let group = group_class(&copy.group);
                        groups.insert(group.as_str(), Value::str(&copy.group));
                        push(group, format!("{}${}", option.key, key_str(id)), copy);
                    }
                }
            }
            let mut table_options = PhpArray::new();
            for (group, entries) in &grouped {
                for (key, option) in entries {
                    table_options.insert(
                        key.as_str(),
                        element(&[
                            (
                                "#attributes",
                                element(&[("class", list(&["filterable-option", group.as_str()]))]),
                            ),
                            (
                                "title",
                                element(&[
                                    (
                                        "data",
                                        element(&[
                                            ("#title", Value::str(&option.title)),
                                            ("#plain_text", Value::str(&option.title)),
                                        ]),
                                    ),
                                    ("class", list(&["title"])),
                                ]),
                            ),
                            ("group", markup_value(&option.group)),
                            (
                                "help",
                                element(&[
                                    ("data", markup_value(&option.help)),
                                    ("class", list(&["description"])),
                                ]),
                            ),
                        ]),
                    );
                }
            }
            override_el.insert(
                "controls_group",
                element(&[
                    ("#type", Value::str("select")),
                    ("#title", t("Category", &[])),
                    ("#options", Value::Array(groups)),
                    (
                        "#wrapper_attributes",
                        element(&[("class", list(&["js-show"]))]),
                    ),
                ]),
            );
            options.insert(
                "name",
                element(&[
                    (
                        "#prefix",
                        Value::str(
                            "<div class=\"views-radio-box form-checkboxes views-filterable-options\">",
                        ),
                    ),
                    ("#suffix", Value::str("</div>")),
                    ("#type", Value::str("tableselect")),
                    (
                        "#header",
                        element(&[
                            ("title", t("Title", &[])),
                            ("group", t("Category", &[])),
                            ("help", t("Description", &[])),
                        ]),
                    ),
                    ("#js_select", Value::Bool(false)),
                    ("#options", Value::Array(table_options)),
                ]),
            );
        }
        form.insert("options", Value::Array(options));
        form.insert("override", Value::Array(override_el));
        form.insert(
            "selected",
            element(&[
                ("#type", Value::str("item")),
                (
                    "#markup",
                    Value::str(&format!(
                        "<span class=\"views-ui-view-title\">{}</span><div class=\"views-selected-options\"></div>",
                        to_str(&t("Selected:", &[]))
                    )),
                ),
                ("#theme_wrappers", list(&["form_element", "views_ui_container"])),
                (
                    "#attributes",
                    element(&[
                        // default_admin's alter drops `container-inline`.
                        ("class", list(&["views-add-form-selected", "views-offset-bottom"])),
                        ("data-drupal-views-offset", Value::str("bottom")),
                    ]),
                ),
            ]),
        );
        standard_buttons(
            &mut form,
            "views_ui_add_handler_form",
            &self.shared,
            Some(t(
                "Add and configure @types",
                &[("@types", Value::str(ltitle))],
            )),
            false,
        );
        if let Some(Value::Array(actions)) = form.get_mut("actions")
            && let Some(Value::Array(submit)) = actions.get_mut("submit")
        {
            submit.insert("#submit", list(&["::submitItemAdd"]));
        }
        standard_state(&form, state);
        Ok(form)
    }

    async fn validate_form(
        &self,
        _form: &mut PhpArray,
        _state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        Ok(())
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
            "validateForm" | "standardCancel" => Ok(()),
            "submitItemAdd" => self.submit_item_add(form, state, ctx).await,
            other => Err(rupal_form::FormError::UnknownCallback(format!(
                "::{other} (views_ui add handler form)"
            ))),
        }
    }
}

// ---------------------------------------------------------------------------
// ConfigHandler
// ---------------------------------------------------------------------------

/// `Views::getHandlerTypes()[$type]['lstitle']`.
fn lstitle(kind: &str) -> &'static str {
    match kind {
        "field" => "field",
        "argument" => "contextual filter",
        "sort" => "sort criterion",
        "filter" => "filter criterion",
        "relationship" => "Relationship",
        "header" => "Header",
        "footer" => "Footer",
        "empty" => "No results behavior",
        _ => "",
    }
}

/// The sort plugins whose options form Rupal builds
/// (`SortPluginBase`, `Date`).
pub const PORTED_SORT_PLUGINS: &[&str] = &["standard", "date", "random"];

/// `defineOptions()` of `HandlerBase` + `SortPluginBase` (+ `Date`): the
/// defaults in definition order.
fn sort_defaults(plugin: &str) -> PhpArray {
    let mut o = arr(&[
        ("id", Value::str("")),
        ("table", Value::str("")),
        ("field", Value::str("")),
        ("relationship", Value::str("none")),
        ("group_type", Value::str("group")),
        ("admin_label", Value::str("")),
        ("order", Value::str("ASC")),
        ("exposed", Value::Bool(false)),
        (
            "expose",
            element(&[
                ("label", Value::str("")),
                ("field_identifier", Value::str("")),
            ]),
        ),
    ]);
    if plugin == "date" {
        o.insert("granularity", Value::str("second"));
    }
    o
}

/// `PluginBase::unpackOptions($storage, $options, $definition, $all)`:
/// `definition` holds the defined keys (nested: their `contains`).
fn unpack_options(storage: &mut PhpArray, options: &PhpArray, definition: &PhpArray, all: bool) {
    for (key, value) in options.iter() {
        let defined = definition.get(key.clone());
        if let Value::Array(value) = value {
            // Arrays with no definition are ignored.
            if !all && defined.is_none() {
                continue;
            }
            if !matches!(storage.get(key.clone()), Some(Value::Array(_))) {
                storage.insert(key.clone(), Value::Array(PhpArray::new()));
            }
            let contains = match defined {
                Some(Value::Array(c)) => c.clone(),
                // A defined option without `contains`: the array as it is.
                Some(_) if !all => {
                    storage.insert(key.clone(), Value::Array(value.clone()));
                    continue;
                }
                _ => PhpArray::new(),
            };
            if let Some(Value::Array(child)) = storage.get_mut(key.clone()) {
                unpack_options(child, value, &contains, all);
            }
            continue;
        }
        if !all && defined.is_none() {
            continue;
        }
        storage.insert(key.clone(), value.clone());
    }
}

/// `Form\Ajax\ConfigHandler` (`views_ui_config_item_form`) for the sorts of
/// [`PORTED_SORT_PLUGINS`]; the other handlers answer 501.
#[derive(Debug)]
pub struct ConfigHandlerForm {
    shared: ViewsFormShared,
    key: FormKey,
    plugin: String,
    /// The handler of a ported options form (`None`: a sort of
    /// [`PORTED_SORT_PLUGINS`], built by [`Self::sort_options_form`]).
    handler: Option<Handler>,
}

impl ViewsForm for ConfigHandlerForm {
    fn shared(&self) -> &ViewsFormShared {
        &self.shared
    }

    fn form_key(&self) -> &FormKey {
        &self.key
    }
}

impl ConfigHandlerForm {
    /// The form of a route (`make` of [`crate::form_base::make_form`]).
    ///
    /// # Errors
    ///
    /// A handler Rupal does not build an options form for, an unknown
    /// display or item.
    pub fn make(
        key: FormKey,
        shared: ViewsFormShared,
        _ctx: &PageContext,
    ) -> Result<Box<dyn ViewsForm>, PageError> {
        checked(&key, &shared, "config handler")?;
        let view = shared.view();
        let item = Display::new(&view.storage, &key.display_id)
            .and_then(|d| d.handlers(&key.kind).get(key.id.as_str()).cloned());
        let Some(Value::Array(item)) = item else {
            return Err(PageError::NotImplemented(format!(
                "views_ui config handler: no {} {}",
                key.kind, key.id
            )));
        };
        let mut plugin = str_of(&item, "plugin_id");
        if key.kind == "sort" {
            // The aggregation handler of a sort (`groupby_numeric`) has the
            // form of `SortPluginBase` (`standard`).
            let group_by =
                Display::new(&view.storage, &key.display_id).is_some_and(|d| d.use_group_by());
            if crate::handler_options::aggregation_plugin("sort", &item, group_by).is_some() {
                plugin = "standard".into();
            }
            if !PORTED_SORT_PLUGINS.contains(&plugin.as_str()) {
                return Err(PageError::NotImplemented(format!(
                    "views_ui config handler: the options form of sort plugin {plugin}"
                )));
            }
            return Ok(Box::new(Self {
                shared,
                key,
                plugin,
                handler: None,
            }));
        }
        let handler = Display::new(&view.storage, &key.display_id)
            .ok_or_else(|| "no display".to_owned())
            .and_then(|d| Handler::on_display(&key.kind, &item, &d))
            .map_err(|m| PageError::NotImplemented(format!("views_ui config handler: {m}")))?;
        Ok(Box::new(Self {
            shared,
            key,
            plugin,
            handler: Some(handler),
        }))
    }

    fn plural(&self) -> &'static str {
        handler_type(&self.key.kind).map_or("", |(p, ..)| p)
    }

    /// The handler on the view as it is now (`getHandler()` reads the
    /// view each build: "Expose filter" changes it before the rebuild).
    fn current_handler(&self) -> Option<Handler> {
        let h = self.handler.as_ref()?;
        let view = self.shared.view();
        let d = Display::new(&view.storage, &self.key.display_id);
        let item = match d.as_ref().map(|d| d.handlers(&self.key.kind)) {
            Some(handlers) => match handlers.get(self.key.id.as_str()) {
                Some(Value::Array(a)) => a.clone(),
                _ => PhpArray::new(),
            },
            None => PhpArray::new(),
        };
        Some(
            d.ok_or_else(String::new)
                .and_then(|d| Handler::on_display(&self.key.kind, &item, &d))
                .unwrap_or_else(|_| h.clone()),
        )
    }

    /// The item and `$handler->options` (the defaults with the item).
    fn handler_options(&self) -> (PhpArray, PhpArray) {
        let view = self.shared.view();
        let item = Display::new(&view.storage, &self.key.display_id)
            .and_then(
                |d| match d.handlers(&self.key.kind).get(self.key.id.as_str()) {
                    Some(Value::Array(a)) => Some(a.clone()),
                    _ => None,
                },
            )
            .unwrap_or_default();
        if let Some(h) = &self.handler {
            let options = Display::new(&view.storage, &self.key.display_id)
                .ok_or_else(String::new)
                .and_then(|d| Handler::on_display(&self.key.kind, &item, &d))
                .map_or_else(|_| h.options.clone(), |h| h.options);
            return (item, options);
        }
        let mut options = sort_defaults(&self.plugin);
        let definition = options.clone();
        unpack_options(&mut options, &item, &definition, true);
        (item, options)
    }

    /// `ViewUI::standardSubmit()` with `ConfigHandler::submitForm()`.
    async fn standard_submit(
        &self,
        form: &PhpArray,
        state: &mut FormState,
        ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        let (was, is, revert) = DisplayForm::override_values(form, state);
        let section = self.plural();
        let display_id = self.key.display_id.clone();
        if revert {
            self.shared
                .update(|v| set_override(&mut v.storage, &display_id, section));
            return self.shared.cache_set(ctx, &display_id).await;
        }
        if was != is {
            self.shared.update(|v| {
                set_override(&mut v.storage, &display_id, section);
                submit_extenders(&mut v.storage, &display_id);
            });
        }
        // submitOptionsForm(), then submitFormCalculateOptions(): the form
        // values + the options, then unpackOptions() of the defined keys.
        let current = self.current_handler();
        if let Some(h) = &current {
            h.submit_options_form(state);
        }
        let (_, mut options) = self.handler_options();
        let values = match state.get_value("options") {
            Some(Value::Array(v)) => v.clone(),
            _ => PhpArray::new(),
        };
        let (definition, calculated) = match &current {
            Some(h) => (h.definition.clone(), h.calculate_options(&options, &values)),
            None => {
                let mut calculated = values;
                for (k, v) in options.iter() {
                    if !calculated.contains_key(k.clone()) {
                        calculated.insert(k.clone(), v.clone());
                    }
                }
                (sort_defaults(&self.plugin), calculated)
            }
        };
        unpack_options(&mut options, &calculated, &definition, false);
        let kind = self.key.kind.clone();
        let id = self.key.id.clone();
        self.shared.update(|v| {
            let mut fields = Display::new(&v.storage, &display_id)
                .map(|d| d.handlers(&kind))
                .unwrap_or_default();
            fields.insert(id.as_str(), Value::Array(options));
            set_option(&mut v.storage, &display_id, section, Value::Array(fields));
        });
        self.shared.cache_set(ctx, &display_id).await
    }

    /// `SortPluginBase::validateExposeForm()` of an exposed sort: the
    /// identifier's characters and its uniqueness among the exposed sorts.
    fn validate_sort_expose(&self, state: &mut FormState) {
        let (_, handler) = self.handler_options();
        if !truthy(handler.get("exposed")) {
            return;
        }
        let identifier = state
            .get_value("options")
            .and_then(Value::as_array)
            .and_then(|o| o.get("expose"))
            .and_then(Value::as_array)
            .map(|e| str_of(e, "field_identifier"))
            .unwrap_or_default();
        let mut chars = identifier.chars();
        let valid = chars.next().is_some_and(|c| c.is_ascii_alphabetic())
            && chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '~' | '.' | '-'));
        if !valid {
            let _ = state.set_error_by_name(
                "expose][field_identifier",
                t("This identifier has invalid characters.", &[]),
            );
            return;
        }
        let view = self.shared.view();
        let Some(d) = Display::new(&view.storage, &self.key.display_id) else {
            return;
        };
        for (key, item) in d.handlers("sort").iter() {
            let Value::Array(item) = item else { continue };
            if key_str(key) == self.key.id
                || !truthy(item.get("exposed"))
                || str_of(item, "plugin_id") == "random"
            {
                continue;
            }
            let other = item
                .get("expose")
                .and_then(Value::as_array)
                .and_then(|e| e.get("field_identifier"))
                .map(to_str);
            if other.as_deref() == Some(identifier.as_str()) {
                let label = handler_labels(&d, "sort", item, true).label;
                let _ = state.set_error_by_name(
                    "expose][field_identifier",
                    t(
                        "This identifier is already used by %label sort handler.",
                        &[("%label", Value::str(&label))],
                    ),
                );
                return;
            }
        }
    }

    /// `FilterPluginBase::buildGroupForm()` ("Grouped filters" / "Single
    /// filter"): flips `is_grouped`, the group defaults, this form again on
    /// top of the stack.
    async fn build_group_form(
        &self,
        state: &mut FormState,
        ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        let Some(h) = &self.current_handler() else {
            return Ok(());
        };
        let (_, mut item) = self.handler_options();
        let grouped = !truthy(item.get("is_grouped"));
        item.insert("is_grouped", Value::Bool(grouped));
        if grouped {
            item.insert(
                "group_info",
                Value::Array(crate::handler_options::group::group_options(h)),
            );
        }
        self.set_handler(item);
        self.shared.add_form_to_stack_top(&self.key, true);
        self.shared.cache_set(ctx, &self.key.display_id).await?;
        state.set("rerender", Value::Bool(true));
        state.rebuild = true;
        Ok(())
    }

    /// `FilterPluginBase::addGroupForm()` ("Add another item"): one more
    /// group item (after the three of a new group).
    async fn add_group_form(
        &self,
        state: &mut FormState,
        ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        let Some(h) = &self.current_handler() else {
            return Ok(());
        };
        let (_, mut item) = self.handler_options();
        let mut items = crate::handler_options::group::group_items(h);
        items.push(Value::Array(PhpArray::new()));
        rupal_form::php::arr_mut(&mut item, "group_info")
            .insert("group_items", Value::Array(items));
        self.set_handler(item);
        self.shared.cache_set(ctx, &self.key.display_id).await?;
        state.set("rerender", Value::Bool(true));
        state.rebuild = true;
        Ok(())
    }

    /// `ConfigHandler::remove()`.
    async fn remove(
        &self,
        form: &PhpArray,
        state: &FormState,
        ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        let (was, is, _) = DisplayForm::override_values(form, state);
        let section = self.plural();
        let display_id = self.key.display_id.clone();
        let kind = self.key.kind.clone();
        let id = self.key.id.clone();
        self.shared.update(|v| {
            if was != is {
                set_override(&mut v.storage, &display_id, section);
            }
            let mut fields = Display::new(&v.storage, &display_id)
                .map(|d| d.handlers(&kind))
                .unwrap_or_default();
            fields.remove(id.as_str());
            set_option(&mut v.storage, &display_id, section, Value::Array(fields));
        });
        self.shared.cache_set(ctx, &display_id).await
    }

    /// Stores the handler options on the display (`setHandler()`).
    fn set_handler(&self, options: PhpArray) {
        let display_id = self.key.display_id.clone();
        let kind = self.key.kind.clone();
        let id = self.key.id.clone();
        let section = self.plural();
        self.shared.update(|v| {
            let mut fields = Display::new(&v.storage, &display_id)
                .map(|d| d.handlers(&kind))
                .unwrap_or_default();
            fields.insert(id.as_str(), Value::Array(options));
            set_option(&mut v.storage, &display_id, section, Value::Array(fields));
        });
    }

    /// `HandlerBase::displayExposedForm()` (the "Expose filter"/"Hide
    /// filter" button): flips `exposed`, sets the expose defaults, and
    /// builds this form again on top of the stack.
    async fn display_exposed_form(
        &self,
        state: &mut FormState,
        ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        let (_, mut item) = self.handler_options();
        let exposed = !truthy(item.get("exposed"));
        item.insert("exposed", Value::Bool(exposed));
        if exposed {
            match &self.current_handler() {
                Some(h) => crate::handler_options::filter::default_expose_options(h, &mut item),
                // SortPluginBase::defaultExposeOptions().
                None => {
                    let title = Labels::get()
                        .field(&str_of(&item, "table"), &str_of(&item, "field"))
                        .and_then(|f| f.handler("sort", "title"))
                        .unwrap_or_default();
                    let id = str_of(&item, "id");
                    item.insert(
                        "expose",
                        element(&[
                            ("label", Value::str(&title)),
                            ("field_identifier", Value::str(&id)),
                        ]),
                    );
                }
            }
        }
        self.set_handler(item);
        self.shared.add_form_to_stack_top(&self.key, true);
        self.shared.cache_set(ctx, &self.key.display_id).await?;
        state.set("rerender", Value::Bool(true));
        state.rebuild = true;
        state.set("force_expose_options", Value::Bool(true));
        Ok(())
    }

    /// `HandlerBase::submitTemporaryForm()` (the formatter select of an
    /// `EntityField`): this form again on top of the stack (PHP's
    /// `temporary_options` live on the executable only and are lost).
    async fn submit_temporary_form(
        &self,
        _form: &mut PhpArray,
        state: &mut FormState,
        ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        if let Some(h) = &self.handler {
            h.submit_options_form(state);
        }
        self.shared.add_form_to_stack_top(&self.key, false);
        state.rebuild = true;
        self.shared.cache_set(ctx, &self.key.display_id).await
    }

    /// `HandlerBase::buildOptionsForm()` + `SortPluginBase` (+ `Date`).
    fn sort_options_form(&self, options: &mut PhpArray, handler: &PhpArray, state: &FormState) {
        let exposed = truthy(handler.get("exposed"));
        options.insert(
            "fieldsets",
            element(&[
                ("#type", Value::str("value")),
                ("#value", list(&["more", "admin_label"])),
            ]),
        );
        options.insert(
            "admin_label",
            element(&[
                ("#type", Value::str("details")),
                ("#title", t("Administrative title", &[])),
                ("#weight", Value::Int(150)),
                (
                    "admin_label",
                    element(&[
                        ("#type", Value::str("textfield")),
                        ("#title", t("Administrative title", &[])),
                        (
                            "#description",
                            t(
                                "This title will be displayed on the views edit page instead of the default one. This might be useful if you have the same item twice.",
                                &[],
                            ),
                        ),
                        (
                            "#default_value",
                            handler.get("admin_label").cloned().unwrap_or(Value::Null),
                        ),
                        ("#parents", list(&["options", "admin_label"])),
                    ]),
                ),
            ]),
        );
        options.insert(
            "more",
            element(&[
                ("#type", Value::str("details")),
                ("#title", t("More", &[])),
                ("#weight", Value::Int(200)),
                ("#optional", Value::Bool(true)),
            ]),
        );
        // showExposeButton() (not exposed: make() answers 501 otherwise).
        options.insert(
            "expose_button",
            element(&[
                ("#prefix", Value::str("<div class=\"views-expose clearfix\">")),
                ("#suffix", Value::str("</div>")),
                ("#weight", Value::Int(-1000)),
                (
                    "checkbox",
                    element(&[
                        ("#theme_wrappers", list(&["container"])),
                        ("#attributes", element(&[("class", list(&["js-only"]))])),
                        (
                            "checkbox",
                            element(&[
                                (
                                    "#title",
                                    t(
                                        "Expose this sort to visitors, to allow them to change it",
                                        &[],
                                    ),
                                ),
                                ("#type", Value::str("checkbox")),
                                ("#default_value", Value::Int(i64::from(exposed))),
                            ]),
                        ),
                    ]),
                ),
                (
                    "markup",
                    element(&[(
                        "#markup",
                        Value::str(&if exposed {
                            format!(
                                "<div class=\"description exposed-description\">{}</div>",
                                to_str(&t(
                                    "This sort is exposed. If you hide it, users will not be able to change it.",
                                    &[]
                                ))
                            )
                        } else {
                            format!(
                                "<div class=\"description exposed-description\" style=\"float: left; margin-right:10px\">{}</div>",
                                to_str(&t(
                                    "This sort is not exposed. Expose it to allow the users to change it.",
                                    &[]
                                ))
                            )
                        }),
                    )]),
                ),
                (
                    "button",
                    element(&[
                        ("#limit_validation_errors", Value::Array(PhpArray::new())),
                        ("#type", Value::str("submit")),
                        (
                            "#value",
                            t(if exposed { "Hide sort" } else { "Expose sort" }, &[]),
                        ),
                        ("#submit", list(&["::displayExposedForm"])),
                    ]),
                ),
            ]),
        );
        options.insert(
            "op_val_start",
            element(&[("#value", Value::str("<div class=\"clearfix\">"))]),
        );
        options.insert(
            "order",
            element(&[
                ("#title", t("Order", &[])),
                ("#type", Value::str("radios")),
                (
                    "#options",
                    element(&[
                        ("ASC", t("Sort ascending", &[])),
                        ("DESC", t("Sort descending", &[])),
                    ]),
                ),
                (
                    "#default_value",
                    handler.get("order").cloned().unwrap_or(Value::Null),
                ),
            ]),
        );
        options.insert("op_val_end", element(&[("#value", Value::str("</div>"))]));
        if exposed {
            // showExposeForm(): buildExposeForm() (flattened before the
            // fieldsets), the defaults kept after "Expose sort".
            let pre = rupal_form::php::arr_mut(options, "#pre_render");
            let mut list_pre = PhpArray::new();
            list_pre.push(Value::str(crate::handler_options::PRE_RENDER_FLATTEN_DATA));
            for (_, v) in pre.iter() {
                list_pre.push(v.clone());
            }
            *pre = list_pre;
            let opt = |k: &str| {
                handler
                    .get("expose")
                    .and_then(Value::as_array)
                    .and_then(|e| e.get(k))
                    .cloned()
                    .unwrap_or(Value::Null)
            };
            let mut expose = arr(&[
                ("#flatten", Value::Bool(true)),
                (
                    "label",
                    element(&[
                        ("#type", Value::str("textfield")),
                        ("#default_value", opt("label")),
                        ("#title", t("Label", &[])),
                        ("#required", Value::Bool(true)),
                        ("#size", Value::Int(40)),
                        ("#weight", Value::Int(-1)),
                    ]),
                ),
                (
                    "field_identifier",
                    element(&[
                        ("#type", Value::str("textfield")),
                        ("#default_value", opt("field_identifier")),
                        ("#title", t("Sort field identifier", &[])),
                        ("#required", Value::Bool(true)),
                        ("#size", Value::Int(40)),
                        (
                            "#description",
                            t(
                                "This will appear in the URL after the ?, as value of 'sort_by' parameter, to identify this sort field. Cannot be blank. Only letters, digits and the dot ('.'), hyphen ('-'), underscore ('_'), and tilde ('~') characters are allowed.",
                                &[],
                            ),
                        ),
                    ]),
                ),
            ]);
            if state
                .get("force_expose_options")
                .is_some_and(rupal_typed_data::php::to_bool)
            {
                for k in ["label", "field_identifier"] {
                    if let Some(Value::Array(el)) = expose.get_mut(k)
                        && let Some(d) = el.get("#default_value").cloned()
                        && !matches!(d, Value::Null)
                    {
                        el.insert("#value", d);
                    }
                }
            }
            options.insert("expose", Value::Array(expose));
        }
        // Random::buildOptionsForm(): no order.
        if self.plugin == "random"
            && let Some(Value::Array(order)) = options.get_mut("order")
        {
            order.insert("#access", Value::Bool(false));
        }
        if self.plugin == "date" {
            let mut granularity = PhpArray::new();
            for (k, label) in [
                ("second", "Second"),
                ("minute", "Minute"),
                ("hour", "Hour"),
                ("day", "Day"),
                ("week", "Week"),
                ("month", "Month"),
                ("year", "Year"),
            ] {
                granularity.insert(k, t(label, &[]));
            }
            options.insert(
                "granularity",
                element(&[
                    ("#type", Value::str("radios")),
                    ("#title", t("Granularity", &[])),
                    ("#options", Value::Array(granularity)),
                    (
                        "#description",
                        t(
                            "The granularity is the smallest unit to use when determining whether two dates are the same; for example, if the granularity is \"Year\" then all dates in 1999, regardless of when they fall in 1999, will be considered the same date.",
                            &[],
                        ),
                    ),
                    (
                        "#default_value",
                        handler.get("granularity").cloned().unwrap_or(Value::Null),
                    ),
                ]),
            );
        }
    }
}

#[async_trait]
impl FormInterface for ConfigHandlerForm {
    fn form_id(&self) -> String {
        "views_ui_config_item_form".into()
    }

    async fn build_form(
        &self,
        _form: PhpArray,
        state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<PhpArray> {
        let view = self.shared.view();
        let display_id = self.key.display_id.as_str();
        let kind = self.key.kind.as_str();
        let id = self.key.id.as_str();
        let d = Display::new(&view.storage, display_id)
            .ok_or_else(|| form_err(format!("no display {display_id}")))?;
        // The relationship of the item must be one of the options: else the
        // first one is stored (`setHandlerOption()`, `cacheSet()`).
        let fixed = {
            let (item, _) = self.handler_options();
            let options = relationship_options(&d, &view.storage, kind, id, &item);
            let rel = str_of(&item, "relationship");
            let rel = if rel.is_empty() {
                "none".to_owned()
            } else {
                rel
            };
            match options.iter().next() {
                Some((first, _)) if !options.contains_key(rel.as_str()) => Some(key_str(first)),
                _ => None,
            }
        };
        if let Some(rel) = fixed {
            let section = self.plural();
            self.shared.update(|v| {
                let mut fields = Display::new(&v.storage, display_id)
                    .map(|d| d.handlers(kind))
                    .unwrap_or_default();
                if let Some(Value::Array(item)) = fields.get_mut(id) {
                    item.insert("relationship", Value::str(&rel));
                }
                set_option(&mut v.storage, display_id, section, Value::Array(fields));
            });
            self.shared.cache_set(_ctx, display_id).await?;
        }
        let view = self.shared.view();
        let d = Display::new(&view.storage, display_id)
            .ok_or_else(|| form_err(format!("no display {display_id}")))?;
        let (item, handler) = self.handler_options();
        let mut form = PhpArray::new();
        let mut options = arr(&[
            ("#tree", Value::Bool(true)),
            ("#theme_wrappers", list(&["container"])),
            (
                "#attributes",
                element(&[
                    ("class", list(&["scroll"])),
                    ("data-drupal-views-scroll", Value::Bool(true)),
                ]),
            ),
        ]);
        let admin_label = handler_labels(&d, kind, &item, false).label;
        let lstitle = to_str(&t(lstitle(kind), &[]));
        let lstitle = lstitle.as_str();
        form.insert(
            "#title",
            t(
                "Configure @type: @item",
                &[
                    ("@type", Value::str(lstitle)),
                    ("@item", Value::str(&admin_label)),
                ],
            ),
        );
        let plural = self.plural();
        if d.defaultable_section(plural) {
            state.set("section", Value::str(plural));
            // getFormProgress(): "2 of 3" of the stack.
            let keys: Vec<i64> = view
                .stack
                .as_array()
                .map(|s| {
                    s.iter()
                        .filter_map(|(k, _)| match k {
                            rupal_php_compat::ArrayKey::Int(i) => Some(*i),
                            rupal_php_compat::ArrayKey::Str(_) => None,
                        })
                        .collect()
                })
                .unwrap_or_default();
            if let (Some(first), Some(last)) = (keys.first(), keys.last())
                && last + 1 > 1
            {
                form.insert(
                    "#title",
                    t(
                        "Configure @type @current of @total: @item",
                        &[
                            ("@type", Value::str(lstitle)),
                            ("@item", Value::str(&admin_label)),
                            ("@current", Value::Int(first + 1)),
                            ("@total", Value::Int(last + 1)),
                        ],
                    ),
                );
            }
            if let Some(el) = standard_display_dropdown(&self.shared, &d, display_id, plural) {
                form.insert("override", Value::Array(el));
            }
        }
        // The relationships whose base offers this item (the select; a missing relationship was fixed before the build).
        let relationship_options = relationship_options(&d, &view.storage, kind, id, &item);
        if relationship_options.is_empty() {
            options.insert(
                "relationship",
                element(&[
                    ("#type", Value::str("value")),
                    ("#value", Value::str("none")),
                ]),
            );
        } else {
            let rel = str_of(&item, "relationship");
            let rel = if rel.is_empty() {
                "none".to_owned()
            } else {
                rel
            };
            options.insert(
                "relationship",
                element(&[
                    ("#type", Value::str("select")),
                    ("#title", t("Relationship", &[])),
                    ("#options", Value::Array(relationship_options)),
                    ("#default_value", Value::str(&rel)),
                    ("#weight", Value::Int(-500)),
                ]),
            );
        }
        if let Some(help) = Labels::get()
            .field(&str_of(&item, "table"), &str_of(&item, "field"))
            .and_then(|f| f.handler(kind, "help"))
            .filter(|h| !h.is_empty())
        {
            options.insert(
                "form_description",
                element(&[
                    ("#markup", markup_value(&help)),
                    ("#theme_wrappers", list(&["container"])),
                    (
                        "#attributes",
                        element(&[("class", list(&["js-form-item form-item description"]))]),
                    ),
                    ("#weight", Value::Int(-1000)),
                ]),
            );
        }
        form.insert("#section", Value::str(&format!("{display_id}-{kind}-{id}")));
        match &self.current_handler() {
            Some(h) => {
                let cx = Cx {
                    display: &d,
                    key: &self.key,
                    view_id: &view.id(),
                    site: &self.shared.site,
                    ajax: self.shared.ajax,
                };
                h.build_options_form(&mut options, state, &cx)?;
                if h.plugin_type == "filter" && self.shared.site.theme == "default_admin" {
                    crate::handler_options::filter::default_admin_alter(&mut options);
                }
            }
            None => self.sort_options_form(&mut options, &handler, state),
        }
        form.insert("options", Value::Array(options));
        standard_buttons(
            &mut form,
            "views_ui_config_item_form",
            &self.shared,
            None,
            false,
        );
        if let Some(Value::Array(actions)) = form.get_mut("actions") {
            actions.insert(
                "remove",
                element(&[
                    ("#type", Value::str("submit")),
                    ("#value", t("Remove", &[])),
                    ("#submit", list(&["::remove"])),
                    (
                        "#limit_validation_errors",
                        Value::Array({
                            let mut l = PhpArray::new();
                            l.push(list(&["override"]));
                            l
                        }),
                    ),
                    ("#button_type", Value::str("danger")),
                ]),
            );
        }
        standard_state(&form, state);
        Ok(form)
    }

    async fn validate_form(
        &self,
        _form: &mut PhpArray,
        state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        if let Some(h) = &self.current_handler() {
            let view = self.shared.view();
            if let Some(d) = Display::new(&view.storage, &self.key.display_id) {
                let cx = Cx {
                    display: &d,
                    key: &self.key,
                    view_id: &view.id(),
                    site: &self.shared.site,
                    ajax: self.shared.ajax,
                };
                let options = match _form.get("options") {
                    Some(Value::Array(o)) => o.clone(),
                    _ => PhpArray::new(),
                };
                h.validate_options_form(&options, state, &cx);
            }
        }
        if self.handler.is_none() {
            self.validate_sort_expose(state);
        }
        if !state.errors.is_empty() {
            state.set("rerender", Value::Bool(true));
        }
        Ok(())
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
            "validateForm" => self.validate_form(form, state, ctx).await,
            "standardSubmit" => self.standard_submit(form, state, ctx).await,
            "standardCancel" => Ok(()),
            "remove" => self.remove(form, state, ctx).await,
            "displayExposedForm" => self.display_exposed_form(state, ctx).await,
            "buildGroupForm" => self.build_group_form(state, ctx).await,
            "addGroupForm" => self.add_group_form(state, ctx).await,
            "submitTemporaryForm" if self.handler.is_some() => {
                self.submit_temporary_form(form, state, ctx).await
            }
            other => Err(rupal_form::FormError::UnknownCallback(format!(
                "::{other} (views_ui config handler form)"
            ))),
        }
    }
}

/// The relationship options of an item in `ConfigHandler::buildForm()`:
/// the display's relationships (before the item itself, for a
/// relationship) whose base offers the item, with "Do not use a
/// relationship" first when the view's base table offers it; empty when no
/// relationship offers it.
pub(crate) fn relationship_options(
    d: &Display<'_>,
    storage: &PhpArray,
    kind: &str,
    id: &str,
    item: &PhpArray,
) -> PhpArray {
    let item_key = format!("{}.{}", str_of(item, "table"), str_of(item, "field"));
    let group_by = d.use_group_by();
    let mut found = PhpArray::new();
    for (_, rel) in d.handlers("relationship").iter() {
        let Value::Array(rel) = rel else { continue };
        if kind == "relationship" && str_of(rel, "id") == id {
            break;
        }
        let Some(base) = Labels::get()
            .field(&str_of(rel, "table"), &str_of(rel, "field"))
            .and_then(|f| f.handler("relationship", "base"))
        else {
            continue;
        };
        if fetch_fields(&[base], kind, group_by, "")
            .iter()
            .any(|f| f.key == item_key)
        {
            found.insert(
                str_of(rel, "id").as_str(),
                Value::str(&handler_labels(d, "relationship", rel, false).label),
            );
        }
    }
    if found.is_empty() {
        return found;
    }
    let mut out = PhpArray::new();
    if fetch_fields(&[str_of(storage, "base_table")], kind, group_by, "")
        .iter()
        .any(|f| f.key == item_key)
    {
        out.insert("none", t("Do not use a relationship", &[]));
    }
    for (k, v) in found.iter() {
        out.insert(k.clone(), v.clone());
    }
    out
}

// ---------------------------------------------------------------------------
// Controllers
// ---------------------------------------------------------------------------

macro_rules! form_controller {
    ($name:ident, $id:literal, $callable:literal, $key:literal) => {
        #[doc = concat!("`", $callable, "` (`", $key, "`).")]
        #[plugin(Controller, id = $id, definition = ControllerDefinition { callable: Cow::Borrowed($callable) })]
        #[derive(Debug)]
        pub struct $name;

        impl CreatePlugin<Controller> for $name {
            fn create(_args: CreateArgs<'_, Controller>) -> Result<Self, PluginError> {
                Ok(Self)
            }
        }

        impl HtmlController for $name {
            fn main_content(&self, _ctx: &PageContext) -> Result<MainContent, PageError> {
                Err(needs_request())
            }

            fn handle<'a>(
                &'a self,
                ctx: &'a PageContext,
                request: &'a Arc<ControllerRequest>,
            ) -> ControllerFuture<'a> {
                Box::pin(async move {
                    let param =
                        |n: &str| ctx.request.raw_parameter(n).unwrap_or_default().to_owned();
                    let key =
                        FormKey::new($key, &param("display_id"), &param("type"), &param("id"));
                    crate::form_base::get_form(ctx, request, key).await
                })
            }
        }
    };
}

// The controllers of the other Views UI forms use the same macro.
pub(crate) use form_controller;

form_controller!(
    RearrangeController,
    "Drupal\\views_ui\\Form\\Ajax\\Rearrange.getForm",
    "\\Drupal\\views_ui\\Form\\Ajax\\Rearrange::getForm",
    "rearrange"
);

form_controller!(
    AddHandlerController,
    "Drupal\\views_ui\\Form\\Ajax\\AddHandler.getForm",
    "\\Drupal\\views_ui\\Form\\Ajax\\AddHandler::getForm",
    "add-handler"
);

form_controller!(
    ConfigHandlerController,
    "Drupal\\views_ui\\Form\\Ajax\\ConfigHandler.getForm",
    "\\Drupal\\views_ui\\Form\\Ajax\\ConfigHandler::getForm",
    "handler"
);

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn weights_compare_as_numbers() {
        assert_eq!(compare_weights("10", "9"), std::cmp::Ordering::Greater);
        assert_eq!(compare_weights("-1", "2"), std::cmp::Ordering::Less);
    }

    #[test]
    fn group_classes() {
        assert_eq!(group_class("Content revision"), "content-revision");
        assert_eq!(group_class("File Usage"), "file-usage");
    }

    #[test]
    fn sort_options_of_content() {
        let bases = vec![
            "node_field_data".to_owned(),
            "#global".to_owned(),
            "users_field_data".to_owned(),
        ];
        let fetched = fetch_fields(&bases, "sort", false, "sort");
        let first = &fetched[0];
        assert_eq!(
            (first.key.as_str(), first.title.as_str()),
            ("node_field_data.uid", "Authored by")
        );
        assert!(fetched.iter().any(|f| f.key == "views.random"));
    }
}
