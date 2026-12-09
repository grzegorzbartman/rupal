//! `ConfigInstaller`: the default config of an extension (`config/install`)
//! and the optional config (`config/optional`) into the active storage.

use std::path::{Path, PathBuf};

use rupal_component::crypt::hash_base64;
use rupal_config::ConfigFactory;
use rupal_config::entity::ConfigDependencyManager;
use rupal_config::entity::{
    ConfigEntity, ConfigEntityStorage, ConfigEntityType, core_config_entity_types,
};
use rupal_php_compat::{ArrayKey, PhpArray, Value, serialize};

use crate::InstallError;
use crate::keyvalue::KeyValueWriter;

/// Reads the `*.yml` files of a config folder: `(name, data)`, sorted by name
/// (a recipe's own `config/` folder; extensions ship theirs in their crates,
/// [`default_config()`]).
///
/// # Errors
///
/// An I/O error or a file that does not parse.
pub fn read_config_dir(dir: &Path) -> Result<Vec<(String, PhpArray)>, InstallError> {
    let mut out = Vec::new();
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Ok(out);
    };
    let mut files: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "yml"))
        .collect();
    files.sort();
    for f in files {
        let name = f
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        let raw =
            std::fs::read(&f).map_err(|e| InstallError::Io(format!("{}: {e}", f.display())))?;
        let data = rupal_yaml::decode(&raw)
            .map_err(|e| InstallError::Data(format!("{}: {e}", f.display())))?;
        let data = match data {
            Value::Array(a) => a,
            Value::Null => PhpArray::new(),
            _ => {
                return Err(InstallError::Data(format!(
                    "{}: not a mapping",
                    f.display()
                )));
            }
        };
        out.push((name, data));
    }
    Ok(out)
}

/// The default config of an extension in one collection (`install` or
/// `optional`): `(name, data)` in PHP's file order, from the Rust crate that
/// ships it.
///
/// # Errors
///
/// A registered document does not decode, or a core extension's crate is
/// not linked.
pub fn default_config(
    extension: &str,
    collection: rupal_config::default_config::Collection,
) -> Result<Vec<(String, PhpArray)>, InstallError> {
    rupal_config::default_config::objects(extension, collection)
        .map_err(|e| InstallError::Data(e.to_string()))
}

/// `['_core' => ['default_config_hash' => Crypt::hashBase64(serialize($data))]] + $data`.
#[must_use]
pub fn with_default_config_hash(data: &PhpArray) -> PhpArray {
    let hash = hash_base64(&serialize(&Value::Array(data.clone())));
    let mut core = PhpArray::new();
    core.insert("default_config_hash", Value::str(&hash));
    let mut out = PhpArray::new();
    out.insert("_core", Value::Array(core));
    for (k, v) in data.iter() {
        if !out.contains_key(k.clone()) {
            out.insert(k.clone(), v.clone());
        }
    }
    out
}

/// The configurable base fields with display options of the entity types
/// whose displays are installed from config here (`media`):
/// `(field, context, options)` in definition order (`Media::
/// baseFieldDefinitions()`, `path` from `PathHooks::entityBaseFieldInfo()`).
/// Fields with options that are not display-configurable are left out:
/// `EntityDisplayBase::toArray()` drops them.
fn display_base_fields(entity_type: &str) -> Vec<(&'static str, &'static str, PhpArray)> {
    let opts = |pairs: &[(&str, Value)]| -> PhpArray {
        let mut a = PhpArray::new();
        for (k, v) in pairs {
            a.insert(*k, v.clone());
        }
        a
    };
    match entity_type {
        "media" => vec![
            (
                "name",
                "form",
                opts(&[
                    ("type", Value::str("string_textfield")),
                    ("weight", Value::Int(-5)),
                ]),
            ),
            (
                "thumbnail",
                "view",
                opts(&[
                    ("type", Value::str("image")),
                    ("weight", Value::Int(5)),
                    ("label", Value::str("hidden")),
                ]),
            ),
            (
                "uid",
                "form",
                opts(&[
                    ("type", Value::str("entity_reference_autocomplete")),
                    ("weight", Value::Int(5)),
                ]),
            ),
            (
                "uid",
                "view",
                opts(&[
                    ("label", Value::str("hidden")),
                    ("type", Value::str("author")),
                    ("weight", Value::Int(0)),
                ]),
            ),
            (
                "status",
                "form",
                opts(&[
                    ("type", Value::str("boolean_checkbox")),
                    ("weight", Value::Int(100)),
                ]),
            ),
            (
                "created",
                "form",
                opts(&[
                    ("type", Value::str("datetime_timestamp")),
                    ("weight", Value::Int(10)),
                ]),
            ),
            (
                "created",
                "view",
                opts(&[
                    ("label", Value::str("hidden")),
                    ("type", Value::str("timestamp")),
                    ("weight", Value::Int(0)),
                ]),
            ),
            (
                "path",
                "form",
                opts(&[("type", Value::str("path")), ("weight", Value::Int(30))]),
            ),
        ],
        _ => Vec::new(),
    }
}

/// `EntityDisplayBase::init()` (base fields of [`display_base_fields`] that
/// are neither in `content` nor in `hidden` get their default options) and
/// `preSave()` (`ksort()` of `content` and `hidden`) for an entity form or
/// view display installed from config. A component added by `init()` gets
/// the module of its plugin as a dependency (`calculateDependencies()`;
/// only the `path` widget so far). Other config is returned unchanged.
#[must_use]
pub fn display_pre_save(name: &str, data: &PhpArray) -> PhpArray {
    let context = if name.starts_with("core.entity_form_display.") {
        "form"
    } else if name.starts_with("core.entity_view_display.") {
        "view"
    } else {
        return data.clone();
    };
    let mut out = data.clone();
    let section = |out: &PhpArray, key: &str| match out.get(key) {
        Some(Value::Array(a)) => a.clone(),
        _ => PhpArray::new(),
    };
    let mut content = section(&out, "content");
    let hidden = section(&out, "hidden");
    let entity_type = out
        .get("targetEntityType")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned();
    let mode = out.get("mode").and_then(Value::as_str).unwrap_or_default();
    let mut added_modules = Vec::new();
    if mode != "_custom" {
        for (field, ctx, options) in display_base_fields(&entity_type) {
            if ctx != context || content.contains_key(field) || hidden.contains_key(field) {
                continue;
            }
            // setComponent() with the plugin manager's
            // prepareConfiguration(): type, weight, region, settings,
            // third_party_settings (view: label first).
            let mut c = PhpArray::new();
            for key in ["label", "type", "weight"] {
                if let Some(v) = options.get(key) {
                    c.insert(key, v.clone());
                }
            }
            c.insert("region", Value::str("content"));
            c.insert("settings", Value::Array(PhpArray::new()));
            c.insert("third_party_settings", Value::Array(PhpArray::new()));
            if options.get("type").and_then(Value::as_str) == Some("path") {
                added_modules.push("path");
            }
            content.insert(field, Value::Array(c));
        }
    }
    let ksort = |a: PhpArray| -> PhpArray {
        let mut items: Vec<(ArrayKey, Value)> = a.iter().cloned().collect();
        items.sort_by_key(|(k, _)| k.to_php_string());
        items.into_iter().collect()
    };
    if out.contains_key("content") {
        out.insert("content", Value::Array(ksort(content)));
    }
    if out.contains_key("hidden") {
        out.insert("hidden", Value::Array(ksort(hidden)));
    }
    if !added_modules.is_empty() {
        let mut deps = section(&out, "dependencies");
        let mut modules: Vec<String> = match deps.get("module") {
            Some(Value::Array(a)) => a
                .iter()
                .filter_map(|(_, v)| v.as_str().map(str::to_owned))
                .collect(),
            _ => Vec::new(),
        };
        for m in added_modules {
            if !modules.iter().any(|x| x == m) {
                modules.push(m.to_owned());
            }
        }
        modules.sort();
        let mut list = PhpArray::new();
        for m in &modules {
            list.push(Value::str(m));
        }
        deps.insert("module", Value::Array(list));
        out.insert("dependencies", Value::Array(deps));
    }
    out
}

/// A `preSave()` of config objects: (name, data) → data to save.
pub type PreSave = dyn Fn(&str, &PhpArray) -> PhpArray + Sync;

/// The config installer of one install run.
pub struct ConfigInstaller<'f, 'a> {
    /// A `preSave()` of config the caller knows (data after the default
    /// config hash; ckeditor5's `hook_editor_presave()`).
    pub pre_save: Option<&'f PreSave>,
    /// `isSyncing()` of a configuration import: the data is written as
    /// given (no default config hash, no display `preSave()`).
    pub syncing: bool,
    factory: &'f ConfigFactory<'a>,
    kv: &'f KeyValueWriter<'f>,
    entity_types: Vec<ConfigEntityType>,
    langcode: String,
}

impl std::fmt::Debug for ConfigInstaller<'_, '_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ConfigInstaller")
            .field("pre_save", &self.pre_save.is_some())
            .field("entity_types", &self.entity_types)
            .field("langcode", &self.langcode)
            .finish_non_exhaustive()
    }
}

impl<'f, 'a> ConfigInstaller<'f, 'a> {
    /// A copy of this installer (same factory, key store and langcode).
    #[must_use]
    pub fn clone_syncing(&self) -> Self {
        Self {
            pre_save: self.pre_save,
            syncing: self.syncing,
            factory: self.factory,
            kv: self.kv,
            entity_types: self.entity_types.clone(),
            langcode: self.langcode.clone(),
        }
    }

    /// An installer on `factory` (with the schema registry of the site).
    #[must_use]
    pub fn new(factory: &'f ConfigFactory<'a>, kv: &'f KeyValueWriter<'f>, langcode: &str) -> Self {
        Self {
            pre_save: None,
            syncing: false,
            factory,
            kv,
            entity_types: core_config_entity_types(),
            langcode: langcode.to_owned(),
        }
    }

    /// Only the config entity types of `core` and of the installed `modules`
    /// are defined (`EntityTypeManager::getDefinitions()` of a running site):
    /// a recipe can import a module's optional config of a type whose module
    /// is not installed (`example` imports `node: '*'` with
    /// `views.view.content` but no views); PHP saves it as simple config
    /// (no UUID, no key store entry).
    #[must_use]
    pub fn with_installed_modules(mut self, modules: &[String]) -> Self {
        self.entity_types
            .retain(|t| t.provider() == "core" || modules.iter().any(|m| m == t.provider()));
        self
    }

    /// `ConfigManager::getEntityTypeIdByName()`: the config entity type whose
    /// prefix (`<prefix>.`) starts the name; the longest prefix wins.
    #[must_use]
    pub fn entity_type_of(&self, name: &str) -> Option<&ConfigEntityType> {
        self.entity_types
            .iter()
            .filter_map(|t| t.config_prefix().ok().map(|p| (t, p)))
            .filter(|(_, p)| name.starts_with(&format!("{p}.")))
            .max_by_key(|(_, p)| p.len())
            .map(|(t, _)| t)
    }

    /// `createConfiguration()`: writes the config objects in dependency order
    /// (`ConfigDependencyManager::sortAll()`). Config entities are saved
    /// through their storage (UUID, `toArray()`, schema cast) and get their
    /// `config.entity.key_store.<type>` entries. Returns the names written.
    ///
    /// # Errors
    ///
    /// A config or database error.
    pub async fn create_configuration(
        &self,
        config: Vec<(String, PhpArray)>,
    ) -> Result<Vec<String>, InstallError> {
        let values: Vec<(String, Value)> = config
            .iter()
            .map(|(n, d)| (n.clone(), Value::Array(d.clone())))
            .collect();
        let mut manager = ConfigDependencyManager::default();
        manager.set_data(values.iter().map(|(n, v)| (n.clone(), v)));
        let mut order = manager.sort_all();
        for (n, _) in &config {
            if !order.contains(n) {
                order.push(n.clone());
            }
        }
        let mut written = Vec::new();
        for name in order {
            let Some((_, data)) = config.iter().find(|(n, _)| *n == name) else {
                continue;
            };
            let mut data = if self.syncing {
                data.clone()
            } else {
                display_pre_save(&name, &with_default_config_hash(data))
            };
            if let Some(f) = self.pre_save {
                data = f(&name, &data);
            }
            if let Some(t) = self.entity_type_of(&name) {
                let storage = ConfigEntityStorage::new(t.clone(), self.factory);
                let existing = self.factory.get_editable(&name).await?;
                if existing.is_new() {
                    let mut entity = ConfigEntity::create(t, data, &self.langcode);
                    storage.save(&mut entity).await?;
                    self.update_key_store(t, &name, &entity).await?;
                } else {
                    // A secondary write (the profile's copy of a config
                    // entity that a module installed):
                    // `updateFromStorageRecord()` sets the new values on the
                    // existing entity, which keeps its UUID.
                    let mut entity = ConfigEntity::from_values(t, existing.data().clone());
                    for (k, v) in data.iter() {
                        entity.set(&key_text(k), v.clone());
                    }
                    storage.save(&mut entity).await?;
                }
            } else {
                let mut c = self.factory.get_editable(&name).await?;
                c.set_data(data);
                c.save().await?;
            }
            written.push(name);
        }
        Ok(written)
    }

    /// `ConfigEntityStorage::updateConfigKeyStore()` for a new entity: the
    /// name under `uuid:<uuid>` and under each lookup key.
    async fn update_key_store(
        &self,
        t: &ConfigEntityType,
        name: &str,
        entity: &ConfigEntity,
    ) -> Result<(), InstallError> {
        let collection = format!("config.entity.key_store.{}", t.id());
        // getLookupKeys(): `uuid` and the entity type's lookup keys.
        let mut keys = vec!["uuid".to_owned()];
        for k in t.lookup_keys() {
            if !keys.contains(k) {
                keys.push(k.clone());
            }
        }
        for key in keys {
            let Some(v) = entity.get(&key) else { continue };
            let text = match v {
                Value::String(s) => String::from_utf8_lossy(s).into_owned(),
                Value::Int(i) => i.to_string(),
                Value::Bool(b) => {
                    if *b {
                        "1".into()
                    } else {
                        String::new()
                    }
                }
                _ => continue,
            };
            self.kv
                .append(&collection, &format!("{key}:{text}"), Value::str(name))
                .await?;
        }
        Ok(())
    }

    /// The names that exist in the active storage.
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn existing(&self) -> Result<Vec<String>, InstallError> {
        Ok(self.factory.list_all("").await?)
    }
}

/// The dependencies of a config object (`dependencies.module|theme|config`
/// and `dependencies.enforced.*`).
#[must_use]
pub fn dependencies(data: &PhpArray, kind: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut collect = |v: Option<&Value>| {
        if let Some(Value::Array(a)) = v {
            for (_, x) in a.iter() {
                if let Some(s) = x.as_str() {
                    out.push(s.to_owned());
                }
            }
        }
    };
    if let Some(Value::Array(d)) = data.get("dependencies") {
        collect(d.get(kind));
        if let Some(Value::Array(e)) = d.get("enforced") {
            collect(e.get(kind));
        }
    }
    out
}

/// `ConfigInstaller::validateDependencies()`: without `dependencies` the
/// provider must be enabled; otherwise every `module`/`theme` dependency
/// (with `enforced` ones and the provider) must be enabled and every
/// `config` dependency must be in `all_config`.
#[must_use]
pub fn dependencies_met(
    name: &str,
    data: &PhpArray,
    enabled: &[String],
    all_config: &[String],
) -> bool {
    let provider = name.split('.').next().unwrap_or_default();
    if data.get("dependencies").is_none() {
        return enabled.iter().any(|e| e == provider);
    }
    let modules_ok = dependencies(data, "module")
        .iter()
        .chain(dependencies(data, "theme").iter())
        .chain(std::iter::once(&provider.to_owned()))
        .all(|m| enabled.contains(m));
    let config_ok = dependencies(data, "config")
        .iter()
        .all(|c| all_config.contains(c));
    modules_ok && config_ok
}

/// A key as text.
#[must_use]
pub fn key_text(k: &ArrayKey) -> String {
    String::from_utf8_lossy(&k.to_php_string()).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn yaml(text: &str) -> PhpArray {
        match rupal_yaml::decode(text.as_bytes()) {
            Ok(Value::Array(a)) => a,
            other => panic!("{other:?}"),
        }
    }

    fn keys(a: &PhpArray) -> Vec<String> {
        a.iter().map(|(k, _)| key_text(k)).collect()
    }

    /// `example` on a fresh minimal site (golden
    /// `rupal-recipe/tests/fixtures/recipes-golden/each/example.json`): PHP
    /// saves node's optional `views.view.content` as simple config because
    /// views is not installed; core's own types stay defined.
    #[tokio::test]
    async fn entity_types_of_installed_modules_only() {
        let conn = rupal_database::Connection::connect("sqlite::memory:", Default::default())
            .await
            .unwrap();
        let storage = rupal_config::DatabaseStorage::without_caches(&conn);
        let factory = ConfigFactory::new(&storage);
        let kv = KeyValueWriter::new(&conn);
        let all = ConfigInstaller::new(&factory, &kv, "en");
        assert!(all.entity_type_of("views.view.content").is_some());
        let modules = vec!["node".to_owned(), "system".to_owned()];
        let some = all.clone_syncing().with_installed_modules(&modules);
        assert!(some.entity_type_of("views.view.content").is_none());
        assert_eq!(
            some.entity_type_of("node.type.page")
                .map(|t| t.id().to_owned()),
            Some("node_type".to_owned())
        );
        assert!(some.entity_type_of("core.date_format.long").is_some());
    }

    /// The standard profile's `core.entity_form_display.media.image.default`
    /// as PHP stores it after `drush pm:install media` (golden
    /// `tests/fixtures/pm/install-media.json`): `init()` adds the `path`
    /// widget (weight 30) and its module, `preSave()` sorts `hidden`.
    #[test]
    fn media_display_init_and_presave_like_php() {
        let form = yaml(
            "dependencies:\n  config: [a]\n  module: [image]\nid: media.image.default\ntargetEntityType: media\nbundle: image\nmode: default\ncontent:\n  status: {type: boolean_checkbox, weight: 100}\n  created: {type: datetime_timestamp, weight: 10}\nhidden:\n  uid: true\n  name: true\n",
        );
        let out = display_pre_save("core.entity_form_display.media.image.default", &form);
        let content = out.get("content").and_then(Value::as_array).unwrap();
        assert_eq!(keys(content), ["created", "path", "status"]);
        let path = content.get("path").and_then(Value::as_array).unwrap();
        assert_eq!(
            keys(path),
            [
                "type",
                "weight",
                "region",
                "settings",
                "third_party_settings"
            ]
        );
        let hidden = out.get("hidden").and_then(Value::as_array).unwrap();
        assert_eq!(keys(hidden), ["name", "uid"]);
        let modules = out
            .get("dependencies")
            .and_then(|d| d.get("module"))
            .and_then(Value::as_array)
            .unwrap();
        let names: Vec<&str> = modules.iter().filter_map(|(_, v)| v.as_str()).collect();
        assert_eq!(names, ["image", "path"]);
        // A view display gets no form widget; other config is unchanged.
        let view = display_pre_save("core.entity_view_display.media.image.default", &form);
        assert!(view.get("content").and_then(|c| c.get("path")).is_none());
        assert_eq!(display_pre_save("system.site", &form), form);
    }
}
