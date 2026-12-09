//! Configuration translation of the locale module (`LocaleConfigManager`,
//! `LocaleDefaultConfigStorage`, `LocaleConfigBatch`).
//!
//! Shipped configuration (the `config/install` and `config/optional` files
//! of the installed extensions and the predefined languages) is read through
//! the config schema; each translatable string gets a `locales_source` row
//! with a `configuration` location, and the translations of a language are
//! written to the `language.<langcode>` config collection.
//!
//! Callers: the `.po` import ([`crate::import`]: the refresh step of
//! `LocaleImportBatch` and drush's `locale_config_batch_update_components()`)
//! and the submit of the translate form (`TranslateEditForm::submitForm()`).

use std::collections::HashMap;

use indexmap::IndexMap;
use rupal_config::DatabaseStorage;
use rupal_config::default_config::{self, Collection};
use rupal_config::schema::{ElementClass, NodeId, SchemaRegistry, TypedConfig};
use rupal_database::{Connection, Value as Db, args};
use rupal_php_compat::{ArrayKey, PhpArray, Value};

use crate::Error;

/// `\Drupal::VERSION`: the version of the `configuration` locations.
pub const VERSION: &str = "12.0.0-rc1";

pub use rupal_module_language::language::STANDARD_LANGUAGES;

/// The English name of a standard language.
#[must_use]
pub fn standard_language_name(langcode: &str) -> Option<&'static str> {
    STANDARD_LANGUAGES
        .iter()
        .find(|(c, _)| *c == langcode)
        .map(|(_, n)| *n)
}

fn other(e: impl std::fmt::Display) -> Error {
    Error::Other(e.to_string())
}

/// The installed extensions of a site (`core.extension`).
#[derive(Debug, Clone, Default)]
pub struct InstalledExtensions {
    /// The modules in `core.extension` order (weight, name).
    pub modules: Vec<String>,
    /// The themes in `core.extension` order.
    pub themes: Vec<String>,
    /// The install profile.
    pub profile: Option<String>,
}

impl InstalledExtensions {
    /// Reads `core.extension` of the active storage.
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn load(conn: &Connection) -> Result<Self, Error> {
        let data = DatabaseStorage::new(conn)
            .read("", "core.extension")
            .await
            .map_err(other)?;
        let keys = |k: &str| -> Vec<String> {
            data.as_ref()
                .and_then(|d| d.as_array())
                .and_then(|d| d.get(k))
                .and_then(Value::as_array)
                .map(|a| {
                    a.iter()
                        .map(|(k, _)| String::from_utf8_lossy(&k.to_php_string()).into_owned())
                        .collect()
                })
                .unwrap_or_default()
        };
        let profile = data
            .as_ref()
            .and_then(|d| d.as_array())
            .and_then(|d| d.get("profile"))
            .and_then(Value::as_str)
            .map(str::to_owned);
        Ok(Self {
            modules: keys("module"),
            themes: keys("theme"),
            profile,
        })
    }
}

/// `LocaleDefaultConfigStorage`: the shipped configuration of the installed
/// extensions (`ExtensionInstallStorage` of the default config `install`
/// and `optional`, the profile first; from the crates) and the
/// predefined languages.
#[derive(Debug, Clone, Default)]
pub struct DefaultConfigStorage {
    /// `install`: name → data, in `getAllFolders()` order.
    required: IndexMap<String, PhpArray>,
    /// `optional`: name → data.
    optional: IndexMap<String, PhpArray>,
    /// `predefinedConfiguredLanguages()`.
    languages: Vec<String>,
}

/// The default config of one extension (`getComponentNames()` of its
/// folder, file name order); `$this->folders += ...`: the first wins.
fn add_objects(
    extension: &str,
    collection: Collection,
    out: &mut IndexMap<String, PhpArray>,
) -> Result<(), Error> {
    for (name, data) in default_config::objects(extension, collection).map_err(other)? {
        out.entry(name).or_insert(data);
    }
    Ok(())
}

impl DefaultConfigStorage {
    /// Builds the storage of a site.
    ///
    /// # Errors
    ///
    /// A default config document that does not decode, or a database error.
    pub async fn load(conn: &Connection, ext: &InstalledExtensions) -> Result<Self, Error> {
        let folders = |collection: Collection| -> Result<IndexMap<String, PhpArray>, Error> {
            let mut rest = IndexMap::new();
            add_objects("core", collection, &mut rest)?;
            for name in ext.modules.iter().chain(&ext.themes) {
                if Some(name) == ext.profile.as_ref() {
                    continue;
                }
                add_objects(name, collection, &mut rest)?;
            }
            // `$profile_folders + $this->folders`.
            let mut out = IndexMap::new();
            if let Some(p) = ext.profile.as_ref() {
                add_objects(p, collection, &mut out)?;
            }
            for (k, v) in rest {
                out.entry(k).or_insert(v);
            }
            Ok(out)
        };
        let required = folders(Collection::Install)?;
        let optional = folders(Collection::Optional)?;
        let languages = DatabaseStorage::new(conn)
            .list_all("", "language.entity.")
            .await
            .map_err(other)?
            .into_iter()
            .filter(|n| standard_language_name(n.trim_start_matches("language.entity.")).is_some())
            .collect();
        Ok(Self {
            required,
            optional,
            languages,
        })
    }

    /// `listAll()`: required, optional, then the predefined languages
    /// (`array_unique()`).
    #[must_use]
    pub fn list_all(&self) -> Vec<String> {
        let mut out: IndexMap<String, ()> = IndexMap::new();
        for n in self
            .required
            .keys()
            .chain(self.optional.keys())
            .chain(&self.languages)
        {
            out.entry(n.clone()).or_insert(());
        }
        out.into_keys().collect()
    }

    /// `read($name)`.
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn read(&self, conn: &Connection, name: &str) -> Result<Option<PhpArray>, Error> {
        if let Some(data) = self.required.get(name).or_else(|| self.optional.get(name)) {
            return Ok(Some(data.clone()));
        }
        if let Some(langcode) = name.strip_prefix("language.entity.")
            && let Some(label) = standard_language_name(langcode)
        {
            let mut data = match DatabaseStorage::new(conn)
                .read("", name)
                .await
                .map_err(other)?
            {
                Some(Value::Array(a)) => a,
                _ => PhpArray::new(),
            };
            data.insert("label", Value::str(label));
            return Ok(Some(data));
        }
        Ok(None)
    }
}

/// A translatable part of a config object (`getTranslatableData()`): a
/// string with its context, or the translatable children of a mapping or
/// sequence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Translatable {
    /// `TranslatableMarkup($value, [], ['context' => ...])`.
    String {
        /// The source string.
        source: String,
        /// `translation context` (empty: none).
        context: String,
    },
    /// The translatable children, in value key order.
    Map(Vec<(ArrayKey, Translatable)>),
}

impl Translatable {
    fn get(&self, key: &ArrayKey) -> Option<&Translatable> {
        match self {
            Self::Map(m) => m.iter().find(|(k, _)| k == key).map(|(_, v)| v),
            Self::String { .. } => None,
        }
    }
}

/// `saveCustomizedTranslation()`'s condition: a new translation
/// (`existing` is `None`) is saved when it differs from the source (the
/// form prefills the source); an existing one when it was empty and the
/// value differs from the source, or when the value changes it.
fn customized_translation_changes(source: &str, existing: Option<&str>, new: &str) -> bool {
    let empty = |s: &str| s.is_empty() || s == "0";
    match existing {
        None => source != new,
        Some(e) if empty(e) => source != new,
        Some(e) => new != e,
    }
}

fn scalar_string(v: &Value) -> Option<String> {
    match v {
        Value::String(s) => Some(String::from_utf8_lossy(s).into_owned()),
        Value::Int(i) => Some(i.to_string()),
        Value::Float(f) => Some(f.to_string()),
        Value::Bool(b) => Some(if *b { "1".to_owned() } else { String::new() }),
        _ => None,
    }
}

/// `getTranslatableData()` of one element.
fn translatable_data(tree: &TypedConfig, id: NodeId) -> Option<Translatable> {
    let node = tree.node(id);
    let traversable = node.class.is_array_element() || node.class == ElementClass::Undefined;
    if traversable {
        let mut out = Vec::new();
        for child in &node.children {
            if let Some(t) = translatable_data(tree, *child) {
                let key = ArrayKey::php(
                    tree.node(*child)
                        .name
                        .as_deref()
                        .unwrap_or_default()
                        .as_bytes(),
                );
                out.push((key, t));
            }
        }
        return (!out.is_empty()).then_some(Translatable::Map(out));
    }
    let translatable = node
        .definition
        .get("translatable")
        .is_some_and(rupal_component::nested_array::php_truthy);
    if !translatable {
        return None;
    }
    let value = match &node.value {
        Value::Null => return None,
        v => scalar_string(v)?,
    };
    if value.is_empty() {
        return None;
    }
    let context = node
        .definition
        .get("translation context")
        .and_then(scalar_string)
        .unwrap_or_default();
    Some(Translatable::String {
        source: value,
        context,
    })
}

/// `filterOverride()`.
fn filter_override(data: &PhpArray, translatable: &Translatable) -> PhpArray {
    let mut out = PhpArray::new();
    for (key, value) in data.iter() {
        match translatable.get(key) {
            Some(t) => {
                if let Value::Array(a) = value {
                    let v = filter_override(a, t);
                    if !v.is_empty() {
                        out.insert(key.clone(), Value::Array(v));
                    }
                }
            }
            None => out.insert(key.clone(), value.clone()),
        }
    }
    out
}

/// A string of a configuration location (`translations[$name][$langcode]`).
#[derive(Debug, Clone)]
struct Entry {
    lid: i64,
    /// The translation (`isTranslation()`).
    translation: Option<String>,
}

/// `LocaleConfigManager`.
#[derive(Debug)]
pub struct LocaleConfigManager<'c> {
    conn: &'c Connection,
    default: DefaultConfigStorage,
    registry: SchemaRegistry,
    translate_english: bool,
    /// `$this->translations`: (name, langcode) → (context, source) → entry.
    translations: HashMap<(String, String), HashMap<(String, String), Entry>>,
}

impl<'c> LocaleConfigManager<'c> {
    /// The manager of a site.
    ///
    /// # Errors
    ///
    /// The schema or the extensions could not be read, or a database error.
    pub async fn load(conn: &'c Connection) -> Result<Self, Error> {
        let ext = InstalledExtensions::load(conn).await?;
        let default = DefaultConfigStorage::load(conn, &ext).await?;
        let registry = SchemaRegistry::installed(ext.profile.as_deref(), &ext.modules, &ext.themes)
            .map_err(other)?;
        let settings = DatabaseStorage::new(conn)
            .read("", "locale.settings")
            .await
            .map_err(other)?;
        let translate_english = settings
            .as_ref()
            .and_then(Value::as_array)
            .and_then(|s| s.get("translate_english"))
            .is_some_and(rupal_component::nested_array::php_truthy);
        Ok(Self {
            conn,
            default,
            registry,
            translate_english,
            translations: HashMap::new(),
        })
    }

    /// The default config storage.
    #[must_use]
    pub fn default_storage(&self) -> &DefaultConfigStorage {
        &self.default
    }

    /// `LocaleLanguages::isTranslatable()`.
    #[must_use]
    pub fn is_translatable(&self, langcode: &str) -> bool {
        langcode != "en" || self.translate_english
    }

    async fn active(&self, collection: &str, name: &str) -> Result<Option<PhpArray>, Error> {
        Ok(
            match DatabaseStorage::new(self.conn)
                .read(collection, name)
                .await
                .map_err(other)?
            {
                Some(Value::Array(a)) => Some(a),
                Some(_) => Some(PhpArray::new()),
                None => None,
            },
        )
    }

    /// `getDefaultConfigLangcode()`.
    async fn default_config_langcode(&self, name: &str) -> Result<Option<String>, Error> {
        let entity_type = config_entity_type_by_name(name);
        let ok = match entity_type.as_deref() {
            None | Some("configurable_language") => true,
            Some(_) => self.active("", name).await?.is_some_and(|a| {
                a.get("_core")
                    .and_then(Value::as_array)
                    .and_then(|c| c.get("default_config_hash"))
                    .is_some_and(rupal_component::nested_array::php_truthy)
            }),
        };
        if !ok {
            return Ok(None);
        }
        Ok(match self.default.read(self.conn, name).await? {
            Some(shipped) if !shipped.is_empty() => Some(
                shipped
                    .get("langcode")
                    .filter(|v| rupal_component::nested_array::php_truthy(v))
                    .and_then(scalar_string)
                    .unwrap_or_else(|| "en".to_owned()),
            ),
            _ => None,
        })
    }

    /// `getTranslatableDefaultConfig($name)`.
    ///
    /// # Errors
    ///
    /// A database error or a shipped file that does not parse.
    pub async fn translatable_default_config(
        &self,
        name: &str,
    ) -> Result<Option<Translatable>, Error> {
        // isSupported(): shipped in English and in the active storage.
        if self.default_config_langcode(name).await?.as_deref() != Some("en")
            || self.active("", name).await?.is_none()
        {
            return Ok(None);
        }
        let Some(data) = self.default.read(self.conn, name).await? else {
            return Ok(None);
        };
        let Ok(tree) =
            TypedConfig::create_from_name_and_data(&self.registry, name, &Value::Array(data))
        else {
            return Ok(None);
        };
        Ok(translatable_data(&tree, tree.root()))
    }

    /// `translateString($name, $langcode, $source, $context)`.
    async fn translate_string(
        &mut self,
        name: &str,
        langcode: &str,
        source: &str,
        context: &str,
    ) -> Result<Option<String>, Error> {
        if source.is_empty() || source == "0" {
            return Ok(None);
        }
        let key = (name.to_owned(), langcode.to_owned());
        if !self.translations.contains_key(&key) {
            let rows = self
                .conn
                .fetch_all(
                    "SELECT s.[lid], s.[source], s.[context], t.[translation] FROM {locales_source} s \
                     INNER JOIN {locales_location} l ON s.[lid] = l.[sid] \
                     LEFT JOIN {locales_target} t ON t.[lid] = s.[lid] AND t.[language] = :langcode \
                     WHERE l.[type] = 'configuration' AND l.[name] = :name",
                    &args![":langcode" => langcode, ":name" => name],
                )
                .await?;
            let mut map = HashMap::new();
            for r in rows {
                let text = |c: &str| r.get(c).and_then(Db::to_php_string);
                map.insert(
                    (
                        text("context").unwrap_or_default(),
                        text("source").unwrap_or_default(),
                    ),
                    Entry {
                        lid: r.get_i64("lid").unwrap_or(0),
                        translation: text("translation"),
                    },
                );
            }
            self.translations.insert(key.clone(), map);
        }
        let ckey = (context.to_owned(), source.to_owned());
        let cached = self
            .translations
            .get(&key)
            .and_then(|m| m.get(&ckey))
            .cloned();
        let entry = match cached {
            Some(e) => e,
            None => {
                let found = crate::storage::find(self.conn, langcode, source, context).await?;
                let entry = match found {
                    Some(s) => {
                        // findTranslation() checks the version; save() adds
                        // the location.
                        check_version(self.conn, s.lid, &s.version).await?;
                        add_location(self.conn, s.lid, "configuration", name).await?;
                        Entry {
                            lid: s.lid,
                            translation: s.translation,
                        }
                    }
                    None => {
                        let lid = crate::storage::insert_source(self.conn, source, context).await?;
                        add_location(self.conn, lid, "configuration", name).await?;
                        check_version(self.conn, lid, "none").await?;
                        Entry {
                            lid,
                            translation: None,
                        }
                    }
                };
                if let Some(m) = self.translations.get_mut(&key) {
                    m.insert(ckey, entry.clone());
                }
                entry
            }
        };
        let _ = entry.lid;
        Ok(entry.translation)
    }

    /// `processTranslatableData()`.
    async fn process(
        &mut self,
        name: &str,
        active: &PhpArray,
        translatable: &Translatable,
        langcode: &str,
    ) -> Result<PhpArray, Error> {
        let mut out = PhpArray::new();
        let Translatable::Map(items) = translatable else {
            return Ok(out);
        };
        for (key, item) in items {
            let Some(value) = active
                .get(key.clone())
                .filter(|v| !matches!(v, Value::Null))
            else {
                continue;
            };
            match item {
                Translatable::Map(_) => {
                    let Value::Array(sub) = value else { continue };
                    let v = Box::pin(self.process(name, sub, item, langcode)).await?;
                    if !v.is_empty() {
                        out.insert(key.clone(), Value::Array(v));
                    }
                }
                Translatable::String { source, context } => {
                    let v = if self.is_translatable(langcode) {
                        self.translate_string(name, langcode, source, context)
                            .await?
                    } else {
                        Some(source.clone())
                    };
                    if let Some(v) = v.filter(|v| !v.is_empty() && v != "0") {
                        out.insert(key.clone(), Value::str(&v));
                    }
                }
            }
        }
        Ok(out)
    }

    /// `updateConfigTranslations($names, $langcodes)`: the number of config
    /// objects (and overrides) written or deleted.
    ///
    /// # Errors
    ///
    /// A database error or a shipped file that does not parse.
    pub async fn update_config_translations(
        &mut self,
        names: &[String],
        langcodes: &[String],
    ) -> Result<i64, Error> {
        let mut count = 0;
        for name in names {
            let Some(translatable) = self.translatable_default_config(name).await? else {
                continue;
            };
            let active = self.active("", name).await?.unwrap_or_default();
            let active_langcode = active
                .get("langcode")
                .filter(|v| rupal_component::nested_array::php_truthy(v))
                .and_then(scalar_string)
                .unwrap_or_else(|| "en".to_owned());
            for langcode in langcodes {
                let processed = self.process(name, &active, &translatable, langcode).await?;
                if *langcode != active_langcode {
                    let collection = format!("language.{langcode}");
                    let existing = self.active(&collection, name).await?;
                    let mut data = filter_override(
                        existing.as_ref().unwrap_or(&PhpArray::new()),
                        &translatable,
                    );
                    if !processed.is_empty() {
                        data = rupal_component::nested_array::merge_deep_array(
                            &[data, processed],
                            true,
                        );
                    }
                    let same = existing.as_ref().is_some_and(|e| {
                        rupal_php_compat::serialize(&Value::Array(e.clone()))
                            == rupal_php_compat::serialize(&Value::Array(data.clone()))
                    });
                    if data.is_empty() && existing.is_some() {
                        DatabaseStorage::new(self.conn)
                            .delete(&collection, name)
                            .await
                            .map_err(other)?;
                        self.invalidate(name).await?;
                        count += 1;
                    } else if !data.is_empty() && !same {
                        DatabaseStorage::new(self.conn)
                            .write(&collection, name, &Value::Array(data))
                            .await
                            .map_err(other)?;
                        self.invalidate(name).await?;
                        count += 1;
                    }
                } else if self.is_translatable(langcode) {
                    let data = rupal_component::nested_array::merge_deep_array(
                        &[active.clone(), processed],
                        true,
                    );
                    if rupal_php_compat::serialize(&Value::Array(data.clone()))
                        != rupal_php_compat::serialize(&Value::Array(active.clone()))
                    {
                        DatabaseStorage::new(self.conn)
                            .write("", name, &Value::Array(data))
                            .await
                            .map_err(other)?;
                        self.invalidate(name).await?;
                        count += 1;
                    }
                }
            }
        }
        Ok(count)
    }

    /// `LocaleConfigSubscriber::onOverrideChange()` (a `language.<langcode>`
    /// override of `name` saved or deleted by a form, not by locale):
    /// `updateLocaleStorage($override, $langcode, $reference_config)`. Each
    /// translatable string of the override is saved as a customized
    /// `locales_target` translation when it changes the translation; a
    /// string the override lacks but the active config has gets the active
    /// value (`resetExistingTranslations()`). `config` is the override's
    /// data (empty after a delete), `reference` the active config.
    ///
    /// # Errors
    ///
    /// A database error or a shipped file that does not parse.
    pub async fn update_locale_storage(
        &mut self,
        name: &str,
        langcode: &str,
        config: &PhpArray,
        reference: &PhpArray,
    ) -> Result<(), Error> {
        if !self.is_translatable(langcode) {
            return Ok(());
        }
        // isSupported() + getTranslatableDefaultConfig().
        let Some(translatable) = self.translatable_default_config(name).await? else {
            return Ok(());
        };
        self.process_customized(name, config, &translatable, langcode, reference)
            .await
    }

    /// `LocaleConfigSubscriber::processTranslatableData()`.
    async fn process_customized(
        &mut self,
        name: &str,
        config: &PhpArray,
        translatable: &Translatable,
        langcode: &str,
        reference: &PhpArray,
    ) -> Result<(), Error> {
        let Translatable::Map(items) = translatable else {
            return Ok(());
        };
        let isset = |a: &PhpArray, k: &ArrayKey| {
            a.get(k.clone())
                .filter(|v| !matches!(v, Value::Null))
                .cloned()
        };
        for (key, item) in items {
            let Some(value) = isset(config, key) else {
                if let Some(r) = isset(reference, key) {
                    Box::pin(self.reset_existing(name, item, &r, langcode)).await?;
                }
                continue;
            };
            match item {
                Translatable::Map(_) => {
                    let Value::Array(sub) = value else { continue };
                    let r = match isset(reference, key) {
                        Some(Value::Array(r)) => r,
                        _ => PhpArray::new(),
                    };
                    Box::pin(self.process_customized(name, &sub, item, langcode, &r)).await?;
                }
                Translatable::String { source, context } => {
                    if let Some(new) = scalar_string(&value) {
                        self.save_customized_translation(name, source, context, &new, langcode)
                            .await?;
                    }
                }
            }
        }
        Ok(())
    }

    /// `LocaleConfigSubscriber::resetExistingTranslations()`.
    async fn reset_existing(
        &mut self,
        name: &str,
        translatable: &Translatable,
        reference: &Value,
        langcode: &str,
    ) -> Result<(), Error> {
        match translatable {
            Translatable::Map(items) => {
                let Value::Array(r) = reference else {
                    return Ok(());
                };
                for (key, item) in items {
                    if let Some(rv) = r.get(key.clone()).filter(|v| !matches!(v, Value::Null)) {
                        Box::pin(self.reset_existing(name, item, rv, langcode)).await?;
                    }
                }
            }
            Translatable::String { source, context } => {
                if let Some(new) = scalar_string(reference) {
                    self.save_customized_translation(name, source, context, &new, langcode)
                        .await?;
                }
            }
        }
        Ok(())
    }

    /// `LocaleConfigSubscriber::saveCustomizedTranslation()` with
    /// `getStringTranslation()` (the source and its `configuration`
    /// location are made when missing).
    async fn save_customized_translation(
        &mut self,
        name: &str,
        source: &str,
        context: &str,
        new: &str,
        langcode: &str,
    ) -> Result<(), Error> {
        // getStringTranslation(): `if ($source)`.
        if source.is_empty() || source == "0" {
            return Ok(());
        }
        self.translate_string(name, langcode, source, context)
            .await?;
        let key = (name.to_owned(), langcode.to_owned());
        let ckey = (context.to_owned(), source.to_owned());
        let Some(entry) = self
            .translations
            .get(&key)
            .and_then(|m| m.get(&ckey))
            .cloned()
        else {
            return Ok(());
        };
        if !customized_translation_changes(source, entry.translation.as_deref(), new) {
            return Ok(());
        }
        match entry.translation {
            None => {
                crate::storage::insert_translation(self.conn, entry.lid, langcode, new, 1).await?;
            }
            Some(_) => {
                crate::storage::update_translation(self.conn, entry.lid, langcode, new, 1).await?;
            }
        }
        if let Some(e) = self
            .translations
            .get_mut(&key)
            .and_then(|m| m.get_mut(&ckey))
        {
            e.translation = Some(new.to_owned());
        }
        Ok(())
    }

    async fn invalidate(&self, name: &str) -> Result<(), Error> {
        rupal_cache::invalidate_tags_now(self.conn, &[format!("config:{name}")])
            .await
            .map_err(other)
    }

    /// `getComponentNames([])`: every shipped config name.
    #[must_use]
    pub fn component_names(&self) -> Vec<String> {
        self.default.list_all()
    }
}

/// `getStringNames($lids)`: the config names of the `configuration`
/// locations of `lids`, in location order.
///
/// # Errors
///
/// A database error.
pub async fn string_names(conn: &Connection, lids: &[i64]) -> Result<Vec<String>, Error> {
    if lids.is_empty() {
        return Ok(Vec::new());
    }
    let list: Vec<String> = lids.iter().map(i64::to_string).collect();
    let sql = format!(
        "SELECT [name] FROM {{locales_location}} WHERE [sid] IN ({}) AND [type] = 'configuration'",
        list.join(", ")
    );
    let mut out: IndexMap<String, ()> = IndexMap::new();
    for r in conn.fetch_all(&sql, &args![]).await? {
        if let Some(n) = r.get("name").and_then(Db::to_php_string) {
            out.entry(n).or_insert(());
        }
    }
    Ok(out.into_keys().collect())
}

/// `ConfigManager::getEntityTypeIdByName()` for the config entity types of
/// core.
#[must_use]
pub fn config_entity_type_by_name(name: &str) -> Option<String> {
    rupal_config::entity::core_config_entity_types()
        .into_iter()
        .find(|t| {
            t.config_prefix()
                .is_ok_and(|p| name.starts_with(&format!("{p}.")))
        })
        .map(|t| t.id().to_owned())
}

/// `checkVersion()`: sets `version` of a source string to [`VERSION`].
async fn check_version(conn: &Connection, lid: i64, version: &str) -> Result<(), Error> {
    if version != VERSION {
        conn.query(
            "UPDATE {locales_source} SET [version] = :version WHERE [lid] = :lid",
            &args![":version" => VERSION, ":lid" => lid],
        )
        .await?;
    }
    Ok(())
}

/// `updateLocation()` of a new location: a merge on (sid, type, name) that
/// sets `version` (select, then update or insert: an upsert would use up
/// an auto-increment `lid` on MySQL).
async fn add_location(conn: &Connection, sid: i64, kind: &str, name: &str) -> Result<(), Error> {
    let name: String = name.chars().take(255).collect();
    let exists = conn
        .fetch_field(
            "SELECT [lid] FROM {locales_location} WHERE [sid] = :sid AND [type] = :type AND [name] = :name",
            &args![":sid" => sid, ":type" => kind, ":name" => name.as_str()],
        )
        .await?
        .is_some();
    if exists {
        conn.query(
            "UPDATE {locales_location} SET [version] = :version WHERE [sid] = :sid AND [type] = :type AND [name] = :name",
            &args![":version" => VERSION, ":sid" => sid, ":type" => kind, ":name" => name.as_str()],
        )
        .await?;
    } else {
        let mut q = conn.insert("locales_location");
        q.set([
            ("sid", Db::Int(sid)),
            ("type", Db::from(kind)),
            ("name", Db::from(name.as_str())),
            ("version", Db::from(VERSION)),
        ]);
        conn.execute_insert(&q).await?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::customized_translation_changes as changes;

    /// `LocaleConfigSubscriber::saveCustomizedTranslation()`: the German
    /// maintenance message of the config translation form is a new
    /// customized translation; the prefilled source is not saved.
    #[test]
    fn customized_translation_condition() {
        let source = "@site is currently under maintenance.";
        assert!(changes(source, None, "@site wird gewartet."));
        assert!(!changes(source, None, source));
        assert!(changes(source, Some(""), "@site wird gewartet."));
        assert!(!changes(source, Some(""), source));
        assert!(changes(source, Some("alt"), "neu"));
        // Changed back to the source: saved (the .po copy must not win).
        assert!(changes(source, Some("alt"), source));
        assert!(!changes(source, Some("alt"), "alt"));
    }
}
