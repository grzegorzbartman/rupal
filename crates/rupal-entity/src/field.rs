//! Configurable fields: a typed field map.
//!
//! Base fields are typed struct fields of the entity. Configurable fields
//! live in a [`FieldMap`]: field name -> list of items, each item a map of
//! property -> [`FieldValue`]. Typed access goes through [`FieldItemType`]:
//! `node.fields.get::<TextLongItem>("body")`.

use std::borrow::Cow;
use std::collections::BTreeMap;

/// An error in field data.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum FieldError {
    /// The field does not exist in the map.
    #[error("field `{0}` is not set")]
    Missing(String),
    /// The property is missing or has the wrong type.
    #[error("field item property `{property}` must be {expected}")]
    Property {
        /// The property name.
        property: String,
        /// The expected type.
        expected: &'static str,
    },
    /// The field type has no column definition in this spike.
    #[error("unknown field type `{0}`")]
    UnknownFieldType(String),
}

/// One stored property value (one column of a dedicated field table).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FieldValue {
    /// SQL NULL.
    Null,
    /// An integer column.
    Int(i64),
    /// A text column.
    Str(String),
    /// A binary column (`blob`), for example PHP-serialized data
    /// (`'serialize' => TRUE` in the field type schema).
    Bytes(Vec<u8>),
}

/// The SQL type of a property column (`FieldItemInterface::schema()`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColumnKind {
    /// Integer.
    Int,
    /// Text (`varchar`, `text`).
    Str,
    /// Binary (`blob`).
    Blob,
}

/// The definition of a field type plugin (Drupal attribute `#[FieldType]`)
/// plus its storage columns. A module registers it with
/// `#[plugin(FieldType, id = "...", definition = ...)]`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FieldTypeDefinition {
    /// `label`
    pub label: Cow<'static, str>,
    /// `description`
    pub description: Cow<'static, str>,
    /// `category` (Drupal default: `general`).
    pub category: &'static str,
    /// `default_widget`
    pub default_widget: Option<&'static str>,
    /// `default_formatter`
    pub default_formatter: Option<&'static str>,
    /// `no_ui`
    pub no_ui: bool,
    /// Property columns (`schema()['columns']`) in schema order.
    pub columns: &'static [(&'static str, ColumnKind)],
    /// `mainPropertyName()`.
    pub main_property: &'static str,
}

impl FieldTypeDefinition {
    /// Defaults of the attribute fields; use with `..FieldTypeDefinition::DEFAULT`.
    pub const DEFAULT: Self = Self {
        label: Cow::Borrowed(""),
        description: Cow::Borrowed(""),
        category: "general",
        default_widget: None,
        default_formatter: None,
        no_ui: false,
        columns: &[],
        main_property: "value",
    };
}

/// The compiled-in field type with this ID, enabled or not. Field storage
/// uses it for the column layout. Code that runs for a site uses the
/// [`crate::plugin::FieldType`] manager of its snapshot instead.
pub fn field_type_definition(field_type: &str) -> Option<&'static FieldTypeDefinition> {
    rupal_plugin::compiled_in::<crate::plugin::FieldType>()
        .find(|r| r.id == field_type)
        .map(|r| &r.definition)
}

/// Property columns of a field type with its default storage settings, from
/// the field type registry ([`crate::field_type::FIELD_TYPES`]), then the
/// compiled-in field type plugins ([`FieldTypeDefinition::columns`]).
///
/// # Errors
///
/// An unknown field type.
pub fn field_type_columns(field_type: &str) -> Result<Vec<(String, ColumnKind)>, FieldError> {
    if let Some(info) = crate::field_type::field_type(field_type) {
        let settings = (info.storage_settings)();
        let columns = (info.columns)(crate::field_type::FieldTypeContext {
            settings: &settings,
            label: None,
        });
        return Ok(columns
            .iter()
            .map(|(k, v)| {
                let name = String::from_utf8_lossy(&k.to_php_string()).into_owned();
                let kind = match v {
                    rupal_php_compat::Value::Array(c) => {
                        match c.get("type").and_then(rupal_php_compat::Value::as_str) {
                            Some("int" | "serial") => ColumnKind::Int,
                            Some("blob") => ColumnKind::Blob,
                            _ => ColumnKind::Str,
                        }
                    }
                    _ => ColumnKind::Str,
                };
                (name, kind)
            })
            .collect());
    }
    match field_type_definition(field_type) {
        Some(def) => Ok(def
            .columns
            .iter()
            .map(|(n, k)| ((*n).to_owned(), *k))
            .collect()),
        None => Err(FieldError::UnknownFieldType(field_type.to_owned())),
    }
}

/// One field item as stored: property name -> value.
pub type RawItem = BTreeMap<String, FieldValue>;

/// Configurable field values of one entity (one language, one revision).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct FieldMap {
    fields: BTreeMap<String, Vec<RawItem>>,
}

impl FieldMap {
    /// Typed items of a field.
    pub fn get<T: FieldItemType>(&self, field: &str) -> Result<Vec<T>, FieldError> {
        self.fields
            .get(field)
            .ok_or_else(|| FieldError::Missing(field.to_owned()))?
            .iter()
            .map(T::from_raw)
            .collect()
    }

    /// Sets typed items of a field.
    pub fn set<T: FieldItemType>(&mut self, field: &str, items: &[T]) {
        self.fields
            .insert(field.to_owned(), items.iter().map(T::to_raw).collect());
    }

    /// Raw items of a field.
    pub fn raw(&self, field: &str) -> Option<&[RawItem]> {
        self.fields.get(field).map(Vec::as_slice)
    }

    /// Sets raw items of a field.
    pub fn set_raw(&mut self, field: &str, items: Vec<RawItem>) {
        self.fields.insert(field.to_owned(), items);
    }

    /// Field names with values.
    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.fields.keys().map(String::as_str)
    }
}

/// A typed field item (one Rust struct for each field type).
pub trait FieldItemType: Sized {
    /// The Drupal field type ID.
    const FIELD_TYPE: &'static str;
    /// Converts a stored item.
    fn from_raw(raw: &RawItem) -> Result<Self, FieldError>;
    /// Converts to a stored item.
    fn to_raw(&self) -> RawItem;
}

fn prop_str(raw: &RawItem, p: &str) -> Result<Option<String>, FieldError> {
    match raw.get(p) {
        None | Some(FieldValue::Null) => Ok(None),
        Some(FieldValue::Str(s)) => Ok(Some(s.clone())),
        Some(FieldValue::Int(_) | FieldValue::Bytes(_)) => Err(FieldError::Property {
            property: p.to_owned(),
            expected: "a string",
        }),
    }
}

fn prop_int(raw: &RawItem, p: &str) -> Result<Option<i64>, FieldError> {
    match raw.get(p) {
        None | Some(FieldValue::Null) => Ok(None),
        Some(FieldValue::Int(n)) => Ok(Some(*n)),
        Some(FieldValue::Str(_) | FieldValue::Bytes(_)) => Err(FieldError::Property {
            property: p.to_owned(),
            expected: "an integer",
        }),
    }
}

fn required<T>(v: Option<T>, p: &str, expected: &'static str) -> Result<T, FieldError> {
    v.ok_or_else(|| FieldError::Property {
        property: p.to_owned(),
        expected,
    })
}

fn opt_str(v: &Option<String>) -> FieldValue {
    v.as_ref()
        .map_or(FieldValue::Null, |s| FieldValue::Str(s.clone()))
}

fn opt_int(v: Option<i64>) -> FieldValue {
    v.map_or(FieldValue::Null, FieldValue::Int)
}

/// `text_long` item: formatted long text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextLongItem {
    /// The text.
    pub value: String,
    /// The text format ID, for example `basic_html`.
    pub format: Option<String>,
}

impl FieldItemType for TextLongItem {
    const FIELD_TYPE: &'static str = "text_long";

    fn from_raw(raw: &RawItem) -> Result<Self, FieldError> {
        Ok(Self {
            value: required(prop_str(raw, "value")?, "value", "a string")?,
            format: prop_str(raw, "format")?,
        })
    }

    fn to_raw(&self) -> RawItem {
        RawItem::from([
            ("value".to_owned(), FieldValue::Str(self.value.clone())),
            ("format".to_owned(), opt_str(&self.format)),
        ])
    }
}

/// `entity_reference` item.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EntityReferenceItem {
    /// The ID of the target entity.
    pub target_id: i64,
}

impl FieldItemType for EntityReferenceItem {
    const FIELD_TYPE: &'static str = "entity_reference";

    fn from_raw(raw: &RawItem) -> Result<Self, FieldError> {
        Ok(Self {
            target_id: required(prop_int(raw, "target_id")?, "target_id", "an integer")?,
        })
    }

    fn to_raw(&self) -> RawItem {
        RawItem::from([("target_id".to_owned(), FieldValue::Int(self.target_id))])
    }
}

/// `image` item.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImageItem {
    /// The file ID.
    pub target_id: i64,
    /// Alternative text.
    pub alt: Option<String>,
    /// Title attribute.
    pub title: Option<String>,
    /// Width in pixels.
    pub width: Option<i64>,
    /// Height in pixels.
    pub height: Option<i64>,
}

impl FieldItemType for ImageItem {
    const FIELD_TYPE: &'static str = "image";

    fn from_raw(raw: &RawItem) -> Result<Self, FieldError> {
        Ok(Self {
            target_id: required(prop_int(raw, "target_id")?, "target_id", "an integer")?,
            alt: prop_str(raw, "alt")?,
            title: prop_str(raw, "title")?,
            width: prop_int(raw, "width")?,
            height: prop_int(raw, "height")?,
        })
    }

    fn to_raw(&self) -> RawItem {
        RawItem::from([
            ("target_id".to_owned(), FieldValue::Int(self.target_id)),
            ("alt".to_owned(), opt_str(&self.alt)),
            ("title".to_owned(), opt_str(&self.title)),
            ("width".to_owned(), opt_int(self.width)),
            ("height".to_owned(), opt_int(self.height)),
        ])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typed_round_trip() {
        let mut map = FieldMap::default();
        let tags = [
            EntityReferenceItem { target_id: 3 },
            EntityReferenceItem { target_id: 2 },
        ];
        map.set("field_tags", &tags);
        assert_eq!(map.get::<EntityReferenceItem>("field_tags").unwrap(), tags);
        // Wrong type: a runtime error, not a compile error (API friction).
        assert!(map.get::<TextLongItem>("field_tags").is_err());
        assert!(map.get::<TextLongItem>("body").is_err());
    }
}
