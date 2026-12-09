//! Field widgets and entity form displays (`docs/guides/field.md`).
//!
//! - [`FieldWidget`]: the widget plugin type (`plugin.manager.field.widget`);
//!   each core widget is one `#[plugin(FieldWidget)]` whose definition carries
//!   the widget behaviour ([`WidgetBehavior`]): `formElement()` and
//!   `massageFormValues()` of the PHP class.
//! - [`collect_form_display`]: `EntityFormDisplay::collectRenderDisplay()` with
//!   the runtime defaults of `EntityDisplayBase::init()` (the same algorithm
//!   as the view display, [`crate::entity_view::collect_render_display`]).
//! - [`widget_form`]: `WidgetBase::form()` (the `field--type-*` container, the
//!   `widget` child, `formMultipleElements()` / `formSingleElement()`).
//!
//! Widgets build PHP-shaped form arrays: they know nothing about the
//! form builder. Values that need the database (labels of referenced
//! entities, dates in the user's time zone) come in [`WidgetEnv`].

use std::borrow::Cow;

use rupal_entity::plugin::DisplayConfiguration;
use rupal_php_compat::{ArrayKey, PhpArray, Value};
use rupal_plugin::{CreateArgs, CreatePlugin, PluginError, plugin};

use crate::definitions::{FieldDefinition, array_union};
use crate::entity_view::{FieldDisplayDefault, collect_render_display};

/// PHP `empty()`.
fn php_empty(v: &Value) -> bool {
    match v {
        Value::Null => true,
        Value::Bool(b) => !b,
        Value::Int(i) => *i == 0,
        Value::Float(f) => *f == 0.0,
        Value::String(s) => s.is_empty() || s.as_slice() == b"0",
        Value::Array(a) => a.is_empty(),
        _ => false,
    }
}

/// A PHP array from pairs.
fn arr(pairs: &[(&str, Value)]) -> PhpArray {
    let mut a = PhpArray::new();
    for (k, v) in pairs {
        a.insert(*k, v.clone());
    }
    a
}

fn list(items: &[&str]) -> Value {
    let mut a = PhpArray::new();
    for i in items {
        a.push(Value::str(i));
    }
    Value::Array(a)
}

fn setting<'a>(settings: &'a PhpArray, key: &str) -> Option<&'a Value> {
    settings.get(key)
}

/// `Html::getClass()`.
fn html_class(s: &str) -> String {
    rupal_component::html::get_class(s)
}

/// `t($string, $args)` as a markup value: the translation in the request's
/// interface language, then the `@` placeholders (escaped).
fn t(template: &str, args: &[(&str, String)]) -> Value {
    let mut out = rupal_string_translation::translate(template, "").into_owned();
    for (k, v) in args {
        out = out.replace(k, &rupal_component::html::escape(v));
    }
    rupal_render::markup::markup_value(&out)
}

/// `[$class, $method]`.
fn callable(class: &str, method: &str) -> Value {
    list(&[class, method])
}

/// One item of a field as PHP values (`$items[$delta]->getValue()`).
pub type ItemValues = PhpArray;

/// An entity that a label typed into an entity autocomplete element can
/// match ([`WidgetEnv::candidates`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AutocompleteCandidate {
    /// The entity type ID.
    pub target_type: String,
    /// The bundle.
    pub bundle: String,
    /// The label (`$entity->label()`).
    pub label: String,
    /// The entity ID.
    pub id: String,
}

/// What a widget needs to know about the entity and the request.
#[derive(Debug, Clone, Default)]
pub struct WidgetEnv {
    /// `$entity->isNew()`.
    pub entity_is_new: bool,
    /// The entity type ID.
    pub entity_type: String,
    /// The entity ID (saved entities).
    pub entity_id: Option<i64>,
    /// `getInternalPath()` of the entity URL (`node/1`), saved entities.
    pub internal_path: Option<String>,
    /// Labels of referenced entities, by `<target type>:<id>`
    /// (`EntityAutocomplete::getEntityLabels()`).
    pub labels: Vec<(String, String)>,
    /// The time zone of dates shown to the user
    /// (`date_default_timezone_get()`).
    pub timezone: String,
    /// `Settings::getHashSalt()` (entity autocomplete selection keys).
    pub hash_salt: String,
    /// Whether the form has an `advanced` group (path widget details).
    pub has_advanced: bool,
    /// The text formats the user may use, by weight (`filter_formats()`):
    /// ID and label.
    pub text_formats: Vec<(String, String)>,
    /// The current user ID (autocreate owner).
    pub current_uid: i64,
    /// Entities a typed label can match (`matchEntityByTitle()`): the
    /// entities the selection handler may reference without a match string
    /// (for terms: the published ones unless the user has `administer
    /// taxonomy`, `TermSelection::buildEntityQuery()`), in ID order. Each
    /// autocomplete element keeps those of its field's target bundles.
    pub candidates: Vec<AutocompleteCandidate>,
    /// `$entity->bundle()`.
    pub entity_bundle: String,
    /// `$entity->language()->getId()`.
    pub entity_langcode: String,
    /// The ckeditor5 module is enabled
    /// (`hook_field_widget_single_element_form_alter()`).
    pub ckeditor5: bool,
    /// The media module is enabled (`MediaHooks::
    /// fieldWidgetSingleElementFormAlter()`).
    pub media: bool,
    /// The layout_builder module is enabled (the
    /// `route.name.is_layout_builder_ui` cache context of entity views,
    /// `hook_entity_build_defaults_alter()`).
    pub layout_builder: bool,
    /// `$items->comment_count` of the entity's comment fields
    /// (`CommentStatistics::read()` on load), by field name.
    pub comment_counts: Vec<(String, i64)>,
    /// The settable options of the fields with an options widget
    /// (`getOptionsProvider()->getSettableOptions($account)`), by field
    /// name: value => label, or optgroup label => (value => label) for an
    /// entity reference to several bundles. Labels are the raw labels
    /// (before `sanitizeLabel()`); the caller reads them (taxonomy terms in
    /// the content language, allowed values with config overrides).
    pub options: Vec<(String, PhpArray)>,
    /// The `items_count` of the widget state of unlimited fields, by field
    /// name, when "Add another item" or "Remove" changed it (else
    /// `count($items)`).
    pub items_count: Vec<(String, usize)>,
}

impl WidgetEnv {
    /// The settable options of a field ([`Self::options`]).
    #[must_use]
    pub fn options_of(&self, field: &str) -> Option<&PhpArray> {
        self.options
            .iter()
            .find(|(n, _)| n == field)
            .map(|(_, o)| o)
    }

    /// The label of a referenced entity (`EntityAutocomplete::getEntityLabels()`).
    #[must_use]
    pub fn label(&self, target_type: &str, id: &str) -> Option<&str> {
        let key = format!("{target_type}:{id}");
        self.labels
            .iter()
            .find(|(k, _)| *k == key)
            .map(|(_, l)| l.as_str())
    }
}

/// The widget behaviour of one PHP widget class.
pub trait WidgetBehavior: Send + Sync + std::fmt::Debug {
    /// `defaultSettings()`.
    fn default_settings(&self) -> PhpArray {
        PhpArray::new()
    }

    /// `formElement($items, $delta, $element, ...)`.
    fn form_element(
        &self,
        field: &FieldDefinition,
        settings: &PhpArray,
        items: &[ItemValues],
        delta: usize,
        element: PhpArray,
        env: &WidgetEnv,
    ) -> PhpArray;

    /// `form()` of a widget that keeps its items in the field state
    /// (`MediaLibraryWidget::form()`: the items that its add and remove
    /// buttons set before a rebuild). `field_state` is the widget state of
    /// the form state (`field_storage`, empty when not set); `input` is the
    /// submitted input of the widget when the form was submitted (Rupal
    /// does not cache entity forms: the field state of PHP's cached form is
    /// what the browser posts back). `None` keeps the entity's items.
    fn rebuild_items(
        &self,
        _field: &FieldDefinition,
        _field_state: &PhpArray,
        _input: Option<&PhpArray>,
        _env: &WidgetEnv,
    ) -> Option<Vec<ItemValues>> {
        None
    }

    /// `massageFormValues($values, ...)`: the submitted values of the widget
    /// (the list of deltas, or the single element value of a widget that
    /// handles multiple values) as field item values.
    fn massage_form_values(&self, values: Value, _env: &WidgetEnv) -> Value {
        values
    }

    /// [`Self::massage_form_values`] of a widget that reads the field's
    /// settings (`$this->getFieldSetting()`, the datetime widgets). Entity
    /// forms call this one; the default ignores the field.
    fn massage_field_values(
        &self,
        _field: &FieldDefinition,
        values: Value,
        env: &WidgetEnv,
    ) -> Value {
        self.massage_form_values(values, env)
    }
}

/// The definition of a widget plugin (attribute `#[FieldWidget]`).
#[derive(Debug, Clone)]
pub struct WidgetDefinition {
    /// `label`.
    pub label: Cow<'static, str>,
    /// `description`.
    pub description: Cow<'static, str>,
    /// `field_types`.
    pub field_types: &'static [&'static str],
    /// `multiple_values`: the widget handles all deltas itself.
    pub multiple_values: bool,
    /// `weight`.
    pub weight: Option<i32>,
    /// The PHP class (`static::class` of the widget's callbacks: the
    /// "Add another item" and "Remove" buttons).
    pub class: &'static str,
    /// The behaviour of the PHP class (`formElement()`,
    /// `massageFormValues()`, `defaultSettings()`). `None`: the widget form
    /// is not ported; entity forms skip the widget like an unknown one.
    pub behavior: Option<&'static dyn WidgetBehavior>,
}

impl WidgetDefinition {
    /// Defaults of the attribute fields; use with `..WidgetDefinition::DEFAULT`.
    pub const DEFAULT: Self = Self {
        label: Cow::Borrowed(""),
        description: Cow::Borrowed(""),
        field_types: &[],
        multiple_values: false,
        weight: None,
        class: "",
        behavior: None,
    };
}

/// A widget instance (Drupal `WidgetInterface`).
pub trait Widget: Send + Sync + std::fmt::Debug {
    /// `settingsSummary()`. The core widgets of this file return none: the
    /// Field UI keeps their summaries as data (`modules/field_ui/src/display.rs`).
    fn settings_summary(&self) -> Vec<String> {
        Vec::new()
    }
}

rupal_plugin::declare_plugin_type! {
    /// Field widgets (`plugin.manager.field.widget`, attribute `#[FieldWidget]`).
    /// The one widget plugin type: entity forms use the definition's
    /// [`WidgetBehavior`], the Field UI the instance (settings summary).
    pub struct FieldWidget: "field.widget" {
        definition = WidgetDefinition;
        instance = dyn Widget;
        configuration = DisplayConfiguration;
    }
}

/// The compiled-in definition of a widget plugin.
#[must_use]
pub fn widget_definition(id: &str) -> Option<&'static WidgetDefinition> {
    rupal_plugin::compiled_in::<FieldWidget>()
        .find(|r| r.id == id)
        .map(|r| &r.definition)
}

/// The compiled-in behaviour of a widget plugin (`None`: unknown widget, or
/// a widget whose form is not ported).
#[must_use]
pub fn widget_behavior(id: &str) -> Option<&'static dyn WidgetBehavior> {
    widget_definition(id).and_then(|d| d.behavior)
}

/// The widget settings with defaults (`getSettings()`: stored + defaults).
#[must_use]
pub fn widget_settings(id: &str, stored: &PhpArray) -> PhpArray {
    match widget_behavior(id) {
        Some(b) => array_union(stored, &b.default_settings()),
        None => stored.clone(),
    }
}

/// One component of a form display.
#[derive(Debug, Clone, PartialEq)]
pub struct FormDisplayComponent {
    /// The field name.
    pub name: String,
    /// The widget plugin ID.
    pub widget: String,
    /// The settings with defaults.
    pub settings: PhpArray,
    /// `third_party_settings`.
    pub third_party_settings: PhpArray,
    /// `weight`.
    pub weight: Value,
}

/// The form display of a bundle and form mode.
#[derive(Debug, Clone)]
pub struct FormDisplay {
    /// The config ID (`node.article.default`).
    pub id: String,
    /// Whether it comes from config.
    pub stored: bool,
    /// The visible components in `getComponents()` order.
    pub components: Vec<FormDisplayComponent>,
}

impl FormDisplay {
    /// `getComponent($name)`.
    #[must_use]
    pub fn component(&self, name: &str) -> Option<&FormDisplayComponent> {
        self.components.iter().find(|c| c.name == name)
    }
}

/// `EntityFormDisplay::collectRenderDisplay($entity, $form_mode)` with
/// `EntityDisplayBase::init()`. `fields` carry the `form` display options of
/// the field definitions.
pub fn collect_form_display<'a>(
    config: impl Fn(&str) -> Option<&'a PhpArray>,
    entity_type: &str,
    bundle: &str,
    form_mode: &str,
    fields: &[FieldDisplayDefault],
) -> FormDisplay {
    // The algorithm of the view display, on `core.entity_form_display.*`.
    let prefixed = |name: &str| {
        let id = name
            .strip_prefix("core.entity_view_display.")
            .unwrap_or(name);
        config(&format!("core.entity_form_display.{id}"))
    };
    let display = collect_render_display(prefixed, entity_type, bundle, form_mode, fields, &[]);
    FormDisplay {
        id: display.id,
        stored: display.stored,
        components: display
            .components
            .into_iter()
            .filter_map(|c| {
                let widget = c.formatter?;
                // The view display merged formatter settings; widgets have
                // their own defaults.
                let stored = c.settings;
                Some(FormDisplayComponent {
                    settings: widget_settings(&widget, &stored),
                    name: c.name,
                    widget,
                    third_party_settings: c.third_party_settings,
                    weight: c.weight,
                })
            })
            .collect(),
    }
}

/// `WidgetBase::getFilteredDescription()` (no tokens in core fields).
fn filtered_description(field: &FieldDefinition) -> Value {
    match field.description.as_deref() {
        Some(d) if !d.is_empty() => Value::str(&rupal_component::xss::filter_admin(
            d,
            &rupal_component::url_helper::AllowedProtocols::new(["http", "https"]),
        )),
        _ => Value::str(""),
    }
}

/// `WidgetBase::form()`: the complete widget form of a field
/// (`field_widget_complete_form`). `parents` are the form's `#parents`.
#[must_use]
pub fn widget_form(
    component: &FormDisplayComponent,
    field: &FieldDefinition,
    items: &[ItemValues],
    parents: &[&str],
    env: &WidgetEnv,
) -> Option<PhpArray> {
    let def = widget_definition(&component.widget)?;
    let behavior = def.behavior?;
    let label = Value::str(field.label.as_deref().unwrap_or(&field.name));
    let description = filtered_description(field);
    let cardinality = field.storage.cardinality;
    let is_multiple = cardinality != 1;
    let single = |delta: usize, element: PhpArray| -> PhpArray {
        // formSingleElement().
        let mut el = element;
        let mut fp = PhpArray::new();
        for p in parents {
            fp.push(Value::str(p));
        }
        el.insert("#field_parents", Value::Array(fp));
        el.insert("#required", Value::Bool(delta == 0 && field.required));
        el.insert("#delta", Value::Int(i64::try_from(delta).unwrap_or(0)));
        el.insert("#weight", Value::Int(i64::try_from(delta).unwrap_or(0)));
        let mut el = behavior.form_element(field, &component.settings, items, delta, el, env);
        // Ckeditor5Hooks::fieldWidgetSingleElementFormAlter().
        if env.ckeditor5
            && el
                .get("#type")
                .and_then(rupal_typed_data::php::to_string)
                .as_deref()
                == Some("text_format")
        {
            let mut attrs = match el.get("#attributes") {
                Some(Value::Array(a)) => a.clone(),
                _ => PhpArray::new(),
            };
            attrs.insert(
                "data-ckeditor5-host-entity-type",
                Value::str(&env.entity_type),
            );
            attrs.insert(
                "data-ckeditor5-host-entity-bundle",
                Value::str(&env.entity_bundle),
            );
            attrs.insert(
                "data-ckeditor5-host-entity-langcode",
                Value::str(&env.entity_langcode),
            );
            el.insert("#attributes", Value::Array(attrs));
        }
        // MediaHooks::fieldWidgetSingleElementFormAlter(): the host
        // entity's language for text editor plugins.
        if env.media
            && el
                .get("#type")
                .and_then(rupal_typed_data::php::to_string)
                .as_deref()
                == Some("text_format")
        {
            let mut attrs = match el.get("#attributes") {
                Some(Value::Array(a)) => a.clone(),
                _ => PhpArray::new(),
            };
            attrs.insert(
                "data-media-embed-host-entity-langcode",
                Value::str(&env.entity_langcode),
            );
            el.insert("#attributes", Value::Array(attrs));
        }
        el
    };
    let mut elements = if def.multiple_values {
        let el = arr(&[
            ("#title", label.clone()),
            ("#description", description.clone()),
        ]);
        single(0, el)
    } else {
        // formMultipleElements().
        let unlimited = cardinality < 0;
        let max = if unlimited {
            // `$field_state['items_count']`, `count($items)` by default.
            env.items_count
                .iter()
                .find(|(n, _)| *n == field.name)
                .map_or(items.len(), |(_, c)| *c)
        } else {
            usize::try_from(cardinality - 1).unwrap_or(0)
        };
        let max_int = i64::try_from(max).unwrap_or(0);
        let id_prefix = {
            let mut p: Vec<&str> = parents.to_vec();
            p.push(&field.name);
            p.join("-")
        };
        // Html::getUniqueId(): the first use of the ID on the page.
        let wrapper_id = rupal_component::html::get_id(&format!("{id_prefix}-add-more-wrapper"));
        let ajax = |method: &str| {
            Value::Array(arr(&[
                ("callback", callable(def.class, method)),
                ("wrapper", Value::str(&wrapper_id)),
                ("effect", Value::str("fade")),
            ]))
        };
        let field_label = field.label.as_deref().unwrap_or(&field.name);
        let mut elements = PhpArray::new();
        for delta in 0..=max {
            let delta_int = i64::try_from(delta).unwrap_or(0);
            let el = if is_multiple {
                arr(&[
                    (
                        "#title",
                        t(
                            "@title (value @number)",
                            &[
                                ("@title", field_label.to_owned()),
                                ("@number", (delta + 1).to_string()),
                            ],
                        ),
                    ),
                    ("#title_display", Value::str("invisible")),
                    ("#description", Value::str("")),
                ])
            } else {
                arr(&[
                    ("#title", label.clone()),
                    ("#title_display", Value::str("before")),
                    ("#description", description.clone()),
                ])
            };
            let mut el = single(delta, el);
            if is_multiple {
                // `$items[$delta]->_weight ?: $delta`.
                let weight = items
                    .get(delta)
                    .and_then(|i| i.get("_weight"))
                    .filter(|w| !php_empty(w))
                    .cloned()
                    .unwrap_or(Value::Int(delta_int));
                el.insert(
                    "_weight",
                    Value::Array(arr(&[
                        ("#type", Value::str("weight")),
                        (
                            "#title",
                            t(
                                "Weight for row @number",
                                &[("@number", (delta + 1).to_string())],
                            ),
                        ),
                        ("#title_display", Value::str("invisible")),
                        ("#delta", Value::Int(max_int)),
                        ("#default_value", weight),
                        ("#weight", Value::Int(100)),
                    ])),
                );
                if unlimited {
                    let remove = arr(&[
                        ("#delta", Value::Int(delta_int)),
                        (
                            "#name",
                            Value::str(&format!(
                                "{}_{delta}_remove_button",
                                id_prefix.replace('-', "_")
                            )),
                        ),
                        ("#type", Value::str("submit")),
                        ("#value", t("Remove", &[])),
                        ("#validate", Value::Array(PhpArray::new())),
                        (
                            "#submit",
                            Value::Array({
                                let mut a = PhpArray::new();
                                a.push(callable(def.class, "deleteSubmit"));
                                a
                            }),
                        ),
                        ("#limit_validation_errors", Value::Array(PhpArray::new())),
                        ("#ajax", ajax("deleteAjax")),
                    ]);
                    el.insert(
                        "_actions",
                        Value::Array(arr(&[
                            ("delete", Value::Array(remove)),
                            ("#weight", Value::Int(101)),
                        ])),
                    );
                }
            }
            elements.insert(delta_int, Value::Array(el));
        }
        let defaults = arr(&[
            ("#theme", Value::str("field_multiple_value_form")),
            ("#field_name", Value::str(&field.name)),
            ("#cardinality", Value::Int(cardinality)),
            ("#cardinality_multiple", Value::Bool(is_multiple)),
            ("#required", Value::Bool(field.required)),
            ("#title", label.clone()),
            ("#description", description.clone()),
            ("#max_delta", Value::Int(max_int)),
        ]);
        let mut elements = array_union(&elements, &defaults);
        if unlimited {
            elements.insert("#prefix", Value::str(&format!("<div id=\"{wrapper_id}\">")));
            elements.insert("#suffix", Value::str("</div>"));
            elements.insert(
                "add_more",
                Value::Array(arr(&[
                    ("#type", Value::str("submit")),
                    (
                        "#name",
                        Value::str(&format!("{}_add_more", id_prefix.replace('-', "_"))),
                    ),
                    ("#value", t("Add another item", &[])),
                    (
                        "#attributes",
                        Value::Array(arr(&[("class", list(&["field-add-more-submit"]))])),
                    ),
                    ("#button_type", Value::str("small")),
                    ("#limit_validation_errors", Value::Array(PhpArray::new())),
                    (
                        "#submit",
                        Value::Array({
                            let mut a = PhpArray::new();
                            a.push(callable(def.class, "addMoreSubmit"));
                            a
                        }),
                    ),
                    ("#ajax", ajax("addMoreAjax")),
                ])),
            );
        }
        elements
    };
    // `#after_build` WidgetBase::afterBuild only records the widget state's
    // `array_parents` (used by AJAX callbacks): not added.
    elements.insert("#field_name", Value::str(&field.name));
    let mut fp = PhpArray::new();
    let mut ep = PhpArray::new();
    for p in parents {
        fp.push(Value::str(p));
        ep.push(Value::str(p));
    }
    ep.push(Value::str(&field.name));
    elements.insert("#field_parents", Value::Array(fp));
    elements.insert("#parents", Value::Array(ep));
    if !elements.contains_key("#tree") {
        elements.insert("#tree", Value::Bool(true));
    }
    let mut wp = PhpArray::new();
    for p in parents {
        wp.push(Value::str(p));
    }
    wp.push(Value::str(&format!("{}_wrapper", field.name)));
    let mut complete = PhpArray::new();
    complete.insert("#type", Value::str("container"));
    complete.insert("#parents", Value::Array(wp));
    complete.insert(
        "#attributes",
        Value::Array(arr(&[(
            "class",
            list(&[
                &format!("field--type-{}", html_class(&field.field_type)),
                &format!("field--name-{}", html_class(&field.name)),
                &format!("field--widget-{}", html_class(&component.widget)),
            ]),
        )])),
    );
    complete.insert("widget", Value::Array(elements));
    Some(complete)
}

/// `$items[$delta]->{$property}` as a PHP value.
fn item_prop(items: &[ItemValues], delta: usize, property: &str) -> Value {
    items
        .get(delta)
        .and_then(|i| i.get(property))
        .cloned()
        .unwrap_or(Value::Null)
}

fn union(mut element: PhpArray, defaults: &[(&str, Value)]) -> PhpArray {
    for (k, v) in defaults {
        if !element.contains_key(*k) {
            element.insert(*k, v.clone());
        }
    }
    element
}

/// `StringTextfieldWidget`.
#[derive(Debug)]
pub struct StringTextfield;

impl WidgetBehavior for StringTextfield {
    fn default_settings(&self) -> PhpArray {
        arr(&[("size", Value::Int(60)), ("placeholder", Value::str(""))])
    }

    fn form_element(
        &self,
        field: &FieldDefinition,
        settings: &PhpArray,
        items: &[ItemValues],
        delta: usize,
        element: PhpArray,
        _env: &WidgetEnv,
    ) -> PhpArray {
        let value = union(
            element.clone(),
            &[
                ("#type", Value::str("textfield")),
                ("#default_value", item_prop(items, delta, "value")),
                (
                    "#size",
                    setting(settings, "size").cloned().unwrap_or(Value::Int(60)),
                ),
                (
                    "#placeholder",
                    setting(settings, "placeholder")
                        .cloned()
                        .unwrap_or(Value::str("")),
                ),
                (
                    "#maxlength",
                    field
                        .settings
                        .get("max_length")
                        .cloned()
                        .unwrap_or(Value::Null),
                ),
                (
                    "#attributes",
                    Value::Array(arr(&[("class", list(&["js-text-full", "text-full"]))])),
                ),
            ],
        );
        let mut element = element;
        element.insert("value", Value::Array(value));
        element
    }
}

/// `StringTextareaWidget`.
#[derive(Debug)]
pub struct StringTextarea;

impl WidgetBehavior for StringTextarea {
    fn default_settings(&self) -> PhpArray {
        arr(&[("rows", Value::Int(5)), ("placeholder", Value::str(""))])
    }

    fn form_element(
        &self,
        _field: &FieldDefinition,
        settings: &PhpArray,
        items: &[ItemValues],
        delta: usize,
        element: PhpArray,
        _env: &WidgetEnv,
    ) -> PhpArray {
        let value = union(
            element.clone(),
            &[
                ("#type", Value::str("textarea")),
                ("#default_value", item_prop(items, delta, "value")),
                (
                    "#rows",
                    setting(settings, "rows").cloned().unwrap_or(Value::Int(5)),
                ),
                (
                    "#placeholder",
                    setting(settings, "placeholder")
                        .cloned()
                        .unwrap_or(Value::str("")),
                ),
                (
                    "#attributes",
                    Value::Array(arr(&[("class", list(&["js-text-full", "text-full"]))])),
                ),
            ],
        );
        let mut element = element;
        element.insert("value", Value::Array(value));
        element
    }
}

/// `BooleanCheckboxWidget` (`multiple_values: TRUE`).
#[derive(Debug)]
pub struct BooleanCheckbox;

impl WidgetBehavior for BooleanCheckbox {
    fn default_settings(&self) -> PhpArray {
        arr(&[("display_label", Value::Bool(true))])
    }

    fn form_element(
        &self,
        field: &FieldDefinition,
        settings: &PhpArray,
        items: &[ItemValues],
        _delta: usize,
        element: PhpArray,
        _env: &WidgetEnv,
    ) -> PhpArray {
        let checked = !php_empty(&item_prop(items, 0, "value"));
        let mut value = union(
            element.clone(),
            &[
                ("#type", Value::str("checkbox")),
                ("#default_value", Value::Bool(checked)),
            ],
        );
        let display_label =
            setting(settings, "display_label").is_some_and(rupal_typed_data::php::to_bool);
        let title = if display_label {
            Value::str(field.label.as_deref().unwrap_or(&field.name))
        } else {
            field
                .settings
                .get("on_label")
                .cloned()
                .unwrap_or(Value::Null)
        };
        value.insert("#title", title);
        let mut element = element;
        element.insert("value", Value::Array(value));
        element
    }

    fn massage_form_values(&self, values: Value, _env: &WidgetEnv) -> Value {
        // The element value is ['value' => 0|1]: one item.
        let mut list = PhpArray::new();
        list.push(values);
        Value::Array(list)
    }
}

/// `EntityReferenceAutocompleteWidget::getAutocreateBundle()`: with
/// `auto_create`, the target type when the field names no bundle
/// (bundleless types), the only target bundle, else `auto_create_bundle`.
fn autocreate_bundle(field: &FieldDefinition) -> Option<String> {
    let Some(Value::Array(handler_settings)) = field.settings.get("handler_settings") else {
        return None;
    };
    if !handler_settings
        .get("auto_create")
        .is_some_and(rupal_typed_data::php::to_bool)
    {
        return None;
    }
    let target_bundles: Vec<String> = match handler_settings.get("target_bundles") {
        Some(Value::Array(b)) => b
            .iter()
            .filter_map(|(_, v)| rupal_typed_data::php::to_string(v))
            .collect(),
        _ => Vec::new(),
    };
    match target_bundles.as_slice() {
        [] => field
            .settings
            .get("target_type")
            .and_then(rupal_typed_data::php::to_string),
        [one] => Some(one.clone()),
        _ => handler_settings
            .get("auto_create_bundle")
            .and_then(rupal_typed_data::php::to_string)
            .filter(|b| !b.is_empty()),
    }
}

/// The `#rupal_candidates` of an entity autocomplete element
/// (`[[label, id], ...]`): the [`WidgetEnv::candidates`] of the target type
/// in the field's `target_bundles` (all bundles when the setting is NULL,
/// none when it is an empty array: `DefaultSelection::buildEntityQuery()`).
fn autocomplete_candidates(
    field: &FieldDefinition,
    target_type: &str,
    env: &WidgetEnv,
) -> PhpArray {
    let bundles: Option<Vec<String>> = match field.settings.get("handler_settings") {
        Some(Value::Array(h)) => match h.get("target_bundles") {
            Some(Value::Array(b)) => Some(
                b.iter()
                    .filter_map(|(_, v)| rupal_typed_data::php::to_string(v))
                    .collect(),
            ),
            _ => None,
        },
        _ => None,
    };
    let mut out = PhpArray::new();
    for c in &env.candidates {
        if c.target_type == target_type && bundles.as_ref().is_none_or(|b| b.contains(&c.bundle)) {
            let mut pair = PhpArray::new();
            pair.push(Value::str(&c.label));
            pair.push(Value::str(&c.id));
            out.push(Value::Array(pair));
        }
    }
    out
}

/// `EntityReferenceAutocompleteWidget`.
#[derive(Debug)]
pub struct EntityReferenceAutocomplete;

impl WidgetBehavior for EntityReferenceAutocomplete {
    fn default_settings(&self) -> PhpArray {
        arr(&[
            ("match_operator", Value::str("CONTAINS")),
            ("match_limit", Value::Int(10)),
            ("size", Value::Int(60)),
            ("placeholder", Value::str("")),
        ])
    }

    fn form_element(
        &self,
        field: &FieldDefinition,
        settings: &PhpArray,
        items: &[ItemValues],
        delta: usize,
        element: PhpArray,
        env: &WidgetEnv,
    ) -> PhpArray {
        let target_type = field
            .settings
            .get("target_type")
            .and_then(rupal_typed_data::php::to_string)
            .unwrap_or_default();
        let handler_settings = match field.settings.get("handler_settings") {
            Some(Value::Array(a)) => a.clone(),
            _ => PhpArray::new(),
        };
        let selection_settings = array_union(
            &handler_settings,
            &arr(&[
                (
                    "match_operator",
                    setting(settings, "match_operator")
                        .cloned()
                        .unwrap_or(Value::str("CONTAINS")),
                ),
                (
                    "match_limit",
                    setting(settings, "match_limit")
                        .cloned()
                        .unwrap_or(Value::Int(10)),
                ),
            ]),
        );
        let default = match item_prop(items, delta, "target_id") {
            Value::Null => Value::Null,
            id => {
                let id = rupal_typed_data::php::to_string(&id).unwrap_or_default();
                match env.label(&target_type, &id) {
                    // getEntityLabels(): "label (id)".
                    Some(l) => Value::str(&format!("{l} ({id})")),
                    None => Value::Null,
                }
            }
        };
        let mut el = union(
            element,
            &[
                ("#type", Value::str("entity_autocomplete")),
                ("#target_type", Value::str(&target_type)),
                (
                    "#selection_handler",
                    field
                        .settings
                        .get("handler")
                        .cloned()
                        .unwrap_or(Value::str("default")),
                ),
                ("#selection_settings", Value::Array(selection_settings)),
                ("#validate_reference", Value::Bool(false)),
                ("#maxlength", Value::Int(1024)),
                ("#default_value", default),
                (
                    "#size",
                    setting(settings, "size").cloned().unwrap_or(Value::Int(60)),
                ),
                (
                    "#placeholder",
                    setting(settings, "placeholder")
                        .cloned()
                        .unwrap_or(Value::str("")),
                ),
            ],
        );
        if !env.entity_is_new
            && let Some(id) = env.entity_id
        {
            el.insert(
                "#autocomplete_query_parameters",
                Value::Array(arr(&[
                    ("entity_type", Value::str(&env.entity_type)),
                    ("entity_id", Value::Int(id)),
                ])),
            );
        }
        // getAutocreateBundle().
        if let Some(bundle) = autocreate_bundle(field) {
            el.insert(
                "#autocreate",
                Value::Array(arr(&[
                    ("bundle", Value::str(&bundle)),
                    ("uid", Value::Int(env.current_uid)),
                ])),
            );
        }
        el.insert(
            "#rupal_candidates",
            Value::Array(autocomplete_candidates(field, &target_type, env)),
        );
        arr(&[("target_id", Value::Array(el))])
    }

    fn massage_form_values(&self, values: Value, _env: &WidgetEnv) -> Value {
        // The element value is the entity ID (or an autocreate entity).
        let Value::Array(deltas) = values else {
            return values;
        };
        let mut out = PhpArray::new();
        for (k, v) in deltas.iter() {
            match v {
                Value::Array(item) => {
                    let mut item = item.clone();
                    if let Some(Value::Array(t)) = item.get("target_id").cloned()
                        && let Some(e) = t.get("entity")
                    {
                        item.insert("entity", e.clone());
                        item.remove("target_id");
                    }
                    out.insert(k.clone(), Value::Array(item));
                }
                other => {
                    out.insert(k.clone(), other.clone());
                }
            }
        }
        Value::Array(out)
    }
}

/// `TimestampDatetimeWidget`.
#[derive(Debug)]
pub struct DatetimeTimestamp;

impl WidgetBehavior for DatetimeTimestamp {
    fn form_element(
        &self,
        _field: &FieldDefinition,
        _settings: &PhpArray,
        items: &[ItemValues],
        delta: usize,
        element: PhpArray,
        env: &WidgetEnv,
    ) -> PhpArray {
        // The default value is a DrupalDateTime: the datetime element gets
        // the timestamp (`#default_value` = `['timestamp' => ts]` here,
        // turned into date and time parts by the element in the request's
        // time zone).
        let default = match item_prop(items, delta, "value") {
            Value::Null => Value::str(""),
            v => Value::Array(arr(&[(
                "__drupal_datetime",
                Value::Int(rupal_typed_data::php::to_int(&v)),
            )])),
        };
        let description = match element.get("#description") {
            Some(d) if rupal_typed_data::php::to_string(d).is_some_and(|s| !s.is_empty()) => {
                d.clone()
            }
            _ => Value::str("Leave blank to use the time of form submission."),
        };
        let mut value = union(
            element.clone(),
            &[
                ("#type", Value::str("datetime")),
                ("#default_value", default),
                ("#date_year_range", Value::str("1902:2037")),
                // Datetime::valueCallback(): date_default_timezone_get()
                // (the user's time zone).
                ("#date_timezone", Value::str(&env.timezone)),
            ],
        );
        value.insert("#description", description);
        let mut element = element;
        element.insert("value", Value::Array(value));
        element
    }

    fn massage_form_values(&self, values: Value, env: &WidgetEnv) -> Value {
        // The datetime element value is ['date' => .., 'time' => .., 'object'
        // => timestamp]: the item value is the timestamp.
        let Value::Array(deltas) = values else {
            return values;
        };
        let mut out = PhpArray::new();
        for (k, v) in deltas.iter() {
            let mut item = match v {
                Value::Array(a) => a.clone(),
                _ => PhpArray::new(),
            };
            let ts = match item.get("value") {
                Some(Value::Array(d)) => d.get("object").cloned(),
                _ => None,
            };
            item.insert(
                "value",
                ts.unwrap_or_else(|| Value::Int(env_request_time(env))),
            );
            out.insert(k.clone(), Value::Array(item));
        }
        Value::Array(out)
    }
}

/// The request time of an empty date: the element value carries it, so
/// this is only reached for a missing element.
fn env_request_time(_env: &WidgetEnv) -> i64 {
    0
}

/// `DateTimeItemInterface::DATETIME_STORAGE_FORMAT`.
const DATETIME_STORAGE_FORMAT: &str = "Y-m-d\\TH:i:s";
/// `DateTimeItemInterface::DATE_STORAGE_FORMAT`.
const DATE_STORAGE_FORMAT: &str = "Y-m-d";

/// The storage setting `datetime_type` of a datetime or daterange field
/// (`datetime`, `date` or `allday`).
fn datetime_type(field: &FieldDefinition) -> String {
    field
        .settings
        .get("datetime_type")
        .and_then(rupal_typed_data::php::to_string)
        .filter(|t| !t.is_empty())
        .unwrap_or_else(|| "datetime".into())
}

fn dt_settings() -> rupal_component::datetime::Settings {
    rupal_component::datetime::Settings::default()
}

/// `DateTimeComputed::getValue()` + `DateTimeWidgetBase::createDefaultValue()`
/// as the timestamp of a stored value: date-only values at 12:00:00 UTC
/// (`setDefaultDateTime()`), the others in UTC. `None` for an empty or
/// invalid value.
#[must_use]
pub fn stored_date_timestamp(value: &str, datetime_type: &str) -> Option<i64> {
    use rupal_component::datetime::DateTimePlus;
    if value.is_empty() {
        return None;
    }
    let d = if datetime_type == "date" {
        DateTimePlus::create_from_format(
            "Y-m-d H:i:s",
            &format!("{value} 12:00:00"),
            Some("UTC"),
            &dt_settings(),
        )
    } else {
        DateTimePlus::create_from_format(
            DATETIME_STORAGE_FORMAT,
            value,
            Some("UTC"),
            &dt_settings(),
        )
    }
    .ok()?;
    if d.has_errors() {
        return None;
    }
    d.timestamp()
}

/// A timestamp formatted in a time zone.
pub(crate) fn format_in(ts: i64, tz: &str, format: &str) -> Option<String> {
    rupal_component::datetime::DateTimePlus::create_from_timestamp(ts, Some(tz), &dt_settings())
        .ok()
        .and_then(|d| d.format(format))
}

/// A wall clock time in a time zone as a timestamp.
fn timestamp_in(text: &str, format: &str, tz: &str) -> Option<i64> {
    let d = rupal_component::datetime::DateTimePlus::create_from_format(
        format,
        text,
        Some(tz),
        &dt_settings(),
    )
    .ok()?;
    d.timestamp()
}

/// `DateTimeWidgetBase::formElement()`: the `datetime` element of a
/// `datetime` field (`#date_timezone` the storage time zone for date-only
/// fields, else the user's; the default value from the stored value,
/// `createDefaultValue()`).
fn datetime_base_value(
    kind: &str,
    items: &[ItemValues],
    delta: usize,
    element: &PhpArray,
    env: &WidgetEnv,
) -> PhpArray {
    let timezone = if kind == "date" || env.timezone.is_empty() {
        "UTC".to_owned()
    } else {
        env.timezone.clone()
    };
    let default = match item_prop(items, delta, "value") {
        Value::Null => Value::Null,
        v => rupal_typed_data::php::to_string(&v)
            .and_then(|s| stored_date_timestamp(&s, kind))
            .map_or(Value::Null, |ts| {
                Value::Array(arr(&[("__drupal_datetime", Value::Int(ts))]))
            }),
    };
    arr(&[
        ("#type", Value::str("datetime")),
        ("#default_value", default),
        ("#date_increment", Value::Int(1)),
        ("#date_timezone", Value::str(&timezone)),
        (
            "#required",
            element
                .get("#required")
                .cloned()
                .unwrap_or(Value::Bool(false)),
        ),
    ])
}

/// Appends `fieldset` to `#theme_wrappers`.
fn push_fieldset(element: &mut PhpArray) {
    let mut wrappers = match element.get("#theme_wrappers") {
        Some(Value::Array(a)) => a.clone(),
        _ => PhpArray::new(),
    };
    wrappers.push(Value::str("fieldset"));
    element.insert("#theme_wrappers", Value::Array(wrappers));
}

/// The timestamp of a validated date element value (`object`).
fn element_object(value: Option<&Value>) -> Option<i64> {
    match value {
        Some(Value::Array(d)) => match d.get("object") {
            Some(Value::Int(ts)) => Some(*ts),
            _ => None,
        },
        _ => None,
    }
}

/// `DateTimeWidgetBase::massageFormValues()`: the element dates (the
/// timestamp in `object`) in UTC and the storage format of the field's
/// `datetime_type`.
fn massage_datetime_values(field: &FieldDefinition, values: Value) -> Value {
    let storage_format = if datetime_type(field) == "date" {
        DATE_STORAGE_FORMAT
    } else {
        DATETIME_STORAGE_FORMAT
    };
    let Value::Array(deltas) = values else {
        return values;
    };
    let mut out = PhpArray::new();
    for (k, v) in deltas.iter() {
        let mut item = match v {
            Value::Array(a) => a.clone(),
            _ => PhpArray::new(),
        };
        if let Some(stored) =
            element_object(item.get("value")).and_then(|ts| format_in(ts, "UTC", storage_format))
        {
            item.insert("value", Value::str(&stored));
        }
        out.insert(k.clone(), Value::Array(item));
    }
    Value::Array(out)
}

/// `DateTimeDefaultWidget` (datetime): a `datetime` element; date-only
/// fields have no time element and show the field's title on the element,
/// the others are wrapped in a fieldset.
#[derive(Debug)]
pub struct DateTimeDefault;

impl WidgetBehavior for DateTimeDefault {
    fn form_element(
        &self,
        field: &FieldDefinition,
        _settings: &PhpArray,
        items: &[ItemValues],
        delta: usize,
        element: PhpArray,
        env: &WidgetEnv,
    ) -> PhpArray {
        let kind = datetime_type(field);
        let mut value = datetime_base_value(&kind, items, delta, &element, env);
        let mut element = element;
        if kind == "date" {
            value.insert(
                "#title",
                Value::str(field.label.as_deref().unwrap_or(&field.name)),
            );
            value.insert(
                "#description",
                field.description.as_deref().map_or(Value::Null, Value::str),
            );
        } else {
            push_fieldset(&mut element);
        }
        // The patterns of the `html_date` and `html_time` date formats.
        let (time_element, time_format) = if kind == "date" {
            ("none", "")
        } else {
            ("time", "H:i:s")
        };
        let value = union(
            value,
            &[
                ("#date_date_format", Value::str("Y-m-d")),
                ("#date_date_element", Value::str("date")),
                ("#date_date_callbacks", Value::Array(PhpArray::new())),
                ("#date_time_format", Value::str(time_format)),
                ("#date_time_element", Value::str(time_element)),
                ("#date_time_callbacks", Value::Array(PhpArray::new())),
            ],
        );
        element.insert("value", Value::Array(value));
        element
    }

    fn massage_field_values(
        &self,
        field: &FieldDefinition,
        values: Value,
        _env: &WidgetEnv,
    ) -> Value {
        massage_datetime_values(field, values)
    }
}

/// The default settings of the select list widgets
/// (`DateTimeDatelistWidget`, `DateRangeDatelistWidget`).
fn datelist_default_settings() -> PhpArray {
    arr(&[
        ("increment", Value::str("15")),
        ("date_order", Value::str("YMD")),
        ("time_type", Value::str("24")),
    ])
}

/// The `#date_increment` and `#date_part_order` of a select list widget:
/// the `date_order` setting, then the time parts of the `time_type`
/// setting for date and time fields.
fn datelist_parts(field: &FieldDefinition, settings: &PhpArray) -> (Value, Value) {
    let setting = |k: &str| {
        settings
            .get(k)
            .and_then(rupal_typed_data::php::to_string)
            .unwrap_or_default()
    };
    let (time_type, increment) = if datetime_type(field) == "datetime" {
        (
            setting("time_type"),
            settings.get("increment").cloned().unwrap_or(Value::str("")),
        )
    } else {
        (String::new(), Value::str(""))
    };
    let mut order: Vec<&str> = match setting("date_order").as_str() {
        "MDY" => vec!["month", "day", "year"],
        "DMY" => vec!["day", "month", "year"],
        _ => vec!["year", "month", "day"],
    };
    match time_type.as_str() {
        "24" => order.extend(["hour", "minute"]),
        "12" => order.extend(["hour", "minute", "ampm"]),
        _ => {}
    }
    (increment, list(&order))
}

/// `[#type => datelist, #date_increment, #date_part_order] + $element`.
fn as_datelist(element: &PhpArray, increment: &Value, order: &Value) -> PhpArray {
    let mut out = arr(&[
        ("#type", Value::str("datelist")),
        ("#date_increment", increment.clone()),
        ("#date_part_order", order.clone()),
    ]);
    for (k, v) in element.iter() {
        if !out.contains_key(k.clone()) {
            out.insert(k.clone(), v.clone());
        }
    }
    out
}

/// `DateTimeDatelistWidget` (datetime): a `datelist` element (selects
/// for the date parts and, for date and time fields, the time parts) in a
/// fieldset.
#[derive(Debug)]
pub struct DateTimeDatelist;

impl WidgetBehavior for DateTimeDatelist {
    fn default_settings(&self) -> PhpArray {
        datelist_default_settings()
    }

    fn form_element(
        &self,
        field: &FieldDefinition,
        settings: &PhpArray,
        items: &[ItemValues],
        delta: usize,
        element: PhpArray,
        env: &WidgetEnv,
    ) -> PhpArray {
        let kind = datetime_type(field);
        let value = datetime_base_value(&kind, items, delta, &element, env);
        let mut element = element;
        push_fieldset(&mut element);
        let (increment, order) = datelist_parts(field, settings);
        element.insert(
            "value",
            Value::Array(as_datelist(&value, &increment, &order)),
        );
        element
    }

    fn massage_field_values(
        &self,
        field: &FieldDefinition,
        values: Value,
        _env: &WidgetEnv,
    ) -> Value {
        massage_datetime_values(field, values)
    }
}

/// `DateRangeDatelistWidget` (datetime_range): the elements of
/// `DateRangeWidgetBase` as `datelist` elements.
#[derive(Debug)]
pub struct DateRangeDatelist;

impl WidgetBehavior for DateRangeDatelist {
    fn default_settings(&self) -> PhpArray {
        datelist_default_settings()
    }

    fn form_element(
        &self,
        field: &FieldDefinition,
        settings: &PhpArray,
        items: &[ItemValues],
        delta: usize,
        element: PhpArray,
        env: &WidgetEnv,
    ) -> PhpArray {
        // DateRangeWidgetBase::formElement() is DateRangeDefault's without
        // the date and time element settings of DateRangeDefaultWidget.
        let mut element =
            DateRangeDefault.form_element(field, settings, items, delta, element, env);
        let (increment, order) = datelist_parts(field, settings);
        for property in ["value", "end_value"] {
            let Some(Value::Array(el)) = element.get(property) else {
                continue;
            };
            let mut el = el.clone();
            for key in [
                "#date_date_format",
                "#date_date_element",
                "#date_date_callbacks",
                "#date_time_format",
                "#date_time_element",
                "#date_time_callbacks",
            ] {
                el.remove(key);
            }
            element.insert(property, Value::Array(as_datelist(&el, &increment, &order)));
        }
        element
    }

    fn massage_field_values(
        &self,
        field: &FieldDefinition,
        values: Value,
        env: &WidgetEnv,
    ) -> Value {
        DateRangeDefault.massage_field_values(field, values, env)
    }
}

/// `DateRangeDefaultWidget` (`DateRangeWidgetBase` + `DateTimeWidgetBase`,
/// datetime_range): two `datetime` elements, start and end, in a fieldset,
/// with `validateStartEnd()`.
#[derive(Debug)]
pub struct DateRangeDefault;

impl WidgetBehavior for DateRangeDefault {
    fn form_element(
        &self,
        field: &FieldDefinition,
        _settings: &PhpArray,
        items: &[ItemValues],
        delta: usize,
        element: PhpArray,
        env: &WidgetEnv,
    ) -> PhpArray {
        let kind = datetime_type(field);
        // DateTimeWidgetBase::formElement(): date-only fields use the
        // storage time zone, the others date_default_timezone_get().
        let timezone = if kind == "date" || env.timezone.is_empty() {
            "UTC".to_owned()
        } else {
            env.timezone.clone()
        };
        // DateRangeDefaultWidget: date-only and all-day fields have no time
        // element.
        let (time_element, time_format) = if kind == "datetime" {
            ("time", "H:i:s")
        } else {
            ("none", "")
        };
        let required = element
            .get("#required")
            .cloned()
            .unwrap_or(Value::Bool(false));
        let date_element = |title: &str, property: &str| {
            let default = match item_prop(items, delta, property) {
                Value::Null => Value::Null,
                v => rupal_typed_data::php::to_string(&v)
                    .and_then(|s| stored_date_timestamp(&s, &kind))
                    .map_or(Value::Null, |ts| {
                        Value::Array(arr(&[("__drupal_datetime", Value::Int(ts))]))
                    }),
            };
            Value::Array(arr(&[
                ("#type", Value::str("datetime")),
                ("#default_value", default),
                ("#date_increment", Value::Int(1)),
                ("#date_timezone", Value::str(&timezone)),
                ("#required", required.clone()),
                ("#title", t(title, &[])),
                ("#date_date_format", Value::str("Y-m-d")),
                ("#date_date_element", Value::str("date")),
                ("#date_date_callbacks", Value::Array(PhpArray::new())),
                ("#date_time_format", Value::str(time_format)),
                ("#date_time_element", Value::str(time_element)),
                ("#date_time_callbacks", Value::Array(PhpArray::new())),
            ]))
        };
        let mut element = element;
        let mut wrappers = match element.get("#theme_wrappers") {
            Some(Value::Array(a)) => a.clone(),
            _ => PhpArray::new(),
        };
        wrappers.push(Value::str("fieldset"));
        element.insert("#theme_wrappers", Value::Array(wrappers));
        let mut validate = match element.get("#element_validate") {
            Some(Value::Array(a)) => a.clone(),
            _ => PhpArray::new(),
        };
        // Registered by rupal-form (`entity_elements::
        // DATERANGE_VALIDATE_START_END`).
        validate.push(Value::str(
            "Drupal\\datetime_range\\Plugin\\Field\\FieldWidget\\DateRangeWidgetBase::validateStartEnd",
        ));
        element.insert("#element_validate", Value::Array(validate));
        element.insert("value", date_element("Start date", "value"));
        element.insert("end_value", date_element("End date", "end_value"));
        element
    }

    fn massage_field_values(
        &self,
        field: &FieldDefinition,
        values: Value,
        env: &WidgetEnv,
    ) -> Value {
        // DateRangeWidgetBase::massageFormValues(): the element objects in
        // the storage time zone and format; all-day ranges from 00:00:00 to
        // 23:59:59 in the user's time zone.
        let kind = datetime_type(field);
        let storage_format = if kind == "date" {
            DATE_STORAGE_FORMAT
        } else {
            DATETIME_STORAGE_FORMAT
        };
        let user_tz = if env.timezone.is_empty() {
            "UTC"
        } else {
            env.timezone.as_str()
        };
        let element_tz = if kind == "date" { "UTC" } else { user_tz };
        let Value::Array(deltas) = values else {
            return values;
        };
        let mut out = PhpArray::new();
        for (k, v) in deltas.iter() {
            let mut item = match v {
                Value::Array(a) => a.clone(),
                _ => PhpArray::new(),
            };
            for (property, time) in [("value", "00:00:00"), ("end_value", "23:59:59")] {
                let ts = match item.get(property) {
                    Some(Value::Array(d)) => match d.get("object") {
                        Some(Value::Int(ts)) => Some(*ts),
                        _ => None,
                    },
                    _ => None,
                };
                let Some(mut ts) = ts else { continue };
                if kind == "allday"
                    && let Some(day) = format_in(ts, element_tz, "Y-m-d")
                    && let Some(at) = timestamp_in(&format!("{day} {time}"), "Y-m-d H:i:s", user_tz)
                {
                    ts = at;
                }
                if let Some(stored) = format_in(ts, "UTC", storage_format) {
                    item.insert(property, Value::str(&stored));
                }
            }
            out.insert(k.clone(), Value::Array(item));
        }
        Value::Array(out)
    }
}

/// `PathWidget`.
#[derive(Debug)]
pub struct PathWidget;

impl WidgetBehavior for PathWidget {
    fn form_element(
        &self,
        _field: &FieldDefinition,
        _settings: &PhpArray,
        items: &[ItemValues],
        delta: usize,
        element: PhpArray,
        env: &WidgetEnv,
    ) -> PhpArray {
        let mut element = union(
            element,
            &[(
                "#element_validate",
                Value::Array({
                    let mut a = PhpArray::new();
                    a.push(list(&[
                        "Drupal\\path\\Plugin\\Field\\FieldWidget\\PathWidget",
                        "validateFormElement",
                    ]));
                    a
                }),
            )],
        );
        let alias = item_prop(items, delta, "alias");
        element.insert(
            "alias",
            Value::Array(arr(&[
                ("#type", Value::str("textfield")),
                (
                    "#title",
                    element.get("#title").cloned().unwrap_or(Value::Null),
                ),
                ("#default_value", alias.clone()),
                (
                    "#required",
                    element.get("#required").cloned().unwrap_or(Value::Bool(false)),
                ),
                ("#maxlength", Value::Int(255)),
                (
                    "#description",
                    Value::str(
                        "Specify an alternative path by which this data can be accessed. For example, type \"/about\" when writing an about page.",
                    ),
                ),
            ])),
        );
        element.insert(
            "pid",
            Value::Array(arr(&[
                ("#type", Value::str("value")),
                ("#value", item_prop(items, delta, "pid")),
            ])),
        );
        element.insert(
            "source",
            Value::Array(arr(&[
                ("#type", Value::str("value")),
                (
                    "#value",
                    match (&env.internal_path, env.entity_is_new) {
                        (Some(p), false) => Value::str(&format!("/{p}")),
                        _ => Value::Null,
                    },
                ),
            ])),
        );
        element.insert(
            "langcode",
            Value::Array(arr(&[
                ("#type", Value::str("value")),
                ("#value", item_prop(items, delta, "langcode")),
            ])),
        );
        if env.has_advanced {
            // No `#open` (PathWidget of Drupal 12): closed with an alias too.
            element = union(
                element,
                &[
                    ("#type", Value::str("details")),
                    ("#title", Value::str("URL alias")),
                    ("#group", Value::str("advanced")),
                    ("#access", Value::Bool(true)),
                    (
                        "#attributes",
                        Value::Array(arr(&[("class", list(&["path-form"]))])),
                    ),
                    (
                        "#attached",
                        Value::Array(arr(&[("library", list(&["path/drupal.path"]))])),
                    ),
                ],
            );
            element.insert("#weight", Value::Int(30));
        }
        element
    }
}

/// `LanguageSelectWidget`.
#[derive(Debug)]
pub struct LanguageSelect;

impl WidgetBehavior for LanguageSelect {
    fn default_settings(&self) -> PhpArray {
        arr(&[("include_locked", Value::Bool(true))])
    }

    fn form_element(
        &self,
        _field: &FieldDefinition,
        settings: &PhpArray,
        items: &[ItemValues],
        delta: usize,
        element: PhpArray,
        _env: &WidgetEnv,
    ) -> PhpArray {
        let all = setting(settings, "include_locked").is_some_and(rupal_typed_data::php::to_bool);
        let value = union(
            element.clone(),
            &[
                ("#type", Value::str("language_select")),
                ("#default_value", item_prop(items, delta, "value")),
                // LanguageInterface::STATE_ALL (3) / STATE_CONFIGURABLE (1).
                ("#languages", Value::Int(if all { 3 } else { 1 })),
            ],
        );
        let mut element = element;
        element.insert("value", Value::Array(value));
        element
    }
}

/// The component setting that carries the request data of the
/// `moderation_state_default` widget ([`moderation_widget_data`]); the
/// entity form sets it before it builds the widget.
pub const MODERATION_WIDGET_DATA: &str = "_rupal_moderation";

/// The request data of content_moderation's `ModerationStateWidget`: the
/// label of the original state, the valid target states (ID, label) of the
/// current user, the default value, whether the entity is new.
#[must_use]
pub fn moderation_widget_data(
    current_label: &str,
    options: &[(String, String)],
    default_value: &str,
    is_new: bool,
) -> Value {
    let mut opts = PhpArray::new();
    for (id, label) in options {
        opts.insert(id.as_str(), Value::str(label));
    }
    Value::Array(arr(&[
        ("current", Value::str(current_label)),
        ("options", Value::Array(opts)),
        ("default_value", Value::str(default_value)),
        ("is_new", Value::Bool(is_new)),
    ]))
}

/// content_moderation's `ModerationStateWidget::formElement()`: a container
/// with the current state item (existing entities) and the "Save as" /
/// "Change to" select of the valid target states. `#element_validate`
/// (`validateElement()`: the value of `state` as the item's `value`) is
/// done by the entity form when it copies the values.
#[derive(Debug)]
pub struct ModerationStateDefault;

impl WidgetBehavior for ModerationStateDefault {
    fn form_element(
        &self,
        _field: &FieldDefinition,
        settings: &PhpArray,
        _items: &[ItemValues],
        _delta: usize,
        element: PhpArray,
        _env: &WidgetEnv,
    ) -> PhpArray {
        let data = match settings.get(MODERATION_WIDGET_DATA) {
            Some(Value::Array(d)) => d.clone(),
            _ => PhpArray::new(),
        };
        let is_new = data.get("is_new").is_some_and(|v| !php_empty(v));
        let options = match data.get("options") {
            Some(Value::Array(o)) => o.clone(),
            _ => PhpArray::new(),
        };
        let inline = || Value::Array(arr(&[("class", list(&["container-inline"]))]));
        let current = arr(&[
            ("#type", Value::str("item")),
            ("#title", Value::str("Current state")),
            (
                "#markup",
                data.get("current").cloned().unwrap_or(Value::str("")),
            ),
            ("#access", Value::Bool(!is_new)),
            ("#wrapper_attributes", inline()),
        ]);
        let has_options = !options.is_empty();
        let state = arr(&[
            ("#type", Value::str("select")),
            (
                "#title",
                if is_new {
                    Value::str("Save as")
                } else {
                    Value::str("Change to")
                },
            ),
            ("#key_column", Value::str("value")),
            ("#options", Value::Array(options)),
            (
                "#default_value",
                data.get("default_value").cloned().unwrap_or(Value::Null),
            ),
            ("#access", Value::Bool(has_options)),
            ("#wrapper_attributes", inline()),
        ]);
        union(
            element,
            &[
                ("#type", Value::str("container")),
                ("current", Value::Array(current)),
                ("state", Value::Array(state)),
            ],
        )
    }

    fn massage_form_values(&self, values: Value, _env: &WidgetEnv) -> Value {
        // validateElement(): ['value' => $element['state']['#value']].
        let Value::Array(deltas) = values else {
            return values;
        };
        let mut out = PhpArray::new();
        for (k, item) in deltas.iter() {
            let state = match item {
                Value::Array(i) => i.get("state").or_else(|| i.get("value")).cloned(),
                _ => None,
            };
            out.insert(
                k.clone(),
                Value::Array(arr(&[("value", state.unwrap_or(Value::Null))])),
            );
        }
        Value::Array(out)
    }
}

macro_rules! widget_instance {
    ($t:ty) => {
        impl CreatePlugin<FieldWidget> for $t {
            fn create(_args: CreateArgs<'_, FieldWidget>) -> Result<Self, PluginError> {
                Ok(Self)
            }
        }
        impl Widget for $t {}
    };
}

/// Plugin `daterange_default`.
#[plugin(FieldWidget, id = "daterange_default", module = "datetime_range", definition = WidgetDefinition {
    label: Cow::Borrowed("Date and time range"),
    field_types: &["daterange"],
    multiple_values: false,
    class: "Drupal\\datetime_range\\Plugin\\Field\\FieldWidget\\DateRangeDefaultWidget",
    behavior: Some(&DateRangeDefault),
    ..WidgetDefinition::DEFAULT
})]
#[derive(Debug)]
pub struct DateRangeDefaultPlugin;

/// Plugin `daterange_datelist`.
#[plugin(FieldWidget, id = "daterange_datelist", module = "datetime_range", definition = WidgetDefinition {
    label: Cow::Borrowed("Select list"),
    field_types: &["daterange"],
    multiple_values: false,
    class: "Drupal\\datetime_range\\Plugin\\Field\\FieldWidget\\DateRangeDatelistWidget",
    behavior: Some(&DateRangeDatelist),
    ..WidgetDefinition::DEFAULT
})]
#[derive(Debug)]
pub struct DateRangeDatelistPlugin;
widget_instance!(DateRangeDefaultPlugin);
widget_instance!(DateRangeDatelistPlugin);

/// Plugin `datetime_default` (datetime).
#[plugin(FieldWidget, id = "datetime_default", module = "datetime", definition = WidgetDefinition {
    label: Cow::Borrowed("Date and time"),
    field_types: &["datetime"],
    multiple_values: false,
    class: "Drupal\\datetime\\Plugin\\Field\\FieldWidget\\DateTimeDefaultWidget",
    behavior: Some(&DateTimeDefault),
    ..WidgetDefinition::DEFAULT
})]
#[derive(Debug)]
pub struct DateTimeDefaultPlugin;

/// Plugin `datetime_datelist` (datetime).
#[plugin(FieldWidget, id = "datetime_datelist", module = "datetime", definition = WidgetDefinition {
    label: Cow::Borrowed("Select list"),
    field_types: &["datetime"],
    multiple_values: false,
    class: "Drupal\\datetime\\Plugin\\Field\\FieldWidget\\DateTimeDatelistWidget",
    behavior: Some(&DateTimeDatelist),
    ..WidgetDefinition::DEFAULT
})]
#[derive(Debug)]
pub struct DateTimeDatelistPlugin;
widget_instance!(DateTimeDefaultPlugin);
widget_instance!(DateTimeDatelistPlugin);

/// Plugin `string_textfield`.
#[plugin(FieldWidget, id = "string_textfield", module = "core", definition = WidgetDefinition {
    label: Cow::Borrowed("Textfield"),
    field_types: &["string"],
    multiple_values: false,
    class: "Drupal\\Core\\Field\\Plugin\\Field\\FieldWidget\\StringTextfieldWidget",
    behavior: Some(&StringTextfield),
    ..WidgetDefinition::DEFAULT
})]
#[derive(Debug)]
pub struct StringTextfieldPlugin;

/// Plugin `string_textarea`.
#[plugin(FieldWidget, id = "string_textarea", module = "core", definition = WidgetDefinition {
    label: Cow::Borrowed("Text area (multiple rows)"),
    field_types: &["string_long"],
    multiple_values: false,
    class: "Drupal\\Core\\Field\\Plugin\\Field\\FieldWidget\\StringTextareaWidget",
    behavior: Some(&StringTextarea),
    ..WidgetDefinition::DEFAULT
})]
#[derive(Debug)]
pub struct StringTextareaPlugin;

/// Plugin `boolean_checkbox`.
#[plugin(FieldWidget, id = "boolean_checkbox", module = "core", definition = WidgetDefinition {
    label: Cow::Borrowed("Single on/off checkbox"),
    field_types: &["boolean"],
    multiple_values: true,
    behavior: Some(&BooleanCheckbox),
    ..WidgetDefinition::DEFAULT
})]
#[derive(Debug)]
pub struct BooleanCheckboxPlugin;

/// Plugin `moderation_state_default` (content_moderation,
/// `ModerationStateWidget`).
#[plugin(FieldWidget, id = "moderation_state_default", module = "content_moderation", definition = WidgetDefinition {
    label: Cow::Borrowed("Moderation state"),
    field_types: &["string"],
    multiple_values: false,
    behavior: Some(&ModerationStateDefault),
    ..WidgetDefinition::DEFAULT
})]
#[derive(Debug)]
pub struct ModerationStateDefaultPlugin;

/// Plugin `entity_reference_autocomplete`.
#[plugin(FieldWidget, id = "entity_reference_autocomplete", module = "core", definition = WidgetDefinition {
    label: Cow::Borrowed("Autocomplete"),
    field_types: &["entity_reference"],
    multiple_values: false,
    class: "Drupal\\Core\\Field\\Plugin\\Field\\FieldWidget\\EntityReferenceAutocompleteWidget",
    behavior: Some(&EntityReferenceAutocomplete),
    ..WidgetDefinition::DEFAULT
})]
#[derive(Debug)]
pub struct EntityReferenceAutocompletePlugin;

/// Plugin `datetime_timestamp`.
#[plugin(FieldWidget, id = "datetime_timestamp", module = "core", definition = WidgetDefinition {
    label: Cow::Borrowed("Datetime Timestamp"),
    field_types: &["timestamp", "created"],
    multiple_values: false,
    behavior: Some(&DatetimeTimestamp),
    ..WidgetDefinition::DEFAULT
})]
#[derive(Debug)]
pub struct DatetimeTimestampPlugin;

/// Plugin `path`.
#[plugin(FieldWidget, id = "path", module = "path", definition = WidgetDefinition {
    label: Cow::Borrowed("URL alias"),
    field_types: &["path"],
    multiple_values: false,
    behavior: Some(&PathWidget),
    ..WidgetDefinition::DEFAULT
})]
#[derive(Debug)]
pub struct PathWidgetPlugin;

/// `NumberWidget` (`number`: integer, decimal and float fields).
#[derive(Debug)]
pub struct NumberWidget;

impl WidgetBehavior for NumberWidget {
    fn default_settings(&self) -> PhpArray {
        arr(&[("placeholder", Value::str(""))])
    }

    fn form_element(
        &self,
        field: &FieldDefinition,
        settings: &PhpArray,
        items: &[ItemValues],
        delta: usize,
        element: PhpArray,
        _env: &WidgetEnv,
    ) -> PhpArray {
        let mut element = union(
            element,
            &[
                ("#type", Value::str("number")),
                ("#default_value", item_prop(items, delta, "value")),
                (
                    "#placeholder",
                    setting(settings, "placeholder")
                        .cloned()
                        .unwrap_or(Value::str("")),
                ),
            ],
        );
        let fs = &field.settings;
        // The step of floating point and decimal numbers.
        match field.field_type.as_str() {
            "decimal" => {
                let scale = fs
                    .get("scale")
                    .map_or(2.0, rupal_render::markup::php_number);
                element.insert("#step", Value::Float(0.1_f64.powf(scale)));
            }
            "float" => {
                element.insert("#step", Value::str("any"));
            }
            _ => {}
        }
        // `is_numeric()` of min and max.
        for key in ["min", "max"] {
            if let Some(v) = fs.get(key).filter(|v| is_numeric(v)) {
                element.insert(format!("#{key}").as_str(), v.clone());
            }
        }
        // The last part of a `singular|plural` prefix or suffix, as
        // FieldFilteredMarkup.
        for (key, prop) in [("prefix", "#field_prefix"), ("suffix", "#field_suffix")] {
            let text = fs
                .get(key)
                .and_then(rupal_render::markup::scalar_to_string)
                .unwrap_or_default();
            if !rupal_render::markup::php_empty_str(&text) {
                let last = text.rsplit('|').next().unwrap_or_default();
                element.insert(
                    prop,
                    rupal_render::markup::markup_value(&crate::formatter::field_filtered(last)),
                );
            }
        }
        let mut out = PhpArray::new();
        out.insert("value", Value::Array(element));
        out
    }
}

/// PHP `is_numeric()` of a setting value.
fn is_numeric(v: &Value) -> bool {
    match v {
        Value::Int(_) | Value::Float(_) => true,
        Value::String(b) => {
            let s = String::from_utf8_lossy(b);
            let t = s.trim_matches([' ', '\t', '\n', '\r', '\x0b', '\x0c']);
            !t.is_empty()
                && t.bytes()
                    .all(|c| c.is_ascii_digit() || b"+-.eE".contains(&c))
                && t.parse::<f64>().is_ok()
        }
        _ => false,
    }
}

/// `OptionGroup::flattenOptions()`.
fn flatten_options(options: &PhpArray) -> PhpArray {
    let mut out = PhpArray::new();
    for (k, v) in options.iter() {
        match v {
            Value::Array(group) => {
                for (gk, gv) in flatten_options(group).iter() {
                    out.insert(gk.clone(), gv.clone());
                }
            }
            other => {
                out.insert(k.clone(), other.clone());
            }
        }
    }
    out
}

/// What `OptionsWidgetBase` and its subclasses decide.
#[derive(Debug, Clone, Copy)]
enum OptionsKind {
    /// `OptionsSelectWidget`.
    Select,
    /// `OptionsButtonsWidget`.
    Buttons,
}

impl OptionsKind {
    fn class(self) -> &'static str {
        match self {
            Self::Select => OPTIONS_SELECT_CLASS,
            Self::Buttons => OPTIONS_BUTTONS_CLASS,
        }
    }

    /// `getEmptyLabel()`.
    fn empty_label(self, required: bool, multiple: bool) -> Option<Value> {
        match self {
            Self::Select if !required => Some(t("- None -", &[])),
            Self::Buttons if !required && !multiple => Some(t("N/A", &[])),
            _ => None,
        }
    }

    /// `sanitizeLabel()`: a select allows unencoded entities but no tags;
    /// buttons a limited set of tags (FieldFilteredMarkup).
    fn sanitize(self, label: &Value) -> Value {
        let text = rupal_render::markup::value_as_markup(label)
            .map(str::to_owned)
            .or_else(|| rupal_render::markup::scalar_to_string(label))
            .unwrap_or_default();
        match self {
            Self::Select => Value::str(&rupal_component::html::decode_entities(
                &rupal_token::strip_tags(&text),
            )),
            Self::Buttons => {
                rupal_render::markup::markup_value(&crate::formatter::field_filtered(&text))
            }
        }
    }

    /// `supportsGroups()`.
    fn supports_groups(self) -> bool {
        matches!(self, Self::Select)
    }
}

/// `OptionsSelectWidget`.
pub const OPTIONS_SELECT_CLASS: &str =
    "Drupal\\Core\\Field\\Plugin\\Field\\FieldWidget\\OptionsSelectWidget";
/// `OptionsButtonsWidget`.
pub const OPTIONS_BUTTONS_CLASS: &str =
    "Drupal\\Core\\Field\\Plugin\\Field\\FieldWidget\\OptionsButtonsWidget";

/// `OptionsWidgetBase::formElement()` and the widget's own part.
fn options_form_element(
    kind: OptionsKind,
    field: &FieldDefinition,
    items: &[ItemValues],
    element: PhpArray,
    env: &WidgetEnv,
) -> PhpArray {
    let required = element.get("#required").is_some_and(|r| !php_empty(r));
    let multiple = field.storage.cardinality != 1;
    // The first property of the field type (`$property_names[0]`).
    let column = match field.field_type.as_str() {
        "entity_reference" => "target_id",
        _ => "value",
    };
    let mut element = element;
    let mut validate = match element.get("#element_validate") {
        Some(Value::Array(a)) => a.clone(),
        _ => PhpArray::new(),
    };
    validate.push(callable(kind.class(), "validateElement"));
    element.insert("#element_validate", Value::Array(validate));
    element.insert("#key_column", Value::str(column));
    // getOptions().
    let mut options = PhpArray::new();
    if let Some(label) = kind.empty_label(required, multiple) {
        options.insert("_none", label);
    }
    for (k, v) in env
        .options_of(&field.name)
        .cloned()
        .unwrap_or_default()
        .iter()
    {
        options.insert(k.clone(), v.clone());
    }
    let sanitize_all = |o: &PhpArray| -> PhpArray {
        let mut out = PhpArray::new();
        for (k, v) in o.iter() {
            match v {
                Value::Array(group) => {
                    let mut g = PhpArray::new();
                    for (gk, gv) in group.iter() {
                        g.insert(gk.clone(), kind.sanitize(gv));
                    }
                    out.insert(k.clone(), Value::Array(g));
                }
                other => {
                    out.insert(k.clone(), kind.sanitize(other));
                }
            }
        }
        out
    };
    let mut options = sanitize_all(&options);
    if !kind.supports_groups() {
        options = flatten_options(&options);
    }
    // getSelectedOptions(): stored values that are in the flat options.
    let flat = flatten_options(&options);
    let mut selected = Vec::new();
    for item in items {
        if let Some(v) = item.get(column).filter(|v| !matches!(v, Value::Null)) {
            let key = rupal_render::markup::scalar_to_string(v).unwrap_or_default();
            if flat.contains_key(ArrayKey::php(key.as_bytes())) {
                selected.push(v.clone());
            }
        }
    }
    let selected_value = |selected: &[Value]| {
        let mut a = PhpArray::new();
        for v in selected {
            a.push(v.clone());
        }
        Value::Array(a)
    };
    match kind {
        OptionsKind::Select => {
            // No 'multiple' select box when there is only one option.
            let multiple = multiple && options.len() > 1;
            if options.get("_none").is_none() && selected.is_empty() && required && !multiple {
                let mut with_none = PhpArray::new();
                with_none.insert("_none", kind.sanitize(&t("- Select a value -", &[])));
                for (k, v) in options.iter() {
                    with_none.insert(k.clone(), v.clone());
                }
                options = with_none;
            }
            union(
                element,
                &[
                    ("#type", Value::str("select")),
                    ("#options", Value::Array(options)),
                    ("#default_value", selected_value(&selected)),
                    ("#multiple", Value::Bool(multiple)),
                ],
            )
        }
        OptionsKind::Buttons => {
            // If required and there is one single option, preselect it.
            if required
                && options.len() == 1
                && let Some((k, _)) = options.iter().next()
            {
                selected = vec![Value::str(&String::from_utf8_lossy(&k.to_php_string()))];
            }
            if multiple {
                union(
                    element,
                    &[
                        ("#type", Value::str("checkboxes")),
                        ("#default_value", selected_value(&selected)),
                        ("#options", Value::Array(options)),
                    ],
                )
            } else {
                union(
                    element,
                    &[
                        ("#type", Value::str("radios")),
                        (
                            "#default_value",
                            selected.first().cloned().unwrap_or(Value::Null),
                        ),
                        ("#options", Value::Array(options)),
                    ],
                )
            }
        }
    }
}

/// `OptionsSelectWidget` (`multiple_values: TRUE`).
#[derive(Debug)]
pub struct OptionsSelect;

impl WidgetBehavior for OptionsSelect {
    fn form_element(
        &self,
        field: &FieldDefinition,
        _settings: &PhpArray,
        items: &[ItemValues],
        _delta: usize,
        element: PhpArray,
        env: &WidgetEnv,
    ) -> PhpArray {
        options_form_element(OptionsKind::Select, field, items, element, env)
    }
}

/// `OptionsButtonsWidget` (`multiple_values: TRUE`).
#[derive(Debug)]
pub struct OptionsButtons;

impl WidgetBehavior for OptionsButtons {
    fn form_element(
        &self,
        field: &FieldDefinition,
        _settings: &PhpArray,
        items: &[ItemValues],
        _delta: usize,
        element: PhpArray,
        env: &WidgetEnv,
    ) -> PhpArray {
        options_form_element(OptionsKind::Buttons, field, items, element, env)
    }
}

/// `OptionsWidgetBase::validateElement()` on the submitted value of the
/// element: the "@name field is required." error of a required element
/// whose value is `_none` (`None` when there is none), and the items
/// (`[[$key_column => $value], ...]`) without the `_none` option.
#[must_use]
pub fn options_validate_element(element: &PhpArray) -> (Option<Value>, Value) {
    let value = element.get("#value").cloned().unwrap_or(Value::Null);
    let required = element.get("#required").is_some_and(|r| !php_empty(r));
    let is_none =
        |v: &Value| rupal_render::markup::scalar_to_string(v).is_some_and(|s| s == "_none");
    let error = (required && !matches!(value, Value::Array(_)) && is_none(&value)).then(|| {
        element.get("#required_error").cloned().unwrap_or_else(|| {
            let title = element
                .get("#title")
                .and_then(|t| {
                    rupal_render::markup::value_as_markup(t)
                        .map(str::to_owned)
                        .or_else(|| rupal_render::markup::scalar_to_string(t))
                })
                .unwrap_or_default();
            t("@name field is required.", &[("@name", title)])
        })
    });
    let mut values: Vec<Value> = match &value {
        Value::Array(a) => a.iter().map(|(_, v)| v.clone()).collect(),
        other => vec![other.clone()],
    };
    // Only the first '_none' (array_search() with a strict comparison).
    if let Some(i) = values
        .iter()
        .position(|v| matches!(v, Value::String(s) if s.as_slice() == b"_none"))
    {
        values.remove(i);
    }
    let column = element
        .get("#key_column")
        .and_then(rupal_render::markup::scalar_to_string)
        .unwrap_or_else(|| "value".to_owned());
    let mut items = PhpArray::new();
    for v in values {
        let mut item = PhpArray::new();
        item.insert(column.as_str(), v);
        items.push(Value::Array(item));
    }
    (error, Value::Array(items))
}

/// `TextareaWidget` (`text_textarea`): a `text_format` element around the
/// string textarea.
#[derive(Debug)]
pub struct TextTextarea;

impl WidgetBehavior for TextTextarea {
    fn default_settings(&self) -> PhpArray {
        arr(&[("rows", Value::Int(5)), ("placeholder", Value::str(""))])
    }

    fn form_element(
        &self,
        field: &FieldDefinition,
        settings: &PhpArray,
        items: &[ItemValues],
        delta: usize,
        element: PhpArray,
        env: &WidgetEnv,
    ) -> PhpArray {
        let main = StringTextarea.form_element(field, settings, items, delta, element, env);
        let mut el = match main.get("value") {
            Some(Value::Array(v)) => v.clone(),
            _ => PhpArray::new(),
        };
        el.insert("#type", Value::str("text_format"));
        el.insert("#format", item_prop(items, delta, "format"));
        el.insert("#base_type", Value::str("textarea"));
        if let Some(Value::Array(allowed)) = field.settings.get("allowed_formats")
            && !allowed.is_empty()
        {
            el.insert("#allowed_formats", Value::Array(allowed.clone()));
        }
        let mut formats = PhpArray::new();
        for (id, label) in &env.text_formats {
            formats.insert(id.as_str(), Value::str(label));
        }
        el.insert("#rupal_formats", Value::Array(formats));
        el
    }
}

/// `EntityReferenceAutocompleteTagsWidget` (`multiple_values: TRUE`).
#[derive(Debug)]
pub struct EntityReferenceAutocompleteTags;

impl WidgetBehavior for EntityReferenceAutocompleteTags {
    fn default_settings(&self) -> PhpArray {
        EntityReferenceAutocomplete.default_settings()
    }

    fn form_element(
        &self,
        field: &FieldDefinition,
        settings: &PhpArray,
        items: &[ItemValues],
        delta: usize,
        element: PhpArray,
        env: &WidgetEnv,
    ) -> PhpArray {
        let mut el =
            EntityReferenceAutocomplete.form_element(field, settings, items, delta, element, env);
        let target_type = field
            .settings
            .get("target_type")
            .and_then(rupal_typed_data::php::to_string)
            .unwrap_or_default();
        if let Some(Value::Array(t)) = el.get_mut("target_id") {
            t.insert("#tags", Value::Bool(true));
            // referencedEntities() as "label (id)" text (getEntityLabels()).
            let labels: Vec<String> = items
                .iter()
                .filter_map(|i| i.get("target_id"))
                .filter_map(rupal_typed_data::php::to_string)
                .filter_map(|id| env.label(&target_type, &id).map(|l| (l.to_owned(), id)))
                .map(|(l, id)| {
                    let l = if l.contains(',') || l.contains('"') {
                        format!("\"{}\"", l.replace('"', "\"\""))
                    } else {
                        l
                    };
                    format!("{l} ({id})")
                })
                .collect();
            t.insert(
                "#default_value",
                if labels.is_empty() {
                    // referencedEntities() of an empty field: [] (no
                    // `value` attribute is printed).
                    Value::Array(PhpArray::new())
                } else {
                    Value::str(&labels.join(", "))
                },
            );
        }
        el
    }

    fn massage_form_values(&self, values: Value, _env: &WidgetEnv) -> Value {
        // $values['target_id']: the list of items of the element.
        match values {
            Value::Array(a) => a
                .get("target_id")
                .cloned()
                .unwrap_or(Value::Array(PhpArray::new())),
            other => other,
        }
    }
}

/// Plugin `text_textarea`.
#[plugin(FieldWidget, id = "text_textarea", module = "text", definition = WidgetDefinition {
    label: Cow::Borrowed("Text area (multiple rows)"),
    field_types: &["text_long"],
    multiple_values: false,
    behavior: Some(&TextTextarea),
    ..WidgetDefinition::DEFAULT
})]
#[derive(Debug)]
pub struct TextTextareaPlugin;

/// Plugin `entity_reference_autocomplete_tags`.
#[plugin(FieldWidget, id = "entity_reference_autocomplete_tags", module = "core", definition = WidgetDefinition {
    label: Cow::Borrowed("Autocomplete (Tags style)"),
    field_types: &["entity_reference"],
    multiple_values: true,
    behavior: Some(&EntityReferenceAutocompleteTags),
    ..WidgetDefinition::DEFAULT
})]
#[derive(Debug)]
pub struct EntityReferenceAutocompleteTagsPlugin;

/// Plugin `language_select`.
#[plugin(FieldWidget, id = "language_select", module = "core", definition = WidgetDefinition {
    label: Cow::Borrowed("Language select"),
    field_types: &["language"],
    multiple_values: false,
    behavior: Some(&LanguageSelect),
    ..WidgetDefinition::DEFAULT
})]
#[derive(Debug)]
pub struct LanguageSelectPlugin;

/// Plugin `number`.
#[plugin(FieldWidget, id = "number", module = "core", definition = WidgetDefinition {
    label: Cow::Borrowed("Number field"),
    field_types: &["integer", "decimal", "float"],
    multiple_values: false,
    class: "Drupal\\Core\\Field\\Plugin\\Field\\FieldWidget\\NumberWidget",
    behavior: Some(&NumberWidget),
    ..WidgetDefinition::DEFAULT
})]
#[derive(Debug)]
pub struct NumberWidgetPlugin;

/// Plugin `options_select`.
#[plugin(FieldWidget, id = "options_select", module = "core", definition = WidgetDefinition {
    label: Cow::Borrowed("Select list"),
    field_types: &["entity_reference", "list_integer", "list_float", "list_string"],
    multiple_values: true,
    class: OPTIONS_SELECT_CLASS,
    behavior: Some(&OptionsSelect),
    ..WidgetDefinition::DEFAULT
})]
#[derive(Debug)]
pub struct OptionsSelectPlugin;

/// Plugin `options_buttons`.
#[plugin(FieldWidget, id = "options_buttons", module = "core", definition = WidgetDefinition {
    label: Cow::Borrowed("Check boxes/radio buttons"),
    field_types: &["boolean", "entity_reference", "list_integer", "list_float", "list_string"],
    multiple_values: true,
    class: OPTIONS_BUTTONS_CLASS,
    behavior: Some(&OptionsButtons),
    ..WidgetDefinition::DEFAULT
})]
#[derive(Debug)]
pub struct OptionsButtonsPlugin;

widget_instance!(StringTextfieldPlugin);
widget_instance!(StringTextareaPlugin);
widget_instance!(BooleanCheckboxPlugin);
widget_instance!(ModerationStateDefaultPlugin);
widget_instance!(EntityReferenceAutocompletePlugin);
widget_instance!(DatetimeTimestampPlugin);
widget_instance!(PathWidgetPlugin);
widget_instance!(LanguageSelectPlugin);
widget_instance!(TextTextareaPlugin);
widget_instance!(EntityReferenceAutocompleteTagsPlugin);
widget_instance!(NumberWidgetPlugin);
widget_instance!(OptionsSelectPlugin);
widget_instance!(OptionsButtonsPlugin);

/// Referenced by tests and module crates so the registrations are linked.
pub const REGISTERED: &[&str] = &[
    "string_textfield",
    "string_textarea",
    "boolean_checkbox",
    "entity_reference_autocomplete",
    "datetime_timestamp",
    "datetime_default",
    "datetime_datelist",
    "daterange_default",
    "daterange_datelist",
    "path",
    "language_select",
    "text_textarea",
    "entity_reference_autocomplete_tags",
    "moderation_state_default",
    "number",
    "options_select",
    "options_buttons",
];

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn every_core_widget_is_registered() {
        for id in REGISTERED {
            assert!(widget_definition(id).is_some(), "{id}");
        }
    }
}
