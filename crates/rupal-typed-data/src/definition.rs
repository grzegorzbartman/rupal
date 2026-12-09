//! Data definitions (`DataDefinition`, `ListDataDefinition`,
//! `MapDataDefinition`, `ComplexDataDefinitionBase`).
//!
//! One Rust struct with a [`DefinitionKind`]: a primitive/plain definition,
//! a list with an item definition, or complex data with ordered property
//! definitions. Constraints are a PHP array (name => options), as in PHP, so
//! the order and the option values stay PHP values.

use rupal_php_compat::{ArrayKey, PhpArray, Value};

use crate::data_type::{DataTypeKind, data_type};

/// What a definition describes.
#[derive(Debug, Clone, PartialEq)]
pub enum DefinitionKind {
    /// `DataDefinition`: a primitive or other non-container data type.
    Data,
    /// `ListDataDefinition`: a list of items.
    List {
        /// The item definition.
        item: Box<DataDefinition>,
    },
    /// `MapDataDefinition` / `ComplexDataDefinitionBase`: named properties.
    Complex {
        /// The property definitions in PHP order.
        properties: Vec<(String, DataDefinition)>,
        /// `getMainPropertyName()`.
        main_property: Option<String>,
    },
}

/// A data definition (`DataDefinitionInterface`).
#[derive(Debug, Clone, PartialEq)]
pub struct DataDefinition {
    /// The data type plugin ID (`string`, `list`, `field_item:string`, ...).
    pub data_type: String,
    /// `getLabel()` (English).
    pub label: Option<String>,
    /// `getDescription()`.
    pub description: Option<String>,
    /// `isRequired()`.
    pub required: bool,
    /// `isReadOnly()`.
    pub read_only: bool,
    /// `isComputed()`.
    pub computed: bool,
    /// `isInternal()`.
    pub internal: bool,
    /// `getSettings()`.
    pub settings: PhpArray,
    /// The constraints set on the definition (`addConstraint()`), without
    /// the defaults of the data type: name => options.
    pub constraints: PhpArray,
    /// Constraints that the data class adds in its own `getConstraints()`
    /// (for example `StringItem` adds `ComplexData` with `Length`), after the
    /// definition constraints. A list: names can repeat.
    pub class_constraints: Vec<(String, Value)>,
    /// Constraint names that the class removes in `getConstraints()` (for
    /// example `EntityReferenceItem` removes `AllowedValues`, because
    /// `ValidReference` checks the references).
    pub class_removed_constraints: Vec<String>,
    /// `DataReferenceTargetDefinition`: required, but `getConstraints()`
    /// adds no `NotNull` (the target can be a new, unsaved entity).
    pub reference_target: bool,
    /// List, complex or plain.
    pub kind: DefinitionKind,
}

impl DataDefinition {
    /// `DataDefinition::create($type)`.
    #[must_use]
    pub fn create(data_type: &str) -> Self {
        Self {
            data_type: data_type.to_owned(),
            label: None,
            description: None,
            required: false,
            read_only: false,
            computed: false,
            internal: false,
            settings: PhpArray::new(),
            constraints: PhpArray::new(),
            class_constraints: Vec::new(),
            class_removed_constraints: Vec::new(),
            reference_target: false,
            kind: DefinitionKind::Data,
        }
    }

    /// `ListDataDefinition::create($item_type)`: a `list` of `item_type`.
    #[must_use]
    pub fn list(item_type: &str) -> Self {
        Self::list_of(Self::create(item_type))
    }

    /// `ListDataDefinition::create()->setItemDefinition($item)`.
    #[must_use]
    pub fn list_of(item: Self) -> Self {
        Self {
            kind: DefinitionKind::List {
                item: Box::new(item),
            },
            ..Self::create("list")
        }
    }

    /// `MapDataDefinition::create()` (data type `map`).
    #[must_use]
    pub fn map() -> Self {
        Self::complex("map", Vec::new())
    }

    /// A complex data definition of a data type with properties.
    #[must_use]
    pub fn complex(data_type: &str, properties: Vec<(String, Self)>) -> Self {
        Self {
            kind: DefinitionKind::Complex {
                properties,
                main_property: None,
            },
            ..Self::create(data_type)
        }
    }

    /// `DataReferenceTargetDefinition::create($type)`.
    #[must_use]
    pub fn reference_target(data_type: &str) -> Self {
        Self {
            reference_target: true,
            ..Self::create(data_type)
        }
    }

    /// `setLabel()`.
    #[must_use]
    pub fn label(mut self, label: &str) -> Self {
        self.label = Some(label.to_owned());
        self
    }

    /// `setDescription()`.
    #[must_use]
    pub fn description(mut self, description: &str) -> Self {
        self.description = Some(description.to_owned());
        self
    }

    /// `setRequired()`.
    #[must_use]
    pub fn required(mut self, required: bool) -> Self {
        self.required = required;
        self
    }

    /// `setReadOnly()`.
    #[must_use]
    pub fn read_only(mut self, read_only: bool) -> Self {
        self.read_only = read_only;
        self
    }

    /// `setComputed()`.
    #[must_use]
    pub fn computed(mut self, computed: bool) -> Self {
        self.computed = computed;
        self
    }

    /// `setInternal()`.
    #[must_use]
    pub fn internal(mut self, internal: bool) -> Self {
        self.internal = internal;
        self
    }

    /// `setSetting()`.
    #[must_use]
    pub fn setting(mut self, key: &str, value: Value) -> Self {
        self.settings.insert(key, value);
        self
    }

    /// `addConstraint($name, $options)`.
    #[must_use]
    pub fn constraint(mut self, name: &str, options: Value) -> Self {
        self.constraints.insert(name, options);
        self
    }

    /// `MapDataDefinition::setPropertyDefinition()`.
    #[must_use]
    pub fn property(mut self, name: &str, definition: Self) -> Self {
        if let DefinitionKind::Complex { properties, .. } = &mut self.kind {
            if let Some(slot) = properties.iter_mut().find(|(n, _)| n == name) {
                slot.1 = definition;
            } else {
                properties.push((name.to_owned(), definition));
            }
        }
        self
    }

    /// `setMainPropertyName()`.
    #[must_use]
    pub fn main_property(mut self, name: &str) -> Self {
        if let DefinitionKind::Complex { main_property, .. } = &mut self.kind {
            *main_property = Some(name.to_owned());
        }
        self
    }

    /// The item definition of a list.
    #[must_use]
    pub fn item_definition(&self) -> Option<&Self> {
        match &self.kind {
            DefinitionKind::List { item } => Some(item),
            _ => None,
        }
    }

    /// The property definitions of complex data.
    #[must_use]
    pub fn property_definitions(&self) -> &[(String, Self)] {
        match &self.kind {
            DefinitionKind::Complex { properties, .. } => properties,
            _ => &[],
        }
    }

    /// One property definition.
    #[must_use]
    pub fn property_definition(&self, name: &str) -> Option<&Self> {
        self.property_definitions()
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, d)| d)
    }

    /// `getConstraints()`: the own constraints, then the defaults of
    /// `TypedDataManager::getDefaultConstraints()` for keys not set
    /// (`PrimitiveType`, the data type's constraints, `NotNull` if required,
    /// `AllowedValues` if the class provides options).
    #[must_use]
    pub fn get_constraints(&self) -> PhpArray {
        let mut out = self.constraints.clone();
        let add = |out: &mut PhpArray, name: &str, options: Value| {
            if !out.contains_key(name) {
                out.insert(name, options);
            }
        };
        let info = data_type(&self.data_type);
        if info.is_some_and(|t| matches!(t.kind, DataTypeKind::Primitive(_))) {
            add(&mut out, "PrimitiveType", Value::Array(PhpArray::new()));
        }
        if let Some(t) = info {
            for (name, options) in (t.constraints)().iter() {
                if let ArrayKey::Str(name) = name {
                    add(&mut out, &String::from_utf8_lossy(name), options.clone());
                }
            }
        }
        if self.required && !self.reference_target {
            add(&mut out, "NotNull", Value::Array(PhpArray::new()));
        }
        if info.is_some_and(|t| t.options_provider) {
            add(&mut out, "AllowedValues", Value::Array(PhpArray::new()));
        }
        out
    }
}
