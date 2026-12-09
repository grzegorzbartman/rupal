//! The "Default value" part of `FieldConfigEditForm`:
//! `FieldItemList::defaultValuesForm()`/`defaultValuesFormValidate()`/
//! `defaultValuesFormSubmit()` with the widget of the field's `default`
//! form display component (else the field type's default widget), and the
//! own forms of `DateTimeFieldItemList` and `DateRangeFieldItemList`
//! ("Default date": current date or a relative date).

use rupal_field::definitions::{FieldConfig, FieldDefinition, FieldStorageConfig};
use rupal_field::widget::{FormDisplayComponent, WidgetEnv, widget_definition, widget_settings};
use rupal_form::FormState;
use rupal_form::php::{self, t as tr};
use rupal_php_compat::{PhpArray, Value};

use crate::{arr, list};

/// `DateTimeFieldItemList::DEFAULT_VALUE_NOW`.
const NOW: &str = "now";
/// `DateTimeFieldItemList::DEFAULT_VALUE_CUSTOM`.
const CUSTOM: &str = "relative";

/// The widget of the default value form: the component, the field
/// definition (not required, without description: `defaultValueWidget()`)
/// and the widget facts.
#[derive(Clone)]
pub struct DefaultWidget {
    /// The form display component (or the field type's default widget).
    pub component: FormDisplayComponent,
    /// The field definition.
    pub field: FieldDefinition,
    /// The widget facts.
    pub env: WidgetEnv,
}

impl std::fmt::Debug for DefaultWidget {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DefaultWidget")
            .field("widget", &self.component.widget)
            .finish_non_exhaustive()
    }
}

/// The field definition of the edit form's field and storage values.
#[must_use]
pub fn definition(field: &PhpArray, storage: &PhpArray) -> Option<FieldDefinition> {
    let f = FieldConfig::from_config("field.field", field).ok()?;
    let s = FieldStorageConfig::from_config("field.storage", storage).ok()?;
    let mut def = rupal_field::definitions::config_definition(&f, &s);
    def.required = false;
    def.description = Some(String::new());
    Some(def)
}

/// `defaultValueWidget()`: the component of the `default` form display
/// (`display` is its config) or the field type's default widget.
#[must_use]
pub fn component(
    display: Option<&PhpArray>,
    field: &FieldDefinition,
) -> Option<FormDisplayComponent> {
    let stored = display
        .map(|d| php::arr(&php::arr(d, "content"), &field.name))
        .filter(|c| !php::str_of(c, "type").is_empty());
    let (widget, settings, weight) = match stored {
        Some(c) => (
            php::str_of(&c, "type"),
            php::arr(&c, "settings"),
            c.get("weight").cloned().unwrap_or(Value::Int(0)),
        ),
        None => (
            rupal_entity::field_type::field_type(&field.field_type)
                .and_then(|t| t.default_widget)?
                .to_owned(),
            PhpArray::new(),
            Value::Int(0),
        ),
    };
    Some(FormDisplayComponent {
        settings: widget_settings(&widget, &settings),
        name: field.name.clone(),
        widget,
        third_party_settings: PhpArray::new(),
        weight,
    })
}

fn is_date(field_type: &str) -> bool {
    matches!(field_type, "datetime" | "daterange")
}

fn first(default: &PhpArray) -> PhpArray {
    match default.iter().next() {
        Some((_, Value::Array(a))) => a.clone(),
        _ => PhpArray::new(),
    }
}

fn date_select(title: &str, description: &str, default: &str) -> Value {
    Value::Array(arr(&[
        ("#type", Value::str("select")),
        ("#title", tr(title, &[])),
        ("#description", tr(description, &[])),
        ("#default_value", Value::str(default)),
        (
            "#options",
            Value::Array(arr(&[
                (NOW, tr("Current date", &[])),
                (CUSTOM, tr("Relative date", &[])),
            ])),
        ),
        ("#empty_value", Value::str("")),
    ]))
}

fn relative_text(id: &str, default: &str) -> Value {
    let mut cond = PhpArray::new();
    cond.insert(
        format!(":input[id=\"{id}\"]").as_str(),
        Value::Array(arr(&[("value", Value::str(CUSTOM))])),
    );
    Value::Array(arr(&[
        ("#type", Value::str("textfield")),
        ("#title", tr("Relative default value", &[])),
        (
            "#description",
            tr(
                "Describe a time by reference to the current day, like '+90 days' (90 days from the day the field is created) or '+1 Saturday' (the next Saturday). See <a href=\"http://php.net/manual/function.strtotime.php\">strtotime</a> for more details.",
                &[],
            ),
        ),
        ("#default_value", Value::str(default)),
        (
            "#states",
            Value::Array(arr(&[("visible", Value::Array(cond))])),
        ),
    ]))
}

/// `DateTimeFieldItemList::defaultValuesForm()` and
/// `DateRangeFieldItemList::defaultValuesForm()`.
fn date_form(field_type: &str, default: &PhpArray) -> PhpArray {
    let item = first(default);
    let text = |k: &str| php::str_of(&item, k);
    let custom = |type_key: &str, key: &str| {
        if text(type_key) == CUSTOM {
            text(key)
        } else {
            String::new()
        }
    };
    let mut el = arr(&[("#parents", list(&["default_value_input"]))]);
    let range = field_type == "daterange";
    el.insert(
        "default_date_type",
        date_select(
            if range {
                "Default start date"
            } else {
                "Default date"
            },
            if range {
                "Set a default value for the start date."
            } else {
                "Set a default value for this date."
            },
            &text("default_date_type"),
        ),
    );
    el.insert(
        "default_date",
        relative_text(
            "edit-default-value-input-default-date-type",
            &custom("default_date_type", "default_date"),
        ),
    );
    if range {
        el.insert(
            "default_end_date_type",
            date_select(
                "Default end date",
                "Set a default value for the end date.",
                &text("default_end_date_type"),
            ),
        );
        el.insert(
            "default_end_date",
            relative_text(
                "edit-default-value-input-default-end-date-type",
                &custom("default_end_date_type", "default_end_date"),
            ),
        );
    }
    el
}

/// `FieldItemList::defaultValuesForm()` (or the date lists' own form): the
/// element before `FieldConfigEditForm::form()` wraps it; `None` for a
/// field without one (`FileFieldItemList`).
#[must_use]
pub fn element(
    widget: Option<&DefaultWidget>,
    field_type: &str,
    default: &PhpArray,
) -> Option<PhpArray> {
    if is_date(field_type) {
        return Some(date_form(field_type, default));
    }
    if matches!(field_type, "file" | "image") {
        return None;
    }
    let mut el = arr(&[("#parents", list(&["default_value_input"]))]);
    let Some(w) = widget else {
        el.insert(
            "#markup",
            tr(
                "No widget available for: %type.",
                &[("%type", Value::str(field_type))],
            ),
        );
        return Some(el);
    };
    let items: Vec<PhpArray> = default
        .iter()
        .filter_map(|(_, v)| match v {
            Value::Array(a) => Some(a.clone()),
            _ => None,
        })
        .collect();
    let built = rupal_field::widget::widget_form(
        &w.component,
        &w.field,
        &items,
        &["default_value_input"],
        &w.env,
    )?;
    el.insert(w.field.name.as_str(), Value::Array(built));
    Some(el)
}

/// `FieldConfigEditForm::hasAnyRequired()`.
#[must_use]
pub fn has_any_required(element: &PhpArray) -> bool {
    element.iter().any(|(k, v)| {
        let k = php::key_str(k);
        if k == "#required" {
            return !rupal_render::markup::php_empty(v);
        }
        !k.starts_with('#') && matches!(v, Value::Array(a) if has_any_required(a))
    })
}

fn input(state: &FormState) -> PhpArray {
    match state.get_value("default_value_input") {
        Some(Value::Array(a)) => a.clone(),
        _ => PhpArray::new(),
    }
}

/// `defaultValuesFormValidate()`: the relative dates of the date lists
/// (`strtotime()`); the other fields are checked by the widget's own
/// element validation.
///
/// # Errors
///
/// A form state error.
pub fn validate(field_type: &str, state: &mut FormState, now: i64) -> rupal_form::Result<()> {
    if !is_date(field_type) {
        return Ok(());
    }
    let values = input(state);
    let range = field_type == "daterange";
    for (type_key, key, message) in [
        (
            "default_date_type",
            "default_date",
            if range {
                "The relative start date value entered is invalid."
            } else {
                "The relative date value entered is invalid."
            },
        ),
        (
            "default_end_date_type",
            "default_end_date",
            "The relative end date value entered is invalid.",
        ),
    ] {
        if !range && type_key == "default_end_date_type" {
            continue;
        }
        if php::str_of(&values, type_key) == CUSTOM {
            let value = php::str_of(&values, key);
            // `@strtotime($value)`: FALSE and 0 are invalid.
            let valid = rupal_component::datetime::strtotime(&value, now).is_some_and(|t| t != 0);
            if !valid {
                state
                    .set_error_by_name(&format!("default_value_input][{key}"), tr(message, &[]))?;
            }
        }
    }
    Ok(())
}

/// `defaultValuesFormSubmit()`: the default value literal.
#[must_use]
pub fn submit(widget: Option<&DefaultWidget>, field_type: &str, state: &FormState) -> PhpArray {
    let values = input(state);
    let mut out = PhpArray::new();
    if is_date(field_type) {
        let text = |k: &str| php::str_of(&values, k);
        let any = !text("default_date_type").is_empty()
            || (field_type == "daterange" && !text("default_end_date_type").is_empty());
        if !any {
            return out;
        }
        let mut item = values.clone();
        for (type_key, key) in [
            ("default_date_type", "default_date"),
            ("default_end_date_type", "default_end_date"),
        ] {
            if text(type_key) == NOW {
                item.insert(key, Value::str(NOW));
            }
        }
        out.push(Value::Array(item));
        return out;
    }
    let Some(w) = widget else {
        return out;
    };
    let Some(behavior) = widget_definition(&w.component.widget).and_then(|d| d.behavior) else {
        return out;
    };
    let Some(value) = values.get(w.field.name.as_str()).cloned() else {
        return out;
    };
    // WidgetBase::extractFormValues(): without the "add more" button, in
    // the order of the `_weight`s.
    let value = match value {
        Value::Array(deltas)
            if !widget_definition(&w.component.widget).is_some_and(|d| d.multiple_values) =>
        {
            let mut sorted: Vec<(i64, Value)> = deltas
                .iter()
                .filter(|(k, _)| php::key_str(k) != "add_more")
                .map(|(_, v)| {
                    let weight = match v {
                        Value::Array(item) => item
                            .get("_weight")
                            .map_or(0, |w| php::to_str(w).trim().parse::<i64>().unwrap_or(0)),
                        _ => 0,
                    };
                    (weight, v.clone())
                })
                .collect();
            sorted.sort_by_key(|(w, _)| *w);
            let mut l = PhpArray::new();
            for (_, v) in sorted {
                l.push(v);
            }
            Value::Array(l)
        }
        other => other,
    };
    let massaged = behavior.massage_field_values(&w.field, value, &w.env);
    let main = rupal_entity::field_type::field_type(field_type)
        .and_then(|t| t.main_property)
        .unwrap_or("value");
    if let Value::Array(deltas) = massaged {
        for (_, item) in deltas.iter() {
            let Value::Array(item) = item else {
                continue;
            };
            let mut clean = PhpArray::new();
            for (k, v) in item.iter() {
                if !php::key_str(k).starts_with('_') {
                    clean.insert(k.clone(), v.clone());
                }
            }
            // ItemList::filterEmptyItems(): `isEmpty()` of the main property.
            let empty = match clean.get(main) {
                None | Some(Value::Null) => true,
                Some(v) => php::to_str(v).is_empty(),
            };
            if !empty {
                out.push(Value::Array(clean));
            }
        }
    }
    out
}

/// The element callbacks of the default value widgets (the options and
/// path widgets' `validateElement`, entity autocomplete selection keys).
pub fn register_callbacks(fctx: &mut rupal_form::FormContext, salt: String) {
    rupal_entity_form::register_selection_settings_key(fctx, salt);
    let mut callbacks = (*fctx.callbacks).clone();
    rupal_entity_form::register_path_widget_validate(&mut callbacks);
    rupal_entity_form::options::register_options_widget_validate(&mut callbacks);
    fctx.callbacks = std::sync::Arc::new(callbacks);
}

/// The [`DefaultWidget`] of the edit form's field: the component of the
/// bundle's `default` form display, the options of an options widget and
/// the text formats of a text widget.
///
/// # Errors
///
/// A database error reading the options of a reference field.
pub async fn load(
    ctx: &rupal_page::PageContext,
    conn: &rupal_database::Connection,
    target: &crate::Target,
    field: &PhpArray,
    storage: &PhpArray,
) -> Result<Option<DefaultWidget>, rupal_page::PageError> {
    let Some(def) = definition(field, storage) else {
        return Ok(None);
    };
    if is_date(&def.field_type) {
        return Ok(None);
    }
    let display_name = format!(
        "core.entity_form_display.{}.{}.default",
        target.entity_type, target.bundle
    );
    let Some(component) = component(ctx.config.get(&display_name), &def) else {
        return Ok(None);
    };
    let display = rupal_field::widget::FormDisplay {
        id: display_name,
        stored: true,
        components: vec![component.clone()],
    };
    let options = rupal_entity_form::options::widget_options(
        conn,
        ctx,
        &display,
        std::slice::from_ref(&def),
        &ctx.request.language.content,
    )
    .await?;
    let env = WidgetEnv {
        options,
        text_formats: rupal_entity_form::text_formats(ctx),
        entity_is_new: true,
        entity_type: target.entity_type.clone(),
        entity_bundle: target.bundle.clone(),
        current_uid: i64::try_from(ctx.account.uid).unwrap_or(0),
        timezone: ctx
            .config
            .string("system.date", &["timezone", "default"])
            .unwrap_or_else(|| "UTC".into()),
        hash_salt: ctx.config.hash_salt.clone(),
        ..WidgetEnv::default()
    };
    Ok(Some(DefaultWidget {
        component,
        field: def,
        env,
    }))
}
