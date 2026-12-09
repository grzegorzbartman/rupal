//! The `comment_default` widget (`CommentWidget`): the commenting status of
//! the host entity (Open, Closed, Hidden) as radios, in a "Comment settings"
//! details of the `advanced` vertical tabs.

use std::borrow::Cow;

use rupal_field::definitions::FieldDefinition;
use rupal_field::widget::{
    FieldWidget, ItemValues, Widget, WidgetBehavior, WidgetDefinition, WidgetEnv,
};
use rupal_php_compat::{PhpArray, Value};
use rupal_plugin::{CreateArgs, CreatePlugin, PluginError, plugin};

use crate::{arr, list};

/// `CommentingStatus::asOptions()`: value, label, description.
const OPTIONS: [(i64, &str, &str); 3] = [
    (
        2,
        "Open",
        "Users with the \"Post comments\" permission can post comments.",
    ),
    (
        1,
        "Closed",
        "Users cannot post comments, but existing comments will be displayed.",
    ),
    (
        0,
        "Hidden",
        "Comments and the comment form are hidden from view.",
    ),
];

fn int(v: Option<&Value>) -> Option<i64> {
    match v? {
        Value::Int(i) => Some(*i),
        Value::String(_) => rupal_typed_data::php::to_string(v?)?.trim().parse().ok(),
        Value::Bool(b) => Some(i64::from(*b)),
        _ => None,
    }
}

/// `$this->fieldDefinition->getDefaultValue($entity)[0]['status']`.
fn default_status(field: &FieldDefinition) -> i64 {
    match field.default_value.get(0) {
        Some(Value::Array(item)) => int(item.get("status")).unwrap_or(2),
        _ => 2,
    }
}

/// `CommentWidget::formElement()` and `massageFormValues()`.
#[derive(Debug)]
pub struct CommentWidgetBehavior;

impl WidgetBehavior for CommentWidgetBehavior {
    fn form_element(
        &self,
        field: &FieldDefinition,
        _settings: &PhpArray,
        items: &[ItemValues],
        delta: usize,
        mut element: PhpArray,
        env: &WidgetEnv,
    ) -> PhpArray {
        let field_default = default_status(field);
        // `$items->status`: the stored item, or the field default of a new
        // entity (`FieldItemList::applyDefaultValue()`).
        let status = items
            .get(delta)
            .and_then(|i| int(i.get("status")))
            .unwrap_or(field_default);
        let mut options = PhpArray::new();
        for (value, label, _) in OPTIONS {
            options.insert(value, rupal_form::php::t(label, &[]));
        }
        let mut radios = arr(&[
            ("#type", Value::str("radios")),
            ("#title", rupal_form::php::t("Comments", &[])),
            ("#title_display", Value::str("invisible")),
            ("#default_value", Value::Int(status)),
            ("#options", Value::Array(options)),
        ]);
        for (value, _, description) in OPTIONS {
            radios.insert(
                value,
                Value::Array(arr(&[(
                    "#description",
                    rupal_form::php::t(description, &[]),
                )])),
            );
        }
        // No comments yet: the "Closed" option makes no sense (unless it is
        // the current value).
        let comment_count = env
            .comment_counts
            .iter()
            .find(|(f, _)| *f == field.name)
            .map_or(0, |(_, n)| *n);
        if comment_count == 0
            && status != 1
            && let Some(Value::Array(closed)) = radios.get_mut(1)
        {
            closed.insert("#access", Value::Bool(false));
        }
        element.insert("status", Value::Array(radios));
        if env.has_advanced {
            element.insert("#title", rupal_form::php::t("Comment settings", &[]));
            let defaults = [
                ("#type", Value::str("details")),
                ("#open", Value::Bool(status != field_default)),
                ("#group", Value::str("advanced")),
                (
                    "#attributes",
                    Value::Array(arr(&[(
                        "class",
                        list(&[&format!(
                            "comment-{}-settings-form",
                            rupal_component::html::get_class(&env.entity_type)
                        )]),
                    )])),
                ),
                (
                    "#attached",
                    Value::Array(arr(&[("library", list(&["comment/drupal.comment"]))])),
                ),
            ];
            for (k, v) in defaults {
                if !element.contains_key(k) {
                    element.insert(k, v);
                }
            }
        }
        element
    }

    /// The statistics properties get their defaults: they are not in the
    /// form.
    fn massage_form_values(&self, values: Value, _env: &WidgetEnv) -> Value {
        let Value::Array(list) = values else {
            return values;
        };
        let mut out = PhpArray::new();
        for (k, v) in list.iter() {
            let mut item = match v {
                Value::Array(a) => a.clone(),
                _ => PhpArray::new(),
            };
            for (key, default) in [
                ("cid", Value::Int(0)),
                ("last_comment_timestamp", Value::Int(0)),
                ("last_comment_name", Value::str("")),
                ("last_comment_uid", Value::Int(0)),
                ("comment_count", Value::Int(0)),
            ] {
                if !item.contains_key(key) {
                    item.insert(key, default);
                }
            }
            out.insert(k.clone(), Value::Array(item));
        }
        Value::Array(out)
    }
}

/// The `comment_default` widget plugin.
#[plugin(FieldWidget, id = "comment_default", module = "comment", definition = WidgetDefinition {
    label: Cow::Borrowed("Comments"),
    field_types: &["comment"],
    multiple_values: false,
    behavior: Some(&CommentWidgetBehavior),
    ..WidgetDefinition::DEFAULT
})]
#[derive(Debug)]
pub struct CommentWidget;

impl CreatePlugin<FieldWidget> for CommentWidget {
    fn create(_args: CreateArgs<'_, FieldWidget>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

impl Widget for CommentWidget {}
