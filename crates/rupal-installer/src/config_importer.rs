//! The configuration importer:
//! `StorageComparer`, `ConfigImporter` and its validate subscribers
//! (`SystemConfigSubscriber`, `ConfigImportSubscriber`,
//! `BundleConfigImportValidate`, config's `ConfigSubscriber`) of PHP Drupal
//! 12.0.0-rc1, for the import pages of the config module (`config.sync`,
//! `config.import_single`; the UI is in `rupal-module-system`).
//!
//! The source is read into memory ([`StorageData`]): the sync directory, or
//! the active configuration with one object replaced
//! (`StorageReplaceDataWrapper`). The steps are PHP's sync steps
//! (`processExtensions`, `processConfigurations`, `processMissingContent`,
//! `finish`); [`ConfigImporter::run_step`] runs one step to its end.
//!
//! Extensions are installed with the module installer while syncing
//! ([`crate::module_installer::install_syncing`] with a config import
//! source: the modules' simple config from the source, no config entities,
//! no optional config). Config entities are written through
//! `ConfigEntityStorage` while syncing (no dependency calculation), with the
//! storage side of new field storages and fields
//! ([`crate::module_installer::config_created`]) and of deleted roles.
//! field storage updates (`preSaveUpdated()`
//! with PHP's messages; a schema change of empty tables drops and creates
//! them), deletes of fields and field storages without data (the tables,
//! `bundle_field_map`, the `entity.storage_schema.sql` row) and menu deletes
//! with their `menu_link_content` links and `menu_tree` rows.
//!
//! Not ported (refused before anything is written, [`ImportError::NotPorted`]):
//! theme uninstalls, deletes of fields with data (PHP keeps the deleted
//! fields in `state` as objects and purges them on cron), the field purge
//! step of a field type provider's uninstall, index changes of a storage
//! with data, image fields with a default image, menus with static links,
//! field and menu renames, workflow changes while content moderation is
//! installed, collections of config entity renames.

use indexmap::IndexMap;
use rupal_config::entity::{
    ConfigDependencyManager, ConfigEntity, ConfigEntityStorage, ConfigEntityType,
    DependencyCalculation, core_config_entity_types,
};
use rupal_config::schema::SchemaRegistry;
use rupal_config::{ConfigFactory, DatabaseStorage, FileStorage};
use rupal_database::Connection;
use rupal_php_compat::{PhpArray, Value};

use crate::InstallError;
use crate::config::key_text;
use crate::extension::{ExtensionKind, ExtensionList, ModuleGraph};
use crate::module_installer::{self, ModuleOptions};

/// `ConfigImporter::LOCK_NAME`.
pub const LOCK_NAME: &str = "config_importer";

/// An error of the importer.
#[derive(Debug, thiserror::Error)]
pub enum ImportError {
    /// Something that Rupal does not port (the caller answers 501).
    #[error("{0}")]
    NotPorted(String),
    /// A database, config or install error.
    #[error(transparent)]
    Install(#[from] InstallError),
}

impl From<rupal_config::ConfigError> for ImportError {
    fn from(e: rupal_config::ConfigError) -> Self {
        Self::Install(InstallError::Config(e))
    }
}

impl From<rupal_database::Error> for ImportError {
    fn from(e: rupal_database::Error) -> Self {
        Self::Install(InstallError::Database(e))
    }
}

/// A message of the importer: a source string with its placeholders
/// (`t()`), or a plural pair (`formatPlural()`); the caller translates and
/// formats it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Msg {
    /// The source string (the singular of a plural).
    pub text: &'static str,
    /// The plural source string.
    pub plural: Option<&'static str>,
    /// The count of a plural.
    pub count: usize,
    /// The placeholders.
    pub args: Vec<(&'static str, String)>,
}

impl Msg {
    /// The message in English without markup (the command line): the
    /// plural form by count, the placeholders replaced by their values.
    #[must_use]
    pub fn plain(&self) -> String {
        let mut out = match self.plural {
            Some(plural) if self.count != 1 => plural.to_owned(),
            _ => self.text.to_owned(),
        };
        out = out.replace("@count", &self.count.to_string());
        let mut args = self.args.clone();
        // Longer placeholders first (`@name` before `@n`).
        args.sort_by_key(|(k, _)| std::cmp::Reverse(k.len()));
        for (k, v) in args {
            out = out.replace(k, &v);
        }
        out
    }
}

/// `t()` of an importer message (the catalog extractor reads the literal).
fn t(text: &'static str, args: &[(&'static str, &str)]) -> Msg {
    Msg {
        text,
        plural: None,
        count: 0,
        args: args.iter().map(|(k, v)| (*k, (*v).to_owned())).collect(),
    }
}

/// `formatPlural()` of an importer message.
fn format_plural(
    count: usize,
    singular: &'static str,
    plural: &'static str,
    args: &[(&'static str, &str)],
) -> Msg {
    Msg {
        text: singular,
        plural: Some(plural),
        count,
        args: args.iter().map(|(k, v)| (*k, (*v).to_owned())).collect(),
    }
}

/// Config objects of a storage by collection (the default collection `""`
/// first), each collection in `listAll()` order.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct StorageData {
    collections: IndexMap<String, IndexMap<String, Value>>,
}

impl StorageData {
    /// The active configuration of every collection.
    ///
    /// # Errors
    ///
    /// A database or decode error.
    pub async fn active(conn: &Connection) -> Result<Self, ImportError> {
        Self::table(conn, "config").await
    }

    /// The objects of a config table (`config_snapshot`: the snapshot of
    /// the last import); an empty storage when the table does not exist.
    ///
    /// # Errors
    ///
    /// A database or decode error.
    pub async fn table(conn: &Connection, table: &str) -> Result<Self, ImportError> {
        if table != "config" && !conn.table_exists(table).await? {
            return Ok(Self::default());
        }
        let storage = if table == "config" {
            DatabaseStorage::without_caches(conn)
        } else {
            DatabaseStorage::with_table(conn, table)
        };
        let mut out = Self::default();
        let mut collections = vec![String::new()];
        collections.extend(storage.all_collection_names().await?);
        for c in collections {
            let mut objects = IndexMap::new();
            for name in storage.list_all(&c, "").await? {
                if let Some(v) = storage.read(&c, &name).await? {
                    objects.insert(name, v);
                }
            }
            out.collections.insert(c, objects);
        }
        out.collections.entry(String::new()).or_default();
        Ok(out)
    }

    /// The files of a sync directory.
    ///
    /// # Errors
    ///
    /// A file that cannot be read or is not valid YAML.
    pub fn files(storage: &FileStorage) -> Result<Self, ImportError> {
        let mut out = Self::default();
        let mut collections = vec![String::new()];
        collections.extend(storage.all_collection_names()?);
        for c in collections {
            let mut objects = IndexMap::new();
            for name in storage.list_all(&c, "")? {
                if let Some(v) = storage.read(&c, &name)? {
                    objects.insert(name, v);
                }
            }
            out.collections.insert(c, objects);
        }
        Ok(out)
    }

    /// `StorageReplaceDataWrapper::replaceData()` on the default collection.
    pub fn replace(&mut self, name: &str, data: Value) {
        self.collections
            .entry(String::new())
            .or_default()
            .insert(name.to_owned(), data);
    }

    /// `read($name)` of a collection.
    #[must_use]
    pub fn read(&self, collection: &str, name: &str) -> Option<&Value> {
        self.collections.get(collection).and_then(|c| c.get(name))
    }

    /// `exists($name)`.
    #[must_use]
    pub fn exists(&self, collection: &str, name: &str) -> bool {
        self.read(collection, name).is_some()
    }

    /// `listAll()` of a collection.
    #[must_use]
    pub fn list_all(&self, collection: &str) -> Vec<String> {
        self.collections
            .get(collection)
            .map(|c| c.keys().cloned().collect())
            .unwrap_or_default()
    }

    /// `getAllCollectionNames()`: the collections other than the default.
    #[must_use]
    pub fn collection_names(&self) -> Vec<String> {
        self.collections
            .iter()
            .filter(|(c, objects)| !c.is_empty() && !objects.is_empty())
            .map(|(c, _)| c.clone())
            .collect()
    }

    /// The objects of the default collection as arrays (the source of a
    /// module install while syncing).
    #[must_use]
    pub fn default_arrays(&self) -> IndexMap<String, PhpArray> {
        self.collections
            .get("")
            .map(|c| {
                c.iter()
                    .filter_map(|(n, v)| v.as_array().map(|a| (n.clone(), a.clone())))
                    .collect()
            })
            .unwrap_or_default()
    }
}

/// The change list of one collection (`getEmptyChangelist()`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ChangeList {
    /// New objects, in source dependency order.
    pub create: Vec<String>,
    /// Changed objects.
    pub update: Vec<String>,
    /// Removed objects, most dependent first.
    pub delete: Vec<String>,
    /// Renamed config entities (`old::new`).
    pub rename: Vec<String>,
}

impl ChangeList {
    /// The list of an operation.
    #[must_use]
    pub fn of(&self, op: Op) -> &[String] {
        match op {
            Op::Create => &self.create,
            Op::Update => &self.update,
            Op::Delete => &self.delete,
            Op::Rename => &self.rename,
        }
    }

    fn of_mut(&mut self, op: Op) -> &mut Vec<String> {
        match op {
            Op::Create => &mut self.create,
            Op::Update => &mut self.update,
            Op::Delete => &mut self.delete,
            Op::Rename => &mut self.rename,
        }
    }

    /// No change.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.create.is_empty()
            && self.update.is_empty()
            && self.delete.is_empty()
            && self.rename.is_empty()
    }

    /// `addChangeList()`: appends the names not listed yet; with a sort
    /// order, the list is put in that order.
    fn add(&mut self, op: Op, changes: &[String], sort_order: Option<&[String]>) {
        let list = self.of_mut(op);
        for c in changes {
            if !list.contains(c) {
                list.push(c.clone());
            }
        }
        if let Some(order) = sort_order {
            let sorted: Vec<String> = order.iter().filter(|n| list.contains(n)).cloned().collect();
            *list = sorted;
        }
    }
}

/// A change operation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Op {
    /// `create`.
    Create,
    /// `update`.
    Update,
    /// `delete`.
    Delete,
    /// `rename`.
    Rename,
}

impl Op {
    /// The PHP name.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Create => "create",
            Self::Update => "update",
            Self::Delete => "delete",
            Self::Rename => "rename",
        }
    }

    /// The order of `getNextConfigurationOperation()`.
    pub const PROCESS_ORDER: [Op; 4] = [Op::Delete, Op::Create, Op::Rename, Op::Update];
}

/// `StorageComparer::createChangelist()` of `source` against `target`.
#[derive(Debug, Clone, Default)]
pub struct StorageComparer {
    changelist: IndexMap<String, ChangeList>,
    source_names: IndexMap<String, Vec<String>>,
    target_names: IndexMap<String, Vec<String>>,
}

/// `ConfigDependencyManager::setData()->sortAll()`.
fn sort_all(data: &StorageData, collection: &str) -> Vec<String> {
    let Some(objects) = data.collections.get(collection) else {
        return Vec::new();
    };
    let mut manager = ConfigDependencyManager::default();
    manager.set_data(objects.iter().map(|(n, v)| (n.clone(), v)));
    let mut sorted = manager.sort_all();
    for n in objects.keys() {
        if !sorted.contains(n) {
            sorted.push(n.clone());
        }
    }
    sorted
}

impl StorageComparer {
    /// `createChangelist()`.
    #[must_use]
    pub fn new(source: &StorageData, target: &StorageData) -> Self {
        let mut me = Self::default();
        for collection in Self::all_collection_names_of(source, target) {
            let (source_names, target_names) = if collection.is_empty() {
                (sort_all(source, ""), sort_all(target, ""))
            } else {
                (source.list_all(&collection), target.list_all(&collection))
            };
            let mut list = ChangeList::default();
            // addChangelistCreate()
            let creates: Vec<String> = source_names
                .iter()
                .filter(|n| !target_names.contains(n))
                .cloned()
                .collect();
            list.add(Op::Create, &creates, None);
            // addChangelistUpdate()
            let mut recreates = Vec::new();
            for name in source_names.iter().filter(|n| target_names.contains(n)) {
                let s = source.read(&collection, name);
                let t = target.read(&collection, name);
                if s != t {
                    let s_uuid = s.and_then(|v| v.get("uuid"));
                    let t_uuid = t.and_then(|v| v.get("uuid"));
                    if s_uuid.is_some() && s_uuid != t_uuid {
                        recreates.push(name.clone());
                    } else {
                        list.add(Op::Update, std::slice::from_ref(name), None);
                    }
                }
            }
            if !recreates.is_empty() {
                list.add(Op::Create, &recreates, Some(&source_names));
                let reversed: Vec<String> = target_names.iter().rev().cloned().collect();
                list.add(Op::Delete, &recreates, Some(&reversed));
            }
            // addChangelistDelete()
            let deletes: Vec<String> = target_names
                .iter()
                .rev()
                .filter(|n| !source_names.contains(n))
                .cloned()
                .collect();
            list.add(Op::Delete, &deletes, None);
            // addChangelistRename()
            if collection.is_empty() && !list.create.is_empty() && !list.delete.is_empty() {
                let mut create_uuids: IndexMap<String, String> = IndexMap::new();
                for name in &source_names {
                    if let Some(Value::String(u)) =
                        source.read("", name).and_then(|v| v.get("uuid"))
                        && list.create.contains(name)
                    {
                        create_uuids.insert(String::from_utf8_lossy(u).into_owned(), name.clone());
                    }
                }
                let mut renames = Vec::new();
                for name in &target_names {
                    if let Some(Value::String(u)) =
                        target.read("", name).and_then(|v| v.get("uuid"))
                        && let Some(new_name) =
                            create_uuids.get(String::from_utf8_lossy(u).as_ref())
                    {
                        list.create.retain(|n| n != new_name);
                        list.delete.retain(|n| n != name);
                        renames.push(format!("{name}::{new_name}"));
                    }
                }
                list.add(Op::Rename, &renames, None);
            }
            me.source_names.insert(collection.clone(), source_names);
            me.target_names.insert(collection.clone(), target_names);
            me.changelist.insert(collection, list);
        }
        me
    }

    fn all_collection_names_of(source: &StorageData, target: &StorageData) -> Vec<String> {
        let mut out = vec![String::new()];
        for c in source
            .collection_names()
            .into_iter()
            .chain(target.collection_names())
        {
            if !out.contains(&c) {
                out.push(c);
            }
        }
        out
    }

    /// `getAllCollectionNames()`: the default collection first.
    #[must_use]
    pub fn collection_names(&self) -> Vec<String> {
        self.changelist.keys().cloned().collect()
    }

    /// `getChangelist(NULL, $collection)`.
    #[must_use]
    pub fn changelist(&self, collection: &str) -> ChangeList {
        self.changelist.get(collection).cloned().unwrap_or_default()
    }

    /// `hasChanges()`.
    #[must_use]
    pub fn has_changes(&self) -> bool {
        self.changelist.values().any(|l| !l.is_empty())
    }

    /// `moveRenameToUpdate()`.
    fn move_rename_to_update(&mut self, rename: &str) {
        let Some((_, new_name)) = rename.split_once("::") else {
            return;
        };
        let order = self.source_names.get("").cloned().unwrap_or_default();
        if let Some(list) = self.changelist.get_mut("") {
            list.rename.retain(|r| r != rename);
            list.add(Op::Update, &[new_name.to_owned()], Some(&order));
        }
    }
}

/// `StorageComparer::validateSiteUuid()`.
#[must_use]
pub fn validate_site_uuid(source: &StorageData, target: &StorageData) -> bool {
    let Some(t) = target.read("", "system.site") else {
        return true;
    };
    match source.read("", "system.site") {
        Some(s) => s.get("uuid").is_some() && s.get("uuid") == t.get("uuid"),
        None => false,
    }
}

/// The extension changes (`createExtensionChangelist()`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ExtensionChanges {
    /// Modules to install, dependencies first.
    pub module_install: Vec<String>,
    /// Modules to uninstall, dependents first.
    pub module_uninstall: Vec<String>,
    /// Themes to install.
    pub theme_install: Vec<String>,
    /// Themes to uninstall.
    pub theme_uninstall: Vec<String>,
}

impl ExtensionChanges {
    /// The number of extensions to process.
    #[must_use]
    pub fn total(&self) -> usize {
        self.module_install.len()
            + self.module_uninstall.len()
            + self.theme_install.len()
            + self.theme_uninstall.len()
    }
}

/// A sync step (`initialize()`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    /// `ConfigImporterFieldPurger::process` (field's
    /// `configImportStepsAlter()`).
    FieldPurge,
    /// `processExtensions`.
    ProcessExtensions,
    /// `processConfigurations`.
    ProcessConfigurations,
    /// `processMissingContent`.
    ProcessMissingContent,
    /// `finish`.
    Finish,
}

impl Step {
    /// The method name.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::FieldPurge => "ConfigImporterFieldPurger::process",
            Self::ProcessExtensions => "processExtensions",
            Self::ProcessConfigurations => "processConfigurations",
            Self::ProcessMissingContent => "processMissingContent",
            Self::Finish => "finish",
        }
    }

    /// A step by method name.
    #[must_use]
    pub fn from_name(name: &str) -> Option<Self> {
        [
            Self::FieldPurge,
            Self::ProcessExtensions,
            Self::ProcessConfigurations,
            Self::ProcessMissingContent,
            Self::Finish,
        ]
        .into_iter()
        .find(|s| s.name() == name)
    }
}

/// What a module or theme is to the validation.
#[derive(Debug, Clone)]
struct ExtInfo {
    label: String,
    /// All dependencies (`requires`).
    requires: Vec<String>,
    /// The module dependencies of a theme.
    module_dependencies: Vec<String>,
    /// `required_by`.
    required_by: Vec<String>,
    /// `info['required']`.
    required: bool,
    weight: i64,
}

/// The modules and themes the binary knows.
#[derive(Debug, Clone)]
struct Extensions {
    list: ExtensionList,
    modules: IndexMap<String, ExtInfo>,
    themes: IndexMap<String, ExtInfo>,
}

fn names_of(v: Option<&Value>) -> Vec<String> {
    v.and_then(Value::as_array)
        .map(|a| a.iter().map(|(k, _)| key_text(k)).collect())
        .unwrap_or_default()
}

impl Extensions {
    fn new(profile: &str) -> Self {
        let list = ExtensionList::declared();
        let graph: ModuleGraph = list.module_graph(profile);
        let mut modules = IndexMap::new();
        for e in list.of_kind(ExtensionKind::Module).chain(
            list.get(profile)
                .filter(|p| p.kind == ExtensionKind::Profile),
        ) {
            modules.insert(
                e.name.clone(),
                ExtInfo {
                    label: e.label.clone(),
                    requires: graph.requires(&e.name).to_vec(),
                    module_dependencies: Vec::new(),
                    required_by: graph.required_by(&e.name).to_vec(),
                    required: e.required,
                    weight: graph.weight(&e.name),
                },
            );
        }
        let mut themes: IndexMap<String, ExtInfo> = IndexMap::new();
        for e in list.of_kind(ExtensionKind::Theme) {
            let mut requires = Vec::new();
            let mut base = e
                .info
                .get("base theme")
                .and_then(Value::as_str)
                .map(str::to_owned);
            while let Some(b) = base.filter(|b| !requires.contains(b) && b != &e.name) {
                requires.push(b.clone());
                base = list
                    .get(&b)
                    .and_then(|x| x.info.get("base theme"))
                    .and_then(Value::as_str)
                    .map(str::to_owned);
            }
            let module_dependencies = e.dependencies.clone();
            requires.extend(module_dependencies.iter().cloned());
            themes.insert(
                e.name.clone(),
                ExtInfo {
                    label: e.label.clone(),
                    requires,
                    module_dependencies,
                    required_by: Vec::new(),
                    required: false,
                    weight: 0,
                },
            );
        }
        for t in rupal_template::themes() {
            let requires: Vec<String> = rupal_template::chain(t.name)
                .iter()
                .skip(1)
                .map(|b| b.name.to_owned())
                .collect();
            themes.insert(
                t.name.to_owned(),
                ExtInfo {
                    label: t.label.to_owned(),
                    requires,
                    module_dependencies: Vec::new(),
                    required_by: Vec::new(),
                    required: false,
                    weight: 0,
                },
            );
        }
        let reverse: Vec<(String, String)> = themes
            .iter()
            .flat_map(|(n, i)| i.requires.iter().map(move |r| (r.clone(), n.clone())))
            .collect();
        for (required, by) in reverse {
            if let Some(info) = themes.get_mut(&required) {
                info.required_by.push(by);
            }
        }
        Self {
            list,
            modules,
            themes,
        }
    }

    fn module_label(&self, name: &str) -> String {
        self.modules
            .get(name)
            .map_or_else(|| name.to_owned(), |m| m.label.clone())
    }

    fn theme_label(&self, name: &str) -> String {
        self.themes
            .get(name)
            .map_or_else(|| name.to_owned(), |m| m.label.clone())
    }
}

/// `ConfigImporter`.
#[derive(Debug, Clone)]
pub struct ConfigImporter {
    source: StorageData,
    target: StorageData,
    comparer: StorageComparer,
    extensions: ExtensionChanges,
    errors: Vec<Msg>,
    /// `processedSystemTheme`.
    pub processed_system_theme: bool,
    /// Config entity types changed (their list cache tags are invalidated).
    changed_types: Vec<String>,
    /// `getFieldStoragesToPurge()` found storages at validation: the steps
    /// start with [`Step::FieldPurge`].
    field_purge: bool,
}

/// The import of one config object, decided before anything is written.
fn not_ported_change(name: &str, op: Op, content_moderation: bool) -> Option<String> {
    let what = |s: &str| Some(format!("importing {s} ({} {name})", op.name()));
    if op == Op::Rename {
        if name.starts_with("field.storage.") {
            return what("the rename of a field storage");
        }
        if name.starts_with("field.field.") {
            return what("the rename of a field");
        }
        if name.starts_with("system.menu.") {
            return what("the rename of a menu");
        }
    }
    if content_moderation
        && name.starts_with("workflows.workflow.")
        && matches!(op, Op::Update | Op::Delete)
    {
        return what("a workflow change while content moderation is installed");
    }
    None
}

impl ConfigImporter {
    /// An importer of `source` into the active configuration of `conn`.
    ///
    /// # Errors
    ///
    /// A database or decode error.
    pub async fn new(conn: &Connection, source: StorageData) -> Result<Self, ImportError> {
        let target = StorageData::active(conn).await?;
        let comparer = StorageComparer::new(&source, &target);
        Ok(Self {
            source,
            target,
            comparer,
            extensions: ExtensionChanges::default(),
            errors: Vec::new(),
            processed_system_theme: false,
            changed_types: Vec::new(),
            field_purge: false,
        })
    }

    /// `createExtensionChangelist()` without the validation (the steps of
    /// an import that was validated in an earlier request).
    pub fn prepare(&mut self) {
        let profile = Self::core_extension(&self.target)
            .and_then(|c| c.get("profile"))
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned();
        let ext = Extensions::new(&profile);
        self.create_extension_changelist(&ext);
    }

    /// The storage comparer.
    #[must_use]
    pub fn comparer(&self) -> &StorageComparer {
        &self.comparer
    }

    /// The source storage.
    #[must_use]
    pub fn source(&self) -> &StorageData {
        &self.source
    }

    /// `getErrors()`.
    #[must_use]
    pub fn errors(&self) -> &[Msg] {
        &self.errors
    }

    /// `getExtensionChangelist()`.
    #[must_use]
    pub fn extension_changes(&self) -> &ExtensionChanges {
        &self.extensions
    }

    fn log_error(&mut self, m: Msg) {
        self.errors.push(m);
    }

    fn core_extension(data: &StorageData) -> Option<&Value> {
        data.read("", "core.extension")
    }

    /// `createExtensionChangelist()`.
    fn create_extension_changelist(&mut self, ext: &Extensions) {
        self.extensions = ExtensionChanges::default();
        let (Some(current), Some(new)) = (
            Self::core_extension(&self.target),
            Self::core_extension(&self.source),
        ) else {
            return;
        };
        let cur_modules = names_of(current.get("module"));
        let new_modules = names_of(new.get("module"));
        // array_multisort(weights ASC, names DESC).
        let mut module_list: Vec<(&String, i64)> =
            ext.modules.iter().map(|(n, i)| (n, i.weight)).collect();
        module_list.sort_by(|a, b| a.1.cmp(&b.1).then_with(|| b.0.cmp(a.0)));
        self.extensions.module_uninstall = module_list
            .iter()
            .filter(|(n, _)| cur_modules.contains(n) && !new_modules.contains(n))
            .map(|(n, _)| (*n).clone())
            .collect();
        let mut required: Vec<(String, i64)> = Vec::new();
        let mut non_required: Vec<(String, i64)> = Vec::new();
        for m in new_modules.iter().filter(|m| !cur_modules.contains(m)) {
            let Some(info) = ext.modules.get(m) else {
                continue;
            };
            if info.required {
                required.push((m.clone(), info.weight));
            } else {
                non_required.push((m.clone(), info.weight));
            }
        }
        // arsort(): descending weight, stable.
        required.sort_by_key(|r| std::cmp::Reverse(r.1));
        non_required.sort_by_key(|r| std::cmp::Reverse(r.1));
        let mut install: Vec<String> = required
            .into_iter()
            .chain(non_required)
            .map(|(n, _)| n)
            .collect();
        if let Some(profile) = new.get("profile").and_then(Value::as_str)
            && let Some(pos) = install.iter().position(|m| m == profile)
        {
            let p = install.remove(pos);
            install.push(p);
        }
        self.extensions.module_install = install;
        let cur_themes = names_of(current.get("theme"));
        let new_themes = names_of(new.get("theme"));
        let mut theme_list: Vec<(&String, i64)> =
            ext.themes.iter().map(|(n, i)| (n, i.weight)).collect();
        theme_list.sort_by(|a, b| a.1.cmp(&b.1).then_with(|| b.0.cmp(a.0)));
        self.extensions.theme_uninstall = theme_list
            .iter()
            .filter(|(n, _)| cur_themes.contains(n) && !new_themes.contains(n))
            .map(|(n, _)| (*n).clone())
            .collect();
        self.extensions.theme_install = theme_list
            .iter()
            .rev()
            .filter(|(n, _)| new_themes.contains(n) && !cur_themes.contains(n))
            .map(|(n, _)| (*n).clone())
            .collect();
    }

    /// The config entity type that owns a config name
    /// (`getEntityTypeIdByName()`), among the types of the installed
    /// modules.
    fn entity_type_of(name: &str, modules: &[String]) -> Option<ConfigEntityType> {
        core_config_entity_types().into_iter().find(|t| {
            (t.provider() == "core" || modules.iter().any(|m| m == t.provider()))
                && t.config_prefix()
                    .is_ok_and(|p| name.starts_with(&format!("{p}.")))
        })
    }

    fn installed_modules(data: &StorageData) -> Vec<String> {
        names_of(Self::core_extension(data).and_then(|c| c.get("module")))
    }

    /// `validate()`: the change list's extensions and the validate
    /// subscribers. The errors are in [`Self::errors`]; `Ok(false)` when
    /// there are any.
    ///
    /// # Errors
    ///
    /// [`ImportError::NotPorted`] for a change that Rupal cannot import; a
    /// database error.
    pub async fn validate(&mut self, conn: &Connection, cli: bool) -> Result<bool, ImportError> {
        self.errors.clear();
        let profile = Self::core_extension(&self.target)
            .and_then(|c| c.get("profile"))
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned();
        let ext = Extensions::new(&profile);
        self.create_extension_changelist(&ext);
        // Renames.
        let modules = Self::installed_modules(&self.target);
        for rename in self.comparer.changelist("").rename.clone() {
            let Some((old, new)) = rename.split_once("::") else {
                continue;
            };
            let old_type = Self::entity_type_of(old, &modules).map(|t| t.id().to_string());
            let new_type = Self::entity_type_of(new, &modules).map(|t| t.id().to_string());
            if old_type != new_type {
                self.log_error(t(
                    "Entity type mismatch on rename. @old_type not equal to @new_type for existing configuration @old_name and staged configuration @new_name.",
                    &[
                        ("@old_type", old_type.as_deref().unwrap_or_default()),
                        ("@new_type", new_type.as_deref().unwrap_or_default()),
                        ("@old_name", old),
                        ("@new_name", new),
                    ],
                ));
            }
            if old_type.is_none() {
                self.log_error(t(
                    "Rename operation for simple configuration. Existing configuration @old_name and staged configuration @new_name.",
                    &[("@old_name", old), ("@new_name", new)],
                ));
            }
        }
        // SystemConfigSubscriber::onConfigImporterValidateNotEmpty() (512).
        if self.source.list_all("").is_empty() {
            self.log_error(t(
                "This import is empty and if applied would delete all of your configuration, so has been rejected.",
                &[],
            ));
            return Ok(false);
        }
        // SystemConfigSubscriber::onConfigImporterValidateSiteUUID() (256).
        if !self.source.exists("", "system.site") {
            self.log_error(t(
                "This import does not contain system.site configuration, so has been rejected.",
                &[],
            ));
        }
        if !validate_site_uuid(&self.source, &self.target) {
            self.log_error(t(
                "Site UUID in source storage does not match the target storage.",
                &[],
            ));
        }
        // ConfigImportSubscriber (20).
        let default = self.comparer.changelist("");
        for op in [Op::Delete, Op::Create, Op::Update] {
            for name in default.of(op) {
                if rupal_config::validate_name(name).is_err() {
                    self.log_error(t(
                        "The config name @config_name is invalid.",
                        &[("@config_name", name)],
                    ));
                }
            }
        }
        if self.source.exists("", "core.extension") {
            self.validate_modules(conn, &ext, &profile).await?;
            self.validate_themes(&ext);
            self.validate_dependencies(&ext);
        } else {
            self.log_error(t("The core.extension configuration does not exist.", &[]));
        }
        // BundleConfigImportValidate (20).
        self.validate_bundles(conn, &modules).await?;
        // config's ConfigSubscriber (20): not for the command line.
        if !cli {
            let new_modules = Self::installed_modules(&self.source);
            if !new_modules.iter().any(|m| m == "config") {
                self.log_error(t(
                    "Can not uninstall the Configuration module as part of a configuration synchronization through the user interface.",
                    &[],
                ));
            }
        }
        if self.errors.is_empty() {
            self.check_ported(&modules)?;
            self.check_ported_field_and_menu_changes(conn).await?;
            self.field_purge = !self.field_storages_to_purge(conn).await?.is_empty();
        }
        Ok(self.errors.is_empty())
    }

    /// Refuses the field and menu changes whose PHP side Rupal does not
    /// port (deletes of fields with data
    /// and the `ConfigImporterFieldPurger` step are ported since index
    /// changes of a storage with data, image fields with a default image
    /// (file usage), menus with static links (`resetInstance()`), links in
    /// other menus below a deleted menu's links, and node types whose
    /// `menu_ui` settings name a deleted menu after the import.
    async fn check_ported_field_and_menu_changes(
        &self,
        conn: &Connection,
    ) -> Result<(), ImportError> {
        let not_ported = |what: String| Err(ImportError::NotPorted(format!("importing {what}")));
        let list = self.comparer.changelist("");
        let default_image = |data: &PhpArray| {
            data.get("settings")
                .and_then(|s| s.get("default_image"))
                .and_then(|d| d.get("uuid"))
                .and_then(Value::as_str)
                .is_some_and(|u| !u.is_empty())
        };
        for name in &list.delete {
            let Some(data) = self
                .target
                .read("", name)
                .and_then(Value::as_array)
                .cloned()
            else {
                continue;
            };
            if name.starts_with("field.storage.") {
                if default_image(&data) {
                    return not_ported(format!("the delete of {name} with a default image"));
                }
            } else if let Some(rest) = name.strip_prefix("field.field.") {
                let mut parts = rest.splitn(3, '.');
                if parts.nth(2).is_none() {
                    continue;
                }
                if default_image(&data) {
                    return not_ported(format!("the delete of {name} with a default image"));
                }
            } else if let Some(menu) = name.strip_prefix("system.menu.")
                && let Some(reason) = self.menu_delete_not_ported(conn, menu).await?
            {
                return not_ported(format!("the delete of the menu {menu}: {reason}"));
            }
        }
        for name in &list.update {
            if !name.starts_with("field.storage.") {
                continue;
            }
            let (Some(original), Some(values)) = (
                self.target.read("", name).and_then(Value::as_array),
                self.source.read("", name).and_then(Value::as_array),
            ) else {
                continue;
            };
            if default_image(original) || default_image(values) {
                return not_ported(format!(
                    "a change of {name}, an image field storage with a default image"
                ));
            }
            let change = rupal_field::crud::storage_update(conn, original, values)
                .await
                .map_err(|e| ImportError::Install(InstallError::Data(e.to_string())))?;
            if change == rupal_field::crud::StorageUpdate::IndexesWithData {
                return not_ported(format!(
                    "a change of the indexes of {name}, a field storage with data"
                ));
            }
        }
        Ok(())
    }

    /// Why the delete of a menu is not ported, if it is not.
    async fn menu_delete_not_ported(
        &self,
        conn: &Connection,
        menu: &str,
    ) -> Result<Option<String>, ImportError> {
        if conn.table_exists("menu_tree").await? {
            let rows = conn
                .fetch_all(
                    "SELECT [id] FROM {menu_tree} WHERE [menu_name] = :m",
                    &rupal_database::args![":m" => menu],
                )
                .await?;
            let ids: Vec<String> = rows
                .iter()
                .filter_map(|r| r.get("id").and_then(rupal_database::Value::to_php_string))
                .collect();
            if let Some(id) = ids.iter().find(|i| !i.starts_with("menu_link_content:")) {
                return Ok(Some(format!(
                    "the static link {id} is in it (MenuLinkManager::resetInstance())"
                )));
            }
            for id in &ids {
                let outside = conn
                    .fetch_field(
                        "SELECT COUNT(*) FROM {menu_tree} WHERE [parent] = :p AND [menu_name] <> :m",
                        &rupal_database::args![":p" => id.as_str(), ":m" => menu],
                    )
                    .await?
                    .and_then(|v| v.as_i64())
                    .unwrap_or(0);
                if outside > 0 {
                    return Ok(Some(format!(
                        "links of other menus are below its link {id} (MenuLinkContent::preDelete() re-parents them)"
                    )));
                }
            }
        }
        // MenuUiHooks::menuDelete(): node types that name the menu are saved
        // by PHP; the import's own update of the node type gives the same
        // config only when the source no longer names the menu.
        let names_menu = |data: &Value| {
            let Some(s) = data
                .get("third_party_settings")
                .and_then(|t| t.get("menu_ui"))
            else {
                return false;
            };
            let available = s
                .get("available_menus")
                .and_then(Value::as_array)
                .is_some_and(|a| a.iter().any(|(_, v)| v.as_str() == Some(menu)));
            let parent = s
                .get("parent")
                .and_then(Value::as_str)
                .is_some_and(|p| p.starts_with(&format!("{menu}:")));
            available || parent
        };
        for name in self.target.list_all("") {
            if !name.starts_with("node.type.") {
                continue;
            }
            if self.target.read("", &name).is_some_and(names_menu)
                && self.source.read("", &name).is_some_and(names_menu)
            {
                return Ok(Some(format!(
                    "{name} names it after the import (MenuUiHooks::menuDelete())"
                )));
            }
        }
        Ok(None)
    }

    /// Refuses a change list that Rupal cannot import.
    fn check_ported(&self, modules: &[String]) -> Result<(), ImportError> {
        if !self.extensions.theme_uninstall.is_empty() {
            return Err(ImportError::NotPorted(format!(
                "a configuration import that uninstalls themes ({})",
                self.extensions.theme_uninstall.join(", ")
            )));
        }
        let content_moderation = modules.iter().any(|m| m == "content_moderation")
            || self
                .extensions
                .module_install
                .iter()
                .any(|m| m == "content_moderation");
        for collection in self.comparer.collection_names() {
            let list = self.comparer.changelist(&collection);
            for op in Op::PROCESS_ORDER {
                for name in list.of(op) {
                    let check = match op {
                        Op::Rename => name.split_once("::").map_or(name.as_str(), |(o, _)| o),
                        _ => name.as_str(),
                    };
                    if let Some(reason) = not_ported_change(check, op, content_moderation) {
                        return Err(ImportError::NotPorted(reason));
                    }
                }
            }
        }
        for m in &self.extensions.module_install {
            if !module_installer::is_available(m) {
                return Err(ImportError::NotPorted(format!(
                    "a configuration import that installs the module {m}, which this Rupal binary does not have"
                )));
            }
        }
        Ok(())
    }

    /// `ConfigImportSubscriber::validateModules()`.
    async fn validate_modules(
        &mut self,
        conn: &Connection,
        ext: &Extensions,
        install_profile: &str,
    ) -> Result<(), ImportError> {
        let Some(core_extension) = Self::core_extension(&self.source).cloned() else {
            return Ok(());
        };
        let new_modules = names_of(core_extension.get("module"));
        let new_profile = core_extension
            .get("profile")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned();
        let driver_module = match conn.driver() {
            rupal_database::Driver::MySql => "mysql",
            rupal_database::Driver::PgSql => "pgsql",
            rupal_database::Driver::Sqlite => "sqlite",
        };
        if install_profile != new_profile {
            if !new_profile.is_empty() {
                self.log_error(t(
                    "Cannot change the install profile from %profile to %new_profile once Drupal is installed.",
                    &[("%profile", install_profile), ("%new_profile", &new_profile)],
                ));
            }
        } else if !new_profile.is_empty() && !new_modules.contains(&new_profile) {
            self.log_error(t(
                "The install profile %profile is not in the list of installed modules.",
                &[("%profile", &new_profile)],
            ));
        }
        for m in new_modules.iter().filter(|m| !ext.modules.contains_key(*m)) {
            self.log_error(t(
                "Unable to install the %module module since it does not exist.",
                &[("%module", m)],
            ));
        }
        for module in self.extensions.module_install.clone() {
            let Some(info) = ext.modules.get(&module) else {
                continue;
            };
            let missing: Vec<String> = info
                .requires
                .iter()
                .filter(|r| !new_modules.contains(r))
                .map(|r| ext.module_label(r))
                .collect();
            if !missing.is_empty() {
                let label = info.label.clone();
                self.log_error(format_plural(
                    missing.len(),
                    "Unable to install the %module module since it requires the %required_module module.",
                    "Unable to install the %module module since it requires the %required_module modules.",
                    &[("%module", &label), ("%required_module", &missing.join(", "))],
                ));
            }
        }
        let uninstalls = self.extensions.module_uninstall.clone();
        let current = Self::installed_modules(&self.target);
        for module in &uninstalls {
            let Some(info) = ext.modules.get(module) else {
                continue;
            };
            for dependent in &info.required_by {
                if current.contains(dependent)
                    && !uninstalls.contains(dependent)
                    && dependent != install_profile
                    && dependent != driver_module
                {
                    self.log_error(t(
                        "Unable to uninstall the %module module since the %dependent_module module is installed.",
                        &[
                            ("%module", &info.label),
                            ("%dependent_module", &ext.module_label(dependent)),
                        ],
                    ));
                }
            }
        }
        if !uninstalls.is_empty() {
            let themes = names_of(Self::core_extension(&self.target).and_then(|c| c.get("theme")));
            let reasons = module_installer::validate_uninstall_config_import(
                conn,
                &ext.list,
                install_profile,
                &themes,
                &uninstalls,
            )
            .await?;
            for (module, list) in reasons {
                for reason in list {
                    let label = ext.module_label(&module);
                    self.log_error(t(
                        "Unable to uninstall the %module module because: @reason.",
                        &[("%module", &label), ("@reason", &reason)],
                    ));
                }
            }
        }
        Ok(())
    }

    /// `ConfigImportSubscriber::validateThemes()`.
    fn validate_themes(&mut self, ext: &Extensions) {
        let Some(core_extension) = Self::core_extension(&self.source).cloned() else {
            return;
        };
        let new_themes = names_of(core_extension.get("theme"));
        let new_modules = names_of(core_extension.get("module"));
        for th in new_themes.iter().filter(|th| !ext.themes.contains_key(*th)) {
            self.log_error(t(
                "Unable to install the %theme theme since it does not exist.",
                &[("%theme", th)],
            ));
        }
        for theme in self.extensions.theme_install.clone() {
            let Some(info) = ext.themes.get(&theme).cloned() else {
                continue;
            };
            for required in info
                .requires
                .iter()
                .filter(|r| !info.module_dependencies.contains(r))
            {
                if !new_themes.contains(required) {
                    self.log_error(t(
                        "Unable to install the %theme theme since it requires the %required_theme theme.",
                        &[
                            ("%theme", &info.label),
                            ("%required_theme", &ext.theme_label(required)),
                        ],
                    ));
                }
            }
            for required in &info.module_dependencies {
                if !new_modules.contains(required) {
                    self.log_error(t(
                        "Unable to install the %theme theme since it requires the %required_module module.",
                        &[
                            ("%theme", &info.label),
                            ("%required_module", &ext.module_label(required)),
                        ],
                    ));
                }
            }
        }
        let uninstalls = self.extensions.theme_uninstall.clone();
        let current = names_of(Self::core_extension(&self.target).and_then(|c| c.get("theme")));
        for theme in &uninstalls {
            let Some(info) = ext.themes.get(theme).cloned() else {
                continue;
            };
            for dependent in &info.required_by {
                if current.contains(dependent) && !uninstalls.contains(dependent) {
                    self.log_error(t(
                        "Unable to uninstall the %theme theme since the %dependent_theme theme is installed.",
                        &[
                            ("%theme", &info.label),
                            ("%dependent_theme", &ext.theme_label(dependent)),
                        ],
                    ));
                }
            }
        }
    }

    /// `ConfigImportSubscriber::validateDependencies()`.
    fn validate_dependencies(&mut self, ext: &Extensions) {
        let Some(core_extension) = Self::core_extension(&self.source).cloned() else {
            return;
        };
        let modules = names_of(core_extension.get("module"));
        let themes = names_of(core_extension.get("theme"));
        let config = self.source.list_all("");
        for name in &config {
            let owner = name.split('.').next().unwrap_or_default();
            if owner != "core" {
                let message = if !modules.iter().any(|m| m == owner)
                    && ext.modules.contains_key(owner)
                {
                    Some(t(
                        "Configuration %name depends on the %owner module that will not be installed after import.",
                        &[("%name", name), ("%owner", &ext.module_label(owner))],
                    ))
                } else if !themes.iter().any(|m| m == owner) && ext.themes.contains_key(owner) {
                    Some(t(
                        "Configuration %name depends on the %owner theme that will not be installed after import.",
                        &[("%name", name), ("%owner", &ext.theme_label(owner))],
                    ))
                } else if !modules.iter().any(|m| m == owner) && !themes.iter().any(|m| m == owner)
                {
                    Some(t(
                        "Configuration %name depends on the %owner extension that will not be installed after import.",
                        &[("%name", name), ("%owner", owner)],
                    ))
                } else {
                    None
                };
                if let Some(m) = message {
                    self.log_error(m);
                    continue;
                }
            }
            let Some(data) = self.source.read("", name).cloned() else {
                continue;
            };
            let (Some(Value::Array(deps)), Some(_)) = (data.get("dependencies"), data.get("uuid"))
            else {
                continue;
            };
            // array_intersect_key(): the data's key order.
            for (key, list) in deps.iter() {
                let kind = key_text(key);
                let kind = kind.as_str();
                if !matches!(kind, "module" | "theme" | "config") {
                    continue;
                }
                let wanted: Vec<String> = list
                    .as_array()
                    .map(|a| {
                        a.iter()
                            .filter_map(|(_, v)| v.as_str().map(str::to_owned))
                            .collect()
                    })
                    .unwrap_or_default();
                let existing = match kind {
                    "module" => &modules,
                    "theme" => &themes,
                    _ => &config,
                };
                let diffs: Vec<String> = wanted
                    .into_iter()
                    .filter(|w| !existing.contains(w))
                    .collect();
                if diffs.is_empty() {
                    continue;
                }
                let m = match kind {
                    "module" => {
                        let names: Vec<String> =
                            diffs.iter().map(|d| ext.module_label(d)).collect();
                        format_plural(
                            diffs.len(),
                            "Configuration %name depends on the %module module that will not be installed after import.",
                            "Configuration %name depends on modules (%module) that will not be installed after import.",
                            &[("%name", name), ("%module", &names.join(", "))],
                        )
                    }
                    "theme" => {
                        let names: Vec<String> = diffs.iter().map(|d| ext.theme_label(d)).collect();
                        format_plural(
                            diffs.len(),
                            "Configuration %name depends on the %theme theme that will not be installed after import.",
                            "Configuration %name depends on themes (%theme) that will not be installed after import.",
                            &[("%name", name), ("%theme", &names.join(", "))],
                        )
                    }
                    _ => format_plural(
                        diffs.len(),
                        "Configuration %name depends on the %config configuration that will not exist after import.",
                        "Configuration %name depends on configuration (%config) that will not exist after import.",
                        &[("%name", name), ("%config", &diffs.join(", "))],
                    ),
                };
                self.log_error(m);
            }
        }
    }

    /// `BundleConfigImportValidate::onConfigImporterValidate()`.
    async fn validate_bundles(
        &mut self,
        conn: &Connection,
        modules: &[String],
    ) -> Result<(), ImportError> {
        for name in self.comparer.changelist("").delete.clone() {
            let Some(t_config) = Self::entity_type_of(&name, modules) else {
                continue;
            };
            let Some(content) = rupal_entity::entity_type::entity_types()
                .iter()
                .find(|c| c.bundle_entity_type == Some(t_config.id()))
            else {
                continue;
            };
            let Some(bundle_key) = content.key("bundle") else {
                continue;
            };
            let prefix = t_config.config_prefix()?;
            let bundle = name
                .strip_prefix(&format!("{prefix}."))
                .unwrap_or_default()
                .to_owned();
            if !conn.table_exists(content.base_table).await? {
                continue;
            }
            let count = conn
                .fetch_field(
                    &format!(
                        "SELECT COUNT(*) FROM {{{}}} WHERE [{bundle_key}] = :b",
                        content.base_table
                    ),
                    &rupal_database::args![":b" => bundle.as_str()],
                )
                .await?
                .and_then(|v| v.as_i64())
                .unwrap_or(0);
            if count > 0 {
                let label_key = t_config.key("label").unwrap_or("label").to_owned();
                let label = self
                    .target
                    .read("", &name)
                    .and_then(|d| d.get(label_key.as_str()))
                    .and_then(Value::as_str)
                    .unwrap_or(&bundle)
                    .to_owned();
                self.log_error(t(
                    "Entities exist of type %entity_type and %bundle_label %bundle. These entities need to be deleted before importing.",
                    &[
                        ("%entity_type", content.label),
                        ("%bundle_label", bundle_label(content.id)),
                        ("%bundle", &label),
                    ],
                ));
            }
        }
        Ok(())
    }

    /// `initialize()`: the sync steps (validation must have passed).
    #[must_use]
    pub fn steps(&self) -> Vec<Step> {
        let mut steps = Vec::new();
        if self.extensions.total() > 0 {
            steps.push(Step::ProcessExtensions);
        }
        steps.push(Step::ProcessConfigurations);
        steps.push(Step::ProcessMissingContent);
        if self.field_purge {
            // FieldHooks::configImportStepsAlter(): array_unshift().
            steps.insert(0, Step::FieldPurge);
        }
        steps.push(Step::Finish);
        steps
    }

    /// Runs one sync step to its end (`doSyncStep()` until `finished` is 1).
    /// Errors of single objects are logged ([`Self::errors`]) like PHP.
    ///
    /// # Errors
    ///
    /// A database or install error that stops the step.
    pub async fn run_step(
        &mut self,
        conn: &Connection,
        opts: &ModuleOptions,
        step: Step,
    ) -> Result<(), ImportError> {
        match step {
            Step::FieldPurge => self.field_purge_step(conn).await,
            Step::ProcessExtensions => self.process_extensions(conn, opts).await,
            Step::ProcessConfigurations => self.process_configurations(conn, opts).await,
            Step::ProcessMissingContent => Ok(()),
            Step::Finish => self.finish(conn).await,
        }
    }

    /// `ConfigImporterFieldPurger::getFieldStoragesToPurge()`: the deleted
    /// storages of the import whose field type provider is not installed
    /// after it (still in the active config), then the storages of the
    /// deleted fields repository of such providers.
    async fn field_storages_to_purge(
        &self,
        conn: &Connection,
    ) -> Result<Vec<PhpArray>, ImportError> {
        let mut providers = Self::installed_modules(&self.source);
        providers.push("core".to_owned());
        let crud = |e: rupal_field::crud::CrudError| InstallError::Data(e.to_string());
        let provided = |d: &PhpArray| {
            let module = d.get("module").and_then(Value::as_str).unwrap_or_default();
            providers.iter().any(|p| p == module)
        };
        let mut out: Vec<PhpArray> = Vec::new();
        for name in &self.comparer.changelist("").delete {
            if !name.starts_with("field.storage.") {
                continue;
            }
            if let Some(data) = rupal_field::crud::read_config(conn, name)
                .await
                .map_err(crud)?
                && !provided(&data)
            {
                out.push(data);
            }
        }
        for (_, d) in rupal_field::purge::read(conn, rupal_field::purge::STORAGES)
            .await
            .map_err(crud)?
            .iter()
        {
            if let Value::Array(d) = d
                && !provided(d)
            {
                out.push(d.clone());
            }
        }
        Ok(out)
    }

    /// `ConfigImporterFieldPurger::process()` run to its end: the first
    /// storage to purge is deleted unless it is (its fields first, as the
    /// dependency removal of `FieldStorageConfig::preDelete()` does; their
    /// display components are written by the configuration step), then
    /// `FieldPurger::purgeBatch()` of that storage, until none is left.
    async fn field_purge_step(&mut self, conn: &Connection) -> Result<(), ImportError> {
        let crud = |e: rupal_field::crud::CrudError| InstallError::Data(e.to_string());
        let batch = rupal_field::purge::batch_size(conn, None)
            .await
            .map_err(crud)?;
        let writer = crate::keyvalue::KeyValueWriter::new(conn);
        let mut last: Option<(String, rupal_field::purge::PurgeReport)> = None;
        while let Some(storage) = self.field_storages_to_purge(conn).await?.into_iter().next() {
            let s = |k: &str| {
                storage
                    .get(k)
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_owned()
            };
            let (et, field_name, uuid) = (s("entity_type"), s("field_name"), s("uuid"));
            if !matches!(
                storage.get("deleted"),
                Some(Value::Bool(true) | Value::Int(1))
            ) {
                for name in rupal_field::crud::list_config(conn, &format!("field.field.{et}."))
                    .await
                    .map_err(crud)?
                {
                    if !name.ends_with(&format!(".{field_name}")) {
                        continue;
                    }
                    let Some(field) = rupal_field::crud::read_config(conn, &name)
                        .await
                        .map_err(crud)?
                    else {
                        continue;
                    };
                    rupal_field::purge::field_pre_delete(conn, &field, &storage)
                        .await
                        .map_err(crud)?;
                    rupal_field::crud::delete_config(conn, &name)
                        .await
                        .map_err(crud)?;
                    module_installer::remove_from_key_store(
                        &writer,
                        "config.entity.key_store.field_config",
                        &name,
                    )
                    .await?;
                    field_config_post_delete(conn, &field).await?;
                }
                let name = format!("field.storage.{et}.{field_name}");
                rupal_field::purge::storage_pre_delete(conn, &storage)
                    .await
                    .map_err(crud)?;
                rupal_field::crud::delete_config(conn, &name)
                    .await
                    .map_err(crud)?;
                module_installer::remove_from_key_store(
                    &writer,
                    "config.entity.key_store.field_storage_config",
                    &name,
                )
                .await?;
                rupal_field::purge::storage_post_delete(conn, &storage)
                    .await
                    .map_err(crud)?;
                rupal_field::crud::invalidate(conn, &["entity_field_info", "views_data"])
                    .await
                    .map_err(crud)?;
            }
            let report = rupal_field::purge::purge_batch(conn, batch, Some(&uuid))
                .await
                .map_err(crud)?;
            // A storage that a batch did not change stays (an unknown
            // entity type): stop instead of looping.
            if report.purged_items == 0
                && report.purged_fields.is_empty()
                && report.purged_storages.is_empty()
                && last.as_ref().is_some_and(|(u, _)| *u == uuid)
            {
                return Err(InstallError::Data(format!(
                    "the deleted field storage {et}.{field_name} can not be purged"
                ))
                .into());
            }
            last = Some((uuid, report));
        }
        if !self
            .changed_types
            .iter()
            .any(|t| t == "field_storage_config")
        {
            self.changed_types.push("field_storage_config".to_owned());
        }
        Ok(())
    }

    /// `processExtensions()`: uninstalls (themes, then modules), then
    /// installs (modules in chunks of 20, then themes).
    async fn process_extensions(
        &mut self,
        conn: &Connection,
        opts: &ModuleOptions,
    ) -> Result<(), ImportError> {
        let source = crate::SyncSource {
            recipe: self.source.default_arrays(),
            config_import: true,
        };
        if !self.extensions.module_uninstall.is_empty() {
            for module in self.extensions.module_uninstall.clone() {
                module_installer::uninstall(conn, opts, std::slice::from_ref(&module)).await?;
            }
        }
        for chunk in self.extensions.module_install.clone().chunks(20) {
            module_installer::install_syncing(conn, opts, chunk, &source).await?;
        }
        for theme in self.extensions.theme_install.clone() {
            module_installer::install_theme_syncing(conn, opts, &theme, &source).await?;
        }
        Ok(())
    }

    /// `processConfigurations()`: the change list again (after the
    /// extensions), then each operation in order.
    async fn process_configurations(
        &mut self,
        conn: &Connection,
        opts: &ModuleOptions,
    ) -> Result<(), ImportError> {
        self.target = StorageData::active(conn).await?;
        self.comparer = StorageComparer::new(&self.source, &self.target);
        let modules = Self::installed_modules(&self.target);
        let themes = names_of(Self::core_extension(&self.target).and_then(|c| c.get("theme")));
        let profile = Self::core_extension(&self.target)
            .and_then(|c| c.get("profile"))
            .and_then(Value::as_str)
            .map(str::to_owned);
        let registry = SchemaRegistry::installed(profile.as_deref(), &modules, &themes)
            .map_err(|e| InstallError::Data(format!("config schema: {e}")))?;
        let langcode = self
            .target
            .read("", "system.site")
            .and_then(|s| s.get("default_langcode"))
            .and_then(Value::as_str)
            .unwrap_or("en")
            .to_owned();
        let mut processed: Vec<(String, Op, String)> = Vec::new();
        loop {
            // getNextConfigurationOperation().
            let mut next = None;
            'find: for collection in self.comparer.collection_names() {
                let list = self.comparer.changelist(&collection);
                for op in Op::PROCESS_ORDER {
                    if let Some(name) = list.of(op).iter().find(|n| {
                        !processed
                            .iter()
                            .any(|(c, o, x)| *c == collection && *o == op && x == *n)
                    }) {
                        next = Some((collection.clone(), op, name.clone()));
                        break 'find;
                    }
                }
            }
            let Some((collection, op, name)) = next else {
                break;
            };
            processed.push((collection.clone(), op, name.clone()));
            if !self
                .check_op(conn, &collection, op, &name, &modules, &registry)
                .await?
            {
                continue;
            }
            let result = self
                .process_configuration(
                    conn,
                    opts,
                    &registry,
                    &langcode,
                    &modules,
                    &collection,
                    op,
                    &name,
                )
                .await;
            if let Err(e) = result {
                match e {
                    ImportError::NotPorted(_) => return Err(e),
                    ImportError::Install(e) => {
                        let message = e.to_string();
                        self.log_error(t(
                            "Unexpected error during import with operation @op for @name: @message",
                            &[("@op", op.name()), ("@name", &name), ("@message", &message)],
                        ));
                    }
                }
            }
        }
        Ok(())
    }

    /// `checkOp()`.
    #[allow(clippy::too_many_arguments)]
    async fn check_op(
        &mut self,
        conn: &Connection,
        collection: &str,
        op: Op,
        name: &str,
        modules: &[String],
        registry: &SchemaRegistry,
    ) -> Result<bool, ImportError> {
        // The target as it is now (secondary writes of earlier operations).
        let target = DatabaseStorage::without_caches(conn);
        if op == Op::Rename {
            let new_name = name.split_once("::").map_or(name, |(_, n)| n);
            if target.exists(collection, new_name).await? {
                self.comparer.move_rename_to_update(name);
                return Ok(false);
            }
            return Ok(true);
        }
        let exists = target.exists(collection, name).await?;
        match op {
            Op::Delete if !exists => return Ok(false),
            Op::Create if exists => {
                let storage = DatabaseStorage::new(conn);
                let factory = ConfigFactory::new(&storage).with_schema(registry);
                if collection.is_empty()
                    && let Some(entity_type) = Self::entity_type_of(name, modules)
                {
                    let es = ConfigEntityStorage::new(entity_type, &factory);
                    let id = name
                        .strip_prefix(&es.prefix()?)
                        .unwrap_or_default()
                        .to_owned();
                    if let Some(e) = es.load_override_free(&id).await? {
                        es.delete(&[e]).await?;
                    }
                    self.log_error(t(
                        "Deleted and replaced configuration entity \"@name\"",
                        &[("@name", name)],
                    ));
                } else {
                    storage.delete(collection, name).await?;
                    self.log_error(t(
                        "Deleted and replaced configuration \"@name\"",
                        &[("@name", name)],
                    ));
                }
            }
            Op::Update if !exists => {
                self.log_error(t("Update target \"@name\" is missing.", &[("@name", name)]));
                return Ok(false);
            }
            _ => {}
        }
        Ok(true)
    }

    /// `processConfiguration()`: `importInvokeOwner()` for config entities
    /// of the default collection, else `importConfig()`.
    #[allow(clippy::too_many_arguments)]
    async fn process_configuration(
        &mut self,
        conn: &Connection,
        opts: &ModuleOptions,
        registry: &SchemaRegistry,
        langcode: &str,
        modules: &[String],
        collection: &str,
        op: Op,
        name: &str,
    ) -> Result<(), ImportError> {
        let storage = DatabaseStorage::new(conn);
        let factory = ConfigFactory::new(&storage).with_schema(registry);
        let (old_name, new_name) = match op {
            Op::Rename => name.split_once("::").unwrap_or((name, name)),
            _ => (name, name),
        };
        if collection.is_empty()
            && let Some(entity_type) = Self::entity_type_of(old_name, modules)
        {
            let type_id = entity_type.id().to_string();
            let mut es = ConfigEntityStorage::new(entity_type.clone(), &factory);
            es.dependencies = DependencyCalculation::Syncing;
            let prefix = es.prefix()?;
            let id_of = |n: &str| n.strip_prefix(&prefix).unwrap_or_default().to_owned();
            let data = self
                .source
                .read("", new_name)
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            match op {
                Op::Create => {
                    let mut entity = ConfigEntity::create(&entity_type, data, langcode);
                    es.save(&mut entity).await?;
                    module_installer::config_created(conn, opts, &[name.to_owned()]).await?;
                }
                Op::Update | Op::Rename => {
                    let Some(mut entity) = es.load_override_free(&id_of(old_name)).await? else {
                        return Err(InstallError::Data(format!("{old_name} does not exist")).into());
                    };
                    let original = entity.values().clone();
                    let storage_update = if type_id == "field_storage_config" {
                        Some(field_storage_pre_save_updated(conn, &original, &data).await?)
                    } else {
                        None
                    };
                    for (k, v) in data.iter() {
                        entity.set(&key_text(k), v.clone());
                    }
                    es.save(&mut entity).await?;
                    if storage_update == Some(rupal_field::crud::StorageUpdate::Recreate) {
                        // onFieldStorageDefinitionUpdate():
                        // updateDedicatedTableSchema() without data.
                        rupal_field::crud::recreate_field_storage_tables(
                            conn,
                            &original,
                            entity.values(),
                        )
                        .await
                        .map_err(|e| InstallError::Data(format!("{new_name}: {e}")))?;
                    }
                    // ContentTranslationHooks::languageContentSettingsUpdate().
                    rupal_field::content_translation::settings_saved(
                        conn,
                        new_name,
                        Some(&original),
                        entity.values(),
                    )
                    .await
                    .map_err(|e| InstallError::Data(format!("{new_name}: {e}")))?;
                }
                Op::Delete => {
                    if let Some(entity) = es.load_override_free(&id_of(name)).await? {
                        let values = entity.values().clone();
                        if type_id == "menu" {
                            // Menu::preDelete(): deleteLinksInMenu().
                            delete_links_in_menu(conn, &id_of(name)).await?;
                        }
                        field_pre_delete(conn, &type_id, name, &values).await?;
                        es.delete(&[entity]).await?;
                        // QueryFactory::onConfigDelete(): the entity's
                        // lookup keys (`uuid:<uuid>`).
                        module_installer::remove_from_key_store(
                            &crate::keyvalue::KeyValueWriter::new(conn),
                            &format!("config.entity.key_store.{type_id}"),
                            name,
                        )
                        .await?;
                        match type_id.as_str() {
                            "field_storage_config" => {
                                // FieldStorageConfig::postDelete():
                                // onFieldStorageDefinitionDelete() (tables
                                // dropped, or renamed while data waits for
                                // the purge).
                                rupal_field::purge::storage_post_delete(conn, &values)
                                    .await
                                    .map_err(|e| InstallError::Data(format!("{name}: {e}")))?;
                            }
                            "field_config" => field_config_post_delete(conn, &values).await?,
                            // MenuLinkContentHooks::menuDelete(): the
                            // links of the menu without a menu_tree row.
                            "menu" => delete_menu_link_entities(conn, &id_of(name)).await?,
                            _ => {}
                        }
                        if type_id == "user_role" {
                            // Role::postDelete(): deleteRoleReferences().
                            conn.query(
                                "DELETE FROM {user__roles} WHERE [roles_target_id] = :r",
                                &rupal_database::args![":r" => id_of(name).as_str()],
                            )
                            .await?;
                            // UserStorage::deleteRoleReferences(): the
                            // users' entity cache items.
                            rupal_entity::memory_cache::reset_cache_all(conn, "user").await;
                        }
                    }
                }
            }
            if !self.changed_types.contains(&type_id) {
                self.changed_types.push(type_id);
            }
            return Ok(());
        }
        // importConfig().
        if op == Op::Delete {
            if collection.is_empty() {
                let mut c = factory.get_editable(name).await?;
                c.delete().await?;
            } else {
                storage.delete(collection, name).await?;
            }
            return Ok(());
        }
        let data = self
            .source
            .read(collection, name)
            .cloned()
            .unwrap_or(Value::Array(PhpArray::new()));
        if collection.is_empty() {
            let mut c = factory.get_editable(name).await?;
            c.set_data(data.as_array().cloned().unwrap_or_default());
            c.save().await?;
            if name == "system.theme" {
                self.processed_system_theme = true;
            }
        } else {
            let cast = rupal_config::schema::cast_config(registry, name, &data).unwrap_or(data);
            storage.write(collection, name, &cast).await?;
        }
        Ok(())
    }

    /// `finish()`: `ConfigSnapshotSubscriber::onConfigImporterImport()` (the
    /// active configuration copied into `config_snapshot`) and the list
    /// cache tags of the changed config entity types.
    async fn finish(&mut self, conn: &Connection) -> Result<(), ImportError> {
        let snapshot = DatabaseStorage::with_table(conn, "config_snapshot");
        snapshot.ensure_table().await?;
        conn.query(
            "DELETE FROM {config_snapshot}",
            &rupal_database::Args::default(),
        )
        .await?;
        conn.query(
            "INSERT INTO {config_snapshot} ([collection], [name], [data]) SELECT [collection], [name], [data] FROM {config}",
            &rupal_database::Args::default(),
        )
        .await?;
        let mut tags: Vec<String> = self
            .changed_types
            .iter()
            .map(|t| format!("config:{t}_list"))
            .collect();
        // FieldStorageConfig/FieldConfig/BaseFieldOverride and bundle
        // entities clear the entity field definitions on save and delete
        // (`EntityFieldManager::clearCachedFieldDefinitions()`): the tag
        // `entity_field_info` also invalidates the persistent entity cache
        // items of both PHP and Rupal.
        if self.changed_types.iter().any(|t| {
            matches!(
                t.as_str(),
                "field_storage_config"
                    | "field_config"
                    | "base_field_override"
                    | "node_type"
                    | "taxonomy_vocabulary"
                    | "media_type"
                    | "comment_type"
                    | "block_content_type"
            )
        }) {
            tags.push("entity_field_info".to_owned());
        }
        if !tags.is_empty() {
            rupal_cache::invalidate_tags_now(conn, &tags)
                .await
                .map_err(|e| InstallError::Data(format!("cache tags: {e}")))?;
        }
        Ok(())
    }
}

/// `FieldStorageConfig::preSaveUpdated()` of a synced storage update: the
/// field type and entity type checks (`FieldException`), options'
/// `hook_field_storage_config_update_forbid()` and the storage's
/// `onFieldStorageDefinitionUpdate()` decision (PHP's messages; the caller
/// logs them as "Unexpected error during import ..." and the config is not
/// written).
async fn field_storage_pre_save_updated(
    conn: &Connection,
    original: &PhpArray,
    values: &PhpArray,
) -> Result<rupal_field::crud::StorageUpdate, ImportError> {
    let s = |a: &PhpArray, k: &str| {
        a.get(k)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned()
    };
    let id = s(original, "id");
    if s(values, "type") != s(original, "type") {
        return Err(InstallError::Data(format!(
            "Cannot change the field type for an existing field storage. The field storage {id} has the type {}.",
            s(original, "type")
        ))
        .into());
    }
    if s(values, "entity_type") != s(original, "entity_type") {
        return Err(InstallError::Data(format!(
            "Cannot change the entity type for an existing field storage. The field storage {id} has the type {}.",
            s(original, "entity_type")
        ))
        .into());
    }
    let crud =
        |e: rupal_field::crud::CrudError| ImportError::from(InstallError::Data(e.to_string()));
    // OptionsHooks::fieldStorageConfigUpdateForbid().
    if s(original, "module") == "options"
        && rupal_field::crud::has_data(conn, original)
            .await
            .map_err(crud)?
    {
        let allowed = |a: &PhpArray| -> Vec<String> {
            a.get("settings")
                .and_then(|x| x.get("allowed_values"))
                .and_then(Value::as_array)
                .map(|list| {
                    list.iter()
                        .filter_map(|(_, item)| {
                            item.get("value").map(|v| match v {
                                Value::Int(i) => i.to_string(),
                                other => other
                                    .as_str()
                                    .map(str::to_owned)
                                    .unwrap_or_else(|| format!("{other:?}")),
                            })
                        })
                        .collect()
                })
                .unwrap_or_default()
        };
        let new_keys = allowed(values);
        let lost: Vec<String> = allowed(original)
            .into_iter()
            .filter(|k| !new_keys.contains(k))
            .collect();
        let in_use = rupal_field::crud::list_values_in_use(conn, original)
            .await
            .map_err(crud)?;
        if lost.iter().any(|k| in_use.contains(k)) {
            return Err(InstallError::Data(format!(
                "A list field '{}' with existing data cannot have its keys changed.",
                s(original, "field_name")
            ))
            .into());
        }
    }
    let change = rupal_field::crud::storage_update(conn, original, values)
        .await
        .map_err(crud)?;
    match change {
        rupal_field::crud::StorageUpdate::Forbidden(message) => {
            Err(InstallError::Data(message).into())
        }
        rupal_field::crud::StorageUpdate::IndexesWithData => Err(ImportError::NotPorted(format!(
            "importing a change of the indexes of {id}, a field storage with data"
        ))),
        other => Ok(other),
    }
}

/// `FieldConfig::postDelete()` while syncing: `onFieldDefinitionDelete()`
/// (the bundle leaves `entity.definitions.bundle_field_map`, the field's
/// rows are marked deleted) and layout_builder's `fieldConfigDelete()` (the bundle's sample entity
/// in the shared temp store).
async fn field_config_post_delete(conn: &Connection, values: &PhpArray) -> Result<(), ImportError> {
    let s = |k: &str| {
        values
            .get(k)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned()
    };
    let (et, bundle, field) = (s("entity_type"), s("bundle"), s("field_name"));
    rupal_field::crud::remove_from_bundle_field_map(conn, &et, &bundle, &field)
        .await
        .map_err(|e| InstallError::Data(format!("field.field.{et}.{bundle}.{field}: {e}")))?;
    if let Some(storage) =
        rupal_field::crud::read_config(conn, &format!("field.storage.{et}.{field}"))
            .await
            .map_err(|e| InstallError::Data(e.to_string()))?
    {
        rupal_field::purge::field_post_delete(conn, values, &storage)
            .await
            .map_err(|e| InstallError::Data(format!("field.field.{et}.{bundle}.{field}: {e}")))?;
    }
    if conn.table_exists("key_value_expire").await? {
        conn.query(
            "DELETE FROM {key_value_expire} WHERE [collection] = 'tempstore.shared.layout_builder.sample_entity' AND [name] = :n",
            &rupal_database::args![":n" => format!("{et}.{bundle}").as_str()],
        )
        .await?;
    }
    Ok(())
}

/// `FieldConfig::preDelete()` and `FieldStorageConfig::preDelete()`: a
/// field or storage with data goes to the deleted fields repository.
async fn field_pre_delete(
    conn: &Connection,
    type_id: &str,
    name: &str,
    values: &PhpArray,
) -> Result<(), ImportError> {
    let data = |e: rupal_field::crud::CrudError| InstallError::Data(format!("{name}: {e}"));
    match type_id {
        "field_config" => {
            let s = |k: &str| values.get(k).and_then(Value::as_str).unwrap_or_default();
            let storage_name = format!("field.storage.{}.{}", s("entity_type"), s("field_name"));
            if let Some(storage) = rupal_field::crud::read_config(conn, &storage_name)
                .await
                .map_err(data)?
            {
                rupal_field::purge::field_pre_delete(conn, values, &storage)
                    .await
                    .map_err(data)?;
            }
        }
        "field_storage_config" => {
            rupal_field::purge::storage_pre_delete(conn, values)
                .await
                .map_err(data)?;
        }
        _ => {}
    }
    Ok(())
}

/// `MenuLinkManager::deleteLinksInMenu()` of a menu whose links are all
/// `menu_link_content` links (`validate()` refuses static links): each
/// link's entity is deleted (`MenuLinkContent::deleteLink()`).
async fn delete_links_in_menu(conn: &Connection, menu: &str) -> Result<(), ImportError> {
    if !conn.table_exists("menu_tree").await? {
        return Ok(());
    }
    let rows = conn
        .fetch_all(
            "SELECT [id] FROM {menu_tree} WHERE [menu_name] = :m ORDER BY [mlid]",
            &rupal_database::args![":m" => menu],
        )
        .await?;
    for id in rows
        .iter()
        .filter_map(|r| r.get("id").and_then(rupal_database::Value::to_php_string))
    {
        let Some(uuid) = id.strip_prefix("menu_link_content:") else {
            continue;
        };
        let entity = conn
            .fetch_field(
                "SELECT [id] FROM {menu_link_content} WHERE [uuid] = :u",
                &rupal_database::args![":u" => uuid],
            )
            .await?
            .and_then(|v| v.as_i64());
        match entity {
            Some(entity) => delete_menu_link_content(conn, entity, uuid).await?,
            // A definition without its entity: MenuTreeStorage::delete().
            None => rupal_menu::links::delete_link(conn, &id)
                .await
                .map_err(|e| InstallError::Data(e.to_string()))?,
        }
    }
    Ok(())
}

/// `MenuLinkContentHooks::menuDelete()`: the `menu_link_content` entities
/// of the deleted menu that are left.
async fn delete_menu_link_entities(conn: &Connection, menu: &str) -> Result<(), ImportError> {
    if !conn.table_exists("menu_link_content_data").await? {
        return Ok(());
    }
    let rows = conn
        .fetch_all(
            "SELECT DISTINCT [id] FROM {menu_link_content_data} WHERE [menu_name] = :m ORDER BY [id]",
            &rupal_database::args![":m" => menu],
        )
        .await?;
    for id in rows
        .iter()
        .filter_map(|r| r.get("id").and_then(rupal_database::Value::as_i64))
    {
        let uuid = conn
            .fetch_field(
                "SELECT [uuid] FROM {menu_link_content} WHERE [id] = :id",
                &rupal_database::args![":id" => id],
            )
            .await?
            .and_then(|v| v.to_php_string())
            .unwrap_or_default();
        delete_menu_link_content(conn, id, &uuid).await?;
    }
    Ok(())
}

/// `$menu_link_content->delete()` (the twin of
/// `rupal_entity_form::menu_link::delete_menu_link_content()`, which this
/// crate cannot depend on): the `menu_tree` row, the entity rows and the
/// entity's cache tags.
async fn delete_menu_link_content(
    conn: &Connection,
    id: i64,
    uuid: &str,
) -> Result<(), ImportError> {
    let data =
        |e: String| ImportError::from(InstallError::Data(format!("menu_link_content {id}: {e}")));
    rupal_menu::links::delete_link(conn, &format!("menu_link_content:{uuid}"))
        .await
        .map_err(|e| data(e.to_string()))?;
    let t = rupal_entity::entity_type::entity_type("menu_link_content")
        .ok_or_else(|| data("no entity type".to_owned()))?;
    let storage = rupal_entity::sql::SqlContentEntityStorage::new(conn, t)
        .await
        .map_err(|e| data(e.to_string()))?;
    rupal_entity::sql::delete_entity_rows(conn, &storage, id)
        .await
        .map_err(data)?;
    rupal_cache::invalidate_tags_now(
        conn,
        &[
            format!("menu_link_content:{id}"),
            format!("menu_link_content:{id}:revisions"),
            "menu_link_content_list".to_owned(),
            "menu_link_content_list:menu_link_content".to_owned(),
        ],
    )
    .await
    .map_err(|e| data(e.to_string()))?;
    Ok(())
}

/// `getBundleLabel()` of the core content entity types.
fn bundle_label(entity_type: &str) -> &'static str {
    match entity_type {
        "node" => "Content type",
        "taxonomy_term" => "Vocabulary",
        "block_content" => "Block type",
        "comment" => "Comment type",
        "media" => "Media type",
        "contact_message" => "Contact form",
        "shortcut" => "Shortcut set",
        "menu_link_content" => "Menu",
        _ => "Bundle",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn data(objects: &[(&str, Value)]) -> StorageData {
        let mut d = StorageData::default();
        for (n, v) in objects {
            d.replace(n, v.clone());
        }
        d
    }

    fn entity(uuid: &str, deps: &[&str]) -> Value {
        let mut a = PhpArray::new();
        a.insert("uuid", Value::str(uuid));
        let mut d = PhpArray::new();
        let mut c = PhpArray::new();
        for x in deps {
            c.push(Value::str(x));
        }
        d.insert("config", Value::Array(c));
        a.insert("dependencies", Value::Array(d));
        Value::Array(a)
    }

    #[test]
    fn creates_follow_the_dependencies_and_renames_match_uuids() {
        let source = data(&[
            ("b.x", entity("u2", &["a.x"])),
            ("a.x", entity("u1", &[])),
            ("c.renamed", entity("u3", &[])),
            ("system.site", Value::Int(1)),
        ]);
        let target = data(&[
            ("c.old", entity("u3", &[])),
            ("system.site", Value::Int(2)),
            ("gone", Value::Int(3)),
        ]);
        let cmp = StorageComparer::new(&source, &target);
        let l = cmp.changelist("");
        assert_eq!(l.create, vec!["a.x".to_owned(), "b.x".to_owned()]);
        assert_eq!(l.update, vec!["system.site".to_owned()]);
        assert_eq!(l.delete, vec!["gone".to_owned()]);
        assert_eq!(l.rename, vec!["c.old::c.renamed".to_owned()]);
        assert!(cmp.has_changes());
    }

    #[test]
    fn a_new_uuid_is_a_delete_and_a_create() {
        let source = data(&[("a.x", entity("new", &[]))]);
        let target = data(&[("a.x", entity("old", &[]))]);
        let l = StorageComparer::new(&source, &target).changelist("");
        assert_eq!(l.create, vec!["a.x".to_owned()]);
        assert_eq!(l.delete, vec!["a.x".to_owned()]);
        assert!(l.update.is_empty());
    }

    #[test]
    fn the_site_uuid_must_match() {
        let site = |u: &str| {
            let mut a = PhpArray::new();
            a.insert("uuid", Value::str(u));
            Value::Array(a)
        };
        assert!(validate_site_uuid(
            &data(&[("system.site", site("a"))]),
            &data(&[("system.site", site("a"))])
        ));
        assert!(!validate_site_uuid(
            &data(&[("system.site", site("b"))]),
            &data(&[("system.site", site("a"))])
        ));
        assert!(!validate_site_uuid(
            &data(&[]),
            &data(&[("system.site", site("a"))])
        ));
    }
}
