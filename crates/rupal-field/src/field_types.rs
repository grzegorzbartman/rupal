//! The core field types as `FieldType` plugins.
//!
//! The behavior of each type (settings, properties, schema, constraints) is
//! the field type registry of `rupal-entity` ([`FIELD_TYPES`]), because base
//! field definitions need it too. This module registers one plugin for each
//! type with the module of the PHP item class, so the field type plugin
//! manager of a site lists the types of its enabled modules, like
//! `plugin.manager.field.field_type->getDefinitions()`.
//!
//! `link` and `comment` are registered by their module crates (`LinkItem`,
//! `CommentItem`), not here.

use std::borrow::Cow;

use rupal_entity::field_type::{FIELD_TYPES, FieldTypeDescription, FieldTypeInfo};
use rupal_entity::plugin::{FieldItem, FieldType};
use rupal_entity::{FieldTypeDefinition, FieldValue, RawItem};
use rupal_plugin::{CreateArgs, CreatePlugin, PluginError};

/// The registry entry of a field type, found at compile time.
const fn info(id: &str) -> &'static FieldTypeInfo {
    let mut n = 0;
    while n < FIELD_TYPES.len() {
        if str_eq(FIELD_TYPES[n].id, id) {
            return &FIELD_TYPES[n];
        }
        n += 1;
    }
    // A missing ID is a compile error of the `definition` constant.
    #[allow(clippy::panic)]
    {
        panic!("unknown field type")
    }
}

const fn str_eq(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    if a.len() != b.len() {
        return false;
    }
    let mut n = 0;
    while n < a.len() {
        if a[n] != b[n] {
            return false;
        }
        n += 1;
    }
    true
}

/// The plugin definition of a registry entry.
const fn definition(info: &'static FieldTypeInfo) -> FieldTypeDefinition {
    FieldTypeDefinition {
        label: Cow::Borrowed(info.label),
        description: Cow::Borrowed(match info.description {
            FieldTypeDescription::Text(t) => t,
            FieldTypeDescription::Lines(lines) if !lines.is_empty() => lines[0],
            FieldTypeDescription::Lines(_) | FieldTypeDescription::None => "",
        }),
        category: info.category,
        default_widget: info.default_widget,
        default_formatter: info.default_formatter,
        no_ui: info.no_ui,
        columns: &[],
        main_property: match info.main_property {
            Some(p) => p,
            None => "",
        },
    }
}

/// `isEmpty()` of the item classes, on stored values.
#[must_use]
pub fn item_is_empty(field_type: &str, item: &RawItem) -> bool {
    let main = info_of(field_type).and_then(|t| t.main_property);
    let value = main.and_then(|m| item.get(m));
    let null_or_blank = |v: Option<&FieldValue>| match v {
        None | Some(FieldValue::Null) => true,
        Some(FieldValue::Str(s)) => s.is_empty(),
        Some(FieldValue::Bytes(b)) => b.is_empty(),
        Some(FieldValue::Int(_)) => false,
    };
    match field_type {
        // DateRangeItem: start and end are NULL or ''.
        "daterange" => null_or_blank(value) && null_or_blank(item.get("end_value")),
        // MapItem: no values.
        "map" => item.values().all(|v| *v == FieldValue::Null),
        // PasswordItem: value and existing are NULL.
        "password" => {
            value.is_none_or(|v| *v == FieldValue::Null)
                && item.get("existing").is_none_or(|v| *v == FieldValue::Null)
        }
        // NumericItemBase, ListItemBase, BooleanItem: empty() but not '0'.
        "integer" | "decimal" | "float" | "list_integer" | "list_float" | "list_string" => {
            match value {
                None | Some(FieldValue::Null) => true,
                Some(FieldValue::Int(_)) => false,
                Some(FieldValue::Str(s)) => s.is_empty(),
                Some(FieldValue::Bytes(b)) => b.is_empty(),
            }
        }
        // String-like items: NULL or ''.
        _ => match value {
            None | Some(FieldValue::Null) => true,
            Some(FieldValue::Str(s)) => s.is_empty() && main != Some("target_id"),
            Some(FieldValue::Bytes(b)) => b.is_empty(),
            Some(FieldValue::Int(_)) => false,
        },
    }
}

fn info_of(id: &str) -> Option<&'static FieldTypeInfo> {
    FIELD_TYPES.iter().find(|t| t.id == id)
}

macro_rules! field_type_plugins {
    ($($name:ident: $id:tt => $module:tt;)*) => {
        $(
            #[doc = concat!("The `", $id, "` field type: an item with its stored values.")]
            #[rupal_plugin::plugin(FieldType, id = $id, module = $module, definition = definition(info($id)))]
            #[derive(Debug, Clone, PartialEq)]
            pub struct $name(pub RawItem);

            impl CreatePlugin<FieldType> for $name {
                fn create(args: CreateArgs<'_, FieldType>) -> Result<Self, PluginError> {
                    Ok(Self(args.configuration))
                }
            }

            impl FieldItem for $name {
                fn is_empty(&self) -> bool {
                    item_is_empty($id, &self.0)
                }

                fn to_raw(&self) -> RawItem {
                    self.0.clone()
                }
            }
        )*

        /// The IDs of the field types registered here, with their modules.
        pub const REGISTERED: &[(&str, &str)] = &[$(($id, $module)),*];
    };
}

field_type_plugins! {
    BooleanItem: "boolean" => "core";
    ChangedItem: "changed" => "core";
    CreatedItem: "created" => "core";
    DateRangeItem: "daterange" => "datetime_range";
    DateTimeItem: "datetime" => "datetime";
    DecimalItem: "decimal" => "core";
    EmailItem: "email" => "core";
    EntityReferenceItem: "entity_reference" => "core";
    FileItem: "file" => "file";
    FileUriItem: "file_uri" => "file";
    FloatItem: "float" => "core";
    ImageItem: "image" => "image";
    IntegerItem: "integer" => "core";
    LanguageItem: "language" => "core";
    LayoutSectionItem: "layout_section" => "layout_builder";
    ListFloatItem: "list_float" => "options";
    ListIntegerItem: "list_integer" => "options";
    ListStringItem: "list_string" => "options";
    MapItem: "map" => "core";
    PasswordItem: "password" => "core";
    PathItem: "path" => "path";
    StringItem: "string" => "core";
    StringLongItem: "string_long" => "core";
    TextItem: "text" => "text";
    TextLongItem: "text_long" => "text";
    TimestampItem: "timestamp" => "core";
    UriItem: "uri" => "core";
    UuidItem: "uuid" => "core";
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_registry_type_is_registered_once() {
        for t in FIELD_TYPES {
            let here = REGISTERED.iter().filter(|(id, _)| *id == t.id).count();
            // `link` and `comment` are registered by their module crates.
            let expected = usize::from(t.id != "link" && t.id != "comment");
            assert_eq!(here, expected, "{}", t.id);
            if let Some((_, module)) = REGISTERED.iter().find(|(id, _)| *id == t.id) {
                assert_eq!(*module, t.provider, "{}", t.id);
            }
        }
    }

    #[test]
    fn empty_items() {
        let item = |v: FieldValue| RawItem::from([("value".to_owned(), v)]);
        assert!(item_is_empty("integer", &item(FieldValue::Null)));
        assert!(!item_is_empty("integer", &item(FieldValue::Int(0))));
        assert!(!item_is_empty(
            "list_string",
            &item(FieldValue::Str("0".into()))
        ));
        assert!(item_is_empty(
            "string",
            &item(FieldValue::Str(String::new()))
        ));
        assert!(!item_is_empty("string", &item(FieldValue::Str("0".into()))));
        let range = |a: FieldValue, b: FieldValue| {
            RawItem::from([("value".to_owned(), a), ("end_value".to_owned(), b)])
        };
        assert!(item_is_empty(
            "daterange",
            &range(FieldValue::Null, FieldValue::Str(String::new()))
        ));
        assert!(!item_is_empty(
            "daterange",
            &range(FieldValue::Null, FieldValue::Str("2026-01-01".into()))
        ));
    }
}
