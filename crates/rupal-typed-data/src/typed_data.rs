//! Typed data values (`TypedDataInterface`) and the manager
//! (`TypedDataManager::create()`).
//!
//! A [`TypedData`] is a tree that borrows its definitions: a primitive holds
//! the PHP value as set (`getValue()` is the raw value, PHP does not cast on
//! set); a list holds its items; complex data holds its defined properties
//! plus the values of undefined keys (`Map::$values`).

use rupal_php_compat::{PhpArray, Value};

use crate::data_type::{DataTypeKind, cast, data_type, get_string};
use crate::definition::{DataDefinition, DefinitionKind};

/// Field item types whose `isEmpty()` is "main property NULL or `''`"
/// (data type, main property).
const EMPTY_STRING_ITEMS: &[(&str, &str)] = &[
    ("field_item:email", "value"),
    ("field_item:link", "uri"),
    ("field_item:password", "value"),
    ("field_item:string", "value"),
    ("field_item:string_long", "value"),
    ("field_item:text", "value"),
    ("field_item:text_long", "value"),
    ("field_item:text_with_summary", "value"),
    ("field_item:uri", "value"),
    ("field_item:uuid", "value"),
];

/// The name of a typed data node in its parent (`getName()`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Name {
    /// The root.
    Root,
    /// A list delta.
    Delta(usize),
    /// A property name.
    Property(String),
}

impl Name {
    /// The name as a property path element.
    #[must_use]
    pub fn as_path_element(&self) -> String {
        match self {
            Self::Root => String::new(),
            Self::Delta(d) => d.to_string(),
            Self::Property(p) => p.clone(),
        }
    }
}

/// The content of a typed data node.
#[derive(Debug, Clone, PartialEq)]
pub enum Data<'d> {
    /// A primitive or other plain value.
    Value(Value),
    /// List items.
    List(Vec<TypedData<'d>>),
    /// Defined properties, then the values of keys without a definition.
    Complex {
        /// The properties in definition order.
        properties: Vec<TypedData<'d>>,
        /// Values of keys that have no property definition (`Map::$values`).
        extra: PhpArray,
    },
}

/// One typed data node.
#[derive(Debug, Clone, PartialEq)]
pub struct TypedData<'d> {
    /// The definition.
    pub definition: &'d DataDefinition,
    /// The name in the parent.
    pub name: Name,
    /// The content.
    pub data: Data<'d>,
}

/// An error of `TypedDataManager::create()` (PHP `InvalidArgumentException`).
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum TypedDataError {
    /// `ItemList::setValue()` with a non-array value.
    #[error("Cannot set a list with a non-array value.")]
    ListValue,
    /// `Map::setValue()` with a non-array value.
    #[error("Invalid values given. Values must be represented as an associative array.")]
    MapValue,
}

/// `TypedDataManager` (create typed data from a definition and a value).
#[derive(Debug, Clone, Copy, Default)]
pub struct TypedDataManager;

impl TypedDataManager {
    /// `create($definition, $value)`.
    ///
    /// # Errors
    ///
    /// A list or map with a non-array value.
    pub fn create<'d>(
        definition: &'d DataDefinition,
        value: Value,
    ) -> Result<TypedData<'d>, TypedDataError> {
        TypedData::new(definition, Name::Root, value)
    }
}

impl<'d> TypedData<'d> {
    /// Makes a node and sets its value (`setValue()`).
    ///
    /// # Errors
    ///
    /// A list or map with a non-array value.
    pub fn new(
        definition: &'d DataDefinition,
        name: Name,
        value: Value,
    ) -> Result<Self, TypedDataError> {
        let data = match &definition.kind {
            DefinitionKind::Data => Data::Value(value),
            DefinitionKind::List { item } => {
                let mut items = Vec::new();
                match value {
                    Value::Null => {}
                    Value::Array(a) => {
                        for (delta, (_, v)) in a.into_iter().enumerate() {
                            items.push(Self::new(item, Name::Delta(delta), v)?);
                        }
                    }
                    _ => return Err(TypedDataError::ListValue),
                }
                Data::List(items)
            }
            DefinitionKind::Complex { properties, .. } => {
                let mut values = match value {
                    Value::Null => PhpArray::new(),
                    Value::Array(a) => a,
                    _ => return Err(TypedDataError::MapValue),
                };
                let mut props = Vec::with_capacity(properties.len());
                for (pname, pdef) in properties {
                    let v = values.remove(pname.as_str()).unwrap_or(Value::Null);
                    props.push(Self::new(pdef, Name::Property(pname.clone()), v)?);
                }
                Data::Complex {
                    properties: props,
                    extra: values,
                }
            }
        };
        Ok(Self {
            definition,
            name,
            data,
        })
    }

    /// `getValue()`.
    #[must_use]
    pub fn value(&self) -> Value {
        match &self.data {
            Data::Value(v) => v.clone(),
            Data::List(items) => {
                let mut a = PhpArray::new();
                for item in items {
                    a.push(item.value());
                }
                Value::Array(a)
            }
            Data::Complex { properties, extra } => {
                let mut a = PhpArray::new();
                for p in properties {
                    let v = p.value();
                    if !matches!(v, Value::Null) {
                        a.insert(p.name.as_path_element().as_str(), v);
                    }
                }
                for (k, v) in extra.iter() {
                    a.insert(k.clone(), v.clone());
                }
                Value::Array(a)
            }
        }
    }

    /// `getCastedValue()` of a primitive; `getValue()` otherwise.
    #[must_use]
    pub fn casted_value(&self) -> Value {
        match (
            &self.data,
            data_type(&self.definition.data_type).map(|t| t.kind),
        ) {
            (Data::Value(v), Some(DataTypeKind::Primitive(kind))) => cast(kind, v),
            _ => self.value(),
        }
    }

    /// `getString()`.
    #[must_use]
    pub fn string(&self) -> String {
        match &self.data {
            Data::Value(v) => get_string(v),
            _ => String::new(),
        }
    }

    /// `isEmpty()` of lists and complex data (`ItemList`, `Map`); for a
    /// plain value: `getValue() === NULL`.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        match &self.data {
            Data::Value(v) => matches!(v, Value::Null),
            Data::List(items) => items.iter().all(TypedData::is_empty),
            Data::Complex { .. }
                if let Some((_, main)) = EMPTY_STRING_ITEMS
                    .iter()
                    .find(|(t, _)| *t == self.definition.data_type) =>
            {
                // StringItemBase, TextItemBase, EmailItem, UriItem, LinkItem:
                // `$value === NULL || $value === ''`.
                self.get(main).is_none_or(|p| {
                    matches!(&p.data, Data::Value(Value::Null))
                        || matches!(&p.data, Data::Value(Value::String(s)) if s.is_empty())
                })
            }
            Data::Complex { properties, extra } => {
                properties
                    .iter()
                    .all(|p| p.definition.computed || p.is_empty_value())
                    && extra.iter().all(|(_, v)| matches!(v, Value::Null))
            }
        }
    }

    /// `getValue() === NULL` (a complex child counts by its own `isEmpty`).
    fn is_empty_value(&self) -> bool {
        match &self.data {
            Data::Value(v) => matches!(v, Value::Null),
            _ => self.is_empty(),
        }
    }

    /// The children (list items or properties) for validation and iteration.
    #[must_use]
    pub fn children(&self) -> &[TypedData<'d>] {
        match &self.data {
            Data::Value(_) => &[],
            Data::List(items) => items,
            Data::Complex { properties, .. } => properties,
        }
    }

    /// A property by name.
    #[must_use]
    pub fn get(&self, name: &str) -> Option<&TypedData<'d>> {
        match &self.data {
            Data::Complex { properties, .. } => properties
                .iter()
                .find(|p| matches!(&p.name, Name::Property(n) if n == name)),
            _ => None,
        }
    }

    /// A list item by delta.
    #[must_use]
    pub fn item(&self, delta: usize) -> Option<&TypedData<'d>> {
        match &self.data {
            Data::List(items) => items.get(delta),
            _ => None,
        }
    }

    /// True for lists and complex data.
    #[must_use]
    pub fn is_container(&self) -> bool {
        !matches!(self.data, Data::Value(_))
    }

    /// The number of list items (0 for other data).
    #[must_use]
    pub fn count(&self) -> usize {
        match &self.data {
            Data::List(items) => items.len(),
            _ => 0,
        }
    }
}
