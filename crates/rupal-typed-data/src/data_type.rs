//! Data types (Drupal `#[DataType]` plugins): the core data types and the
//! casting rules of the primitive ones (`getCastedValue()`, `getString()`).
//!
//! Data types are a registry of [`DataTypeInfo`] items (`inventory`): this
//! crate submits the core types; `rupal-entity` submits `entity:*`,
//! `field_item:*` and `entity_reference`; modules submit their own (`filter`:
//! `filter_format` is in core here because the Entity API needs it).
//! A data type has no instance trait: values are PHP values (see
//! [`crate::TypedData`]), and the type decides the cast and the defaults.

use rupal_php_compat::{PhpArray, Value};

use crate::php;

/// The primitive classes (`PrimitiveInterface` implementations).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrimitiveKind {
    /// `StringData`, also `filter_format`, `resolvable_uri`.
    String,
    /// `IntegerData`.
    Integer,
    /// `FloatData`.
    Float,
    /// `BooleanData`.
    Boolean,
    /// `Uri`.
    Uri,
    /// `Email`.
    Email,
    /// `Timestamp` (an integer).
    Timestamp,
    /// `DateTimeIso8601` (a string).
    DateTimeIso8601,
    /// `DurationIso8601` (a string).
    DurationIso8601,
    /// `TimeSpan` (an integer).
    TimeSpan,
    /// `DecimalData` (a string).
    Decimal,
    /// `BinaryData`.
    Binary,
    /// `Enum`.
    Enum,
}

/// The structure of a data type.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DataTypeKind {
    /// A primitive value.
    Primitive(PrimitiveKind),
    /// A list (`ItemList`, `FieldItemList`).
    List,
    /// Complex data with properties (`Map`, `FieldItem`, `EntityAdapter`).
    Complex,
    /// A data reference (`entity_reference`, `language_reference`).
    Reference,
    /// Any other data (`any`, `language`, `layout_section`).
    Other,
}

/// One data type plugin definition.
#[derive(Debug)]
pub struct DataTypeInfo {
    /// The plugin ID (`string`, `field_item:string`).
    pub id: &'static str,
    /// The module.
    pub provider: &'static str,
    /// The structure.
    pub kind: DataTypeKind,
    /// The `constraints` of the attribute.
    pub constraints: fn() -> PhpArray,
    /// The class implements `OptionsProviderInterface` (adds `AllowedValues`).
    pub options_provider: bool,
    /// `unwrap_for_canonical_representation` (FALSE for entities and fields).
    pub unwrap: bool,
}

inventory::collect!(DataTypeInfo);

fn none() -> PhpArray {
    PhpArray::new()
}

fn email_constraints() -> PhpArray {
    let mut a = PhpArray::new();
    a.insert("Email", Value::Array(PhpArray::new()));
    a
}

macro_rules! core_type {
    ($id:literal, $kind:expr) => {
        core_type!($id, $kind, none, false);
    };
    ($id:literal, $kind:expr, $constraints:expr, $options:expr) => {
        core_type!($id, "core", $kind, $constraints, $options);
    };
    ($id:literal, $provider:literal, $kind:expr, $constraints:expr, $options:expr) => {
        inventory::submit! {
            DataTypeInfo {
                id: $id,
                provider: $provider,
                kind: $kind,
                constraints: $constraints,
                options_provider: $options,
                unwrap: true,
            }
        }
    };
}

use DataTypeKind::{Complex, List, Other, Primitive, Reference};
use PrimitiveKind as P;

core_type!("any", Other);
core_type!("binary", Primitive(P::Binary));
core_type!("boolean", Primitive(P::Boolean));
core_type!("datetime_iso8601", Primitive(P::DateTimeIso8601));
core_type!("decimal", Primitive(P::Decimal));
core_type!("duration_iso8601", Primitive(P::DurationIso8601));
core_type!("email", Primitive(P::Email), email_constraints, false);
core_type!("enum", Primitive(P::Enum));
core_type!("float", Primitive(P::Float));
core_type!("integer", Primitive(P::Integer));
core_type!("language", Other);
core_type!("language_reference", Reference);
core_type!("list", List);
core_type!("map", Complex);
core_type!("string", Primitive(P::String));
core_type!("timespan", Primitive(P::TimeSpan));
core_type!("timestamp", Primitive(P::Timestamp));
core_type!("uri", Primitive(P::Uri));
core_type!("filter_format", "filter", Primitive(P::String), none, true);
core_type!("resolvable_uri", "link", Primitive(P::String), none, false);

/// All registered data types, sorted by ID.
#[must_use]
pub fn data_types() -> Vec<&'static DataTypeInfo> {
    let mut all: Vec<_> = inventory::iter::<DataTypeInfo>.into_iter().collect();
    all.sort_by_key(|t| t.id);
    all
}

/// The data type with this ID.
#[must_use]
pub fn data_type(id: &str) -> Option<&'static DataTypeInfo> {
    inventory::iter::<DataTypeInfo>
        .into_iter()
        .find(|t| t.id == id)
}

/// `getCastedValue()` of a primitive (PHP casts; `getValue()` for binary
/// and enum).
#[must_use]
pub fn cast(kind: PrimitiveKind, value: &Value) -> Value {
    match kind {
        P::String | P::Uri | P::Email | P::DateTimeIso8601 | P::DurationIso8601 => {
            Value::str(&get_string(value))
        }
        P::Integer | P::Timestamp | P::TimeSpan => Value::Int(php::to_int(value)),
        P::Float => Value::Float(php::to_float(value)),
        P::Boolean => Value::Bool(php::to_bool(value)),
        P::Decimal => {
            let s = get_string(value);
            // `$this->getString() ?: '0.0'`: "" and "0" are falsy.
            if s.is_empty() || s == "0" {
                Value::str("0.0")
            } else {
                Value::str(&s)
            }
        }
        P::Binary | P::Enum => value.clone(),
    }
}

/// `TypedData::getString()`: `(string) $this->getValue()`.
#[must_use]
pub fn get_string(value: &Value) -> String {
    php::to_string(value).unwrap_or_default()
}
