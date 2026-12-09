//! `MediaLibraryWidget` (`media_library_widget`): the field widget of media reference fields.
//!
//! [`MediaLibraryWidgetBehavior::form_element`] is `formElement()`: the
//! `fieldset__media_library_widget` fieldset with the weight toggle, the
//! `selection` container (one `media_library_item__widget` per referenced
//! item: remove button, the item rendered in the `media_library` view mode
//! through the media lazy builder, the hidden target ID and the weight),
//! the hidden `media_library_selection` value, the hidden "Update widget"
//! button and the "Add media" button with its [`MediaLibraryState`]
//! parameters (`#media_library_state`; the hash is computed when the
//! library opens, it needs the private key). `preRenderWidget()` is the
//! `#pre_render` callback [`PRE_RENDER_WIDGET`].

use std::borrow::Cow;

use rupal_field::definitions::FieldDefinition;
use rupal_field::formatter::ENTITY_VIEW_LAZY_BUILDER;
use rupal_field::widget::{
    FieldWidget, ItemValues, Widget, WidgetBehavior, WidgetDefinition, WidgetEnv,
};
use rupal_form::php;
use rupal_php_compat::{ArrayKey, PhpArray, Value};
use rupal_plugin::{CreateArgs, CreatePlugin, PluginError, plugin};

use crate::{arr, list};

/// `MediaLibraryWidget::preRenderWidget()` (`[$this, 'preRenderWidget']`).
pub const PRE_RENDER_WIDGET: &str =
    "Drupal\\media_library\\Plugin\\Field\\FieldWidget\\MediaLibraryWidget::preRenderWidget";
/// The widget class (`#ajax` callbacks are `[class, method]`).
pub const WIDGET_CLASS: &str =
    "Drupal\\media_library\\Plugin\\Field\\FieldWidget\\MediaLibraryWidget";
/// `MediaLibraryWidget::removeItem()`.
pub const REMOVE_ITEM: &str =
    "Drupal\\media_library\\Plugin\\Field\\FieldWidget\\MediaLibraryWidget::removeItem";
/// `MediaLibraryWidget::addItems()`.
pub const ADD_ITEMS: &str =
    "Drupal\\media_library\\Plugin\\Field\\FieldWidget\\MediaLibraryWidget::addItems";
/// `MediaLibraryWidget::validateItems()`.
pub const VALIDATE_ITEMS: &str =
    "Drupal\\media_library\\Plugin\\Field\\FieldWidget\\MediaLibraryWidget::validateItems";
/// `MediaLibraryWidget::validateRequired()`.
pub const VALIDATE_REQUIRED: &str =
    "Drupal\\media_library\\Plugin\\Field\\FieldWidget\\MediaLibraryWidget::validateRequired";

fn text(v: Option<&Value>) -> String {
    v.and_then(rupal_typed_data::php::to_string)
        .unwrap_or_default()
}

/// `getAllowedMediaTypeIdsSorted()` with PHP's keys: the target bundles
/// (or, without them, the `media_type` entity query: ID => ID) when the
/// widget has no `media_types` order, else a list. `all_types` are the
/// media type IDs in ID order.
#[must_use]
pub fn allowed_media_type_ids_sorted(
    settings: &PhpArray,
    field: &FieldDefinition,
    all_types: &[String],
) -> PhpArray {
    let sorted: Vec<String> = match settings.get("media_types") {
        Some(Value::Array(a)) => a.iter().map(|(_, v)| text(Some(v))).collect(),
        _ => Vec::new(),
    };
    let handler = match field.settings.get("handler_settings") {
        Some(Value::Array(h)) => h.clone(),
        _ => PhpArray::new(),
    };
    let allowed: PhpArray = match handler.get("target_bundles") {
        Some(Value::Array(b)) if b.is_empty() => return PhpArray::new(),
        Some(Value::Array(b)) => b.clone(),
        _ => {
            let mut a = PhpArray::new();
            for t in all_types {
                a.insert(t.as_str(), Value::str(t));
            }
            a
        }
    };
    if sorted.is_empty() {
        return allowed;
    }
    let allowed: Vec<String> = allowed.iter().map(|(_, v)| text(Some(v))).collect();
    let mut out: Vec<String> = sorted.clone();
    out.extend(allowed.iter().filter(|a| !sorted.contains(a)).cloned());
    out.retain(|t| allowed.contains(t));
    let mut list = PhpArray::new();
    for t in out {
        list.push(Value::str(&t));
    }
    list
}

/// The parameters of `MediaLibraryState::create()` that the widget knows
/// (`#media_library_state` of the open button): opener ID, allowed types,
/// selected type, remaining slots, opener parameters.
fn state_array(
    allowed: &PhpArray,
    remaining: i64,
    field_widget_id: &str,
    field_name: &str,
    env: &WidgetEnv,
) -> PhpArray {
    let types = allowed.clone();
    let first = allowed
        .iter()
        .next()
        .map(|(_, v)| text(Some(v)))
        .unwrap_or_default();
    let mut opener = arr(&[
        ("field_widget_id", Value::str(field_widget_id)),
        ("entity_type_id", Value::str(&env.entity_type)),
        ("bundle", Value::str(&env.entity_bundle)),
        ("field_name", Value::str(field_name)),
    ]);
    if let (false, Some(id)) = (env.entity_is_new, env.entity_id) {
        opener.insert("entity_id", Value::str(&id.to_string()));
        // `(string) $entity->getRevisionId()` of a revisionable entity type
        // (the form passes it as the `revision_id:<entity type>` label).
        let key = format!("revision_id:{}", env.entity_type);
        if let Some((_, vid)) = env.labels.iter().find(|(k, _)| *k == key) {
            opener.insert("revision_id", Value::str(vid));
        }
    }
    arr(&[
        (
            "media_library_opener_id",
            Value::str("media_library.opener.field_widget"),
        ),
        ("media_library_allowed_types", Value::Array(types)),
        ("media_library_selected_type", Value::str(&first)),
        ("media_library_remaining", Value::Int(remaining)),
        ("media_library_opener_parameters", Value::Array(opener)),
    ])
}

fn ajax(callback: &str, wrapper: Option<&str>, message: Value) -> Value {
    let mut a = arr(&[("callback", php::list(&[WIDGET_CLASS, callback]))]);
    if let Some(w) = wrapper {
        a.insert("wrapper", Value::str(w));
    }
    a.insert(
        "progress",
        Value::Array(arr(&[
            ("type", Value::str("throbber")),
            ("message", message),
        ])),
    );
    Value::Array(a)
}

/// The behaviour of `MediaLibraryWidget`.
#[derive(Debug)]
pub struct MediaLibraryWidgetBehavior;

impl WidgetBehavior for MediaLibraryWidgetBehavior {
    fn default_settings(&self) -> PhpArray {
        arr(&[("media_types", Value::Array(PhpArray::new()))])
    }

    fn form_element(
        &self,
        field: &FieldDefinition,
        settings: &PhpArray,
        items: &[ItemValues],
        _delta: usize,
        mut element: PhpArray,
        env: &WidgetEnv,
    ) -> PhpArray {
        let field_name = field.name.as_str();
        // The entity form's `#parents` are empty: no ID suffix.
        let field_widget_id = field_name.to_owned();
        let wrapper_id = format!("{field_name}-media-library-wrapper");
        let limit = {
            let mut l = PhpArray::new();
            l.push(php::list(&[field_name]));
            Value::Array(l)
        };
        let handler = match field.settings.get("handler_settings") {
            Some(Value::Array(h)) => h.clone(),
            _ => PhpArray::new(),
        };
        let cardinality = field.storage.cardinality;
        let defaults = arr(&[
            ("#type", Value::str("fieldset")),
            ("#cardinality", Value::Int(cardinality)),
            (
                "#target_bundles",
                handler
                    .get("target_bundles")
                    .cloned()
                    .unwrap_or(Value::Array(PhpArray::new())),
            ),
            (
                "#attributes",
                Value::Array(arr(&[
                    ("id", Value::str(&wrapper_id)),
                    ("class", list(&["js-media-library-widget"])),
                ])),
            ),
            ("#pre_render", list(&[PRE_RENDER_WIDGET])),
            (
                "#attached",
                Value::Array(arr(&[("library", list(&["media_library/widget"]))])),
            ),
            ("#theme_wrappers", list(&["fieldset__media_library_widget"])),
        ]);
        for (k, v) in defaults.iter() {
            if !element.contains_key(k.clone()) {
                element.insert(k.clone(), v.clone());
            }
        }
        if field.required {
            element.insert("#element_validate", list(&[VALIDATE_REQUIRED]));
        }
        let all_types = env
            .labels
            .iter()
            .filter_map(|(k, _)| k.strip_prefix("media_type:").map(str::to_owned))
            .collect::<Vec<_>>();
        let allowed = allowed_media_type_ids_sorted(settings, field, &all_types);
        if allowed.is_empty() {
            element.insert(
                "no_types_message",
                Value::Array(arr(&[(
                    "#markup",
                    php::t(
                        "There are no allowed media types configured for this field. Contact the site administrator.",
                        &[],
                    ),
                )])),
            );
            return element;
        }
        let referenced: Vec<(String, String)> = items
            .iter()
            .filter_map(|i| {
                let id = text(i.get("target_id"));
                let label = env
                    .labels
                    .iter()
                    .find(|(k, _)| *k == format!("media:{id}"))
                    .map(|(_, l)| l.clone())?;
                Some((id, label))
            })
            .collect();
        let multiple_items = referenced.len() > 1;
        let mut prefix = PhpArray::new();
        if referenced.is_empty() {
            prefix.insert(
                "empty_selection",
                Value::Array(arr(&[(
                    "#markup",
                    php::t("No media items are selected.", &[]),
                )])),
            );
        } else {
            prefix.insert(
                "weight_toggle",
                Value::Array(arr(&[
                    ("#type", Value::str("html_tag")),
                    ("#tag", Value::str("button")),
                    ("#value", php::t("Show media item weights", &[])),
                    ("#access", Value::Bool(multiple_items)),
                    (
                        "#attributes",
                        Value::Array(arr(&[(
                            "class",
                            list(&["link", "js-media-library-widget-toggle-weight"]),
                        )])),
                    ),
                ])),
            );
        }
        element.insert("#field_prefix", Value::Array(prefix));
        let mut selection = arr(&[
            ("#type", Value::str("container")),
            (
                "#theme_wrappers",
                list(&["container__media_library_widget_selection"]),
            ),
            (
                "#attributes",
                Value::Array(arr(&[("class", list(&["js-media-library-selection"]))])),
            ),
        ]);
        for (delta, (id, label)) in referenced.iter().enumerate() {
            let delta = i64::try_from(delta).unwrap_or(0);
            let mut lazy = PhpArray::new();
            lazy.push(Value::str(ENTITY_VIEW_LAZY_BUILDER));
            lazy.push(php::list(&[
                "media",
                id,
                "media_library",
                &env.entity_langcode,
            ]));
            // The keys of `$view_builder->view()`: a GET finds the cached
            // item (without the form's attributes), a POST renders it.
            let mut cache = rupal_field::formatter::entity_view_cache(
                "media",
                id.parse().unwrap_or(0),
                "media_library",
                env.layout_builder,
            );
            // getBuildDefaults() adds the langcode to the keys of a
            // translated entity; the item renders in the host's language,
            // so the key keeps an `es` form from reusing the `en` item
            // (Rupal's render cache is its own).
            if !env.entity_langcode.is_empty()
                && let Some(Value::Array(keys)) = cache.get_mut("keys")
            {
                keys.push(Value::str(&env.entity_langcode));
            }
            let rendered = arr(&[
                ("#lazy_builder", Value::Array(lazy)),
                ("#cache", Value::Array(cache)),
            ]);
            let item = arr(&[
                ("#theme", Value::str("media_library_item__widget")),
                (
                    "#attributes",
                    Value::Array(arr(&[
                        ("class", list(&["js-media-library-item"])),
                        ("tabindex", Value::str("-1")),
                        ("data-media-library-item-delta", Value::Int(delta)),
                    ])),
                ),
                (
                    "remove_button",
                    Value::Array(arr(&[
                        ("#type", Value::str("submit")),
                        (
                            "#name",
                            Value::str(&format!(
                                "{field_name}-{delta}-media-library-remove-button"
                            )),
                        ),
                        ("#value", php::t("Remove", &[])),
                        ("#media_id", Value::str(id)),
                        (
                            "#attributes",
                            Value::Array(arr(&[(
                                "aria-label",
                                php::t("Remove @label", &[("@label", Value::str(label))]),
                            )])),
                        ),
                        (
                            "#ajax",
                            ajax(
                                "updateWidget",
                                Some(&wrapper_id),
                                php::t("Removing @label.", &[("@label", Value::str(label))]),
                            ),
                        ),
                        ("#submit", list(&[REMOVE_ITEM])),
                        ("#limit_validation_errors", limit.clone()),
                    ])),
                ),
                ("rendered_entity", Value::Array(rendered)),
                (
                    "target_id",
                    Value::Array(arr(&[
                        ("#type", Value::str("hidden")),
                        ("#value", Value::str(id)),
                    ])),
                ),
                (
                    "weight",
                    Value::Array(arr(&[
                        ("#type", Value::str("number")),
                        (
                            "#theme",
                            Value::str("input__number__media_library_item_weight"),
                        ),
                        ("#title", php::t("Weight", &[])),
                        ("#access", Value::Bool(multiple_items)),
                        ("#default_value", Value::Int(delta)),
                        (
                            "#attributes",
                            Value::Array(arr(&[(
                                "class",
                                list(&["js-media-library-item-weight"]),
                            )])),
                        ),
                    ])),
                ),
            ]);
            selection.insert(delta, Value::Array(item));
        }
        element.insert("selection", Value::Array(selection));
        let unlimited = cardinality == -1;
        let count = i64::try_from(referenced.len()).unwrap_or(0);
        let remaining = cardinality - count;
        if !unlimited {
            let message = if remaining > 0 {
                rupal_string_translation::format_plural(
                    remaining as f64,
                    "@count media item remaining.",
                    "@count media items remaining.",
                    "",
                    None,
                )
                .replace("@count", &remaining.to_string())
            } else {
                php::to_str(&php::t(
                    "The maximum number of media items have been selected.",
                    &[],
                ))
            };
            let mut description = text(element.get("#description"));
            if !description.is_empty() {
                description.push_str("<br />");
            }
            description.push_str(&message);
            element.insert("#description", Value::str(&description));
        }
        let remaining = if unlimited { -1 } else { remaining };
        let mut open_attrs = arr(&[("class", list(&["js-media-library-open-button"]))]);
        let mut open = arr(&[
            ("#type", Value::str("button")),
            ("#value", php::t("Add media", &[])),
            (
                "#name",
                Value::str(&format!("{field_name}-media-library-open-button")),
            ),
        ]);
        if !unlimited && remaining == 0 {
            // Built without a selection change: disabled (the rebuild after
            // "Update widget" sets `data-disabled-focus` instead).
            open_attrs.insert(
                "class",
                list(&["js-media-library-open-button", "visually-hidden"]),
            );
            open.insert("#disabled", Value::Bool(true));
        }
        open.insert("#attributes", Value::Array(open_attrs));
        open.insert(
            "#media_library_state",
            Value::Array(state_array(
                &allowed,
                remaining,
                &field_widget_id,
                field_name,
                env,
            )),
        );
        open.insert(
            "#ajax",
            ajax(
                "openMediaLibrary",
                None,
                php::t("Opening media library.", &[]),
            ),
        );
        open.insert("#limit_validation_errors", Value::Array(PhpArray::new()));
        element.insert("open_button", Value::Array(open));
        element.insert(
            "media_library_selection",
            Value::Array(arr(&[
                ("#type", Value::str("hidden")),
                (
                    "#attributes",
                    Value::Array(arr(&[(
                        "data-media-library-widget-value",
                        Value::str(&field_widget_id),
                    )])),
                ),
            ])),
        );
        element.insert(
            "media_library_update_widget",
            Value::Array(arr(&[
                ("#type", Value::str("submit")),
                ("#value", php::t("Update widget", &[])),
                (
                    "#name",
                    Value::str(&format!("{field_name}-media-library-update")),
                ),
                (
                    "#ajax",
                    ajax(
                        "updateWidget",
                        Some(&wrapper_id),
                        php::t("Adding selection.", &[]),
                    ),
                ),
                (
                    "#attributes",
                    Value::Array(arr(&[
                        (
                            "data-media-library-widget-update",
                            Value::str(&field_widget_id),
                        ),
                        ("class", list(&["js-hide"])),
                    ])),
                ),
                ("#validate", list(&[VALIDATE_ITEMS])),
                ("#submit", list(&[ADD_ITEMS])),
                (
                    "#limit_validation_errors",
                    if referenced.is_empty() {
                        Value::Array(PhpArray::new())
                    } else {
                        limit
                    },
                ),
            ])),
        );
        element
    }

    /// `form()`: the items of the field state (set by [`ADD_ITEMS`] and
    /// [`REMOVE_ITEM`] before a rebuild, else submitted) sorted by weight
    /// (`SortArray::sortByWeightElement()`, stable). `Media::loadMultiple()`
    /// of `addItems()`: IDs without a media item are dropped.
    fn rebuild_items(
        &self,
        field: &FieldDefinition,
        field_state: &PhpArray,
        input: Option<&PhpArray>,
        env: &WidgetEnv,
    ) -> Option<Vec<ItemValues>> {
        // The items of the field state, else the submitted selection (the
        // field state of PHP's cached form; the hidden
        // `media_library_selection` value is always posted).
        let items = match (field_state.get("items"), input) {
            (Some(Value::Array(items)), _) => items.clone(),
            (_, Some(input)) => php::arr(input, "selection"),
            _ => return None,
        };
        // `#target_bundles` (validateItems() refuses other types).
        let bundles: Vec<String> = match field.settings.get("handler_settings") {
            Some(Value::Array(h)) => php::arr(h, "target_bundles")
                .iter()
                .map(|(_, v)| php::to_str(v))
                .collect(),
            _ => Vec::new(),
        };
        let label = |key: String| {
            env.labels
                .iter()
                .find(|(k, _)| *k == key)
                .map(|(_, l)| l.clone())
        };
        let mut list: Vec<(f64, usize, String)> = items
            .iter()
            .enumerate()
            .filter_map(|(i, (_, v))| {
                let Value::Array(item) = v else {
                    return None;
                };
                let id = text(item.get("target_id"));
                label(format!("media:{id}"))?;
                let bundle = label(format!("media_bundle:{id}")).unwrap_or_default();
                (bundles.is_empty() || bundles.contains(&bundle))
                    .then(|| (weight(item.get("weight")), i, id))
            })
            .collect();
        list.sort_by(|a, b| {
            a.0.partial_cmp(&b.0)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then(a.1.cmp(&b.1))
        });
        Some(
            list.into_iter()
                .map(|(_, _, id)| arr(&[("target_id", Value::str(&id))]))
                .collect(),
        )
    }

    /// `massageFormValues()`: the `selection` items sorted by weight.
    fn massage_form_values(&self, values: Value, _env: &WidgetEnv) -> Value {
        let Value::Array(values) = values else {
            return Value::Array(PhpArray::new());
        };
        let Some(Value::Array(selection)) = values.get("selection") else {
            return Value::Array(PhpArray::new());
        };
        let mut items: Vec<(f64, usize, Value)> = selection
            .iter()
            .enumerate()
            .map(|(i, (_, v))| {
                let w = match v {
                    Value::Array(a) => a.get("weight").map_or(0.0, |w| {
                        rupal_typed_data::php::to_string(w)
                            .and_then(|s| s.parse::<f64>().ok())
                            .unwrap_or(0.0)
                    }),
                    _ => 0.0,
                };
                (w, i, v.clone())
            })
            .collect();
        // SortArray::sortByWeightElement() with usort (stable since PHP 8).
        items.sort_by(|a, b| {
            a.0.partial_cmp(&b.0)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then(a.1.cmp(&b.1))
        });
        let mut out = PhpArray::new();
        for (_, _, v) in items {
            out.push(v);
        }
        Value::Array(out)
    }
}

/// Plugin `media_library_widget`.
#[plugin(FieldWidget, id = "media_library_widget", module = "media_library", definition = WidgetDefinition {
    label: Cow::Borrowed("Media library"),
    description: Cow::Borrowed("Allows you to select items from the media library."),
    field_types: &["entity_reference"],
    multiple_values: true,
    weight: None,
    class: "Drupal\\media_library\\Plugin\\Field\\FieldWidget\\MediaLibraryWidget",
    behavior: Some(&MediaLibraryWidgetBehavior),
})]
#[derive(Debug)]
pub struct MediaLibraryWidget;

impl CreatePlugin<FieldWidget> for MediaLibraryWidget {
    fn create(_args: CreateArgs<'_, FieldWidget>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

impl Widget for MediaLibraryWidget {}

/// `MediaLibraryWidget::preRenderWidget()`: the open button goes into the
/// fieldset's `#field_suffix`.
///
/// # Errors
///
/// A render array that cannot be converted.
pub fn pre_render_widget(
    el: rupal_render::Element,
) -> Result<rupal_render::Element, rupal_render::RenderError> {
    let mut php = el.to_php();
    if let Some(open) = php.remove("open_button") {
        let mut suffix = match php.get("#field_suffix") {
            Some(Value::Array(a)) => a.clone(),
            _ => PhpArray::new(),
        };
        suffix.insert("open_button", open);
        php.insert("#field_suffix", Value::Array(suffix));
    }
    rupal_render::Element::from_php(&php)
}

fn weight(v: Option<&Value>) -> f64 {
    v.and_then(rupal_typed_data::php::to_string)
        .and_then(|s| s.trim().parse::<f64>().ok())
        .unwrap_or(0.0)
}

/// `getWidgetState()` of a field of an entity form (`#parents` empty).
pub(crate) fn widget_state(state: &rupal_form::FormState, field: &str) -> PhpArray {
    php::arr(
        &php::arr(
            &php::arr(&php::arr(&state.storage, "field_storage"), "#parents"),
            "#fields",
        ),
        field,
    )
}

/// `setWidgetState()` of a field of an entity form.
fn set_widget_state(state: &mut rupal_form::FormState, field: &str, widget_state: PhpArray) {
    let mut storage = php::arr(&state.storage, "field_storage");
    let mut parents = php::arr(&storage, "#parents");
    let mut fields = php::arr(&parents, "#fields");
    fields.insert(field, Value::Array(widget_state));
    parents.insert("#fields", Value::Array(fields));
    storage.insert("#parents", Value::Array(parents));
    state.storage.insert("field_storage", Value::Array(storage));
}

/// The `#parents` of the triggering element.
fn trigger_parents(state: &rupal_form::FormState) -> Vec<String> {
    state
        .triggering_element
        .as_ref()
        .map(|t| php::parents(t).iter().map(php::key_str).collect())
        .unwrap_or_default()
}

/// `NestedArray::getValue($form_state->getUserInput(), $parents)` as an array.
fn input_at(state: &rupal_form::FormState, parents: &[String]) -> PhpArray {
    let mut a = state.input.clone().unwrap_or_default();
    for p in parents {
        a = php::arr(&a, p);
    }
    a
}

/// `NestedArray::setValue($form_state->getUserInput(), $parents, NULL)`.
fn clear_input(state: &mut rupal_form::FormState, parents: &[String]) {
    fn clear(a: &mut PhpArray, parents: &[String]) {
        match parents {
            [] => {}
            [last] => {
                a.insert(last.as_str(), Value::Null);
            }
            [first, rest @ ..] => {
                let mut child = php::arr(a, first);
                clear(&mut child, rest);
                a.insert(first.as_str(), Value::Array(child));
            }
        }
    }
    let mut input = state.input.clone().unwrap_or_default();
    clear(&mut input, parents);
    state.input = Some(input);
}

/// `getFieldState()`: the widget state, its items defaulting to the
/// submitted `selection`.
fn field_state(state: &rupal_form::FormState, element_parents: &[String]) -> PhpArray {
    let field = element_parents.last().cloned().unwrap_or_default();
    let mut ws = widget_state(state, &field);
    if !matches!(ws.get("items"), Some(Value::Array(_))) {
        let selection = php::arr(&input_at(state, element_parents), "selection");
        ws.insert("items", Value::Array(selection));
    }
    ws
}

/// `addItems()`: the IDs of the hidden `media_library_selection` value
/// (numeric ones, each once, `Media::loadMultiple()`) after the items of the
/// field state, with increasing weights; the submitted `selection` is
/// cleared and the form rebuilt. The media items are loaded when the form
/// is rebuilt ([`MediaLibraryWidgetBehavior::rebuild_items`]); the
/// `view` access check of each new item is not ported (an item that does
/// not exist is dropped).
fn add_items(_form: &mut PhpArray, state: &mut rupal_form::FormState) -> rupal_form::Result<()> {
    let parents = trigger_parents(state);
    let element_parents = parents[..parents.len().saturating_sub(1)].to_vec();
    let raw = php::str_of(
        &input_at(state, &element_parents),
        "media_library_selection",
    );
    let mut fs = field_state(state, &element_parents);
    let mut items = php::arr(&fs, "items");
    let mut ids: Vec<String> = Vec::new();
    for id in raw.split(',') {
        let id = id.trim();
        if !id.is_empty() && id.parse::<f64>().is_ok() && !ids.iter().any(|i| i == id) {
            ids.push(id.to_owned());
        }
    }
    if !ids.is_empty() {
        let mut w = items
            .iter()
            .last()
            .and_then(|(_, v)| match v {
                Value::Array(a) => Some(weight(a.get("weight"))),
                _ => None,
            })
            .unwrap_or(0.0);
        for id in ids {
            w += 1.0;
            let weight = if w.fract() == 0.0 {
                #[allow(clippy::cast_possible_truncation)]
                Value::Int(w as i64)
            } else {
                Value::Float(w)
            };
            items.push(Value::Array(arr(&[
                ("target_id", Value::str(&id)),
                ("weight", weight),
            ])));
        }
        fs.insert("items", Value::Array(items));
        if let Some(field) = element_parents.last() {
            set_widget_state(state, field, fs);
        }
    }
    let mut selection = element_parents.clone();
    selection.push("selection".into());
    clear_input(state, &selection);
    state.rebuild = true;
    Ok(())
}

/// `removeItem()`: the submitted `selection` without the item of the
/// button; the weight and ID of the removed item stay in the field state.
fn remove_item(_form: &mut PhpArray, state: &mut rupal_form::FormState) -> rupal_form::Result<()> {
    let parents = trigger_parents(state);
    if parents.len() < 4 {
        return Err(rupal_form::FormError::NotImplemented(
            "media library remove button at an unexpected depth".into(),
        ));
    }
    let selection_parents = parents[..parents.len() - 2].to_vec();
    let element_parents = parents[..parents.len() - 3].to_vec();
    // `$values['selection'][$delta]`: a numeric delta is an integer key.
    let delta = ArrayKey::php(parents[parents.len() - 2].as_bytes());
    clear_input(state, &selection_parents);
    let mut values = state.values.clone();
    for p in &element_parents {
        values = php::arr(&values, p);
    }
    let mut selection = php::arr(&values, "selection");
    let mut fs = field_state(state, &element_parents);
    if let Some(Value::Array(item)) = selection.get(delta.clone()).cloned() {
        fs.insert(
            "removed_item_weight",
            item.get("weight").cloned().unwrap_or(Value::Null),
        );
        let media_id = state
            .triggering_element
            .as_ref()
            .and_then(|t| t.get("#media_id"))
            .cloned()
            .unwrap_or(Value::Null);
        fs.insert("removed_item_id", media_id);
        selection.remove(delta);
        fs.insert("items", Value::Array(selection));
        if let Some(field) = element_parents.last() {
            set_widget_state(state, field, fs);
        }
    }
    state.rebuild = true;
    Ok(())
}

/// `validateItems()`: the cardinality error. The error of an item of a
/// type that is not allowed is not ported: the rebuild drops such items
/// ([`MediaLibraryWidgetBehavior::rebuild_items`]).
fn validate_items(
    form: &mut PhpArray,
    state: &mut rupal_form::FormState,
) -> rupal_form::Result<()> {
    let Some(te) = state.triggering_element.clone() else {
        return Ok(());
    };
    let array_parents: Vec<String> = php::arr(&te, "#array_parents")
        .iter()
        .map(|(_, v)| php::to_str(v))
        .collect();
    let mut element = form.clone();
    for p in &array_parents[..array_parents.len().saturating_sub(1)] {
        element = php::arr(&element, p);
    }
    let parents = trigger_parents(state);
    let element_parents = parents[..parents.len().saturating_sub(1)].to_vec();
    let raw = php::str_of(
        &input_at(state, &element_parents),
        "media_library_selection",
    );
    let mut seen: Vec<&str> = Vec::new();
    for id in raw.split(',').map(str::trim) {
        if !id.is_empty() && id.parse::<f64>().is_ok() && !seen.contains(&id) {
            seen.push(id);
        }
    }
    if seen.is_empty() {
        return Ok(());
    }
    let cardinality = element
        .get("#cardinality")
        .map_or(-1, rupal_typed_data::php::to_int);
    let selected = php::arr(&field_state(state, &element_parents), "items").len() + seen.len();
    if cardinality != -1 && i64::try_from(selected).unwrap_or(i64::MAX) > cardinality {
        #[allow(clippy::cast_precision_loss)]
        let count = cardinality as f64;
        let message = rupal_string_translation::format_plural(
            count,
            "Only @count item can be selected.",
            "Only @count items can be selected.",
            "",
            None,
        )
        .replace("@count", &cardinality.to_string());
        state.set_error(&element, Value::str(&message))?;
    }
    Ok(())
}

/// `validateRequired()`: "@name field is required." when the field state
/// has no items (not for a remove button's submit, nor without access).
fn validate_required(
    element: &PhpArray,
    state: &mut rupal_form::FormState,
) -> rupal_form::Result<()> {
    let removing = state.triggering_element.as_ref().is_some_and(|te| {
        php::arr(te, "#submit")
            .iter()
            .any(|(_, v)| php::to_str(v) == REMOVE_ITEM)
    });
    if removing || matches!(element.get("#access"), Some(Value::Bool(false))) {
        return Ok(());
    }
    let parents: Vec<String> = php::arr(element, "#parents")
        .iter()
        .map(|(_, v)| php::to_str(v))
        .collect();
    let items = php::arr(&field_state(state, &parents), "items");
    if items.is_empty() {
        let title = element.get("#title").cloned().unwrap_or(Value::Null);
        state.set_error(
            element,
            php::t("@name field is required.", &[("@name", title)]),
        )?;
    }
    Ok(())
}

/// The `#validate`/`#submit` handlers of the widget's buttons.
fn register_handlers(callbacks: &mut rupal_form::FormCallbacks) {
    callbacks.handler(ADD_ITEMS, add_items);
    callbacks.handler(REMOVE_ITEM, remove_item);
    callbacks.handler(VALIDATE_ITEMS, validate_items);
    callbacks.element_validate(VALIDATE_REQUIRED, |el, state, _| {
        validate_required(el, state)
    });
}

inventory::submit! {
    rupal_page::form::FormCallbacksRegistration {
        module: "media_library",
        register: register_handlers,
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn item(id: &str, weight: i64) -> Value {
        Value::Array(arr(&[
            ("target_id", Value::str(id)),
            ("weight", Value::Int(weight)),
        ]))
    }

    fn state(input: PhpArray, parents: &[&str]) -> rupal_form::FormState {
        let mut state = rupal_form::FormState::new();
        state.input = Some(arr(&[("field_media", Value::Array(input))]));
        state.triggering_element = Some(arr(&[("#parents", list(parents))]));
        state
    }

    #[test]
    fn add_items_appends_the_new_ids_after_the_selection() {
        let mut selection = PhpArray::new();
        selection.insert(0, item("1", 0));
        let mut s = state(
            arr(&[
                ("selection", Value::Array(selection)),
                ("media_library_selection", Value::str("2,2,x,3")),
            ]),
            &["field_media", "media_library_update_widget"],
        );
        add_items(&mut PhpArray::new(), &mut s).unwrap();
        let items = php::arr(&widget_state(&s, "field_media"), "items");
        let got: Vec<(String, String)> = items
            .iter()
            .map(|(_, v)| match v {
                Value::Array(a) => (php::str_of(a, "target_id"), php::str_of(a, "weight")),
                _ => (String::new(), String::new()),
            })
            .collect();
        assert_eq!(
            got,
            [
                ("1".to_owned(), "0".to_owned()),
                ("2".to_owned(), "1".to_owned()),
                ("3".to_owned(), "2".to_owned())
            ]
        );
        assert!(s.rebuild);
        let input = s.input.clone().unwrap();
        assert_eq!(
            php::arr(&input, "field_media").get("selection"),
            Some(&Value::Null)
        );
    }

    #[test]
    fn remove_item_keeps_the_other_items_and_the_removed_weight() {
        let mut selection = PhpArray::new();
        selection.insert(0, item("1", 0));
        selection.insert(1, item("2", 1));
        let mut s = state(
            arr(&[("selection", Value::Array(selection.clone()))]),
            &["field_media", "selection", "0", "remove_button"],
        );
        s.values = arr(&[(
            "field_media",
            Value::Array(arr(&[("selection", Value::Array(selection))])),
        )]);
        remove_item(&mut PhpArray::new(), &mut s).unwrap();
        let ws = widget_state(&s, "field_media");
        let items = php::arr(&ws, "items");
        assert_eq!(items.len(), 1);
        assert!(items.get(1).is_some());
        assert_eq!(php::str_of(&ws, "removed_item_weight"), "0");
        assert!(s.rebuild);
    }
}
