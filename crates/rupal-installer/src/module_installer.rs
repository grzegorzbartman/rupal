//! Module install and uninstall on an installed site (guide
//! `docs/guides/module-model.md`): `ModuleInstaller::install()` and
//! `ModuleInstaller::uninstall()` of PHP Drupal 12.0.0-rc1 as `drush pm:install`
//! and `drush pm:uninstall` run them.
//!
//! The database part is here: dependency resolution, the
//! `ModuleInstaller::doInstall()` phases of [`crate::Installer`]
//! (`core.extension`, `hook_schema()`, entity type tables, default config,
//! `system.schema`, post updates, `hook_install()`), then optional config;
//! uninstall validators, config removal, table drops, `core.extension`,
//! `system.schema`, post updates, cache bins. The caller rebuilds what lives in
//! memory (routes, registry snapshot) and the `menu_tree` rows (`rupal
//! pm:install`, `rupal serve`).
//!
//! Only modules that this binary has can be installed ([`is_available`]):
//! the module crates named in `link_modules!` and the core modules whose
//! behaviour is in a framework crate ([`FRAMEWORK_MODULES`]).

use std::path::PathBuf;

use rupal_config::schema::SchemaRegistry;
use rupal_config::{ConfigFactory, DatabaseStorage};
use rupal_database::Connection;
use rupal_php_compat::{PhpArray, Value};

use crate::config::{ConfigInstaller, default_config, key_text};
use crate::extension::{ExtensionKind, ExtensionList};
use crate::keyvalue::KeyValueWriter;
use crate::{InstallError, InstallOptions, InstallReport, Installer, SyncSource, schema};
use rupal_config::default_config::Collection;

/// Core modules without a module crate whose behaviour Rupal has in its
/// framework crates (plan Appendix B, "Framework crate"), the database
/// drivers and the module crates that do not declare `module!` (file,
/// serialization). Any other module needs its crate in the binary.
pub const FRAMEWORK_MODULES: &[&str] = &[
    "breakpoint",
    "ckeditor5",
    "config",
    "datetime",
    "datetime_range",
    "dblog",
    "dynamic_page_cache",
    "editor",
    "field",
    "file",
    "mysql",
    "options",
    "page_cache",
    "path",
    "path_alias",
    "pgsql",
    "phpass",
    "serialization",
    "sqlite",
    "taxonomy",
    "text",
];

/// True if this binary has `module`: its crate is linked (`module!`) or it
/// is one of [`FRAMEWORK_MODULES`].
#[must_use]
pub fn is_available(module: &str) -> bool {
    rupal_hook::find_module(module).is_some() || FRAMEWORK_MODULES.contains(&module)
}

/// `getPluralLabel()` of the core content entity types (the
/// `label_plural` of their attributes).
fn plural_label(entity_type: &str, label: &str) -> String {
    match entity_type {
        "block_content" => "content blocks".into(),
        "comment" => "comments".into(),
        "file" => "files".into(),
        "media" => "media items".into(),
        "menu_link_content" => "custom menu links".into(),
        "node" => "content items".into(),
        "path_alias" => "URL aliases".into(),
        "taxonomy_term" => "taxonomy terms".into(),
        "user" => "users".into(),
        _ => format!("{} entities", label.to_lowercase()),
    }
}

/// The parameters of a module install or uninstall.
#[derive(Debug, Clone)]
pub struct ModuleOptions {
    /// Which modules the binary has (default [`is_available`]).
    pub available: fn(&str) -> bool,
    /// The folder of `public://` for file copies of `hook_install()`
    /// (media icons); `None`: not copied.
    pub public_files: Option<PathBuf>,
}

impl Default for ModuleOptions {
    fn default() -> Self {
        Self::new()
    }
}

impl ModuleOptions {
    /// Options with the default availability check.
    #[must_use]
    pub fn new() -> Self {
        Self {
            available: is_available,
            public_files: None,
        }
    }
}

/// What an install or uninstall did.
#[derive(Debug, Clone, Default)]
pub struct ModuleReport {
    /// The modules in the order they were installed or uninstalled.
    pub modules: Vec<String>,
    /// The modules the caller asked for that were installed (or not
    /// installed) already.
    pub skipped: Vec<String>,
    /// Tables created or dropped.
    pub tables: Vec<String>,
    /// Config objects created or deleted.
    pub config: Vec<String>,
}

/// The site state that both operations read first.
struct Site {
    modules: Vec<(String, i64)>,
    themes: Vec<(String, i64)>,
    profile: String,
    langcode: String,
}

/// Whether the site's default theme (`system.theme:default`) is a Rupal
/// theme: the site runs Rupal's product, not the legacy Drupal-theme path.
///
/// # Errors
///
/// The config cannot be read.
pub async fn on_rupal_themes(conn: &Connection) -> Result<bool, InstallError> {
    let storage = DatabaseStorage::without_caches(conn);
    let default = match storage.read("", "system.theme").await? {
        Some(theme) => theme
            .get("default")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned(),
        None => String::new(),
    };
    Ok(rupal_template::is_rupal_theme(&default))
}

async fn read_site(conn: &Connection) -> Result<Site, InstallError> {
    let storage = DatabaseStorage::without_caches(conn);
    let ext = storage.read("", "core.extension").await?.ok_or_else(|| {
        InstallError::Data("no config core.extension: is Drupal installed?".into())
    })?;
    let list = |key: &str| -> Vec<(String, i64)> {
        ext.get(key)
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .map(|(k, v)| (key_text(k), v.as_int().unwrap_or(0)))
                    .collect()
            })
            .unwrap_or_default()
    };
    let profile = ext
        .get("profile")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned();
    let langcode = match storage.read("", "system.site").await? {
        Some(site) => site
            .get("default_langcode")
            .and_then(Value::as_str)
            .unwrap_or("en")
            .to_owned(),
        None => "en".to_owned(),
    };
    Ok(Site {
        modules: list("module"),
        themes: list("theme"),
        profile,
        langcode,
    })
}

/// `ModuleInstaller::getModulesToInstall()` plus the Rupal check that the
/// binary has each module: the modules to install in install order
/// (dependencies first: descending graph weight, stable).
///
/// # Errors
///
/// [`InstallError::Refused`] with PHP's message for a missing module or
/// dependency; Rupal's message for a module that this binary does not have.
pub fn modules_to_install(
    extensions: &ExtensionList,
    profile: &str,
    installed: &[String],
    requested: &[String],
    available: fn(&str) -> bool,
) -> Result<Vec<String>, InstallError> {
    let mut list: Vec<String> = Vec::new();
    for m in requested {
        if !installed.contains(m) && !list.contains(m) {
            list.push(m.clone());
        }
    }
    if list.is_empty() {
        return Ok(list);
    }
    let missing: Vec<&String> = list
        .iter()
        .filter(|m| {
            extensions
                .get(m)
                .is_none_or(|e| e.kind != ExtensionKind::Module)
        })
        .collect();
    if !missing.is_empty() {
        return Err(InstallError::Refused(format!(
            "Unable to install modules {} due to missing modules {}.",
            list.join(", "),
            missing
                .iter()
                .map(|s| s.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        )));
    }
    let graph = extensions.module_graph(profile);
    let mut i = 0;
    while i < list.len() {
        let module = list[i].clone();
        for dep in graph.requires(&module) {
            if extensions.get(dep).is_none() {
                return Err(InstallError::Refused(format!(
                    "Unable to install modules: module '{module}' is missing its dependency module {dep}."
                )));
            }
            if !list.contains(dep) && !installed.contains(dep) {
                list.push(dep.clone());
            }
        }
        i += 1;
    }
    let unavailable: Vec<&String> = list.iter().filter(|m| !available(m)).collect();
    if !unavailable.is_empty() {
        return Err(InstallError::Refused(format!(
            "Unable to install modules {} due to modules that this Rupal binary does not have: {}. \
             Add the module crate to the binary (`link_modules!`) and build it again.",
            requested.join(", "),
            unavailable
                .iter()
                .map(|s| s.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        )));
    }
    // arsort(): descending weight; PHP's sort is stable.
    list.sort_by_key(|m| std::cmp::Reverse(graph.weight(m)));
    Ok(list)
}

/// `drush pm:install`'s list: the requested modules, then their
/// dependencies that are not installed (`addInstallDependencies()`).
#[must_use]
pub fn install_list_for_display(
    extensions: &ExtensionList,
    profile: &str,
    installed: &[String],
    requested: &[String],
) -> Vec<String> {
    let graph = extensions.module_graph(profile);
    let mut list: Vec<String> = Vec::new();
    for m in requested {
        if !list.contains(m) {
            list.push(m.clone());
        }
    }
    let mut i = 0;
    while i < list.len() {
        for dep in graph.requires(&list[i].clone()) {
            if !list.contains(dep) && !installed.contains(dep) {
                list.push(dep.clone());
            }
        }
        i += 1;
    }
    list.retain(|m| !installed.contains(m));
    list
}

/// `ModuleInstaller::install($modules, TRUE)` on the site of `conn`.
///
/// # Errors
///
/// [`InstallError::Refused`] (PHP's message) when a module or a dependency
/// is missing, this binary does not have it, or its default config exists
/// already; database and config errors.
pub async fn install(
    conn: &Connection,
    opts: &ModuleOptions,
    requested: &[String],
) -> Result<ModuleReport, InstallError> {
    install_with(conn, opts, requested, None).await
}

/// `RecipeRunner::installModules()`: `ModuleInstaller::
/// install()` while the config installer syncs from the recipe's config
/// (`setSyncing(TRUE)`, `RecipeOverrideConfigStorage`): no check of
/// existing config, only the modules' simple config (the recipe's copy
/// winning), no config entities and no optional config. The caches are not
/// flushed (the caller does it once at the end).
///
/// # Errors
///
/// As [`install`].
pub async fn install_syncing(
    conn: &Connection,
    opts: &ModuleOptions,
    requested: &[String],
    source: &SyncSource,
) -> Result<ModuleReport, InstallError> {
    install_with(conn, opts, requested, Some(source)).await
}

/// The schema registry and config factory parts of a run on the site.
async fn run_parts(
    conn: &Connection,
    opts: &ModuleOptions,
    site: &Site,
    all_modules: &[String],
    themes: &[String],
) -> Result<SchemaRegistry, InstallError> {
    let profile = (!site.profile.is_empty()).then_some(site.profile.as_str());
    let _ = (conn, opts);
    SchemaRegistry::installed(profile, all_modules, themes)
        .map_err(|e| InstallError::Data(format!("config schema: {e}")))
}

fn runner<'c>(
    conn: &'c Connection,
    install_opts: &'c InstallOptions,
    extensions: ExtensionList,
    site: &Site,
    sync: Option<&SyncSource>,
) -> Result<Installer<'c>, InstallError> {
    Ok(Installer {
        conn,
        opts: install_opts,
        extensions,
        kv: KeyValueWriter::new(conn),
        modules: site.modules.clone(),
        themes: site.themes.clone(),
        report: InstallReport::default(),
        pending_post_updates: Vec::new(),
        updates: crate::modules::UpdateFacts::collect()?,
        runtime: true,
        sync: sync.cloned(),
    })
}

fn install_options(opts: &ModuleOptions, site: &Site) -> InstallOptions {
    let mut install_opts = InstallOptions::new(&site.profile);
    install_opts.langcode.clone_from(&site.langcode);
    install_opts.public_files.clone_from(&opts.public_files);
    install_opts
}

/// `RecipeRunner::installTheme()`: `ThemeInstaller::
/// install([$theme])` while syncing from the recipe's config. Base themes
/// and the theme's module dependencies are not installed here (the recipe's
/// `InstallConfigurator` lists them).
///
/// # Errors
///
/// An unknown theme, a theme name used by a module, a config or database
/// error.
pub async fn install_theme_syncing(
    conn: &Connection,
    opts: &ModuleOptions,
    theme: &str,
    source: &SyncSource,
) -> Result<ModuleReport, InstallError> {
    let site = read_site(conn).await?;
    if site.modules.iter().any(|(n, _)| n == theme) {
        return Err(InstallError::Refused(format!(
            "Theme name {theme} is already in use by an installed module."
        )));
    }
    let extensions = ExtensionList::declared();
    let modules: Vec<String> = site.modules.iter().map(|(n, _)| n.clone()).collect();
    let mut themes: Vec<String> = site.themes.iter().map(|(n, _)| n.clone()).collect();
    if !themes.iter().any(|t| t == theme) {
        themes.push(theme.to_owned());
    }
    let registry = run_parts(conn, opts, &site, &modules, &themes).await?;
    let storage = DatabaseStorage::new(conn);
    let factory = ConfigFactory::new(&storage).with_schema(&registry);
    let kv = KeyValueWriter::new(conn);
    let installer = ConfigInstaller::new(&factory, &kv, &site.langcode);
    let install_opts = install_options(opts, &site);
    let mut run = runner(conn, &install_opts, extensions, &site, Some(source))?;
    run.install_theme_syncing(&factory, &installer, theme)
        .await?;
    Ok(ModuleReport {
        modules: run.report.themes,
        config: run.report.config,
        ..ModuleReport::default()
    })
}

/// `ConfigInstaller::createConfiguration()` of the default collection on
/// the installed site, not syncing (the recipe config of
/// `RecipeConfigInstaller::installRecipeConfig()`): dependency order,
/// `_core.default_config_hash`, config entities through their storage with
/// their key store entries; new field storages get their tables and new
/// fields their `bundle_field_map` entry. Returns the names written.
///
/// # Errors
///
/// A config or database error.
pub async fn create_configuration(
    conn: &Connection,
    opts: &ModuleOptions,
    config: Vec<(String, PhpArray)>,
    pre_save: Option<&crate::config::PreSave>,
) -> Result<Vec<String>, InstallError> {
    let site = read_site(conn).await?;
    let extensions = ExtensionList::declared();
    let modules: Vec<String> = site.modules.iter().map(|(n, _)| n.clone()).collect();
    let themes: Vec<String> = site.themes.iter().map(|(n, _)| n.clone()).collect();
    let registry = run_parts(conn, opts, &site, &modules, &themes).await?;
    let storage = DatabaseStorage::new(conn);
    let factory = ConfigFactory::new(&storage).with_schema(&registry);
    let kv = KeyValueWriter::new(conn);
    let mut installer =
        ConfigInstaller::new(&factory, &kv, &site.langcode).with_installed_modules(&modules);
    installer.pre_save = pre_save;
    let install_opts = install_options(opts, &site);
    let mut run = runner(conn, &install_opts, extensions, &site, None)?;
    let written = installer.create_configuration(config).await?;
    run.config_created(&written).await?;
    Ok(written)
}

/// The storage side of config entities that a configuration import created
/// (`FieldStorageConfig::postSave()`: the dedicated tables;
/// `FieldConfig::postSave()`: the `bundle_field_map` entry;
/// `languageContentSettingsInsert()`: the `content_translation_*` columns).
/// Other names are left alone.
///
/// # Errors
///
/// A config or database error.
pub async fn config_created(
    conn: &Connection,
    opts: &ModuleOptions,
    names: &[String],
) -> Result<(), InstallError> {
    if !names.iter().any(|n| {
        n.starts_with("field.storage.")
            || n.starts_with("field.field.")
            || n.starts_with(rupal_field::content_translation::SETTINGS_PREFIX)
    }) {
        return Ok(());
    }
    let site = read_site(conn).await?;
    let install_opts = install_options(opts, &site);
    let mut run = runner(conn, &install_opts, ExtensionList::declared(), &site, None)?;
    run.config_created(names).await
}

async fn install_with(
    conn: &Connection,
    opts: &ModuleOptions,
    requested: &[String],
    sync: Option<&SyncSource>,
) -> Result<ModuleReport, InstallError> {
    let site = read_site(conn).await?;
    let extensions = ExtensionList::declared();
    let installed: Vec<String> = site.modules.iter().map(|(n, _)| n.clone()).collect();
    let refused: Vec<&String> = requested
        .iter()
        .filter(|m| rupal_extension::NOT_IN_RUPAL.contains(&m.as_str()) && !installed.contains(m))
        .collect();
    if !refused.is_empty() && on_rupal_themes(conn).await? {
        return Err(InstallError::Refused(format!(
            "Unable to install modules {}: not part of Rupal. They show Drupal's own announcements and release data, which are not about a Rupal site.",
            refused
                .iter()
                .map(|s| s.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        )));
    }
    let list = modules_to_install(
        &extensions,
        &site.profile,
        &installed,
        requested,
        opts.available,
    )?;
    let mut report = ModuleReport {
        skipped: requested
            .iter()
            .filter(|m| installed.contains(m))
            .cloned()
            .collect(),
        ..ModuleReport::default()
    };
    if list.is_empty() {
        return Ok(report);
    }
    let theme_names: Vec<String> = site.themes.iter().map(|(n, _)| n.clone()).collect();
    for m in &list {
        if theme_names.contains(m) {
            return Err(InstallError::Refused(format!(
                "Module name {m} is already in use by an installed theme."
            )));
        }
    }
    let storage = DatabaseStorage::new(conn);
    // checkConfigurationToInstall(): default config that exists already
    // (not while syncing).
    let existing = if sync.is_some() {
        Vec::new()
    } else {
        storage.list_all("", "").await?
    };
    for m in &list {
        if extensions.get(m).is_none() {
            continue;
        }
        let clash: Vec<String> = default_config(m, Collection::Install)?
            .into_iter()
            .map(|(n, _)| n)
            .filter(|n| existing.contains(n))
            .collect();
        if !clash.is_empty() {
            return Err(InstallError::Refused(format!(
                "Configuration objects ({}) provided by {m} already exist in active configuration",
                clash.join(", ")
            )));
        }
    }
    // The schema of the site after the install.
    let mut all_modules = installed.clone();
    all_modules.extend(list.iter().cloned());
    let registry = run_parts(conn, opts, &site, &all_modules, &theme_names).await?;
    let factory = ConfigFactory::new(&storage).with_schema(&registry);
    let kv = KeyValueWriter::new(conn);
    let installer = ConfigInstaller::new(&factory, &kv, &site.langcode);
    let install_opts = install_options(opts, &site);
    let mut run = runner(conn, &install_opts, extensions.clone(), &site, sync)?;
    // Groups: a module with `container_rebuild_required` alone.
    let mut groups: Vec<Vec<String>> = vec![Vec::new()];
    for m in &list {
        let rebuild = extensions
            .get(m)
            .is_some_and(|e| e.container_rebuild_required);
        if rebuild && groups.last().is_some_and(|g| !g.is_empty()) {
            groups.push(Vec::new());
        }
        if let Some(g) = groups.last_mut() {
            g.push(m.clone());
        }
        if rebuild {
            groups.push(Vec::new());
        }
    }
    groups.retain(|g| !g.is_empty());
    for group in &groups {
        run.install_modules(&factory, &installer, group, 0).await?;
    }
    if list.iter().any(|m| m == "language") {
        language_modules_installed(&factory).await?;
    }
    report.modules = run.report.modules;
    report.tables = run.report.tables;
    report.config = run.report.config;
    update_extensions_changed(conn).await?;
    if sync.is_none() {
        rupal_update::flush::drupal_flush_all_caches(conn)
            .await
            .map_err(|e| InstallError::Data(format!("cache flush: {e}")))?;
    }
    Ok(report)
}

/// The display options of the `language` base fields (`langcode`) of the
/// core content entity types (Drupal 12.0.0-rc1, `getDisplayOptions()`):
/// (form, view); `None` for a context without options.
fn language_field_display_options(entity_type: &str) -> (Option<PhpArray>, Option<PhpArray>) {
    let opts = |pairs: &[(&str, Value)]| -> PhpArray {
        let mut a = PhpArray::new();
        for (k, v) in pairs {
            a.insert(*k, v.clone());
        }
        a
    };
    let hidden = Some(opts(&[("region", Value::str("hidden"))]));
    match entity_type {
        "user" => (hidden.clone(), hidden),
        "path_alias" => {
            let mut settings = PhpArray::new();
            settings.insert("include_locked", Value::Bool(false));
            (
                Some(opts(&[
                    ("type", Value::str("language_select")),
                    ("weight", Value::Int(0)),
                    ("settings", Value::Array(settings)),
                ])),
                hidden,
            )
        }
        _ => (
            Some(opts(&[
                ("type", Value::str("language_select")),
                ("weight", Value::Int(2)),
            ])),
            hidden,
        ),
    }
}

/// `LanguageHooks::modulesInstalled()` when `language` is installed: every
/// entity view and form display is saved again; the `langcode` field is now
/// display configurable (`entityBaseFieldInfoAlter()`), so
/// `EntityDisplayBase::init()` adds it to `content` (`setComponent()` with
/// the widget's default settings) or to `hidden` (region `hidden`), and
/// `preSave()` sorts both lists.
async fn language_modules_installed(factory: &ConfigFactory<'_>) -> Result<(), InstallError> {
    for (prefix, context) in [
        ("core.entity_view_display.", "view"),
        ("core.entity_form_display.", "form"),
    ] {
        for name in factory.list_all(prefix).await? {
            let mut config = factory.get_editable(&name).await?;
            let mut data = config.data().clone();
            let entity_type = data
                .get("targetEntityType")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned();
            if data.get("mode").and_then(Value::as_str) == Some("_custom") {
                continue;
            }
            let (form, view) = language_field_display_options(&entity_type);
            let options = if context == "form" { form } else { view };
            let section = |d: &PhpArray, k: &str| match d.get(k) {
                Some(Value::Array(a)) => a.clone(),
                _ => PhpArray::new(),
            };
            let mut content = section(&data, "content");
            let mut hidden = section(&data, "hidden");
            let mut changed = false;
            if let Some(options) = options
                && !content.contains_key("langcode")
                && !hidden.contains_key("langcode")
            {
                if options.get("region").and_then(Value::as_str) == Some("hidden") {
                    hidden.insert("langcode", Value::Bool(true));
                } else {
                    // setComponent() + prepareConfiguration() of the widget.
                    let mut c = PhpArray::new();
                    for key in ["type", "weight"] {
                        if let Some(v) = options.get(key) {
                            c.insert(key, v.clone());
                        }
                    }
                    c.insert("region", Value::str("content"));
                    let mut settings = PhpArray::new();
                    settings.insert(
                        "include_locked",
                        options
                            .get("settings")
                            .and_then(Value::as_array)
                            .and_then(|s| s.get("include_locked"))
                            .cloned()
                            .unwrap_or(Value::Bool(true)),
                    );
                    c.insert("settings", Value::Array(settings));
                    c.insert("third_party_settings", Value::Array(PhpArray::new()));
                    content.insert("langcode", Value::Array(c));
                }
                changed = true;
            }
            if !changed {
                continue;
            }
            let ksort = |a: PhpArray| -> PhpArray {
                let mut items: Vec<(rupal_php_compat::ArrayKey, Value)> =
                    a.iter().cloned().collect();
                items.sort_by_key(|(k, _)| k.to_php_string());
                items.into_iter().collect()
            };
            data.insert("content", Value::Array(ksort(content)));
            data.insert("hidden", Value::Array(ksort(hidden)));
            config.set_data(data);
            config.save().await?;
        }
    }
    Ok(())
}

/// `drush pm:uninstall`'s list: the requested modules, then the installed
/// modules that need them (`addUninstallDependencies()`, not the profile).
#[must_use]
pub fn uninstall_list(
    extensions: &ExtensionList,
    profile: &str,
    installed: &[String],
    requested: &[String],
) -> Vec<String> {
    let graph = extensions.module_graph(profile);
    let mut list: Vec<String> = Vec::new();
    for m in requested {
        if installed.contains(m) && !list.contains(m) {
            list.push(m.clone());
        }
    }
    let snapshot = list.clone();
    for m in &snapshot {
        for dependent in graph.required_by(m) {
            if installed.contains(dependent) && !list.contains(dependent) && dependent != profile {
                list.push(dependent.clone());
            }
        }
    }
    list
}

/// `ModuleInstaller::validateUninstall()`: the reasons of the core
/// uninstall validators (content, required, themes, database driver,
/// install profile) and of field (`FieldUninstallValidator`), per module.
///
/// # Errors
///
/// A database error.
pub async fn validate_uninstall(
    conn: &Connection,
    extensions: &ExtensionList,
    profile: &str,
    installed_themes: &[String],
    modules: &[String],
) -> Result<Vec<(String, Vec<String>)>, InstallError> {
    validate_uninstall_for(conn, extensions, profile, installed_themes, modules, false).await
}

/// [`validate_uninstall`] of a configuration import
/// (`validateConfigImport()`): `FieldUninstallValidator` gives no reason,
/// the `ConfigImporterFieldPurger` step purges the module's fields first.
///
/// # Errors
///
/// A database error.
pub async fn validate_uninstall_config_import(
    conn: &Connection,
    extensions: &ExtensionList,
    profile: &str,
    installed_themes: &[String],
    modules: &[String],
) -> Result<Vec<(String, Vec<String>)>, InstallError> {
    validate_uninstall_for(conn, extensions, profile, installed_themes, modules, true).await
}

async fn validate_uninstall_for(
    conn: &Connection,
    extensions: &ExtensionList,
    profile: &str,
    installed_themes: &[String],
    modules: &[String],
    config_import: bool,
) -> Result<Vec<(String, Vec<String>)>, InstallError> {
    let installed_modules: &[String] = &read_site(conn)
        .await?
        .modules
        .into_iter()
        .map(|(n, _)| n)
        .collect::<Vec<_>>();
    let graph = extensions.module_graph(profile);
    let storage = DatabaseStorage::without_caches(conn);
    let mut out = Vec::new();
    for module in modules {
        let mut reasons = Vec::new();
        let label = extensions
            .get(module)
            .map_or(module.clone(), |e| e.label.clone());
        // ContentUninstallValidator
        for t in rupal_entity::entity_type::entity_types()
            .iter()
            .filter(|t| t.provider == module)
        {
            if conn.table_exists(t.base_table).await? {
                let has = conn
                    .fetch_field(
                        &format!("SELECT 1 FROM {{{}}}", t.base_table),
                        &rupal_database::Args::default(),
                    )
                    .await?
                    .is_some();
                if has {
                    reasons.push(format!(
                        "There is content for the entity type: {}. <a href=\"/admin/modules/uninstall/entity/{}\">Remove {}</a>.",
                        t.label,
                        t.id,
                        plural_label(t.id, t.label)
                    ));
                }
            }
        }
        // RequiredModuleUninstallValidator
        if extensions.get(module).is_some_and(|e| e.required) {
            reasons.push(format!("The {label} module is required"));
        }
        // ModuleRequiredByThemesUninstallValidator
        let themes: Vec<String> = installed_themes
            .iter()
            .filter(|t| {
                extensions
                    .get(t)
                    .is_some_and(|e| e.dependencies.contains(module))
            })
            .map(|t| extensions.get(t).map_or(t.clone(), |e| e.label.clone()))
            .collect();
        if themes.len() == 1 {
            reasons.push(format!(
                "The {label} module is required by the theme {}",
                themes[0]
            ));
        } else if !themes.is_empty() {
            reasons.push(format!(
                "The {label} module is required by the themes {}",
                themes.join(", ")
            ));
        }
        // DatabaseDriverUninstallValidator
        let driver = match conn.driver() {
            rupal_database::Driver::MySql => {
                ("mysql", "MySQL, MariaDB, Percona Server, or equivalent")
            }
            rupal_database::Driver::PgSql => ("pgsql", "PostgreSQL"),
            rupal_database::Driver::Sqlite => ("sqlite", "SQLite"),
        };
        if module == driver.0 {
            // `Connection::driver()`: the driver's machine name.
            reasons.push(format!(
                "The module '{label}' is providing the database driver '{}'.",
                driver.0
            ));
        }
        // InstallProfileUninstallValidator
        if module == profile {
            // Installed extensions that exist only in the profile's folder
            // (`<profile>/modules/<name>`, `<profile>/themes/<name>`): their
            // declared paths.
            let dir = extensions.get(profile).map(|p| p.path.clone());
            let only = |kind: &str, names: &[String]| -> Vec<String> {
                names
                    .iter()
                    .filter(|n| *n != profile)
                    .filter(|n| {
                        dir.as_ref().is_some_and(|d| {
                            rupal_extension::path(n)
                                .is_some_and(|p| std::path::Path::new(&p) == d.join(kind).join(n))
                        })
                    })
                    .cloned()
                    .collect()
            };
            let modules_only = only("modules", installed_modules);
            if !modules_only.is_empty() {
                reasons.push(format!(
                    "The install profile '{label}' is providing the following module(s): {}",
                    modules_only.join(", ")
                ));
            }
            let themes_only = only("themes", installed_themes);
            if !themes_only.is_empty() {
                reasons.push(format!(
                    "The install profile '{label}' is providing the following theme(s): {}",
                    themes_only.join(", ")
                ));
            }
        } else if !profile.is_empty() && graph.required_by(module).iter().any(|m| m == profile) {
            let profile_label = extensions
                .get(profile)
                .map_or(profile.to_owned(), |e| e.label.clone());
            reasons.push(format!(
                "The '{profile_label}' install profile requires '{label}'"
            ));
        }
        // FieldUninstallValidator: field storages of a field type of the module.
        let mut in_use: Vec<(String, Vec<String>)> = Vec::new();
        let mut pending = false;
        let field_storages = if config_import {
            Vec::new()
        } else {
            storage.list_all("", "field.storage.").await?
        };
        for name in field_storages {
            let Some(data) = storage.read("", &name).await? else {
                continue;
            };
            if data.get("module").and_then(Value::as_str) != Some(module.as_str()) {
                continue;
            }
            if matches!(data.get("deleted"), Some(Value::Bool(true))) {
                pending = true;
                continue;
            }
            let field_type = data
                .get("type")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned();
            // FieldStorageConfig::getLabel(): the ID (`node.field_image`).
            let field_name = data
                .get("id")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned();
            match in_use.iter_mut().find(|(t, _)| *t == field_type) {
                Some((_, f)) => f.push(field_name),
                None => in_use.push((field_type, vec![field_name])),
            }
        }
        for (field_type, fields) in &in_use {
            let type_label = rupal_entity::field_type::field_type_info(field_type)
                .map_or(field_type.as_str(), |i| i.label);
            reasons.push(format!(
                "The <em class=\"placeholder\">{type_label}</em> field type is used in the following field{}: {}",
                if fields.len() == 1 { "" } else { "s" },
                fields.join(", ")
            ));
        }
        // `include_deleted`: the storages of the deleted fields repository.
        if !config_import
            && let Ok(deleted) = rupal_field::purge::read(conn, rupal_field::purge::STORAGES).await
        {
            pending |= deleted
                .iter()
                .any(|(_, d)| d.get("module").and_then(Value::as_str) == Some(module.as_str()));
        }
        if in_use.is_empty() && pending {
            reasons.push("Fields pending deletion".to_owned());
        }
        // FilterUninstallValidator: an enabled filter of the module in a
        // text format (`filter.format.*` in config name order).
        let mut formats: Vec<String> = Vec::new();
        for name in storage.list_all("", "filter.format.").await? {
            let Some(data) = storage.read("", &name).await? else {
                continue;
            };
            let used = data
                .get("filters")
                .and_then(Value::as_array)
                .is_some_and(|filters| {
                    filters.iter().any(|(_, f)| {
                        f.get("provider").and_then(Value::as_str) == Some(module.as_str())
                            && matches!(f.get("status"), Some(Value::Bool(true)))
                    })
                });
            if used {
                formats.push(
                    data.get("name")
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_owned(),
                );
            }
        }
        if !formats.is_empty() {
            reasons.push(format!(
                "Provides a filter plugin that is in use in the following filter formats: <em class=\"placeholder\">{}</em>",
                formats.join(", ")
            ));
        }
        if !reasons.is_empty() {
            out.push((module.clone(), reasons));
        }
    }
    Ok(out)
}

/// The cache bins of a module (services tagged `cache.bin`, declared in
/// `rupal-extension`): `removeCacheBins()`.
fn module_cache_bins(module: &str) -> Vec<String> {
    rupal_extension::find(module)
        .map(|e| e.cache_bins.iter().map(|b| (*b).to_owned()).collect())
        .unwrap_or_default()
}

/// `ModuleInstaller::uninstall($modules, TRUE)` on the site of `conn`.
///
/// # Errors
///
/// [`InstallError::Refused`] with PHP's message when a validator gives a
/// reason (content exists, a required module, ...); database and config
/// errors.
pub async fn uninstall(
    conn: &Connection,
    _opts: &ModuleOptions,
    requested: &[String],
) -> Result<ModuleReport, InstallError> {
    let site = read_site(conn).await?;
    let extensions = ExtensionList::declared();
    let unknown: Vec<&String> = requested
        .iter()
        .filter(|m| extensions.get(m).is_none())
        .collect();
    if !unknown.is_empty() {
        return Err(InstallError::Refused(format!(
            "A specified extension does not exist: {}",
            unknown
                .iter()
                .map(|s| s.as_str())
                .collect::<Vec<_>>()
                .join(",")
        )));
    }
    let installed: Vec<String> = site.modules.iter().map(|(n, _)| n.clone()).collect();
    let mut report = ModuleReport {
        skipped: requested
            .iter()
            .filter(|m| !installed.contains(m))
            .cloned()
            .collect(),
        ..ModuleReport::default()
    };
    let list = uninstall_list(&extensions, &site.profile, &installed, requested);
    if list.is_empty() {
        return Ok(report);
    }
    let theme_names: Vec<String> = site.themes.iter().map(|(n, _)| n.clone()).collect();
    let reasons = validate_uninstall(conn, &extensions, &site.profile, &theme_names, &list).await?;
    if !reasons.is_empty() {
        let parts: Vec<String> = reasons.iter().map(|(_, r)| r.join(", ")).collect();
        return Err(InstallError::Refused(format!(
            "The following reasons prevent the modules from being uninstalled: {}",
            parts.join("; ")
        )));
    }
    // asort(): ascending graph weight (dependents first), stable.
    let graph = extensions.module_graph(&site.profile);
    let mut order = list.clone();
    order.sort_by_key(|m| graph.weight(m));

    let storage = DatabaseStorage::new(conn);
    let kv = KeyValueWriter::new(conn);
    let mut modules = site.modules.clone();
    for module in &order {
        // ConfigManager::uninstall('module', $module).
        let removed = uninstall_config(&storage, &kv, module).await?;
        report.config.extend(removed);
        // Entity type tables and hook_schema() tables.
        let mut tables: Vec<String> = Vec::new();
        for t in rupal_entity::entity_type::entity_types()
            .iter()
            .filter(|t| t.provider == module)
        {
            for (table, _) in schema::entity_type_tables(t)? {
                tables.push(table);
            }
        }
        for (table, _) in crate::modules::hook_schema(module)? {
            tables.push(table);
        }
        for table in tables {
            if conn.table_exists(&table).await? {
                conn.drop_table(&table).await?;
                report.tables.push(table);
            }
        }
        // core.extension
        modules.retain(|(n, _)| n != module);
        let mut c = ConfigFactory::new(&storage)
            .get_editable("core.extension")
            .await?;
        c.set("module", Value::Array(crate::ext_weights(&modules)))?;
        if c.get("profile").and_then(Value::as_str) == Some(module.as_str()) {
            c.clear("profile");
        }
        c.save().await?;
        // UpdateRegistry::filterOutInvokedUpdatesByExtension()
        if let Some(Value::Array(list)) = kv.get("post_update", "existing_updates").await? {
            let prefix = format!("{module}_post_update_");
            let mut kept = PhpArray::new();
            for (_, f) in list.iter() {
                if !f.as_str().is_some_and(|s| s.starts_with(&prefix)) {
                    kept.push(f.clone());
                }
            }
            kv.set("post_update", "existing_updates", &Value::Array(kept))
                .await?;
        }
        // removeCacheBins()
        if extensions.get(module).is_some() {
            for bin in module_cache_bins(module) {
                let table = format!("cache_{bin}");
                if conn.table_exists(&table).await? {
                    conn.drop_table(&table).await?;
                    report.tables.push(table);
                }
            }
        }
        // deleteInstalledVersion()
        kv.delete("system.schema", module).await?;
        report.modules.push(module.clone());
    }
    update_extensions_changed(conn).await?;
    // Cache::getBins() deleteAll().
    rupal_update::flush::drupal_flush_all_caches(conn)
        .await
        .map_err(|e| InstallError::Data(format!("cache flush: {e}")))?;
    Ok(report)
}

/// `UpdateExtensionHooks::extensionsChanged()` (`hook_modules_installed()`
/// and `hook_modules_uninstalled()` of the update module, when it is
/// installed): `UpdateManager::reset()` empties the `update` and
/// `update_available_releases` collections. `DatabaseStorageExpirable::deleteAll()` ignores a missing table
/// (`catchException()`): a fresh site has no `key_value_expire` until its
/// first write.
async fn update_extensions_changed(conn: &Connection) -> Result<(), InstallError> {
    let site = read_site(conn).await?;
    if !site.modules.iter().any(|(m, _)| m == "update") {
        return Ok(());
    }
    for collection in ["update", "update_available_releases"] {
        if let Err(e) = conn
            .query(
                "DELETE FROM {key_value_expire} WHERE [collection] = :collection",
                &rupal_database::args![":collection" => collection],
            )
            .await
        {
            if conn.missing_table("key_value_expire", &e).await? {
                return Ok(());
            }
            return Err(e.into());
        }
    }
    Ok(())
}

/// `ConfigManager::uninstall('module', $module)`: config entities that
/// depend on the module are deleted (dependents last first), then every
/// config object named `<module>.*`; their `config.entity.key_store.*`
/// entries go too. Returns the deleted names.
///
/// `onDependencyRemoval()` (an entity that can drop the dependency instead
/// of being deleted) is ported for `user.role.*` only: the role loses the
/// permissions of the module. Another dependent of a type that PHP would
/// fix makes the uninstall fail before anything changes is NOT checked yet.
async fn uninstall_config(
    storage: &DatabaseStorage<'_>,
    kv: &KeyValueWriter<'_>,
    module: &str,
) -> Result<Vec<String>, InstallError> {
    let names = storage.list_all("", "").await?;
    let data: Vec<(String, Value)> = storage.read_multiple("", &names).await?;
    let mut manager = rupal_config::entity::ConfigDependencyManager::default();
    manager.set_data(data.iter().map(|(n, v)| (n.clone(), v)));
    let dependents = manager.get_dependent_entities("module", module);
    let factory = ConfigFactory::new(storage);
    let entity_types = rupal_config::entity::core_config_entity_types();
    let entity_type_of = |name: &str| {
        entity_types
            .iter()
            .filter_map(|t| t.config_prefix().ok().map(|p| (t, p)))
            .filter(|(_, p)| name.starts_with(&format!("{p}.")))
            .max_by_key(|(_, p)| p.len())
            .map(|(t, _)| t.id().to_owned())
    };
    let mut deleted = Vec::new();
    let mut to_delete: Vec<String> = Vec::new();
    for name in dependents.iter().rev() {
        if name.starts_with("user.role.") {
            fix_role(&factory, name, module).await?;
            continue;
        }
        to_delete.push(name.clone());
    }
    for name in storage.list_all("", &format!("{module}.")).await? {
        if !to_delete.contains(&name) {
            to_delete.push(name);
        }
    }
    for name in to_delete {
        let mut c = factory.get_editable(&name).await?;
        if c.is_new() {
            continue;
        }
        c.delete().await?;
        if let Some(t) = entity_type_of(&name) {
            remove_from_key_store(kv, &format!("config.entity.key_store.{t}"), &name).await?;
        }
        deleted.push(name);
    }
    Ok(deleted)
}

/// `Role::onDependencyRemoval()`: the permissions that the module provides
/// (`<module>.permissions.yml`) and the module dependency are removed.
async fn fix_role(
    factory: &ConfigFactory<'_>,
    name: &str,
    module: &str,
) -> Result<(), InstallError> {
    let mut c = factory.get_editable(name).await?;
    let mut deps = c
        .get("dependencies")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    if let Some(Value::Array(mods)) = deps.get("module") {
        let mut kept = PhpArray::new();
        for (_, m) in mods.iter() {
            if m.as_str() != Some(module) {
                kept.push(m.clone());
            }
        }
        if kept.is_empty() {
            deps.remove("module");
        } else {
            deps.insert("module", Value::Array(kept));
        }
    }
    c.set("dependencies", Value::Array(deps))?;
    c.save().await?;
    Ok(())
}

/// `QueryFactory::onConfigDelete()`: the config name leaves the
/// `config.entity.key_store.<type>` lists (a list that gets empty is
/// deleted).
pub(crate) async fn remove_from_key_store(
    kv: &KeyValueWriter<'_>,
    collection: &str,
    config_name: &str,
) -> Result<(), InstallError> {
    for key in kv.names(collection).await? {
        let Some(Value::Array(list)) = kv.get(collection, &key).await? else {
            continue;
        };
        if !list.iter().any(|(_, v)| v.as_str() == Some(config_name)) {
            continue;
        }
        let mut kept = PhpArray::new();
        for (_, v) in list.iter() {
            if v.as_str() != Some(config_name) {
                kept.push(v.clone());
            }
        }
        if kept.is_empty() {
            kv.delete(collection, &key).await?;
        } else {
            kv.set(collection, &key, &Value::Array(kept)).await?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all(_: &str) -> bool {
        true
    }

    fn none(m: &str) -> bool {
        m != "menu_link_content"
    }

    fn s(v: &[&str]) -> Vec<String> {
        v.iter().map(|x| (*x).to_owned()).collect()
    }

    /// PHP `drush pm:install menu_ui` on minimal (2026-12-02): drush lists
    /// "menu_ui, menu_link_content, link"; the install order is
    /// dependencies first.
    #[test]
    fn menu_ui_on_minimal() {
        let ext = ExtensionList::declared();
        let installed = s(&[
            "block",
            "dblog",
            "dynamic_page_cache",
            "field",
            "filter",
            "mysql",
            "node",
            "page_cache",
            "path_alias",
            "system",
            "text",
            "user",
            "minimal",
        ]);
        assert_eq!(
            install_list_for_display(&ext, "minimal", &installed, &s(&["menu_ui"])),
            s(&["menu_ui", "menu_link_content", "link"])
        );
        let order = modules_to_install(&ext, "minimal", &installed, &s(&["menu_ui"]), all)
            .unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(order, s(&["link", "menu_link_content", "menu_ui"]));
        // Already installed: nothing to do.
        assert!(
            modules_to_install(&ext, "minimal", &installed, &s(&["node"]), all)
                .unwrap_or_else(|e| panic!("{e}"))
                .is_empty()
        );
        // PHP's message for a module that does not exist.
        let err = modules_to_install(&ext, "minimal", &installed, &s(&["nonexistent_mod"]), all)
            .err()
            .map(|e| e.to_string());
        assert_eq!(
            err.as_deref(),
            Some(
                "Unable to install modules nonexistent_mod due to missing modules nonexistent_mod."
            )
        );
        // A dependency that the binary does not have.
        let err = modules_to_install(&ext, "minimal", &installed, &s(&["menu_ui"]), none)
            .err()
            .map(|e| e.to_string())
            .unwrap_or_default();
        assert!(err.contains("does not have: menu_link_content"), "{err}");
        // Uninstall of link takes its dependents.
        let after = {
            let mut a = installed.clone();
            a.extend(s(&["link", "menu_link_content", "menu_ui"]));
            a
        };
        assert_eq!(
            uninstall_list(&ext, "minimal", &after, &s(&["link"])),
            s(&["link", "menu_link_content", "menu_ui"])
        );
    }

    #[test]
    fn framework_modules_are_core_modules() {
        let ext = ExtensionList::declared();
        for m in FRAMEWORK_MODULES {
            assert!(ext.get(m).is_some(), "{m} is not a core module");
        }
    }

    /// A fresh minimal site has the update module but no `key_value_expire`
    /// table (PHP makes it on the first write): `UpdateManager::reset()`'s
    /// `deleteAll()` ignores the missing table (`catchException()`). Before,
    /// every recipe that installs a module failed on a fresh minimal site.
    #[tokio::test]
    async fn update_reset_without_key_value_expire() {
        let conn = Connection::connect("sqlite::memory:", Default::default())
            .await
            .unwrap();
        let none = rupal_database::args![];
        conn.query(
            "CREATE TABLE {config} (collection TEXT, name TEXT, data BLOB)",
            &none,
        )
        .await
        .unwrap();
        conn.query(
            "INSERT INTO {config} (collection, name, data) VALUES ('', 'core.extension', :d)",
            &rupal_database::args![":d" => r#"a:1:{s:6:"module";a:1:{s:6:"update";i:0;}}"#],
        )
        .await
        .unwrap();
        update_extensions_changed(&conn).await.unwrap();
        // With the table, both collections are emptied, nothing else.
        conn.create_table(
            "key_value_expire",
            &rupal_keyvalue::schema::key_value_expire(),
        )
        .await
        .unwrap();
        for c in ["update", "update_available_releases", "other"] {
            conn.query(
                "INSERT INTO {key_value_expire} (collection, name, value, expire) VALUES (:c, 'n', :v, 9)",
                &rupal_database::args![":c" => c, ":v" => "b:1;"],
            )
            .await
            .unwrap();
        }
        update_extensions_changed(&conn).await.unwrap();
        let left = conn
            .fetch_all("SELECT collection FROM {key_value_expire}", &none)
            .await
            .unwrap();
        assert_eq!(left.len(), 1);
    }
}
