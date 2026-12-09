//! The options forms of the views handlers in `views_ui.form_handler`:
//! `buildOptionsForm()`,
//! `validateOptionsForm()`, `submitOptionsForm()` and
//! `submitFormCalculateOptions()` of the handler plugins Rupal ports
//! ([`PORTED`]), on `$handler->options` (the plugin's option defaults with
//! the stored item, `init()`).
//!
//! The option defaults and definitions are PHP's, dumped for the standard
//! profile by `tests/fixtures/handler_info.php` into `src/data/handler_info.rs`;
//! the form arrays are templates (`*.yml` next to this file,
//! [`crate::form_tpl`]) of the PHP methods.

pub mod area;
pub mod argument;
pub mod field;
pub mod filter;
pub mod group;
pub mod in_operator;
pub mod plugins;
pub mod relationship;

use std::sync::OnceLock;

use rupal_form::FormState;
use rupal_form::php::{str_of, t, to_str};
use rupal_php_compat::{ArrayKey, PhpArray, Value};

use crate::arr;
use crate::edit::EditSite;
use crate::form_base::FormKey;
use crate::summary::{Display, Labels, handler_labels};

/// The handler plugins whose options form Rupal builds: (handler plugin
/// type, plugin ID). The sorts `standard`/`date` have their own form in
/// [`crate::handler_forms`].
pub const PORTED: &[(&str, &str)] = &[
    ("field", "field"),
    ("filter", "string"),
    ("filter", "numeric"),
    ("filter", "date"),
    ("argument", "numeric"),
    ("argument", "node_nid"),
    // the argument plugins of revision 10.
    ("argument", "date"),
    ("argument", "date_fulldate"),
    ("argument", "date_year_month"),
    ("argument", "date_year"),
    ("argument", "date_month"),
    ("argument", "date_day"),
    ("argument", "date_week"),
    ("argument", "node_type"),
    ("argument", "string"),
    ("argument", "entity_target_id"),
    ("area", "text_custom"),
    ("area", "result"),
    // the field plugins of revision 11 (`field::PLUGINS`)
    // and the many-to-one arguments.
    ("field", "standard"),
    ("field", "custom"),
    ("field", "counter"),
    ("field", "dropbutton"),
    ("field", "entity_link"),
    ("field", "entity_link_edit"),
    ("field", "entity_link_delete"),
    ("field", "entity_operations"),
    ("field", "boolean"),
    ("field", "markup"),
    ("field", "url"),
    ("field", "date"),
    ("field", "numeric"),
    ("argument", "taxonomy_index_tid"),
    ("argument", "many_to_one"),
    // the relationship plugins.
    ("relationship", "standard"),
    ("relationship", "entity_reverse"),
    ("relationship", "node_term_data"),
    // the boolean and in_operator filters, the bulk form
    // and rendered entity fields.
    ("filter", "boolean"),
    ("filter", "bundle"),
    ("filter", "language"),
    ("field", "bulk_form"),
    ("field", "node_bulk_form"),
    ("field", "user_bulk_form"),
    ("field", "rendered_entity"),
    ("field", "comment_bulk_form"),
    ("filter", "node_status"),
    ("filter", "media_status"),
];

/// The plugins whose option defaults and definitions are another dumped
/// plugin's plus their own `defineOptions()` keys:
/// (plugin type, plugin, base plugin).
const DERIVED_OPTIONS: &[(&str, &str, &str)] = &[
    ("field", "bulk_form", "standard"),
    ("field", "node_bulk_form", "standard"),
    ("field", "user_bulk_form", "standard"),
    ("field", "rendered_entity", "standard"),
    ("field", "comment_bulk_form", "standard"),
    ("filter", "media_status", "node_status"),
];

/// The keys a [`DERIVED_OPTIONS`] plugin adds (`BulkForm::defineOptions()`,
/// `RenderedEntity::defineOptions()`).
fn derived_keys(plugin: &str) -> Vec<(&'static str, Value)> {
    match plugin {
        "rendered_entity" => vec![("view_mode", Value::str("default"))],
        // node's and media's `Status` filters define no options.
        "media_status" => Vec::new(),
        _ => vec![
            ("action_title", t("Action", &[])),
            ("include_exclude", Value::str("exclude")),
            ("selected_actions", Value::Array(PhpArray::new())),
        ],
    }
}

/// The dumped option defaults (`defaults`) or definitions (`definitions`)
/// of a plugin, derived for [`DERIVED_OPTIONS`].
fn plugin_options(what: &str, plugin_type: &str, plugin: &str) -> Option<PhpArray> {
    let dumped = |p: &str| {
        sub(info(), what)
            .and_then(|d| sub(d, plugin_type))
            .and_then(|d| sub(d, p))
            .cloned()
    };
    if let Some(o) = dumped(plugin) {
        return Some(o);
    }
    let (.., base) = DERIVED_OPTIONS
        .iter()
        .find(|(ty, p, _)| *ty == plugin_type && *p == plugin)?;
    let mut o = dumped(base)?;
    for (k, v) in derived_keys(plugin) {
        o.insert(
            k,
            if what == "definitions" {
                Value::Bool(true)
            } else {
                v
            },
        );
    }
    Some(o)
}

/// The formatters whose settings form Rupal builds (`settingsForm()`).
pub const PORTED_FORMATTERS: &[&str] = &[
    "string",
    "number_integer",
    "entity_reference_label",
    "entity_reference_entity_id",
    "basic_string",
    "number_unformatted",
    // the author's name through a relationship.
    "user_name",
];

/// The `title` of a views plugin definition (`argument_default`,
/// `argument_validator`) from `src/data/handler_info.rs`.
#[must_use]
pub fn plugin_title(plugin_type: &str, id: &str) -> Option<String> {
    let list = sub(info(), "plugins").and_then(|p| sub(p, plugin_type))?;
    list.iter().find_map(|(_, d)| match d {
        Value::Array(d) if str_of(d, "id") == id => Some(str_of(d, "title")),
        _ => None,
    })
}

/// `src/data/handler_info.rs`.
pub(crate) fn info() -> &'static PhpArray {
    static INFO: OnceLock<PhpArray> = OnceLock::new();
    INFO.get_or_init(|| crate::data::handler_info::HANDLER_INFO.to_array())
}

pub(crate) fn sub<'a>(a: &'a PhpArray, key: &str) -> Option<&'a PhpArray> {
    match a.get(key) {
        Some(Value::Array(x)) => Some(x),
        _ => None,
    }
}

pub(crate) fn element(pairs: &[(&str, Value)]) -> Value {
    Value::Array(arr(pairs))
}

pub(crate) fn truthy(v: Option<&Value>) -> bool {
    v.is_some_and(rupal_typed_data::php::to_bool)
}

/// The handler plugin type of a form type (`header` → `area`).
#[must_use]
pub fn plugin_type(kind: &str) -> &'static str {
    match kind {
        "header" | "footer" | "empty" => "area",
        "field" => "field",
        "filter" => "filter",
        "argument" => "argument",
        "sort" => "sort",
        "relationship" => "relationship",
        _ => "",
    }
}

/// `PluginBase::unpackOptions($storage, $options, $definition, $all)`:
/// `definition` holds the defined keys (nested: their `contains`).
pub fn unpack_options(
    storage: &mut PhpArray,
    options: &PhpArray,
    definition: &PhpArray,
    all: bool,
) {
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

/// What the options forms read besides the handler: the display, the
/// view, the form key and the request.
pub struct Cx<'a> {
    /// The display of the form.
    pub display: &'a Display<'a>,
    /// The form key (`buildFormUrl()`).
    pub key: &'a FormKey,
    /// The view ID.
    pub view_id: &'a str,
    /// Site facts (roles, rewrite elements).
    pub site: &'a EditSite,
    /// `$form_state->get('ajax')`.
    pub ajax: bool,
}

impl std::fmt::Debug for Cx<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Cx")
            .field("key", &self.key)
            .field("view_id", &self.view_id)
            .finish_non_exhaustive()
    }
}

impl Cx<'_> {
    /// `ViewsFormHelperTrait::buildFormUrl()`.
    #[must_use]
    pub fn form_url(&self) -> Value {
        rupal_theme::values::url_value(&self.key.url(self.view_id, self.ajax, false))
    }
}

/// A handler of a display with its `options` after `init()`.
#[derive(Debug, Clone)]
pub struct Handler {
    /// The form type (`field`, `filter`, `header`, ...).
    pub kind: String,
    /// The handler plugin type (`area` for `header`).
    pub plugin_type: &'static str,
    /// The plugin ID.
    pub plugin: String,
    /// `$handler->options`.
    pub options: PhpArray,
    /// The option definitions (`defineOptions()`, `contains` trees).
    pub definition: PhpArray,
    /// The dumped facts of the views data field (`src/data/handler_info.rs`).
    pub facts: PhpArray,
}

impl Handler {
    /// `getHandler()` + `init()` of a stored item.
    ///
    /// # Errors
    ///
    /// The plugin is not in [`PORTED`] or not in the dump (the message
    /// names it).
    pub fn new(kind: &str, item: &PhpArray, table_style: bool) -> Result<Self, String> {
        let plugin = str_of(item, "plugin_id");
        if !PORTED.contains(&(plugin_type(kind), plugin.as_str())) {
            return Err(format!("the options form of {kind} plugin {plugin}"));
        }
        Self::of_plugin(kind, item, table_style, &plugin)
    }

    /// `getHandler()` + `init()` of a stored item on a display: with
    /// aggregation on, a `group_type` other than `group` swaps in the
    /// aggregation handler (`numeric` fields, `groupby_numeric` filters,
    /// sorts and arguments: `Sql::getAggregationInfo()`).
    ///
    /// # Errors
    ///
    /// As [`Self::new`].
    pub fn on_display(kind: &str, item: &PhpArray, display: &Display<'_>) -> Result<Self, String> {
        let table_style = display.plugin_of("style").0 == "table";
        let plugin = aggregation_plugin(kind, item, display.use_group_by())
            .unwrap_or_else(|| str_of(item, "plugin_id"));
        if !PORTED.contains(&(plugin_type(kind), plugin.as_str())) {
            return Err(format!("the options form of {kind} plugin {plugin}"));
        }
        Self::of_plugin(kind, item, table_style, &plugin)
    }

    /// `$handler->options` of any dumped plugin (the plugin's defaults with
    /// the item), without the [`PORTED`] check: the forms that store
    /// `$handler->options` without the options form (`ConfigHandlerExtra`,
    /// `ConfigHandlerGroup`).
    ///
    /// # Errors
    ///
    /// The plugin's defaults are not dumped.
    pub fn of_plugin(
        kind: &str,
        item: &PhpArray,
        table_style: bool,
        plugin: &str,
    ) -> Result<Self, String> {
        let plugin_type = plugin_type(kind);
        let plugin = plugin.to_owned();
        let key = format!("{}.{}", str_of(item, "table"), str_of(item, "field"));
        let info = info();
        let dumped = sub(info, "handlers")
            .and_then(|h| sub(h, plugin_type))
            .and_then(|h| sub(h, &key))
            // The facts of the views data's own plugin only (a stored
            // `plugin_id` may name another one).
            .filter(|f| str_of(f, "plugin_id") == plugin)
            .cloned();
        // The plugins of revision 12 do not need the facts of an
        // `EntityField` (field type, columns) or of a validator: the views
        // data's title is the label default.
        let without_facts = (plugin_type == "field" && plugin != "field")
            || matches!(
                plugin.as_str(),
                "taxonomy_index_tid"
                    | "many_to_one"
                    | "boolean"
                    | "bundle"
                    | "language"
                    | "node_status"
                    | "media_status"
            )
            || !PORTED.contains(&(plugin_type, plugin.as_str()));
        let facts = match dumped {
            Some(f) => f,
            None if without_facts => arr(&[("plugin_id", Value::str(&plugin))]),
            None => return Err(format!("no handler facts for {plugin_type} {key}")),
        };
        let mut options = plugin_options("defaults", plugin_type, &plugin)
            .ok_or_else(|| format!("no option defaults of {plugin_type} {plugin}"))?;
        if let Some(changed) = sub(&facts, "options") {
            for (k, v) in changed.iter() {
                options.insert(k.clone(), v.clone());
            }
        } else if plugin_type == "field" && options.contains_key("label") {
            // FieldPluginBase::defineOptions(): `$this->definition['title']`.
            let title = Labels::get()
                .field(&str_of(item, "table"), &str_of(item, "field"))
                .and_then(|f| f.handler("field", "title"))
                .unwrap_or_default();
            options.insert("label", Value::str(&title));
        }
        // FieldPluginBase::defineOptions(): the label default is the views
        // data title under a style with defaultFieldLabels() (table) only.
        if plugin_type == "field" && !table_style && options.contains_key("label") {
            options.insert("label", Value::str(""));
        }
        let definition = plugin_options("definitions", plugin_type, &plugin).unwrap_or_default();
        // The keys before the defaults: HandlerBase::defineOptions() starts
        // with id, table, field.
        let mut full = arr(&[
            ("id", Value::str("")),
            ("table", Value::str("")),
            ("field", Value::str("")),
        ]);
        for (k, v) in options.iter() {
            full.insert(k.clone(), v.clone());
        }
        unpack_options(&mut full, item, &definition, true);
        // FilterPluginBase::init(): the operator ID default.
        if plugin_type == "filter"
            && truthy(item.get("exposed"))
            && let Some(Value::Array(expose)) = item.get("expose")
            && truthy(expose.get("operator"))
            && !expose.contains_key("operator_id")
            && let Some(Value::Array(e)) = full.get_mut("expose")
        {
            let op = expose.get("operator").cloned().unwrap_or(Value::Null);
            e.insert("operator_id", op);
        }
        Ok(Self {
            kind: kind.to_owned(),
            plugin_type,
            plugin,
            options,
            definition,
            facts,
        }
        .with_options(full))
    }

    fn with_options(mut self, options: PhpArray) -> Self {
        self.options = options;
        self
    }

    /// `$this->options[...]` at a dotted path.
    #[must_use]
    pub fn opt(&self, path: &str) -> Option<&Value> {
        crate::form_tpl::lookup(&self.options, path)
    }

    /// `$this->options[...]` as a string.
    #[must_use]
    pub fn opt_str(&self, path: &str) -> String {
        self.opt(path).map(to_str).unwrap_or_default()
    }

    /// The handler `id`.
    #[must_use]
    pub fn id(&self) -> String {
        str_of(&self.options, "id")
    }

    /// `adminLabel()`.
    #[must_use]
    pub fn admin_label(&self, display: &Display<'_>) -> String {
        handler_labels(display, &self.kind, &self.options, false).label
    }

    /// The views data definition title of the handler.
    #[must_use]
    pub fn title(&self) -> String {
        Labels::get()
            .field(
                &str_of(&self.options, "table"),
                &str_of(&self.options, "field"),
            )
            .and_then(|f| f.handler(self.plugin_type, "title"))
            .unwrap_or_default()
    }

    /// `buildOptionsForm()` into `$form['options']`.
    ///
    /// # Errors
    ///
    /// A part of the form Rupal does not build (`NotImplemented`).
    pub fn build_options_form(
        &self,
        form: &mut PhpArray,
        state: &mut FormState,
        cx: &Cx<'_>,
    ) -> rupal_form::Result<()> {
        handler_base_form(self, form);
        match self.plugin_type {
            "field" => field::build(self, form, state, cx),
            "filter" => filter::build(self, form, state, cx),
            "argument" => argument::build(self, form, state, cx),
            "area" => area::build(self, form, state, cx),
            "relationship" => relationship::build(self, form, state, cx),
            _ => Err(not_ported(&self.plugin)),
        }
    }

    /// `validateOptionsForm()`.
    pub fn validate_options_form(&self, form: &PhpArray, state: &mut FormState, cx: &Cx<'_>) {
        match self.plugin_type {
            "field" => field::validate(self, state),
            "filter" => filter::validate(self, form, state, cx),
            "argument" => argument::validate(self, form, state),
            _ => {}
        }
    }

    /// `submitOptionsForm()`: the changes to the submitted values.
    pub fn submit_options_form(&self, state: &mut FormState) {
        match self.plugin_type {
            "field" => field::submit(self, state),
            "filter" => filter::submit(self, state),
            "argument" => argument::submit(self, state),
            "relationship" => relationship::submit(self, state),
            _ => {}
        }
    }

    /// `submitFormCalculateOptions($options, $form_state_options)`.
    #[must_use]
    pub fn calculate_options(&self, options: &PhpArray, values: &PhpArray) -> PhpArray {
        let mut base = options.clone();
        if self.plugin_type == "field" && self.plugin == "field" {
            // EntityField: a new formatter drops the previous settings.
            base.remove("settings");
        }
        let mut out = values.clone();
        for (k, v) in base.iter() {
            if !out.contains_key(k.clone()) {
                out.insert(k.clone(), v.clone());
            }
        }
        if self.plugin_type == "field" && self.plugin == "field" && !out.contains_key("settings") {
            out.insert("settings", Value::Array(PhpArray::new()));
        }
        out
    }
}

/// The aggregation handler of an item (`getAggregationInfo()[$group_type]
/// ['handler'][$type]`) when the display uses aggregation.
#[must_use]
pub fn aggregation_plugin(kind: &str, item: &PhpArray, group_by: bool) -> Option<String> {
    let group_type = str_of(item, "group_type");
    if !group_by
        || !matches!(
            group_type.as_str(),
            "count" | "count_distinct" | "sum" | "avg" | "min" | "max" | "stddev_pop"
        )
    {
        return None;
    }
    match plugin_type(kind) {
        "field" => Some("numeric".into()),
        "filter" | "sort" | "argument" => Some("groupby_numeric".into()),
        _ => None,
    }
}

pub(crate) fn not_ported(what: &str) -> rupal_form::FormError {
    rupal_form::FormError::NotImplemented(format!("views_ui config handler: {what}"))
}

/// The pre-render callbacks of the options forms (`PluginBase`).
pub const PRE_RENDER_ADD_FIELDSET_MARKUP: &str =
    "Drupal\\views\\Plugin\\views\\PluginBase::preRenderAddFieldsetMarkup";
/// `PluginBase::preRenderFlattenData()`.
pub const PRE_RENDER_FLATTEN_DATA: &str =
    "Drupal\\views\\Plugin\\views\\PluginBase::preRenderFlattenData";
/// `ArgumentPluginBase::preRenderMoveArgumentOptions()`.
pub const PRE_RENDER_MOVE_ARGUMENT_OPTIONS: &str =
    "Drupal\\views\\Plugin\\views\\argument\\ArgumentPluginBase::preRenderMoveArgumentOptions";

fn children(form: &PhpArray) -> Vec<ArrayKey> {
    form.iter()
        .filter(|(k, _)| !matches!(k, ArrayKey::Str(s) if s.starts_with(b"#")))
        .map(|(k, _)| k.clone())
        .collect()
}

/// `PluginBase::preRenderAddFieldsetMarkup()`: elements with `#fieldset`
/// move into that fieldset.
#[must_use]
pub fn pre_render_add_fieldset_markup(mut form: PhpArray) -> PhpArray {
    for key in children(&form) {
        let Some(Value::Array(el)) = form.get(key.clone()).cloned() else {
            continue;
        };
        let Some(target) = el.get("#fieldset").map(to_str) else {
            continue;
        };
        if let Some(Value::Array(set)) = form.get_mut(target.as_str()) {
            set.insert(key.clone(), Value::Array(el));
            form.remove(key);
        }
    }
    form
}

/// `PluginBase::preRenderFlattenData()`: the children of a `#flatten`
/// element move up.
#[must_use]
pub fn pre_render_flatten_data(mut form: PhpArray) -> PhpArray {
    for key in children(&form) {
        let Some(Value::Array(el)) = form.get(key.clone()).cloned() else {
            continue;
        };
        if !truthy(el.get("#flatten")) {
            continue;
        }
        for child in children(&el) {
            if let Some(v) = el.get(child.clone()) {
                form.insert(child, v.clone());
            }
        }
        form.remove(key);
    }
    form
}

/// Registers the pre-render callbacks of the options forms.
pub fn register_callbacks(callbacks: &mut rupal_render::CallbackRegistry) {
    fn run(
        e: rupal_render::Element,
        f: fn(PhpArray) -> PhpArray,
    ) -> Result<rupal_render::Element, rupal_render::RenderError> {
        rupal_render::Element::from_php(&f(e.to_php()))
    }
    callbacks.pre_render(PRE_RENDER_ADD_FIELDSET_MARKUP, |e, _| {
        run(e, pre_render_add_fieldset_markup)
    });
    callbacks.pre_render(PRE_RENDER_FLATTEN_DATA, |e, _| {
        run(e, pre_render_flatten_data)
    });
    callbacks.pre_render(PRE_RENDER_MOVE_ARGUMENT_OPTIONS, |e, _| {
        run(e, argument::pre_render_move_argument_options)
    });
    callbacks.pre_render(plugins::PRE_RENDER_CUSTOM_FORM, |e, _| {
        run(e, plugins::pre_render_custom_form)
    });
}

/// `HandlerBase::buildOptionsForm()`: the pre-render of the fieldsets
/// (twice: `PluginBase::buildOptionsForm()` adds it, then `HandlerBase`
/// again), the administrative title and "More" (first: every plugin calls
/// its parent first).
fn handler_base_form(h: &Handler, form: &mut PhpArray) {
    let pre_render = rupal_form::php::arr_mut(form, "#pre_render");
    pre_render.push(Value::str(PRE_RENDER_ADD_FIELDSET_MARKUP));
    pre_render.push(Value::str(PRE_RENDER_ADD_FIELDSET_MARKUP));
    let vars = arr(&[("opt", Value::Array(h.options.clone()))]);
    crate::form_tpl::merge(form, templates().build("handler_base", &vars));
}

pub(crate) fn templates() -> &'static crate::form_tpl::Templates {
    crate::form_tpl::cached(
        "handler_options",
        &crate::data::handler_options::HANDLER_OPTIONS,
    )
}
