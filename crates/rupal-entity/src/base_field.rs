//! Field definitions: `BaseFieldDefinition` (code-defined fields of an
//! entity type) and the storage view that the table mapping uses
//! (`FieldStorageDefinitionInterface`, also for configurable fields).

use rupal_php_compat::{PhpArray, Value};
use rupal_typed_data::DataDefinition;
use rupal_typed_data::php::translate;

use crate::field_type::{self, FieldTypeContext, FieldTypeInfo, field_type};
use crate::php_values::{arr, i, map, s};

/// `FieldStorageDefinitionInterface::CARDINALITY_UNLIMITED`.
pub const CARDINALITY_UNLIMITED: i64 = -1;

/// A base field definition (`BaseFieldDefinition`). Build it like PHP:
/// `BaseFieldDefinition::create("string").label("Title").required(true)`.
#[derive(Debug, Clone, PartialEq)]
pub struct BaseFieldDefinition {
    /// `getName()`.
    pub name: String,
    /// `getType()`.
    pub field_type: &'static str,
    /// `getLabel()`.
    pub label: Option<String>,
    /// `getDescription()`.
    pub description: Option<String>,
    /// `getProvider()`.
    pub provider: &'static str,
    /// `getCardinality()`.
    pub cardinality: i64,
    /// `isRequired()`.
    pub required: bool,
    /// `isTranslatable()`.
    pub translatable: bool,
    /// `isRevisionable()`.
    pub revisionable: bool,
    /// `isReadOnly()`.
    pub read_only: bool,
    /// `isComputed()`.
    pub computed: bool,
    /// `hasCustomStorage()`.
    pub custom_storage: bool,
    /// The settings set with `setSetting()` (merged over the field type
    /// defaults by [`Self::settings`]).
    pub setting_overrides: PhpArray,
    /// `getDefaultValueLiteral()`.
    pub default_value: PhpArray,
    /// `getDefaultValueCallback()`.
    pub default_value_callback: Option<&'static str>,
    /// `addConstraint()` on the field (list level).
    pub constraints: PhpArray,
    /// The item definition's own constraints (`addPropertyConstraints()`
    /// makes `ComplexData`).
    pub item_constraints: PhpArray,
}

impl BaseFieldDefinition {
    /// `BaseFieldDefinition::create($type)`.
    #[must_use]
    pub fn create(field_type: &'static str) -> Self {
        Self {
            name: String::new(),
            field_type,
            label: None,
            description: None,
            provider: "",
            cardinality: 1,
            required: false,
            translatable: false,
            revisionable: false,
            read_only: false,
            computed: false,
            custom_storage: false,
            setting_overrides: PhpArray::new(),
            default_value: PhpArray::new(),
            default_value_callback: None,
            constraints: PhpArray::new(),
            item_constraints: PhpArray::new(),
        }
    }

    /// `setName()`.
    #[must_use]
    pub fn name(mut self, name: &str) -> Self {
        name.clone_into(&mut self.name);
        self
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

    /// `setProvider()`.
    #[must_use]
    pub fn provider(mut self, provider: &'static str) -> Self {
        self.provider = provider;
        self
    }

    /// `setCardinality()`.
    #[must_use]
    pub fn cardinality(mut self, cardinality: i64) -> Self {
        self.cardinality = cardinality;
        self
    }

    /// `setRequired()`.
    #[must_use]
    pub fn required(mut self, v: bool) -> Self {
        self.required = v;
        self
    }

    /// `setTranslatable()`.
    #[must_use]
    pub fn translatable(mut self, v: bool) -> Self {
        self.translatable = v;
        self
    }

    /// `setRevisionable()`.
    #[must_use]
    pub fn revisionable(mut self, v: bool) -> Self {
        self.revisionable = v;
        self
    }

    /// `setReadOnly()`.
    #[must_use]
    pub fn read_only(mut self, v: bool) -> Self {
        self.read_only = v;
        self
    }

    /// `setComputed()`.
    #[must_use]
    pub fn computed(mut self, v: bool) -> Self {
        self.computed = v;
        self
    }

    /// `setCustomStorage()`.
    #[must_use]
    pub fn custom_storage(mut self, v: bool) -> Self {
        self.custom_storage = v;
        self
    }

    /// `setSetting()`.
    #[must_use]
    pub fn setting(mut self, key: &str, value: Value) -> Self {
        self.setting_overrides.insert(key, value);
        self
    }

    /// `setDefaultValue()` (the literal item list).
    #[must_use]
    pub fn default_value(mut self, items: PhpArray) -> Self {
        self.default_value = items;
        self
    }

    /// `setDefaultValueCallback()`.
    #[must_use]
    pub fn default_value_callback(mut self, callback: &'static str) -> Self {
        self.default_value_callback = Some(callback);
        self
    }

    /// `addConstraint()`.
    #[must_use]
    pub fn constraint(mut self, name: &str, options: Value) -> Self {
        self.constraints.insert(name, options);
        self
    }

    /// The item definition's own constraints (`addPropertyConstraints()` and
    /// constraints set on the item definition).
    #[must_use]
    pub fn item_constraint(mut self, name: &str, options: Value) -> Self {
        self.item_constraints.insert(name, options);
        self
    }

    /// The field type.
    #[must_use]
    pub fn type_info(&self) -> Option<&'static FieldTypeInfo> {
        field_type(self.field_type)
    }

    /// `getSettings()`: storage defaults + field defaults, then the
    /// `setSetting()` values (existing keys keep their position).
    #[must_use]
    pub fn settings(&self) -> PhpArray {
        let mut out = PhpArray::new();
        if let Some(t) = self.type_info() {
            for (k, v) in (t.storage_settings)()
                .into_iter()
                .chain((t.field_settings)())
            {
                if !out.contains_key(k.clone()) {
                    out.insert(k, v);
                }
            }
        }
        for (k, v) in self.setting_overrides.iter() {
            out.insert(k.clone(), v.clone());
        }
        out
    }

    /// `isMultiple()`.
    #[must_use]
    pub fn is_multiple(&self) -> bool {
        self.cardinality == CARDINALITY_UNLIMITED || self.cardinality > 1
    }

    /// `getMainPropertyName()`.
    #[must_use]
    pub fn main_property(&self) -> Option<&'static str> {
        self.type_info().and_then(|t| t.main_property)
    }

    /// `getPropertyDefinitions()`.
    #[must_use]
    pub fn property_definitions(&self) -> Vec<(String, DataDefinition)> {
        let settings = self.settings();
        self.type_info().map_or_else(Vec::new, |t| {
            (t.properties)(FieldTypeContext {
                settings: &settings,
                label: self.label.as_deref(),
            })
        })
    }

    /// `getColumns()` (`schema()['columns']`); empty for custom storage.
    #[must_use]
    pub fn columns(&self) -> PhpArray {
        let settings = self.settings();
        self.type_info().map_or_else(PhpArray::new, |t| {
            (t.columns)(FieldTypeContext {
                settings: &settings,
                label: self.label.as_deref(),
            })
        })
    }

    /// The item definition (`FieldItemDataDefinition`, data type
    /// `field_item:<type>`), with the class constraints of the item.
    #[must_use]
    pub fn item_definition(&self) -> DataDefinition {
        let settings = self.settings();
        let ctx = FieldTypeContext {
            settings: &settings,
            label: self.label.as_deref(),
        };
        let mut def = DataDefinition::complex(
            &format!("field_item:{}", self.field_type),
            self.property_definitions(),
        );
        if let Some(t) = self.type_info() {
            if let Some(main) = t.main_property {
                def = def.main_property(main);
            }
            def.class_constraints = (t.item_class_constraints)(ctx);
        }
        // EntityReferenceItem::getConstraints() (also file and image items)
        // removes AllowedValues: ValidReference checks the references.
        if matches!(self.field_type, "entity_reference" | "file" | "image") {
            def.class_removed_constraints = vec!["AllowedValues".to_owned()];
        }
        def.settings = settings;
        def.constraints = self.item_constraints.clone();
        def
    }

    /// The field item list definition (`BaseFieldDefinition` as a
    /// `ListDataDefinition`), with the class constraints of the list
    /// (`Count` for limited cardinality, `ValidReference` for references).
    #[must_use]
    pub fn list_definition(&self) -> DataDefinition {
        let mut def = DataDefinition::list_of(self.item_definition()).required(self.required);
        def.label.clone_from(&self.label);
        def.computed = self.computed;
        def.read_only = self.read_only;
        def.constraints = self.constraints.clone();
        def.class_constraints = self.list_class_constraints();
        def
    }

    fn list_class_constraints(&self) -> Vec<(String, Value)> {
        let mut out = Vec::new();
        if self.cardinality != CARDINALITY_UNLIMITED {
            let mut options = vec![("max", i(self.cardinality))];
            if let Some(label) = self.label.as_deref().filter(|l| !l.is_empty()) {
                let message = translate(
                    "%name: this field cannot hold more than @count values.",
                    &[
                        ("%name", label.to_owned()),
                        ("@count", self.cardinality.to_string()),
                    ],
                    None,
                );
                options.push(("maxMessage", s(&message)));
            }
            out.push(("Count".to_owned(), map(&options)));
        }
        if matches!(self.field_type, "entity_reference" | "image" | "file") {
            out.push(("ValidReference".to_owned(), Value::Array(arr(&[]))));
        }
        out
    }
}

/// The storage view of a field for the table mapping and the SQL storage
/// (`FieldStorageDefinitionInterface`).
#[derive(Debug, Clone, PartialEq)]
pub struct FieldStorage {
    /// The field name.
    pub name: String,
    /// The field type.
    pub field_type: String,
    /// `isBaseField()`.
    pub base_field: bool,
    /// `getCardinality()`.
    pub cardinality: i64,
    /// `hasCustomStorage()`.
    pub custom_storage: bool,
    /// `isRevisionable()`.
    pub revisionable: bool,
    /// `isTranslatable()`.
    pub translatable: bool,
    /// `getUniqueStorageIdentifier()`.
    pub unique_storage_id: String,
    /// `getColumns()`.
    pub columns: PhpArray,
    /// `getSettings()` (storage and field settings merged over the defaults).
    pub settings: PhpArray,
}

impl FieldStorage {
    /// The storage of a base field of `entity_type`.
    #[must_use]
    pub fn from_base_field(entity_type: &str, field: &BaseFieldDefinition) -> Self {
        Self {
            name: field.name.clone(),
            field_type: field.field_type.to_owned(),
            base_field: true,
            cardinality: field.cardinality,
            custom_storage: field.custom_storage,
            revisionable: field.revisionable,
            translatable: field.translatable,
            unique_storage_id: format!("{entity_type}-{}", field.name),
            columns: if field.custom_storage {
                PhpArray::new()
            } else {
                field.columns()
            },
            settings: field.settings(),
        }
    }

    /// The storage of a configurable field (`FieldStorageConfig`):
    /// `settings` are the stored settings; the field type defaults fill the
    /// missing keys (`$this->settings + $defaults`).
    #[must_use]
    pub fn configurable(
        name: &str,
        field_type: &str,
        cardinality: i64,
        settings: &PhpArray,
        unique_storage_id: &str,
    ) -> Self {
        let mut merged = settings.clone();
        let info = field_type::field_type_info(field_type);
        if let Some(t) = info {
            for (k, v) in (t.storage_settings)() {
                if !merged.contains_key(k.clone()) {
                    merged.insert(k, v);
                }
            }
        }
        let columns = info.map_or_else(PhpArray::new, |t| {
            (t.columns)(FieldTypeContext {
                settings: &merged,
                label: None,
            })
        });
        // FieldStorageConfig::getCardinality(): the field type's enforced
        // cardinality wins over the stored one (`layout_section` is
        // unlimited, its storage config says 1).
        let cardinality = info.and_then(|t| t.cardinality).unwrap_or(cardinality);
        Self {
            name: name.to_owned(),
            field_type: field_type.to_owned(),
            base_field: false,
            cardinality,
            custom_storage: false,
            revisionable: true,
            translatable: true,
            unique_storage_id: unique_storage_id.to_owned(),
            columns,
            settings: merged,
        }
    }

    /// `isMultiple()`.
    #[must_use]
    pub fn is_multiple(&self) -> bool {
        self.cardinality == CARDINALITY_UNLIMITED || self.cardinality > 1
    }

    /// The property names of the columns, in schema order.
    #[must_use]
    pub fn column_names(&self) -> Vec<String> {
        self.columns
            .iter()
            .map(|(k, _)| String::from_utf8_lossy(&k.to_php_string()).into_owned())
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn configurable_storage_uses_enforced_cardinality() {
        // The `layout_builder__layout` storage config has `cardinality: 1`;
        // `LayoutSectionItem` enforces unlimited (a node keeps all sections).
        let s = FieldStorage::configurable(
            "layout_builder__layout",
            "layout_section",
            1,
            &PhpArray::new(),
            "node.layout_builder__layout",
        );
        assert_eq!(s.cardinality, CARDINALITY_UNLIMITED);
        let body =
            FieldStorage::configurable("body", "text_long", 1, &PhpArray::new(), "node.body");
        assert_eq!(body.cardinality, 1);
    }
}
