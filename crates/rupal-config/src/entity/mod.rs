//! Config entities: `ConfigEntityType`,
//! `ConfigEntityBase` (data part) and `ConfigEntityStorage`.
//!
//! A config entity is the config object `<config prefix>.<id>`. Its values stay
//! a PHP array: the export list of the entity type
//! (`getPropertiesToExport()`) decides what is saved, the schema cast
//! (`Config::save()`) decides the key order and the types.
//!
//! This crate does not depend on `rupal-entity`: the entity type here only has
//! what the config storage needs (id, provider, prefix, keys, export list).

mod core_types;
mod dependency;

pub use dependency::{ConfigDependencyManager, ConfigEntityDependency, strnatcasecmp};

use crate::factory::{ConfigFactory, ImmutableConfig};
use crate::{ConfigError, Result};
use rupal_php_compat::{ArrayKey, PhpArray, Value};

/// `ConfigEntityStorage::MAX_ID_LENGTH`.
pub const MAX_ID_LENGTH: usize = 166;

/// `ConfigEntityTypeInterface::PREFIX_LENGTH`.
pub const PREFIX_LENGTH: usize = 83;

/// What a `#[ConfigEntityType(...)]` attribute declares (static form, for
/// tables of entity types compiled into the binary).
#[derive(Debug, Clone, Copy)]
pub struct ConfigEntityTypeDef {
    /// Entity type ID.
    pub id: &'static str,
    /// PHP class (metadata).
    pub class: &'static str,
    /// The module (or `core`) that provides the type.
    pub provider: &'static str,
    /// Label.
    pub label: &'static str,
    /// `config_prefix` (default: the ID).
    pub config_prefix: Option<&'static str>,
    /// Declared `entity_keys`, in order.
    pub entity_keys: &'static [(&'static str, &'static str)],
    /// `config_export`: `(None, name)` for a list item, `(Some(property), name)`
    /// for `property => name`.
    pub config_export: &'static [(Option<&'static str>, &'static str)],
    /// Declared `lookup_keys` (`uuid` is added).
    pub lookup_keys: &'static [&'static str],
    /// `static_cache`.
    pub static_cache: bool,
}

/// `ConfigEntityType`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfigEntityType {
    id: String,
    class: String,
    provider: String,
    label: String,
    config_prefix: Option<String>,
    entity_keys: Vec<(String, String)>,
    config_export: Vec<(Option<String>, String)>,
    lookup_keys: Vec<String>,
    static_cache: bool,
}

impl From<&ConfigEntityTypeDef> for ConfigEntityType {
    fn from(d: &ConfigEntityTypeDef) -> Self {
        let mut t = Self::new(d.id, d.provider, d.entity_keys);
        t.class = d.class.to_string();
        t.label = d.label.to_string();
        t.config_prefix = d.config_prefix.map(str::to_string);
        t.config_export = d
            .config_export
            .iter()
            .map(|(k, v)| (k.map(str::to_string), (*v).to_string()))
            .collect();
        t.lookup_keys = d.lookup_keys.iter().map(|k| (*k).to_string()).collect();
        t.lookup_keys.push("uuid".to_string());
        t.static_cache = d.static_cache;
        t
    }
}

impl ConfigEntityType {
    /// A config entity type with its declared entity keys. Like the PHP
    /// constructors, the default keys of `EntityType` and the `uuid` and
    /// `langcode` keys of `ConfigEntityType` are added.
    pub fn new(id: &str, provider: &str, entity_keys: &[(&str, &str)]) -> Self {
        let mut keys: Vec<(String, String)> = Vec::new();
        let mut put = |k: &str, v: &str, overwrite: bool| {
            if let Some(slot) = keys.iter_mut().find(|(n, _)| n == k) {
                if overwrite {
                    slot.1 = v.to_string();
                }
            } else {
                keys.push((k.to_string(), v.to_string()));
            }
        };
        for (k, v) in entity_keys {
            put(k, v, true);
        }
        for (k, v) in [
            ("revision", ""),
            ("bundle", ""),
            ("langcode", ""),
            ("default_langcode", "default_langcode"),
            (
                "revision_translation_affected",
                "revision_translation_affected",
            ),
        ] {
            put(k, v, false);
        }
        put("uuid", "uuid", true);
        put("langcode", "langcode", true);
        Self {
            id: id.to_string(),
            class: String::new(),
            provider: provider.to_string(),
            label: String::new(),
            config_prefix: None,
            entity_keys: keys,
            config_export: Vec::new(),
            lookup_keys: vec!["uuid".to_string()],
            static_cache: false,
        }
    }

    /// Sets `config_prefix`.
    pub fn with_config_prefix(mut self, prefix: &str) -> Self {
        self.config_prefix = Some(prefix.to_string());
        self
    }

    /// Sets `config_export` (list items: `(None, name)`).
    pub fn with_config_export(mut self, export: &[(Option<&str>, &str)]) -> Self {
        self.config_export = export
            .iter()
            .map(|(k, v)| (k.map(str::to_string), (*v).to_string()))
            .collect();
        self
    }

    /// Entity type ID.
    pub fn id(&self) -> &str {
        &self.id
    }

    /// PHP class name.
    pub fn class(&self) -> &str {
        &self.class
    }

    /// Provider (module name or `core`).
    pub fn provider(&self) -> &str {
        &self.provider
    }

    /// Label.
    pub fn label(&self) -> &str {
        &self.label
    }

    /// The declared `config_prefix`.
    pub fn declared_config_prefix(&self) -> Option<&str> {
        self.config_prefix.as_deref()
    }

    /// `getConfigPrefix()`: `<provider>.<config_prefix or id>`.
    pub fn config_prefix(&self) -> Result<String> {
        let prefix = format!(
            "{}.{}",
            self.provider,
            self.config_prefix.as_deref().unwrap_or(&self.id)
        );
        if prefix.len() > PREFIX_LENGTH {
            return Err(ConfigError::Invalid {
                name: prefix.clone(),
                reason: format!(
                    "The configuration file name prefix {prefix} exceeds the maximum character limit of {PREFIX_LENGTH}"
                ),
            });
        }
        Ok(prefix)
    }

    /// `getKeys()`.
    pub fn keys(&self) -> &[(String, String)] {
        &self.entity_keys
    }

    /// `getKey($key)`: `None` for a missing or empty key (PHP `FALSE`).
    pub fn key(&self, key: &str) -> Option<&str> {
        self.entity_keys
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.as_str())
            .filter(|v| !v.is_empty())
    }

    /// The `config_export` list as declared.
    pub fn config_export(&self) -> &[(Option<String>, String)] {
        &self.config_export
    }

    /// `getLookupKeys()`.
    pub fn lookup_keys(&self) -> &[String] {
        &self.lookup_keys
    }

    /// `isStaticallyCacheable()`.
    pub fn static_cache(&self) -> bool {
        self.static_cache
    }

    /// `getPropertiesToExport()`: `(property, export name)` pairs; the default
    /// properties first. `None` when `config_export` is empty (PHP `NULL`).
    pub fn properties_to_export(&self) -> Option<Vec<(String, String)>> {
        if self.config_export.is_empty() {
            return None;
        }
        let mut out: Vec<(String, String)> = [
            "uuid",
            "langcode",
            "status",
            "dependencies",
            "third_party_settings",
            "_core",
        ]
        .iter()
        .map(|p| ((*p).to_string(), (*p).to_string()))
        .collect();
        for (property, name) in &self.config_export {
            let property = property.clone().unwrap_or_else(|| name.clone());
            if let Some(slot) = out.iter_mut().find(|(p, _)| *p == property) {
                slot.1 = name.clone();
            } else {
                out.push((property, name.clone()));
            }
        }
        Some(out)
    }
}

/// The 27 config entity types of Drupal core (definition level).
pub fn core_config_entity_types() -> Vec<ConfigEntityType> {
    core_types::CORE_TYPES
        .iter()
        .map(ConfigEntityType::from)
        .collect()
}

/// A config entity type of core by ID.
pub fn core_config_entity_type(id: &str) -> Option<ConfigEntityType> {
    core_types::CORE_TYPES
        .iter()
        .find(|d| d.id == id)
        .map(ConfigEntityType::from)
}

/// A config entity (`ConfigEntityBase`): its property values.
#[derive(Debug, Clone, PartialEq)]
pub struct ConfigEntity {
    entity_type: String,
    values: PhpArray,
    original_id: Option<String>,
}

/// PHP `empty()` of a value.
fn php_empty(v: Option<&Value>) -> bool {
    match v {
        None | Some(Value::Null) => true,
        Some(Value::Bool(b)) => !b,
        Some(Value::Int(i)) => *i == 0,
        Some(Value::Float(f)) => *f == 0.0,
        Some(Value::String(s)) => s.is_empty() || s.as_slice() == b"0",
        Some(Value::Array(a)) => a.is_empty(),
        Some(_) => false,
    }
}

fn text(v: &Value) -> Option<String> {
    match v {
        Value::String(s) => Some(String::from_utf8_lossy(s).into_owned()),
        Value::Int(i) => Some(i.to_string()),
        _ => None,
    }
}

impl ConfigEntity {
    /// An entity from stored values (`mapFromStorageRecords()`); not new.
    pub fn from_values(entity_type: &ConfigEntityType, values: PhpArray) -> Self {
        let mut e = Self {
            entity_type: entity_type.id().to_string(),
            values,
            original_id: None,
        };
        e.original_id = e.id(entity_type);
        e
    }

    /// `create($values)`: a new entity. Adds a UUID when there is none and the
    /// `ConfigEntityBase` defaults (`status: true`, `langcode`, empty
    /// `dependencies`). Defaults of entity type classes are not known here.
    pub fn create(entity_type: &ConfigEntityType, mut values: PhpArray, langcode: &str) -> Self {
        if php_empty(values.get("uuid")) {
            values.insert("uuid", Value::str(&rupal_component::uuid::generate()));
        }
        if !values.contains_key("langcode") {
            values.insert("langcode", Value::str(langcode));
        }
        if !values.contains_key("status") {
            values.insert("status", Value::Bool(true));
        }
        if !values.contains_key("dependencies") {
            values.insert("dependencies", Value::Array(PhpArray::new()));
        }
        Self {
            entity_type: entity_type.id().to_string(),
            values,
            original_id: None,
        }
    }

    /// The entity type ID.
    pub fn entity_type_id(&self) -> &str {
        &self.entity_type
    }

    /// `isNew()`: not loaded from (or saved to) the storage.
    pub fn is_new(&self) -> bool {
        self.original_id.is_none()
    }

    /// `id()`: the value of the `id` entity key.
    pub fn id(&self, entity_type: &ConfigEntityType) -> Option<String> {
        let key = entity_type.key("id")?;
        self.values
            .get(ArrayKey::php(key.as_bytes()))
            .and_then(text)
    }

    /// The ID at load (`getOriginalId()`).
    pub fn original_id(&self) -> Option<&str> {
        self.original_id.as_deref()
    }

    /// `uuid()`.
    pub fn uuid(&self) -> Option<String> {
        self.values.get("uuid").and_then(text)
    }

    /// `status()`.
    pub fn status(&self) -> bool {
        !php_empty(self.values.get("status"))
    }

    /// `get($property)`.
    pub fn get(&self, property: &str) -> Option<&Value> {
        self.values.get(ArrayKey::php(property.as_bytes()))
    }

    /// `set($property, $value)`.
    pub fn set(&mut self, property: &str, value: Value) -> &mut Self {
        self.values
            .insert(ArrayKey::php(property.as_bytes()), value);
        self
    }

    /// All values.
    pub fn values(&self) -> &PhpArray {
        &self.values
    }

    /// `getConfigDependencyName()`: `<prefix>.<id>`.
    pub fn config_dependency_name(&self, entity_type: &ConfigEntityType) -> Result<String> {
        Ok(format!(
            "{}.{}",
            entity_type.config_prefix()?,
            self.id(entity_type).unwrap_or_default()
        ))
    }

    /// `getDependencies()`.
    pub fn dependencies(&self) -> PhpArray {
        match self.values.get("dependencies") {
            Some(Value::Array(a)) => a.clone(),
            _ => PhpArray::new(),
        }
    }

    /// `DependencyTrait::addDependency($type, $name)`: a module dependency on
    /// the provider or `core` is not added; type keys are kept sorted
    /// (`ksort`), names sorted (`sort(.., SORT_FLAG_CASE)`).
    pub fn add_dependency(&mut self, entity_type: &ConfigEntityType, kind: &str, name: &str) {
        if kind == "module" && (name == entity_type.provider() || name == "core") {
            return;
        }
        let mut deps = self.dependencies();
        let list = match deps.get(kind) {
            Some(Value::Array(a)) if !a.is_empty() => Some(a.clone()),
            _ => None,
        };
        match list {
            None => {
                let mut a = PhpArray::new();
                a.push(Value::str(name));
                deps.insert(kind, Value::Array(a));
                if deps.len() > 1 {
                    deps = ksort(deps);
                }
            }
            Some(list) => {
                let mut names: Vec<Value> = list.iter().map(|(_, v)| v.clone()).collect();
                if !names.iter().any(|v| text(v).as_deref() == Some(name)) {
                    names.push(Value::str(name));
                    // sort($list, SORT_FLAG_CASE): SORT_FLAG_CASE alone is
                    // SORT_REGULAR (0 | 8): strings compare as strings.
                    names.sort_by(|a, b| {
                        text(a)
                            .unwrap_or_default()
                            .cmp(&text(b).unwrap_or_default())
                    });
                }
                let mut a = PhpArray::new();
                for n in names {
                    a.push(n);
                }
                deps.insert(kind, Value::Array(a));
            }
        }
        self.values.insert("dependencies", Value::Array(deps));
    }

    /// The `ConfigEntityBase::calculateDependencies()` base part: keep only
    /// the enforced dependencies, then add the third party setting providers.
    /// Entity type classes add their own dependencies after this (plugins,
    /// bundles, ...); those are not ported here.
    pub fn calculate_base_dependencies(&mut self, entity_type: &ConfigEntityType) {
        let deps = self.dependencies();
        let mut kept = PhpArray::new();
        if let Some(enforced) = deps.get("enforced") {
            kept.insert("enforced", enforced.clone());
        }
        self.values.insert("dependencies", Value::Array(kept));
        self.add_third_party_dependencies(entity_type);
    }

    /// Adds a module dependency for each third party settings provider.
    pub fn add_third_party_dependencies(&mut self, entity_type: &ConfigEntityType) {
        let providers: Vec<String> = match self.values.get("third_party_settings") {
            Some(Value::Array(a)) => a
                .iter()
                .map(|(k, _)| String::from_utf8_lossy(&k.to_php_string()).into_owned())
                .collect(),
            _ => Vec::new(),
        };
        for p in providers {
            self.add_dependency(entity_type, "module", &p);
        }
    }

    /// `toArray()`: the export properties in `getPropertiesToExport()` order;
    /// missing properties are `NULL` (`status` defaults to `TRUE`); empty
    /// `third_party_settings` and `_core` are left out. `FilterFormat` leaves
    /// out `roles`.
    pub fn to_array(&self, entity_type: &ConfigEntityType) -> Result<PhpArray> {
        let Some(properties) = entity_type.properties_to_export() else {
            return Err(ConfigError::Invalid {
                name: entity_type.id().to_string(),
                reason: format!(
                    "Entity type '{}' is missing 'config_export' definition in its attribute",
                    entity_type.id()
                ),
            });
        };
        let id_key = entity_type.key("id");
        let mut out = PhpArray::new();
        for (property, export) in properties {
            let value = if Some(property.as_str()) == id_key {
                self.id(entity_type).map(|s| Value::str(&s))
            } else {
                self.get(&property).cloned()
            };
            let value = value.unwrap_or(match property.as_str() {
                "status" => Value::Bool(true),
                "dependencies" | "third_party_settings" | "_core" => Value::Array(PhpArray::new()),
                _ => Value::Null,
            });
            out.insert(ArrayKey::php(export.as_bytes()), value);
        }
        if php_empty(self.get("third_party_settings")) {
            out.remove("third_party_settings");
        }
        if php_empty(self.get("_core")) {
            out.remove("_core");
        }
        // Class overrides of toArray().
        if entity_type.class() == "Drupal\\filter\\Entity\\FilterFormat" {
            // "The 'roles' property is only used during install and should
            // never actually be saved."
            out.remove("roles");
        }
        // EntityDisplayBase::toArray() also drops the `content` / `hidden`
        // options of fields whose display is not configurable: that needs the
        // field definitions (rupal-entity, phase 3) and is not done here.
        Ok(out)
    }
}

fn ksort(a: PhpArray) -> PhpArray {
    let mut items: Vec<(ArrayKey, Value)> = a.iter().cloned().collect();
    items.sort_by_key(|(k, _)| k.to_php_string());
    items.into_iter().collect()
}

/// How [`ConfigEntityStorage::save`] treats the dependencies.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DependencyCalculation {
    /// Keep the entity's dependencies and add the third party providers.
    /// The type-specific `calculateDependencies()` (plugins, bundles) is not
    /// ported, so this is the default: it never drops a dependency.
    #[default]
    Keep,
    /// `ConfigEntityBase::calculateDependencies()` only: enforced
    /// dependencies plus third party providers.
    Base,
    /// `isSyncing()` (a configuration import): the dependencies are saved
    /// as given (`ConfigEntityBase::preSave()` skips the calculation).
    Syncing,
}

/// `ConfigEntityStorage` for one config entity type.
#[derive(Debug)]
pub struct ConfigEntityStorage<'f, 'a> {
    entity_type: ConfigEntityType,
    factory: &'f ConfigFactory<'a>,
    /// How `save()` calculates dependencies.
    pub dependencies: DependencyCalculation,
}

impl<'f, 'a> ConfigEntityStorage<'f, 'a> {
    /// Storage of `entity_type` on the factory's storage.
    pub fn new(entity_type: ConfigEntityType, factory: &'f ConfigFactory<'a>) -> Self {
        Self {
            entity_type,
            factory,
            dependencies: DependencyCalculation::Keep,
        }
    }

    /// The entity type.
    pub fn entity_type(&self) -> &ConfigEntityType {
        &self.entity_type
    }

    /// `getPrefix()`: `<config prefix>.`.
    pub fn prefix(&self) -> Result<String> {
        Ok(format!("{}.", self.entity_type.config_prefix()?))
    }

    async fn names(&self, ids: Option<&[String]>) -> Result<Vec<String>> {
        let prefix = self.prefix()?;
        Ok(match ids {
            None => self.factory.list_all(&prefix).await?,
            Some(ids) => ids.iter().map(|id| format!("{prefix}{id}")).collect(),
        })
    }

    fn entity_from(&self, config: &ImmutableConfig, override_free: bool) -> ConfigEntity {
        let values = if override_free {
            config.raw_data().clone()
        } else {
            config.data().clone()
        };
        ConfigEntity::from_values(&self.entity_type, values)
    }

    /// `loadMultiple($ids)` (`None`: all) with config overrides.
    pub async fn load_multiple(&self, ids: Option<&[String]>) -> Result<Vec<ConfigEntity>> {
        self.load_impl(ids, false).await
    }

    /// `loadMultipleOverrideFree($ids)`.
    pub async fn load_multiple_override_free(
        &self,
        ids: Option<&[String]>,
    ) -> Result<Vec<ConfigEntity>> {
        self.load_impl(ids, true).await
    }

    async fn load_impl(
        &self,
        ids: Option<&[String]>,
        override_free: bool,
    ) -> Result<Vec<ConfigEntity>> {
        let names = self.names(ids).await?;
        let configs = self.factory.load_multiple(&names).await?;
        Ok(configs
            .iter()
            .map(|c| self.entity_from(c, override_free))
            .collect())
    }

    /// `load($id)` with config overrides.
    pub async fn load(&self, id: &str) -> Result<Option<ConfigEntity>> {
        Ok(self
            .load_multiple(Some(&[id.to_string()]))
            .await?
            .into_iter()
            .next())
    }

    /// `loadOverrideFree($id)`.
    pub async fn load_override_free(&self, id: &str) -> Result<Option<ConfigEntity>> {
        Ok(self
            .load_multiple_override_free(Some(&[id.to_string()]))
            .await?
            .into_iter()
            .next())
    }

    /// `save($entity)`: `toArray()` into the editable config, then
    /// `Config::save()` (schema cast and key order). Returns true for a new
    /// entity (`SAVED_NEW`). The entity gets the saved (cast) values.
    pub async fn save(&self, entity: &mut ConfigEntity) -> Result<bool> {
        let t = &self.entity_type;
        let id = entity.id(t).unwrap_or_default();
        let invalid = |reason: String| ConfigError::Invalid {
            name: format!("{}.{id}", t.id()),
            reason,
        };
        if id.is_empty() {
            return Err(invalid("The entity does not have an ID.".to_string()));
        }
        if id.len() > MAX_ID_LENGTH {
            return Err(invalid(format!(
                "Configuration entity ID {id} exceeds maximum allowed length of {MAX_ID_LENGTH} characters."
            )));
        }
        let prefix = self.prefix()?;
        let name = format!("{prefix}{id}");
        let is_new = entity.is_new();
        let existing = self.factory.get_editable(&name).await?;
        if is_new && !existing.is_new() {
            return Err(invalid(format!(
                "'{}' entity with ID '{id}' already exists.",
                t.id()
            )));
        }
        // ConfigEntityStorage::doPreSave(): the UUID must not change.
        if !existing.is_new()
            && let (Some(Value::String(old)), Some(new)) = (existing.get("uuid"), entity.uuid())
            && old.as_slice() != new.as_bytes()
        {
            return Err(invalid(format!(
                "Attempt to save a configuration entity '{id}' with UUID '{new}' when this entity already exists with UUID '{}'",
                String::from_utf8_lossy(old)
            )));
        }
        match self.dependencies {
            DependencyCalculation::Keep => entity.add_third_party_dependencies(t),
            DependencyCalculation::Base => entity.calculate_base_dependencies(t),
            DependencyCalculation::Syncing => {}
        }
        if let Some(original) = entity.original_id.clone()
            && original != id
        {
            self.factory
                .rename(&format!("{prefix}{original}"), &name)
                .await?;
        }
        let mut config = self.factory.get_editable(&name).await?;
        config.set_data(entity.to_array(t)?);
        config.save().await?;
        for (k, v) in config.data().iter() {
            entity.values.insert(k.clone(), v.clone());
        }
        entity.original_id = Some(id);
        Ok(is_new)
    }

    /// `delete($entities)`.
    pub async fn delete(&self, entities: &[ConfigEntity]) -> Result<()> {
        let prefix = self.prefix()?;
        for e in entities {
            let id = e
                .original_id()
                .map(str::to_string)
                .or_else(|| e.id(&self.entity_type))
                .unwrap_or_default();
            let mut config = self.factory.get_editable(&format!("{prefix}{id}")).await?;
            config.delete().await?;
        }
        Ok(())
    }
}
