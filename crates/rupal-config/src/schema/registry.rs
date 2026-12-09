//! The config schema type registry (`TypedConfigManager` definitions part).
//!
//! Definitions stay PHP arrays ([`PhpArray`]) because a schema definition is
//! open-ended (`label`, `translatable`, `form_element_class`, `translation
//! context`, any constraint options). The registry resolves them exactly like
//! `TypedConfigManager::getDefinitionWithReplacements()`, so that
//! `serialize(getDefinition($type))` is byte-identical with PHP.

use std::sync::LazyLock;

use regex::Regex;
use rupal_component::nested_array::merge_deep_array;
use rupal_php_compat::{ArrayKey, PhpArray, Value};

use super::resolve::{ResolveContext, resolve_dynamic_type_name};
use super::{SchemaError, key_str};

/// One `*.schema.yml` file.
#[derive(Debug, Clone)]
pub struct SchemaFile {
    /// The file name without `.yml` (for example `system.schema`).
    pub name: String,
    /// The extension that provides it (`core`, a module or a theme).
    pub provider: String,
    /// The decoded file: type name => definition.
    pub types: PhpArray,
}

/// The config schema type registry.
#[derive(Debug, Clone, Default)]
pub struct SchemaRegistry {
    /// type name => raw definition (after discovery processing and alters).
    definitions: PhpArray,
    /// The files that were read, in discovery order.
    files: Vec<String>,
    /// `getDefinition($type)` of each type, computed once (the result only
    /// depends on the type that `determineType()` finds).
    resolved: std::collections::HashMap<String, PhpArray>,
}

/// An alter hook for the schema definitions (`hook_config_schema_info_alter`).
pub type SchemaAlter = fn(&mut PhpArray);

static FALLBACK_LAST: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"([^\.:]+)([\.:\*]*)$").ok());
static FALLBACK_ONE_STAR: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"\.([:\.\*]*)$").ok());

impl SchemaRegistry {
    /// Builds a registry from decoded schema files (`ConfigSchemaDiscovery`):
    /// later files override earlier types; `class` loses a leading `\`
    /// (`DefaultPluginManager::processDefinition()`). The alters run after.
    pub fn from_files(files: Vec<SchemaFile>, alters: &[SchemaAlter]) -> Self {
        let mut definitions = PhpArray::new();
        let mut names = Vec::new();
        for file in files {
            names.push(file.name.clone());
            for (key, definition) in file.types.iter() {
                let mut definition = definition.clone();
                if let Value::Array(a) = &mut definition
                    && let Some(Value::String(class)) = a.get_mut("class")
                {
                    let trimmed: Vec<u8> =
                        class.iter().skip_while(|b| **b == b'\\').copied().collect();
                    *class = trimmed;
                }
                definitions.insert(key.clone(), definition);
            }
        }
        for alter in alters {
            alter(&mut definitions);
        }
        let mut registry = Self {
            definitions,
            files: names,
            resolved: std::collections::HashMap::new(),
        };
        let mut resolved = std::collections::HashMap::new();
        for name in registry.type_names() {
            if let Ok(d) = registry.get_definition_with_replacements(&name, None) {
                resolved.insert(name, d);
            }
        }
        registry.resolved = resolved;
        registry
    }

    /// The registry of all linked schema declarations, in the discovery
    /// order of all core schema (core, then the modules, profiles and themes
    /// by name): PHP's `TypedConfigManager` with every core extension's
    /// `config/schema` folder.
    #[must_use]
    pub fn declared_all(alters: &[SchemaAlter]) -> Self {
        Self::from_declarations(&super::declare::all_declarations(), alters)
    }

    /// The registry of an installed site like `ExtensionInstallStorage`
    /// (`config.storage.schema`): the install profile first, then core, the
    /// modules (in `core.extension` order) and the themes, from the Rust
    /// declarations of the linked crates; the alters of installed modules
    /// run.
    ///
    /// # Errors
    ///
    /// [`SchemaError::NotLinked`] when a core extension that has config
    /// schema has no declarations in this binary (its crate is not linked).
    pub fn installed(
        profile: Option<&str>,
        modules: &[String],
        themes: &[String],
    ) -> Result<Self, SchemaError> {
        let mut providers: Vec<&str> = Vec::new();
        if let Some(p) = profile {
            providers.push(p);
        }
        providers.push("core");
        for name in modules.iter().chain(themes) {
            if Some(name.as_str()) != profile {
                providers.push(name);
            }
        }
        let mut list = Vec::new();
        for p in providers {
            let found = super::declare::declarations_of(p);
            if found.is_empty() && super::declared::SCHEMA_PROVIDERS.contains(&p) {
                return Err(SchemaError::NotLinked(p.to_owned()));
            }
            list.extend(found);
        }
        Ok(Self::from_declarations(&list, &alters_for_modules(modules)))
    }

    /// A registry of the given declarations, in this order.
    #[must_use]
    pub fn from_declarations(
        declarations: &[&super::declare::SchemaDeclaration],
        alters: &[SchemaAlter],
    ) -> Self {
        let files = declarations
            .iter()
            .map(|d| SchemaFile {
                name: d.file.to_owned(),
                provider: d.provider.to_owned(),
                types: (d.types)(),
            })
            .collect();
        Self::from_files(files, alters)
    }

    /// The schema files that were read (names without `.yml`).
    pub fn files(&self) -> &[String] {
        &self.files
    }

    /// All type names in discovery order (`array_keys(getDefinitions())`).
    pub fn type_names(&self) -> Vec<String> {
        self.definitions.iter().map(|(k, _)| key_str(k)).collect()
    }

    /// The raw definition of a type (as discovered), if it exists.
    pub fn raw(&self, type_name: &str) -> Option<&PhpArray> {
        self.definitions.get(type_name).and_then(Value::as_array)
    }

    /// Whether a type is defined (`isset($definitions[$type])`).
    pub fn has(&self, type_name: &str) -> bool {
        matches!(self.definitions.get(type_name), Some(v) if !matches!(v, Value::Null))
    }

    /// `TypedConfigManager::getDefinition()`: the resolved definition of a
    /// type (base types merged in, `type`, `definition_class` and
    /// `unwrap_for_canonical_representation` added).
    pub fn get_definition(&self, base_plugin_id: &str) -> Result<PhpArray, SchemaError> {
        if !base_plugin_id.contains("||")
            && let Some(d) = self.resolved.get(&self.determine_type(base_plugin_id))
        {
            return Ok(d.clone());
        }
        self.get_definition_with_replacements(base_plugin_id, None)
    }

    /// A reference to `getDefinition($type)` when it is precomputed (not for
    /// `a||b` types).
    pub fn definition_ref(&self, base_plugin_id: &str) -> Option<&PhpArray> {
        if base_plugin_id.contains("||") {
            return None;
        }
        self.resolved.get(&self.determine_type(base_plugin_id))
    }

    /// `TypedConfigManager::getDefinitionWithReplacements()`.
    pub(crate) fn get_definition_with_replacements(
        &self,
        base_plugin_id: &str,
        replacements: Option<&ResolveContext<'_>>,
    ) -> Result<PhpArray, SchemaError> {
        // A type `a||b` is the result of an earlier dynamic resolution. PHP
        // stores it in the definitions; Rupal computes it again.
        if let Some((first, sub)) = base_plugin_id.split_once("||")
            && !self.has(base_plugin_id)
        {
            return self.pair_definition(first, sub, base_plugin_id);
        }
        let mut type_name = self.determine_type(base_plugin_id);
        let mut definition = self.raw(&type_name).cloned().unwrap_or_default();
        if let Some(parent_type) = definition.get("type").and_then(type_string) {
            let merge = self.get_definition(&parent_type)?;
            definition = merge_deep_array(&[merge, definition], true);
            if let Some(ctx) = replacements
                && let Some(own_type) = definition.get("type").and_then(type_string)
                && own_type.find(']').is_some_and(|p| p > 0)
            {
                let resolved = resolve_dynamic_type_name(&own_type, ctx)?;
                let sub_type = self.determine_type(&resolved);
                let sub_definition = self.merged_raw(&sub_type)?;
                definition = merge_deep_array(&[sub_definition, definition], true);
                type_name = format!("{type_name}||{sub_type}");
            }
            definition.remove("type");
        }
        add_default(
            &mut definition,
            "definition_class",
            Value::str("\\Drupal\\Core\\TypedData\\DataDefinition"),
        );
        add_default(&mut definition, "type", Value::str(&type_name));
        add_default(
            &mut definition,
            "unwrap_for_canonical_representation",
            Value::Bool(true),
        );
        Ok(definition)
    }

    /// The raw definition of `type_name` merged with the definition of its
    /// base type (the sub-type part of `getDefinitionWithReplacements()`).
    fn merged_raw(&self, type_name: &str) -> Result<PhpArray, SchemaError> {
        let raw = self.raw(type_name).cloned().unwrap_or_default();
        match raw.get("type").and_then(type_string) {
            Some(parent) => {
                let merge = self.get_definition(&parent)?;
                Ok(merge_deep_array(&[merge, raw], true))
            }
            None => Ok(raw),
        }
    }

    fn pair_definition(&self, first: &str, sub: &str, full: &str) -> Result<PhpArray, SchemaError> {
        let type_name = self.determine_type(first);
        let mut definition = self.raw(&type_name).cloned().unwrap_or_default();
        if let Some(parent_type) = definition.get("type").and_then(type_string) {
            let merge = self.get_definition(&parent_type)?;
            definition = merge_deep_array(&[merge, definition], true);
        }
        let sub_definition = self.merged_raw(sub)?;
        definition = merge_deep_array(&[sub_definition, definition], true);
        definition.remove("type");
        add_default(
            &mut definition,
            "definition_class",
            Value::str("\\Drupal\\Core\\TypedData\\DataDefinition"),
        );
        add_default(&mut definition, "type", Value::str(full));
        add_default(
            &mut definition,
            "unwrap_for_canonical_representation",
            Value::Bool(true),
        );
        Ok(definition)
    }

    /// `TypedConfigManager::determineType()`.
    pub fn determine_type(&self, base_plugin_id: &str) -> String {
        if self.has(base_plugin_id) {
            return base_plugin_id.to_string();
        }
        if base_plugin_id.find('.').is_some_and(|p| p > 0)
            && let Some(name) = self.fallback_name(base_plugin_id)
        {
            return name;
        }
        "undefined".to_string()
    }

    /// `TypedConfigManager::findFallback()` / `getFallbackName()`.
    pub fn fallback_name(&self, name: &str) -> Option<String> {
        let last = FALLBACK_LAST.as_ref()?;
        let one = FALLBACK_ONE_STAR.as_ref()?;
        let mut name = name.to_string();
        loop {
            let replaced = last.replace(&name, "*${2}").into_owned();
            if replaced == name {
                return None;
            }
            if self.has(&replaced) {
                return Some(replaced);
            }
            let one_star = one.replace(&replaced, ".*").into_owned();
            if one_star != replaced && self.has(&one_star) {
                return Some(one_star);
            }
            name = replaced;
        }
    }

    /// `TypedConfigManager::hasConfigSchema()`.
    pub fn has_config_schema(&self, name: &str) -> Result<bool, SchemaError> {
        let definition = self.get_definition(name)?;
        Ok(definition.get("class").and_then(Value::as_str)
            != Some("Drupal\\Core\\Config\\Schema\\Undefined"))
    }

    /// The `class` of a type (`getDefinition($type)['class']`).
    pub fn class_of(&self, type_name: &str) -> Result<String, SchemaError> {
        Ok(self
            .get_definition(type_name)?
            .get("class")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string())
    }
}

/// `$array += [$key => $value]`.
pub(crate) fn add_default(array: &mut PhpArray, key: &str, value: Value) {
    if !array.contains_key(key) {
        array.insert(key, value);
    }
}

/// `isset($definition['type'])` and the string value.
pub(crate) fn type_string(v: &Value) -> Option<String> {
    match v {
        Value::String(s) => Some(String::from_utf8_lossy(s).into_owned()),
        Value::Int(i) => Some(i.to_string()),
        _ => None,
    }
}

/// `hook_config_schema_info_alter()` of the ckeditor5 module.
pub fn ckeditor5_schema_alter(definitions: &mut PhpArray) {
    if !definitions.contains_key("ckeditor5_valid_pair__format_and_editor") {
        return;
    }
    let filters = definitions
        .get("filter.format.*")
        .and_then(|d| d.get("mapping"))
        .and_then(|m| m.get("filters"))
        .cloned()
        .unwrap_or(Value::Null);
    let image_upload = definitions
        .get("editor.editor.*")
        .and_then(|d| d.get("mapping"))
        .and_then(|m| m.get("image_upload"))
        .cloned()
        .unwrap_or(Value::Null);
    if let Some(Value::Array(def)) = definitions.get_mut("ckeditor5_valid_pair__format_and_editor")
    {
        let mapping = def.entry("mapping");
        if !matches!(mapping, Value::Array(_)) {
            *mapping = Value::Array(PhpArray::new());
        }
        if let Value::Array(m) = mapping {
            m.insert("filters", filters);
            m.insert("image_upload", image_upload);
        }
    }
}

/// `hook_config_schema_info_alter()` of the config_translation module.
pub fn config_translation_schema_alter(definitions: &mut PhpArray) {
    const MAP: [(&str, &str); 7] = [
        (
            "label",
            "\\Drupal\\config_translation\\FormElement\\Textfield",
        ),
        (
            "text",
            "\\Drupal\\config_translation\\FormElement\\Textarea",
        ),
        (
            "date_format",
            "\\Drupal\\config_translation\\FormElement\\DateFormat",
        ),
        (
            "text_format",
            "\\Drupal\\config_translation\\FormElement\\TextFormat",
        ),
        (
            "mapping",
            "\\Drupal\\config_translation\\FormElement\\ListElement",
        ),
        (
            "sequence",
            "\\Drupal\\config_translation\\FormElement\\ListElement",
        ),
        (
            "plural_label",
            "\\Drupal\\config_translation\\FormElement\\PluralVariants",
        ),
    ];
    for (type_name, class) in MAP {
        if let Some(Value::Array(def)) = definitions.get_mut(type_name) {
            add_default(def, "form_element_class", Value::str(class));
        }
    }
}

/// The alters of the given installed modules, in module order.
pub fn alters_for_modules(modules: &[String]) -> Vec<SchemaAlter> {
    let mut alters: Vec<SchemaAlter> = Vec::new();
    for module in modules {
        match module.as_str() {
            "ckeditor5" => alters.push(ckeditor5_schema_alter),
            "config_translation" => alters.push(config_translation_schema_alter),
            _ => {}
        }
    }
    alters
}

/// Makes a key from a string the way PHP does (`$a["8"]` is `$a[8]`).
pub(crate) fn php_key(s: &str) -> ArrayKey {
    ArrayKey::php(s.as_bytes())
}
