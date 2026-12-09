//! `LinkWidget::formElement()`, `massageFormValues()` and the element
//! validation callbacks (`validateUriElement()`, `validateTitleNoLink()`) of
//! the `link_default` widget in content entity forms (the content block form of `demo_umami`'s banner and footer
//! promo blocks).
//!
//! Not ported: the URL access check of the shown value
//! (`$item->getUrl()->access()` without `link to any page`: the value is
//! always shown) and the default value widget of the field settings form.

use rupal_field::definitions::FieldDefinition;
use rupal_field::widget::{ItemValues, WidgetBehavior, WidgetEnv};
use rupal_form::php::{self, t};
use rupal_php_compat::{PhpArray, Value};

use crate::item::LinkType;
use crate::widget::{
    uri_as_displayable_string_with, user_entered_string_as_uri, validate_uri_element,
};

/// The PHP class of the widget (`static::class` of its callbacks).
pub const CLASS: &str = "Drupal\\link\\Plugin\\Field\\FieldWidget\\LinkWidget";

fn arr(pairs: &[(&str, Value)]) -> PhpArray {
    let mut a = PhpArray::new();
    for (k, v) in pairs {
        a.insert(*k, v.clone());
    }
    a
}

fn int(v: Option<&Value>) -> i64 {
    v.and_then(rupal_typed_data::php::to_string)
        .and_then(|s| s.trim().parse().ok())
        .unwrap_or(0)
}

/// `LinkTitleVisibility`: 0 disabled, 1 optional, 2 required.
const TITLE_DISABLED: i64 = 0;
const TITLE_OPTIONAL: i64 = 1;
const TITLE_REQUIRED: i64 = 2;

/// `LinkWidget` as a [`WidgetBehavior`].
#[derive(Debug)]
pub struct LinkWidgetBehavior;

impl WidgetBehavior for LinkWidgetBehavior {
    fn default_settings(&self) -> PhpArray {
        arr(&[
            ("placeholder_url", Value::str("")),
            ("placeholder_title", Value::str("")),
        ])
    }

    #[allow(clippy::too_many_lines)]
    fn form_element(
        &self,
        field: &FieldDefinition,
        settings: &PhpArray,
        items: &[ItemValues],
        delta: usize,
        mut element: PhpArray,
        env: &WidgetEnv,
    ) -> PhpArray {
        let item = items.get(delta);
        let prop = |k: &str| item.and_then(|i| i.get(k)).map(php::to_str);
        let uri = prop("uri").unwrap_or_default();
        let display_uri = if uri.is_empty() {
            Value::Null
        } else {
            Value::str(&uri_as_displayable_string_with(&uri, |id| {
                env.label("node", id).map(|l| format!("{l} ({id})"))
            }))
        };
        let link_type =
            LinkType(u8::try_from(int(field.settings.get("link_type"))).unwrap_or(0x11));
        let title_setting = int(field.settings.get("title"));
        let required = element
            .get("#required")
            .is_some_and(|r| matches!(r, Value::Bool(true)) || php::to_str(r) == "1");
        let setting = |k: &str| settings.get(k).cloned().unwrap_or_else(|| Value::str(""));
        let mut uri_el = arr(&[
            ("#type", Value::str("url")),
            ("#title", t("URL", &[])),
            ("#placeholder", setting("placeholder_url")),
            ("#default_value", display_uri),
            (
                "#element_validate",
                php::list(&[&format!("{CLASS}::validateUriElement")]),
            ),
            ("#maxlength", Value::Int(2048)),
            ("#required", Value::Bool(required)),
            ("#link_type", Value::Int(i64::from(link_type.0))),
        ]);
        if link_type.allows_internal() {
            uri_el.insert("#type", Value::str("entity_autocomplete"));
            uri_el.insert("#target_type", Value::str("node"));
            uri_el.insert(
                "#attributes",
                Value::Array(arr(&[(
                    "data-autocomplete-first-character-denylist",
                    Value::str("/#?"),
                )])),
            );
            uri_el.insert("#process_default_value", Value::Bool(false));
        }
        let description = if !link_type.allows_external() {
            Some(t(
                "This must be an internal path such as %add-node. You can also start typing the title of a piece of content to select it. Enter %front to link to the front page. Enter %nolink to display link text only. Enter %button to display keyboard-accessible link text only.",
                &[
                    ("%add-node", Value::str("/node/add")),
                    ("%front", Value::str("<front>")),
                    ("%nolink", Value::str("<nolink>")),
                    ("%button", Value::str("<button>")),
                ],
            ))
        } else if link_type.allows_internal() {
            Some(t(
                "Start typing the title of a piece of content to select it. You can also enter an internal path such as %add-node or an external URL such as %url. Enter %front to link to the front page. Enter %nolink to display link text only. Enter %button to display keyboard-accessible link text only.",
                &[
                    ("%front", Value::str("<front>")),
                    ("%add-node", Value::str("/node/add")),
                    ("%url", Value::str("https://example.com")),
                    ("%nolink", Value::str("<nolink>")),
                    ("%button", Value::str("<button>")),
                ],
            ))
        } else {
            Some(t(
                "This must be an external URL such as %url.",
                &[("%url", Value::str("https://example.com"))],
            ))
        };
        if let Some(d) = description {
            uri_el.insert("#description", d);
        }
        // The input name prefix of the field (`$element['#field_parents']`
        // + the field name).
        let mut parents: Vec<String> = match element.get("#field_parents") {
            Some(Value::Array(a)) => a.iter().map(|(_, v)| php::to_str(v)).collect(),
            _ => Vec::new(),
        };
        parents.push(field.name.clone());
        let root = parents.remove(0);
        let selector = if parents.is_empty() {
            root
        } else {
            format!("{root}[{}]", parents.join("]["))
        };
        if title_setting != TITLE_DISABLED && !required {
            uri_el.insert(
                "#states",
                Value::Array(arr(&[(
                    "required",
                    Value::Array(arr(&[(
                        &format!(":input[name=\"{selector}[{delta}][title]\"]"),
                        Value::Array(arr(&[("filled", Value::Bool(true))])),
                    )])),
                )])),
            );
        }
        let mut title_el = arr(&[
            ("#type", Value::str("textfield")),
            ("#title", t("Link text", &[])),
            ("#placeholder", setting("placeholder_title")),
            (
                "#default_value",
                prop("title").map_or(Value::Null, |s| Value::str(&s)),
            ),
            ("#maxlength", Value::Int(255)),
            ("#access", Value::Bool(title_setting != TITLE_DISABLED)),
            (
                "#required",
                Value::Bool(title_setting == TITLE_REQUIRED && required),
            ),
        ]);
        let mut validate = match element.get("#element_validate") {
            Some(Value::Array(a)) => a.clone(),
            _ => PhpArray::new(),
        };
        if title_setting == TITLE_REQUIRED || title_setting == TITLE_OPTIONAL {
            validate.push(Value::str(&format!("{CLASS}::validateTitleNoLink")));
        }
        if title_setting == TITLE_REQUIRED && !required {
            title_el.insert(
                "#states",
                Value::Array(arr(&[(
                    "required",
                    Value::Array(arr(&[(
                        &format!(":input[name=\"{selector}[{delta}][uri]\"]"),
                        Value::Array(arr(&[("filled", Value::Bool(true))])),
                    )])),
                )])),
            );
        }
        if !validate.is_empty() {
            element.insert("#element_validate", Value::Array(validate));
        }
        let attributes = item
            .and_then(|i| i.get("options"))
            .and_then(|o| match o {
                Value::Array(a) => a.get("attributes").cloned(),
                _ => None,
            })
            .filter(|a| matches!(a, Value::Array(x) if !x.is_empty()))
            .unwrap_or_else(|| Value::Array(PhpArray::new()));
        let cardinality_one = field.storage.cardinality == 1;
        if cardinality_one && title_setting == TITLE_DISABLED {
            if let Some(title) = element.get("#title").cloned() {
                uri_el.insert("#title", title);
            }
            let field_description = element
                .get("#description")
                .filter(|d| !php::to_str(d).is_empty())
                .cloned();
            if let Some(field_description) = field_description {
                match uri_el.get("#description").cloned() {
                    None => {
                        uri_el.insert("#description", field_description);
                    }
                    Some(own) => {
                        let mut list = PhpArray::new();
                        list.push(field_description);
                        list.push(own);
                        uri_el.insert(
                            "#description",
                            Value::Array(arr(&[
                                ("#theme", Value::str("item_list")),
                                ("#items", Value::Array(list)),
                            ])),
                        );
                    }
                }
            }
        }
        element.insert("uri", Value::Array(uri_el));
        element.insert("title", Value::Array(title_el));
        element.insert(
            "attributes",
            Value::Array(arr(&[
                ("#type", Value::str("value")),
                ("#value", attributes),
            ])),
        );
        if cardinality_one && title_setting != TITLE_DISABLED && !element.contains_key("#type") {
            element.insert("#type", Value::str("fieldset"));
        }
        element
    }

    /// `massageFormValues()`: the stored URI of each entered value and
    /// `options` (`[]` by default).
    fn massage_form_values(&self, values: Value, _env: &WidgetEnv) -> Value {
        let Value::Array(list) = values else {
            return values;
        };
        let mut out = PhpArray::new();
        for (k, v) in list.iter() {
            let Value::Array(mut item) = v.clone() else {
                out.insert(k.clone(), v.clone());
                continue;
            };
            let entered = item.get("uri").map(php::to_str).unwrap_or_default();
            item.insert("uri", Value::str(&user_entered_string_as_uri(&entered)));
            // `$value += ['options' => []]`; the `map` property is stored as
            // PHP serialize() bytes (`a:0:{}`).
            let options = match item.get("options") {
                Some(Value::Array(a)) => Value::Array(a.clone()),
                _ => Value::Array(PhpArray::new()),
            };
            let bytes = rupal_php_compat::serialize(&options);
            item.insert("options", Value::str(&String::from_utf8_lossy(&bytes)));
            out.insert(k.clone(), Value::Array(item));
        }
        Value::Array(out)
    }
}

/// Registers the element validation callbacks of the widget
/// (`validateUriElement()`, `validateTitleNoLink()`) for an entity form.
pub fn register_callbacks(callbacks: &mut rupal_form::FormCallbacks) {
    callbacks.element_validate(&format!("{CLASS}::validateUriElement"), |el, state, _| {
        let entered = el.get("#value").map(php::to_str).unwrap_or_default();
        let uri = user_entered_string_as_uri(&entered);
        state.set_value_for_element(el, Value::str(&uri));
        let link_type = LinkType(u8::try_from(int(el.get("#link_type"))).unwrap_or(0x11));
        if let Some(message) = validate_uri_element(&entered, link_type) {
            // The message is PHP's TranslatableMarkup with
            // `%link_example`; the helper has it replaced already.
            let source = match link_type {
                LinkType::EXTERNAL => Some(
                    "External links must be a full URL including the protocol, such as %link_example.",
                ),
                LinkType::INTERNAL => None,
                _ => Some(
                    "Enter a content title to select it, or enter an internal path starting with /, ? or #. External links must be a full URL including the protocol, such as %link_example.",
                ),
            };
            let value = match source {
                Some(s) => t(s, &[("%link_example", Value::str("https://example.com"))]),
                None => t(&message, &[]),
            };
            state.set_error(el, value)?;
        }
        Ok(())
    });
    callbacks.element_validate(&format!("{CLASS}::validateTitleNoLink"), |el, state, _| {
        let part = |k: &str| match el.get(k) {
            Some(Value::Array(a)) => a.clone(),
            _ => PhpArray::new(),
        };
        let (uri, title) = (part("uri"), part("title"));
        let value = |a: &PhpArray| a.get("#value").map(php::to_str).unwrap_or_default();
        if value(&uri).is_empty() && !value(&title).is_empty() {
            let label = |a: &PhpArray| a.get("#title").map(php::to_str).unwrap_or_default();
            state.set_error(
                &uri,
                t(
                    "The @uri field is required when the @title field is specified.",
                    &[
                        ("@title", Value::str(&label(&title))),
                        ("@uri", Value::str(&label(&uri))),
                    ],
                ),
            )?;
        }
        Ok(())
    });
}

#[cfg(test)]
#[allow(clippy::panic)]
mod tests {
    use super::*;

    /// PHP's row after the same submit on the demo_umami scratch site:
    /// `internal:/about`, the title, `options` `a:0:{}`.
    #[test]
    fn massage_stores_the_uri_and_serialized_options() {
        let mut item = PhpArray::new();
        item.insert("uri", Value::str("/about"));
        item.insert("title", Value::str("About"));
        item.insert("attributes", Value::Array(PhpArray::new()));
        let mut list = PhpArray::new();
        list.push(Value::Array(item));
        let Value::Array(out) =
            LinkWidgetBehavior.massage_form_values(Value::Array(list), &WidgetEnv::default())
        else {
            panic!("not an array");
        };
        let Some(Value::Array(item)) = out.get(0) else {
            panic!("no item");
        };
        assert_eq!(
            item.get("uri").map(php::to_str).as_deref(),
            Some("internal:/about")
        );
        assert_eq!(
            item.get("options").map(php::to_str).as_deref(),
            Some("a:0:{}")
        );
    }
}
