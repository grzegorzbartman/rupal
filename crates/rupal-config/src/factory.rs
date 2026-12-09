//! `Drupal\Core\Config\ConfigFactory`, `Config`, `ImmutableConfig` and config
//! overrides (`ConfigFactoryOverrideInterface`, `$config` in `settings.php`,
//! language overrides).
//!
//! - [`ConfigFactory::get`] returns an [`ImmutableConfig`] with the overrides:
//!   storage data, then module overrides (merged by priority), then the
//!   `settings.php` overrides, each with `NestedArray::mergeDeepArray(.., TRUE)`.
//! - [`ConfigFactory::get_editable`] returns a [`Config`] with the raw data.
//!
//! Differences to PHP: no static cache (each call reads the storage), no
//! config events, no cache tags; `load_multiple` returns the configs in name
//! order (PHP: the order of the storage's `readMultiple()`).

use crate::schema::SchemaRegistry;
use crate::{ConfigError, DEFAULT_COLLECTION, DatabaseStorage, Result};
use rupal_component::nested_array::{
    get_value, key_exists, merge_deep_array, set_value, unset_value,
};
use rupal_php_compat::{ArrayKey, PhpArray, SettingsPhp, Value};
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

/// A boxed future (the override trait is object safe).
pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// `ConfigFactoryOverrideInterface`: a module that overrides config values.
///
/// PHP registers overrides as services tagged `config.factory.override` with a
/// priority; Rust modules register them with the [`ConfigFactoryOverrides`]
/// hook (or [`ConfigFactory::add_override`]).
pub trait ConfigFactoryOverride: Send + Sync {
    /// `loadOverrides($names)`: config name → override data, for the names
    /// that this override changes.
    fn load_overrides<'a>(
        &'a self,
        names: &'a [String],
        storage: &'a DatabaseStorage<'a>,
    ) -> BoxFuture<'a, Result<PhpArray>>;

    /// `getCacheSuffix()`.
    fn cache_suffix(&self) -> Option<String> {
        None
    }
}

/// Overrides from a fixed array (config name → override data).
#[derive(Debug, Clone, Default)]
pub struct StaticOverride(pub PhpArray);

impl ConfigFactoryOverride for StaticOverride {
    fn load_overrides<'a>(
        &'a self,
        names: &'a [String],
        _storage: &'a DatabaseStorage<'a>,
    ) -> BoxFuture<'a, Result<PhpArray>> {
        Box::pin(async move { Ok(intersect(&self.0, names)) })
    }
}

/// `LanguageConfigFactoryOverride`: the config of the `language.<langcode>`
/// collection of the active storage.
#[derive(Debug, Clone)]
pub struct LanguageConfigOverride {
    /// The language (`$this->language->getId()`); `None`: no overrides.
    pub langcode: Option<String>,
}

impl LanguageConfigOverride {
    /// The collection of a language (`language.fr`).
    pub fn collection(langcode: &str) -> String {
        format!("language.{langcode}")
    }
}

impl ConfigFactoryOverride for LanguageConfigOverride {
    fn load_overrides<'a>(
        &'a self,
        names: &'a [String],
        storage: &'a DatabaseStorage<'a>,
    ) -> BoxFuture<'a, Result<PhpArray>> {
        Box::pin(async move {
            let Some(langcode) = &self.langcode else {
                return Ok(PhpArray::new());
            };
            let collection = Self::collection(langcode);
            let mut out = PhpArray::new();
            for (name, data) in storage.read_multiple(&collection, names).await? {
                out.insert(ArrayKey::php(name.as_bytes()), data);
            }
            Ok(out)
        })
    }

    fn cache_suffix(&self) -> Option<String> {
        self.langcode.clone()
    }
}

/// Collects the config overrides of the enabled modules (PHP: the
/// `config.factory.override` service tag).
#[derive(Default)]
pub struct OverrideCollector {
    overrides: Vec<(i32, Arc<dyn ConfigFactoryOverride>)>,
}

impl std::fmt::Debug for OverrideCollector {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("OverrideCollector")
            .field("overrides", &self.overrides.len())
            .finish()
    }
}

impl OverrideCollector {
    /// Adds an override with a priority (higher priority wins).
    pub fn add(&mut self, priority: i32, o: Arc<dyn ConfigFactoryOverride>) {
        self.overrides.push((priority, o));
    }
}

rupal_hook::declare_hook! {
    /// Registers config factory overrides (PHP: services tagged
    /// `config.factory.override`, with `priority`).
    pub struct ConfigFactoryOverrides: "config_factory_overrides" {
        context<'a> = OverrideCollector;
        output = ();
    }
}

/// The `$config` array of `settings.php` (`$GLOBALS['config']`).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SettingsOverrides(pub PhpArray);

impl SettingsOverrides {
    /// Reads `$config` from the values of a `settings.php`.
    pub fn from_settings_php(php: &SettingsPhp) -> Self {
        match php.var("config") {
            Some(Value::Array(a)) => Self(a.clone()),
            _ => Self::default(),
        }
    }

    /// `$GLOBALS['config'][$name]`. PHP throws a `TypeError` in
    /// `setSettingsOverride(array $data)` when it is not an array.
    fn get(&self, name: &str) -> Result<Option<PhpArray>> {
        match self.0.get(ArrayKey::php(name.as_bytes())) {
            None | Some(Value::Null) => Ok(None),
            Some(Value::Array(a)) => Ok(Some(a.clone())),
            Some(_) => Err(ConfigError::Invalid {
                name: name.to_string(),
                reason: "the settings.php override is not an array (PHP TypeError)".to_string(),
            }),
        }
    }
}

fn intersect(all: &PhpArray, names: &[String]) -> PhpArray {
    let mut out = PhpArray::new();
    for name in names {
        let key = ArrayKey::php(name.as_bytes());
        if let Some(v) = all.get(key.clone()) {
            out.insert(key, v.clone());
        }
    }
    out
}

/// `explode('.', $key)` as array keys.
fn key_parts(key: &str) -> Vec<ArrayKey> {
    key.split('.')
        .map(|p| ArrayKey::php(p.as_bytes()))
        .collect()
}

/// PHP `empty($key)` for a string key.
fn empty_key(key: &str) -> bool {
    key.is_empty() || key == "0"
}

fn get_key<'v>(data: &'v Value, key: &str) -> Option<&'v Value> {
    if empty_key(key) {
        return Some(data);
    }
    get_value(data, &key_parts(key))
}

fn merge(base: &PhpArray, over: &PhpArray) -> PhpArray {
    merge_deep_array(&[base.clone(), over.clone()], true)
}

/// PHP `empty()` of an override array (`NULL` or `[]`).
fn empty_override(o: &Option<PhpArray>) -> bool {
    o.as_ref().is_none_or(PhpArray::is_empty)
}

/// `ImmutableConfig`: a config object with overrides, from
/// [`ConfigFactory::get`].
#[derive(Debug, Clone, PartialEq)]
pub struct ImmutableConfig {
    name: String,
    data: PhpArray,
    module_overrides: Option<PhpArray>,
    settings_overrides: Option<PhpArray>,
    overridden: Value,
    is_new: bool,
}

impl ImmutableConfig {
    fn new(
        name: &str,
        data: Option<PhpArray>,
        module_overrides: Option<PhpArray>,
        settings_overrides: Option<PhpArray>,
    ) -> Self {
        let is_new = data.is_none();
        let data = data.unwrap_or_default();
        let mut overridden = data.clone();
        if let Some(m) = &module_overrides {
            overridden = merge(&overridden, m);
        }
        if let Some(s) = &settings_overrides {
            overridden = merge(&overridden, s);
        }
        Self {
            name: name.to_string(),
            data,
            module_overrides,
            settings_overrides,
            overridden: Value::Array(overridden),
            is_new,
        }
    }

    /// The config name.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// `isNew()`: the config does not exist in the storage.
    pub fn is_new(&self) -> bool {
        self.is_new
    }

    /// `get($key)` with overrides. `""` (and `"0"`, PHP `empty()`) is all data;
    /// `a.b.c` is a nested key. `None` is PHP `NULL` for a missing key.
    pub fn get(&self, key: &str) -> Option<&Value> {
        get_key(&self.overridden, key)
    }

    /// All data with overrides (`get()`).
    pub fn data(&self) -> &PhpArray {
        match &self.overridden {
            Value::Array(a) => a,
            _ => &self.data,
        }
    }

    /// `getRawData()`: the data without overrides.
    pub fn raw_data(&self) -> &PhpArray {
        &self.data
    }

    /// `getOriginal($key, $apply_overrides)`.
    pub fn get_original(&self, key: &str, apply_overrides: bool) -> Option<Value> {
        let mut original = self.data.clone();
        if apply_overrides {
            if let Some(m) = &self.module_overrides {
                original = merge(&original, m);
            }
            if let Some(s) = &self.settings_overrides {
                original = merge(&original, s);
            }
        }
        get_key(&Value::Array(original), key).cloned()
    }

    /// `hasOverrides($key)`.
    pub fn has_overrides(&self, key: &str) -> bool {
        if empty_key(key) {
            return !(empty_override(&self.module_overrides)
                && empty_override(&self.settings_overrides));
        }
        let parts = key_parts(key);
        let exists = |o: &Option<PhpArray>| {
            o.as_ref()
                .is_some_and(|a| key_exists(&Value::Array(a.clone()), &parts))
        };
        exists(&self.module_overrides) || exists(&self.settings_overrides)
    }
}

/// `ConfigBase::validateName()`.
pub fn validate_name(name: &str) -> Result<()> {
    let invalid = |reason: String| ConfigError::Invalid {
        name: name.to_string(),
        reason,
    };
    if !name.contains('.') {
        return Err(invalid(format!(
            "Missing namespace in Config object name {name}."
        )));
    }
    if name.len() > 250 {
        return Err(invalid(format!(
            "Config object name {name} exceeds maximum allowed length of 250 characters."
        )));
    }
    if name
        .chars()
        .any(|c| matches!(c, ':' | '?' | '*' | '<' | '>' | '"' | '\'' | '/' | '\\'))
    {
        return Err(invalid(format!(
            "Invalid character in Config object name {name}."
        )));
    }
    Ok(())
}

/// `ConfigBase::validateValue()`: no key may contain a dot.
fn validate_value(name: &str, key: &ArrayKey, value: &Value) -> Result<()> {
    let k = String::from_utf8_lossy(&key.to_php_string()).into_owned();
    if k.contains('.') {
        return Err(ConfigError::Invalid {
            name: name.to_string(),
            reason: format!("{k} key contains a dot which is not supported."),
        });
    }
    if let Value::Array(a) = value {
        for (k, v) in a.iter() {
            validate_value(name, k, v)?;
        }
    }
    Ok(())
}

/// `Config`: an editable config object (no overrides), from
/// [`ConfigFactory::get_editable`].
#[derive(Debug)]
pub struct Config<'f> {
    name: String,
    data: Value,
    original: PhpArray,
    is_new: bool,
    storage: &'f DatabaseStorage<'f>,
    schema: Option<&'f SchemaRegistry>,
}

impl<'f> Config<'f> {
    /// The config name.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// `isNew()`.
    pub fn is_new(&self) -> bool {
        self.is_new
    }

    /// `get($key)` (raw data). `""` is all data.
    pub fn get(&self, key: &str) -> Option<&Value> {
        get_key(&self.data, key)
    }

    /// All data (`getRawData()`).
    pub fn data(&self) -> &PhpArray {
        match &self.data {
            Value::Array(a) => a,
            _ => &self.original,
        }
    }

    /// `getOriginal($key, FALSE)`: the data at load or at the last save.
    pub fn get_original(&self, key: &str) -> Option<Value> {
        get_key(&Value::Array(self.original.clone()), key).cloned()
    }

    /// `setData($data)`.
    pub fn set_data(&mut self, data: PhpArray) -> &mut Self {
        self.data = Value::Array(data);
        self
    }

    /// `set($key, $value)`: `a.b` sets a nested key. A scalar on the way is
    /// an error (PHP: "Cannot use a scalar value as an array").
    pub fn set(&mut self, key: &str, value: Value) -> Result<&mut Self> {
        let parts = key_parts(key);
        if parts.len() == 1 {
            if let Value::Array(a) = &mut self.data {
                a.insert(parts[0].clone(), value);
            }
        } else {
            set_value(&mut self.data, &parts, value, false).map_err(|e| ConfigError::Invalid {
                name: self.name.clone(),
                reason: e.to_string(),
            })?;
        }
        Ok(self)
    }

    /// `clear($key)`.
    pub fn clear(&mut self, key: &str) -> &mut Self {
        let parts = key_parts(key);
        if parts.len() == 1 {
            if let Value::Array(a) = &mut self.data {
                a.remove(parts[0].clone());
            }
        } else {
            unset_value(&mut self.data, &parts);
        }
        self
    }

    /// `save()`: casts the data with the schema (when the factory has a schema
    /// registry and the name has a schema), else checks the keys, then writes.
    pub async fn save(&mut self) -> Result<()> {
        validate_name(&self.name)?;
        let schema_cast = match self.schema {
            Some(registry) => registry
                .has_config_schema(&self.name)
                .map_err(|e| ConfigError::Invalid {
                    name: self.name.clone(),
                    reason: e.to_string(),
                })?
                .then_some(registry),
            None => None,
        };
        if let Some(registry) = schema_cast {
            self.data =
                crate::schema::cast_config(registry, &self.name, &self.data).map_err(|e| {
                    ConfigError::Invalid {
                        name: self.name.clone(),
                        reason: e.to_string(),
                    }
                })?;
        } else if let Value::Array(a) = &self.data {
            for (k, v) in a.iter() {
                validate_value(&self.name, k, v)?;
            }
        }
        self.storage
            .write(DEFAULT_COLLECTION, &self.name, &self.data)
            .await?;
        // Cache::invalidateTags($this->getCacheTags()) for existing config:
        // pages that show it (page cache, dynamic page cache, render cache)
        // are rebuilt, in Rupal and in PHP Drupal.
        if !self.is_new {
            self.invalidate_cache_tags().await?;
        }
        self.is_new = false;
        self.original = self.data().clone();
        Ok(())
    }

    /// `getCacheTags()`: `config:<name>`.
    pub fn cache_tags(&self) -> Vec<String> {
        vec![format!("config:{}", self.name)]
    }

    async fn invalidate_cache_tags(&self) -> Result<()> {
        if !self.storage.writes_caches() {
            return Ok(());
        }
        rupal_cache::invalidate_tags_now(self.storage.connection(), &self.cache_tags())
            .await
            .map_err(|e| ConfigError::Invalid {
                name: self.name.clone(),
                reason: format!("cache tag invalidation: {e}"),
            })
    }

    /// `delete()`.
    pub async fn delete(&mut self) -> Result<()> {
        self.data = Value::Array(PhpArray::new());
        self.storage.delete(DEFAULT_COLLECTION, &self.name).await?;
        self.invalidate_cache_tags().await?;
        self.is_new = true;
        self.original = PhpArray::new();
        Ok(())
    }
}

/// `ConfigFactory` on the default collection of a [`DatabaseStorage`].
pub struct ConfigFactory<'a> {
    storage: &'a DatabaseStorage<'a>,
    schema: Option<&'a SchemaRegistry>,
    /// Sorted by priority, highest first (stable for equal priorities).
    overrides: Vec<(i32, Arc<dyn ConfigFactoryOverride>)>,
    settings: SettingsOverrides,
}

impl std::fmt::Debug for ConfigFactory<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ConfigFactory")
            .field("overrides", &self.overrides.len())
            .field("settings", &self.settings)
            .finish_non_exhaustive()
    }
}

impl<'a> ConfigFactory<'a> {
    /// A factory without overrides and without schema casting.
    pub fn new(storage: &'a DatabaseStorage<'a>) -> Self {
        Self {
            storage,
            schema: None,
            overrides: Vec::new(),
            settings: SettingsOverrides::default(),
        }
    }

    /// Casts data on save with this schema (`Config::save()` with the typed
    /// config manager).
    pub fn with_schema(mut self, schema: &'a SchemaRegistry) -> Self {
        self.schema = Some(schema);
        self
    }

    /// The `$config` overrides of `settings.php`.
    pub fn with_settings_overrides(mut self, settings: SettingsOverrides) -> Self {
        self.settings = settings;
        self
    }

    /// Adds the overrides that the enabled modules register with the
    /// [`ConfigFactoryOverrides`] hook.
    pub fn with_hook_overrides(mut self, hooks: &rupal_hook::HookRegistry) -> Self {
        let mut collector = OverrideCollector::default();
        hooks.invoke_all::<ConfigFactoryOverrides>(&mut collector);
        for (priority, o) in collector.overrides {
            self.add_override(priority, o);
        }
        self
    }

    /// `addOverride()` with the service priority (higher first).
    pub fn add_override(&mut self, priority: i32, o: Arc<dyn ConfigFactoryOverride>) {
        let at = self
            .overrides
            .iter()
            .position(|(p, _)| *p < priority)
            .unwrap_or(self.overrides.len());
        self.overrides.insert(at, (priority, o));
    }

    /// The storage.
    pub fn storage(&self) -> &'a DatabaseStorage<'a> {
        self.storage
    }

    /// The schema registry (if any).
    pub fn schema(&self) -> Option<&'a SchemaRegistry> {
        self.schema
    }

    /// `getCacheKeys()`: the cache suffixes of the overrides.
    pub fn cache_keys(&self) -> Vec<String> {
        self.overrides
            .iter()
            .filter_map(|(_, o)| o.cache_suffix())
            .collect()
    }

    /// `loadOverrides($names)`: higher priority overrides win.
    async fn load_overrides(&self, names: &[String]) -> Result<PhpArray> {
        let mut merged = PhpArray::new();
        for (_, o) in &self.overrides {
            let loaded = o.load_overrides(names, self.storage).await?;
            merged = merge_deep_array(&[loaded, merged], true);
        }
        Ok(merged)
    }

    fn module_override(overrides: &PhpArray, name: &str) -> Option<PhpArray> {
        match overrides.get(ArrayKey::php(name.as_bytes())) {
            Some(Value::Array(a)) => Some(a.clone()),
            _ => None,
        }
    }

    /// `get($name)`: immutable config with overrides. A config that does not
    /// exist is empty and new, but still gets its overrides.
    pub async fn get(&self, name: &str) -> Result<ImmutableConfig> {
        let names = [name.to_string()];
        let data = self.storage.read(DEFAULT_COLLECTION, name).await?;
        let overrides = self.load_overrides(&names).await?;
        Ok(ImmutableConfig::new(
            name,
            data.map(into_array),
            Self::module_override(&overrides, name),
            self.settings.get(name)?,
        ))
    }

    /// `loadMultiple($names)`: the existing configs with overrides (name order).
    pub async fn load_multiple(&self, names: &[String]) -> Result<Vec<ImmutableConfig>> {
        let found = self
            .storage
            .read_multiple(DEFAULT_COLLECTION, names)
            .await?;
        if found.is_empty() {
            return Ok(Vec::new());
        }
        let overrides = self.load_overrides(names).await?;
        let mut out = Vec::with_capacity(found.len());
        for (name, data) in found {
            out.push(ImmutableConfig::new(
                &name,
                Some(into_array(data)),
                Self::module_override(&overrides, &name),
                self.settings.get(&name)?,
            ));
        }
        Ok(out)
    }

    /// `getEditable($name)`: the raw data, no overrides.
    pub async fn get_editable(&self, name: &str) -> Result<Config<'a>> {
        let data = self.storage.read(DEFAULT_COLLECTION, name).await?;
        let is_new = data.is_none();
        let data = data.map(into_array).unwrap_or_default();
        Ok(Config {
            name: name.to_string(),
            original: data.clone(),
            data: Value::Array(data),
            is_new,
            storage: self.storage,
            schema: self.schema,
        })
    }

    /// `listAll($prefix)`.
    pub async fn list_all(&self, prefix: &str) -> Result<Vec<String>> {
        self.storage.list_all(DEFAULT_COLLECTION, prefix).await
    }

    /// `rename($old, $new)`: moves the data (no events).
    pub async fn rename(&self, old: &str, new: &str) -> Result<()> {
        if let Some(data) = self.storage.read(DEFAULT_COLLECTION, old).await? {
            self.storage.write(DEFAULT_COLLECTION, new, &data).await?;
            self.storage.delete(DEFAULT_COLLECTION, old).await?;
        }
        Ok(())
    }
}

/// Config data is an array; PHP `(array)` of a scalar is `[0 => scalar]`.
fn into_array(v: Value) -> PhpArray {
    match v {
        Value::Array(a) => a,
        Value::Null => PhpArray::new(),
        other => {
            let mut a = PhpArray::new();
            a.insert(0, other);
            a
        }
    }
}
