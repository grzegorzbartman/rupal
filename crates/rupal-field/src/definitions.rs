//! Field definitions of a bundle: base fields (code) merged with the
//! configurable fields of the `field` module (config entities
//! `field.storage.*` and `field.field.*`) and the base field overrides
//! (`core.base_field_override.*`), like
//! `entity_field.manager->getFieldDefinitions($entity_type, $bundle)`.
//!
//! The config entities are read at the boundary ([`FieldConfigSet::from_config`])
//! into typed [`FieldStorageConfig`] and [`FieldConfig`] values; nothing in
//! this module hard-codes a configurable field.

use rupal_entity::base_field::{BaseFieldDefinition, FieldStorage};
use rupal_entity::entity_type::entity_type;
use rupal_entity::field_type::{FieldTypeContext, FieldTypeInfo, field_type};
use rupal_php_compat::{ArrayKey, PhpArray, Value};

/// An error in field config.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum FieldConfigError {
    /// A config object misses a key or has a key of the wrong type.
    #[error("config `{name}`: `{key}` is missing or not {expected}")]
    Invalid {
        /// The config name.
        name: String,
        /// The key.
        key: &'static str,
        /// The expected type.
        expected: &'static str,
    },
    /// The field type is not known (its module is not ported).
    #[error("config `{name}`: unknown field type `{field_type}`")]
    UnknownFieldType {
        /// The config name.
        name: String,
        /// The field type.
        field_type: String,
    },
    /// A field config has no field storage config.
    #[error("config `{0}`: no field storage")]
    MissingStorage(String),
}

fn get<'a>(data: &'a PhpArray, key: &str) -> Option<&'a Value> {
    data.get(key)
}

fn string(name: &str, data: &PhpArray, key: &'static str) -> Result<String, FieldConfigError> {
    get(data, key)
        .and_then(Value::as_str)
        .map(str::to_owned)
        .ok_or_else(|| FieldConfigError::Invalid {
            name: name.to_owned(),
            key,
            expected: "a string",
        })
}

fn opt_string(data: &PhpArray, key: &str) -> Option<String> {
    get(data, key).and_then(Value::as_str).map(str::to_owned)
}

fn boolean(data: &PhpArray, key: &str, default: bool) -> bool {
    get(data, key).map_or(default, rupal_typed_data::php::to_bool)
}

fn array(data: &PhpArray, key: &str) -> PhpArray {
    match get(data, key) {
        Some(Value::Array(a)) => a.clone(),
        _ => PhpArray::new(),
    }
}

/// `$a + $b` of PHP arrays: keys of `b` that `a` does not have are appended.
#[must_use]
pub fn array_union(a: &PhpArray, b: &PhpArray) -> PhpArray {
    let mut out = a.clone();
    for (k, v) in b.iter() {
        if !out.contains_key(k.clone()) {
            out.insert(k.clone(), v.clone());
        }
    }
    out
}

/// A `field.storage.<entity_type>.<field_name>` config entity
/// (`FieldStorageConfig`).
#[derive(Debug, Clone, PartialEq)]
pub struct FieldStorageConfig {
    /// `uuid` (also `getUniqueStorageIdentifier()`).
    pub uuid: String,
    /// `field_name`
    pub field_name: String,
    /// `entity_type`
    pub entity_type: String,
    /// `type`
    pub field_type: &'static FieldTypeInfo,
    /// `module`
    pub module: String,
    /// `settings` as stored.
    pub settings: PhpArray,
    /// `cardinality`
    pub cardinality: i64,
    /// `translatable`
    pub translatable: bool,
    /// `locked`
    pub locked: bool,
    /// `indexes` (custom indexes, merged over the field type indexes).
    pub indexes: PhpArray,
    /// `persist_with_no_fields`
    pub persist_with_no_fields: bool,
    /// `custom_storage`
    pub custom_storage: bool,
}

impl FieldStorageConfig {
    /// Parses stored config data.
    ///
    /// # Errors
    ///
    /// A missing key or an unknown field type.
    pub fn from_config(name: &str, data: &PhpArray) -> Result<Self, FieldConfigError> {
        let type_id = string(name, data, "type")?;
        let info = field_type(&type_id).ok_or_else(|| FieldConfigError::UnknownFieldType {
            name: name.to_owned(),
            field_type: type_id.clone(),
        })?;
        Ok(Self {
            uuid: opt_string(data, "uuid").unwrap_or_default(),
            field_name: string(name, data, "field_name")?,
            entity_type: string(name, data, "entity_type")?,
            field_type: info,
            module: opt_string(data, "module").unwrap_or_else(|| info.provider.to_owned()),
            settings: array(data, "settings"),
            cardinality: get(data, "cardinality")
                .and_then(Value::as_int)
                .unwrap_or(1),
            translatable: boolean(data, "translatable", true),
            locked: boolean(data, "locked", false),
            indexes: array(data, "indexes"),
            persist_with_no_fields: boolean(data, "persist_with_no_fields", false),
            custom_storage: boolean(data, "custom_storage", false),
        })
    }

    /// `getSettings()`: stored settings + the field type's storage defaults.
    #[must_use]
    pub fn settings(&self) -> PhpArray {
        array_union(&self.settings, &(self.field_type.storage_settings)())
    }

    /// `getSchema()`: the field type schema; custom indexes prevail.
    #[must_use]
    pub fn schema(&self) -> PhpArray {
        let settings = self.settings();
        let ctx = FieldTypeContext {
            settings: &settings,
            label: None,
        };
        let mut schema = self.field_type.schema(ctx);
        let type_indexes = match schema.get("indexes") {
            Some(Value::Array(a)) => a.clone(),
            _ => PhpArray::new(),
        };
        schema.insert(
            "indexes",
            Value::Array(array_union(&self.indexes, &type_indexes)),
        );
        schema
    }

    /// `getPropertyNames()`.
    #[must_use]
    pub fn property_names(&self) -> Vec<String> {
        let settings = self.settings();
        (self.field_type.properties)(FieldTypeContext {
            settings: &settings,
            label: None,
        })
        .into_iter()
        .map(|(n, _)| n)
        .collect()
    }

    /// The storage view of the table mapping (`rupal-entity`).
    #[must_use]
    pub fn to_field_storage(&self) -> FieldStorage {
        FieldStorage::configurable(
            &self.field_name,
            self.field_type.id,
            self.cardinality,
            &self.settings,
            &self.uuid,
        )
    }
}

/// A `field.field.<entity_type>.<bundle>.<field_name>` config entity
/// (`FieldConfig`), or a `core.base_field_override.*` (`BaseFieldOverride`):
/// both have the same keys.
#[derive(Debug, Clone, PartialEq)]
pub struct FieldConfig {
    /// `field_name`
    pub field_name: String,
    /// `entity_type`
    pub entity_type: String,
    /// `bundle`
    pub bundle: String,
    /// `label`
    pub label: String,
    /// `description`
    pub description: String,
    /// `required`
    pub required: bool,
    /// `translatable`
    pub translatable: bool,
    /// `default_value`
    pub default_value: PhpArray,
    /// `default_value_callback`
    pub default_value_callback: String,
    /// `settings` as stored.
    pub settings: PhpArray,
    /// `field_type`
    pub field_type: String,
}

impl FieldConfig {
    /// Parses stored config data.
    ///
    /// # Errors
    ///
    /// A missing key.
    pub fn from_config(name: &str, data: &PhpArray) -> Result<Self, FieldConfigError> {
        Ok(Self {
            field_name: string(name, data, "field_name")?,
            entity_type: string(name, data, "entity_type")?,
            bundle: string(name, data, "bundle")?,
            label: opt_string(data, "label").unwrap_or_default(),
            description: opt_string(data, "description").unwrap_or_default(),
            required: boolean(data, "required", false),
            translatable: boolean(data, "translatable", true),
            default_value: array(data, "default_value"),
            default_value_callback: opt_string(data, "default_value_callback").unwrap_or_default(),
            settings: array(data, "settings"),
            field_type: string(name, data, "field_type")?,
        })
    }
}

/// The field config entities of a site.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct FieldConfigSet {
    /// `field.storage.*`, sorted by config name.
    pub storages: Vec<FieldStorageConfig>,
    /// `field.field.*`, sorted by config name.
    pub fields: Vec<FieldConfig>,
    /// `core.base_field_override.*`, sorted by config name.
    pub overrides: Vec<FieldConfig>,
}

impl FieldConfigSet {
    /// Parses config objects (name, data). Other names are ignored.
    ///
    /// # Errors
    ///
    /// An invalid field config object.
    pub fn from_config<'a>(
        objects: impl IntoIterator<Item = (&'a str, &'a PhpArray)>,
    ) -> Result<Self, FieldConfigError> {
        let mut objects: Vec<_> = objects.into_iter().collect();
        objects.sort_by(|a, b| a.0.cmp(b.0));
        let mut set = Self::default();
        for (name, data) in objects {
            if name.starts_with("field.storage.") {
                set.storages
                    .push(FieldStorageConfig::from_config(name, data)?);
            } else if name.starts_with("field.field.") {
                set.fields.push(FieldConfig::from_config(name, data)?);
            } else if name.starts_with("core.base_field_override.") {
                set.overrides.push(FieldConfig::from_config(name, data)?);
            }
        }
        Ok(set)
    }

    /// The storage config of a field.
    #[must_use]
    pub fn storage(&self, entity_type: &str, field_name: &str) -> Option<&FieldStorageConfig> {
        self.storages
            .iter()
            .find(|s| s.entity_type == entity_type && s.field_name == field_name)
    }

    /// `getFieldStorageDefinitions()` of the configurable fields of an entity type.
    #[must_use]
    pub fn storages_of(&self, entity_type: &str) -> Vec<&FieldStorageConfig> {
        self.storages
            .iter()
            .filter(|s| s.entity_type == entity_type)
            .collect()
    }
}

/// What kind of definition a field of a bundle is (the PHP class).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FieldDefinitionKind {
    /// `BaseFieldDefinition`
    BaseField,
    /// `BaseFieldOverride`
    BaseFieldOverride,
    /// `FieldConfig`
    FieldConfig,
}

impl FieldDefinitionKind {
    /// The PHP class name without namespace.
    #[must_use]
    pub fn php_class(self) -> &'static str {
        match self {
            Self::BaseField => "BaseFieldDefinition",
            Self::BaseFieldOverride => "BaseFieldOverride",
            Self::FieldConfig => "FieldConfig",
        }
    }
}

/// The storage side of a field definition
/// (`FieldStorageDefinitionInterface`).
#[derive(Debug, Clone, PartialEq)]
pub struct FieldStorageDefinition {
    /// `getProvider()`
    pub provider: String,
    /// `isBaseField()`
    pub base_field: bool,
    /// `getCardinality()`
    pub cardinality: i64,
    /// `isRevisionable()`
    pub revisionable: bool,
    /// `isTranslatable()`
    pub translatable: bool,
    /// `hasCustomStorage()`
    pub custom_storage: bool,
    /// `getUniqueStorageIdentifier()`
    pub unique_storage_id: String,
    /// `getMainPropertyName()`
    pub main_property: Option<&'static str>,
    /// `getPropertyNames()`
    pub property_names: Vec<String>,
    /// `getSettings()`
    pub settings: PhpArray,
    /// `getSchema()` (`None` with custom storage).
    pub schema: Option<PhpArray>,
}

/// One field of a bundle (`FieldDefinitionInterface`).
#[derive(Debug, Clone, PartialEq)]
pub struct FieldDefinition {
    /// `getName()`
    pub name: String,
    /// The PHP class.
    pub kind: FieldDefinitionKind,
    /// `getType()`
    pub field_type: String,
    /// `getLabel()`
    pub label: Option<String>,
    /// `getDescription()`
    pub description: Option<String>,
    /// `isRequired()`
    pub required: bool,
    /// `isTranslatable()`
    pub translatable: bool,
    /// `isComputed()`
    pub computed: bool,
    /// `isReadOnly()`
    pub read_only: bool,
    /// `getTargetBundle()`
    pub target_bundle: Option<String>,
    /// `getSettings()` (field settings + storage settings).
    pub settings: PhpArray,
    /// `getDefaultValueLiteral()`
    pub default_value: PhpArray,
    /// `getDefaultValueCallback()`
    pub default_value_callback: Option<String>,
    /// The storage definition.
    pub storage: FieldStorageDefinition,
}

fn base_storage(entity_type: &str, f: &BaseFieldDefinition) -> FieldStorageDefinition {
    let settings = f.settings();
    let schema = (!f.custom_storage).then(|| {
        f.type_info().map_or_else(PhpArray::new, |t| {
            t.schema(FieldTypeContext {
                settings: &settings,
                label: f.label.as_deref(),
            })
        })
    });
    FieldStorageDefinition {
        provider: f.provider.to_owned(),
        base_field: true,
        cardinality: f.cardinality,
        revisionable: f.revisionable,
        translatable: f.translatable,
        custom_storage: f.custom_storage,
        unique_storage_id: format!("{entity_type}-{}", f.name),
        main_property: f.main_property(),
        property_names: f
            .property_definitions()
            .into_iter()
            .map(|(n, _)| n)
            .collect(),
        settings: settings.clone(),
        schema,
    }
}

fn base_definition(entity_type: &str, f: &BaseFieldDefinition) -> FieldDefinition {
    FieldDefinition {
        name: f.name.clone(),
        kind: FieldDefinitionKind::BaseField,
        field_type: f.field_type.to_owned(),
        label: f.label.clone(),
        description: f.description.clone(),
        required: f.required,
        translatable: f.translatable,
        computed: f.computed,
        read_only: f.read_only,
        target_bundle: None,
        settings: f.settings(),
        default_value: f.default_value.clone(),
        default_value_callback: f.default_value_callback.map(str::to_owned),
        storage: base_storage(entity_type, f),
    }
}

/// The [`FieldDefinition`] of a base field definition of `entity_type`
/// (a field that a module adds in `hook_entity_base_field_info()`).
#[must_use]
pub fn base_field_definition(entity_type: &str, f: &BaseFieldDefinition) -> FieldDefinition {
    base_definition(entity_type, f)
}

/// `BaseFieldOverride`: the override replaces label, description,
/// required, translatable, default value and callback; settings are
/// merged over the base field settings.
fn apply_override(def: &mut FieldDefinition, o: &FieldConfig) {
    def.kind = FieldDefinitionKind::BaseFieldOverride;
    def.label = Some(o.label.clone());
    def.description = Some(o.description.clone());
    def.required = o.required;
    def.translatable = o.translatable;
    def.default_value = o.default_value.clone();
    def.default_value_callback = Some(o.default_value_callback.clone());
    def.settings = array_union(&o.settings, &def.settings);
    def.target_bundle = Some(o.bundle.clone());
}

/// The definition of a configurable field (`FieldConfig` on its storage).
#[must_use]
pub fn config_definition(f: &FieldConfig, s: &FieldStorageConfig) -> FieldDefinition {
    let storage_settings = s.settings();
    let settings = array_union(&f.settings, &storage_settings);
    FieldDefinition {
        name: f.field_name.clone(),
        kind: FieldDefinitionKind::FieldConfig,
        field_type: f.field_type.clone(),
        label: Some(f.label.clone()),
        description: Some(f.description.clone()),
        required: f.required,
        translatable: f.translatable,
        computed: false,
        read_only: false,
        target_bundle: Some(f.bundle.clone()),
        settings,
        default_value: f.default_value.clone(),
        default_value_callback: Some(f.default_value_callback.clone()),
        storage: FieldStorageDefinition {
            provider: "field".to_owned(),
            base_field: false,
            cardinality: s.cardinality,
            revisionable: true,
            translatable: s.translatable,
            custom_storage: s.custom_storage,
            unique_storage_id: s.uuid.clone(),
            main_property: s.field_type.main_property,
            property_names: s.property_names(),
            settings: storage_settings,
            schema: (!s.custom_storage).then(|| s.schema()),
        },
    }
}

/// `bundleFieldDefinitions()` of the entity classes: `Term` clones `parent`
/// and allows only its own bundle. Bundle fields get the target bundle.
fn bundle_field_definitions(entity_type_id: &str, bundle: &str, fields: &mut [FieldDefinition]) {
    if entity_type_id != "taxonomy_term" {
        return;
    }
    if let Some(parent) = fields.iter_mut().find(|d| d.name == "parent") {
        let mut target_bundles = PhpArray::new();
        target_bundles.insert(bundle, Value::str(bundle));
        let mut handler = PhpArray::new();
        handler.insert("target_bundles", Value::Array(target_bundles));
        parent
            .settings
            .insert("handler_settings", Value::Array(handler.clone()));
        parent
            .storage
            .settings
            .insert("handler_settings", Value::Array(handler));
        parent.target_bundle = Some(bundle.to_owned());
    }
}

/// `entity_field.manager->getFieldDefinitions($entity_type, $bundle)`:
/// the base fields (with the bundle's overrides), then the bundle's
/// configurable fields.
///
/// # Errors
///
/// A field config without its storage config.
pub fn field_definitions(
    entity_type_id: &str,
    bundle: &str,
    config: &FieldConfigSet,
) -> Result<Vec<FieldDefinition>, FieldConfigError> {
    let mut out: Vec<FieldDefinition> = entity_type(entity_type_id)
        .map(|t| {
            t.base_field_definitions()
                .iter()
                .map(|f| base_definition(entity_type_id, f))
                .collect()
        })
        .unwrap_or_default();
    bundle_field_definitions(entity_type_id, bundle, &mut out);
    for o in config
        .overrides
        .iter()
        .filter(|o| o.entity_type == entity_type_id && o.bundle == bundle)
    {
        if let Some(def) = out.iter_mut().find(|d| d.name == o.field_name) {
            apply_override(def, o);
        }
    }
    for f in config
        .fields
        .iter()
        .filter(|f| f.entity_type == entity_type_id && f.bundle == bundle)
    {
        let s = config
            .storage(entity_type_id, &f.field_name)
            .ok_or_else(|| {
                FieldConfigError::MissingStorage(format!(
                    "field.field.{entity_type_id}.{bundle}.{}",
                    f.field_name
                ))
            })?;
        out.push(config_definition(f, s));
    }
    Ok(out)
}

/// The config names a [`FieldConfigSet`] needs.
pub const CONFIG_PREFIXES: &[&str] = &[
    "field.storage.",
    "field.field.",
    "core.base_field_override.",
];

/// A key of a PHP array as text.
#[must_use]
pub fn key_text(k: &ArrayKey) -> String {
    String::from_utf8_lossy(&k.to_php_string()).into_owned()
}
