//! Rupal installer (guide
//! `docs/guides/installer.md`): `rupal site:install <profile>` on an empty
//! database, with the database result of `drush site:install` of PHP Drupal
//! 12.0.0-rc1.
//!
//! The steps follow `install.core.inc`:
//! 1. `install_base_system`: the `config` table and the default config of
//!    `core` (`core/config/install`), `core.extension` with the profile.
//! 2. `install_profile_modules`: the database driver module, the required
//!    modules, then the profile's modules with their dependencies; each module
//!    is installed like `ModuleInstaller::install()`: `core.extension`,
//!    `hook_schema()`, the tables of its content entity types, its default
//!    config (the profile's copy of a config object wins), `system.schema`,
//!    the `post_update` list, `hook_install()`.
//! 3. `install_profile_themes`: the profile's themes; with Rupal's defaults
//!    ([`Defaults::Rupal`]) Rupal's themes instead.
//! 4. `install_install_profile`: optional config, then the profile itself
//!    (weight 1000); with Rupal's defaults then Rupal's additions: the
//!    profile's `rupal` default config (content types of `standard`), the
//!    block placements of the Rupal themes and `system.theme`.
//! 5. `install_configure_form`: site name and mail, default time zone, the
//!    update module and its notification address, user 1.
//! 6. `install_finished`: the `router` and `menu_tree` tables; `install_task`.
//!
//! What is not done yet is listed ("Gaps").

pub mod config;
pub mod config_importer;
pub mod extension;
mod hook_schema_data;
pub mod keyvalue;
pub mod module_installer;
mod modules;
pub mod schema;

use std::path::PathBuf;

use rupal_config::schema::SchemaRegistry;
use rupal_config::{ConfigFactory, DatabaseStorage};
use rupal_database::{Connection, Driver};
use rupal_php_compat::{ArrayKey, PhpArray, Value};

use crate::config::{ConfigInstaller, default_config};
use crate::extension::{ExtensionKind, ExtensionList};
use crate::keyvalue::KeyValueWriter;
use rupal_config::default_config::Collection;

/// An install error.
#[derive(Debug, thiserror::Error)]
pub enum InstallError {
    /// A database error.
    #[error("database: {0}")]
    Database(#[from] rupal_database::Error),
    /// A config error.
    #[error("config: {0}")]
    Config(#[from] rupal_config::ConfigError),
    /// A file could not be read.
    #[error("{0}")]
    Io(String),
    /// Invalid or unexpected data.
    #[error("{0}")]
    Data(String),
    /// The database already has a Drupal site.
    #[error(
        "the database already has a Drupal site (table `config` exists); use an empty database"
    )]
    AlreadyInstalled,
    /// A password could not be hashed.
    #[error("password: {0}")]
    Password(String),
    /// A module install or uninstall that PHP refuses too (its message).
    #[error("{0}")]
    Refused(String),
}

/// The default theme of a site installed with Rupal's defaults: the
/// front-end theme.
pub const RUPAL_DEFAULT_THEME: &str = "rupal_front";

/// The admin theme of a site installed with Rupal's defaults.
pub const RUPAL_ADMIN_THEME: &str = "rupal_admin";

/// The demo theme of the `demo_umami` profile.
pub const RUPAL_DEMO_THEME: &str = "rupal_demo";

/// The default theme of `profile` with Rupal's defaults: the demo theme for
/// the demo profile `demo_umami`, else [`RUPAL_DEFAULT_THEME`].
#[must_use]
pub fn rupal_default_theme(profile: &str) -> &'static str {
    match profile {
        "demo_umami" => RUPAL_DEMO_THEME,
        _ => RUPAL_DEFAULT_THEME,
    }
}

/// Profiles that install only with Rupal's defaults: their Drupal themes
/// (`umami`) are not part of Rupal.
pub const RUPAL_ONLY_PROFILES: &[&str] = &["demo_umami"];

/// Rupal's additions to a profile besides its `rupal` default config:
/// the modules installed with the
/// profile's modules, then, after the `rupal` config, simple values set on
/// config objects (name, key path, value) and permissions granted to roles.
#[derive(Debug, Clone, Copy, Default)]
pub struct ProfileAdditions {
    /// More modules (their dependencies must be in the profile's list).
    pub modules: &'static [&'static str],
    /// `$config->set()` on existing config: (name, `a.b` key, value).
    pub settings: &'static [(&'static str, &'static str, ProfileValue)],
    /// `user_role_grant_permissions()`: (role, permissions).
    pub grants: &'static [(&'static str, &'static [&'static str])],
}

/// A value of [`ProfileAdditions::settings`].
#[derive(Debug, Clone, Copy)]
pub enum ProfileValue {
    /// A string.
    Str(&'static str),
    /// A boolean.
    Bool(bool),
}

/// The additions of `profile` with Rupal's defaults: `standard` is a site
/// with articles, comments, responsive pictures and the promoted content
/// front page (what Drupal 11's `standard` had; Drupal 12 moved it to
/// recipes).
#[must_use]
pub fn rupal_profile_additions(profile: &str) -> ProfileAdditions {
    match profile {
        "standard" => ProfileAdditions {
            modules: &["comment", "responsive_image"],
            settings: &[
                ("system.site", "page.front", ProfileValue::Str("/node")),
                // Drupal 12 ships the front page view disabled.
                (
                    "views.view.promoted_content",
                    "status",
                    ProfileValue::Bool(true),
                ),
            ],
            // The permissions of core's `comment_base` recipe.
            grants: &[
                ("anonymous", &["access comments"]),
                (
                    "authenticated",
                    &["access comments", "post comments", "skip comment approval"],
                ),
            ],
        },
        _ => ProfileAdditions::default(),
    }
}

/// The modules of a profile's list that Rupal's defaults leave out
/// ([`rupal_extension::NOT_IN_RUPAL`];
/// Drupal's defaults keep them.
pub const RUPAL_SKIPPED_MODULES: &[&str] = rupal_extension::NOT_IN_RUPAL;

/// Which defaults `site:install` gives a profile.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Defaults {
    /// Rupal's: the Rupal themes ([`RUPAL_DEFAULT_THEME`],
    /// [`RUPAL_ADMIN_THEME`] and their base themes) instead of the profile's
    /// Drupal themes (`default_admin`, `stark`) with their block placements,
    /// and the profile's `rupal` default config (the `article` and `page`
    /// content types of `standard`). The profile's config that depends on a
    /// theme that is not installed (`block.block.default_admin_login`,
    /// `block.block.stark_*`) is left out.
    #[default]
    Rupal,
    /// PHP Drupal's: the database of `drush site:install` (the parity tests
    /// and scripts; `rupal site:install --drupal-defaults`).
    Drupal,
}

/// The parameters of `site:install` (drush option names).
#[derive(Debug, Clone)]
pub struct InstallOptions {
    /// The install profile (`minimal`).
    pub profile: String,
    /// `--site-name`.
    pub site_name: String,
    /// `--site-mail`.
    pub site_mail: String,
    /// `--account-name`.
    pub account_name: String,
    /// `--account-pass`.
    pub account_pass: String,
    /// `--account-mail`.
    pub account_mail: String,
    /// The default language.
    pub langcode: String,
    /// The default time zone of the site and of user 1 (`date_default_timezone`).
    pub timezone: String,
    /// `enable_update_status_module` (drush default: on).
    pub update_status_module: bool,
    /// `enable_update_status_emails` (drush default: on).
    pub update_status_emails: bool,
    /// The request time of the install (`install_time`, `created`).
    pub request_time: i64,
    /// The folder of `public://` (`file_public_path` under the docroot),
    /// for `hook_install()` file copies (media icons); `None`: not copied.
    pub public_files: Option<PathBuf>,
    /// Rupal's or PHP Drupal's defaults (themes, content types).
    pub defaults: Defaults,
}

/// The site name of an install without `--site-name`: `Rupal` with Rupal's
/// defaults; drush's `Drush Site-Install` with PHP Drupal's (the database of
/// `drush site:install`).
#[must_use]
pub fn default_site_name(defaults: Defaults) -> &'static str {
    match defaults {
        Defaults::Rupal => "Rupal",
        Defaults::Drupal => "Drush Site-Install",
    }
}

impl InstallOptions {
    /// The drush defaults for `profile`, with `request_time` now.
    #[must_use]
    pub fn new(profile: &str) -> Self {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(0));
        Self {
            profile: profile.to_owned(),
            site_name: default_site_name(Defaults::Rupal).into(),
            site_mail: "admin@example.com".into(),
            account_name: "admin".into(),
            account_pass: String::new(),
            account_mail: "admin@example.com".into(),
            langcode: "en".into(),
            timezone: "Etc/UTC".into(),
            update_status_module: true,
            update_status_emails: true,
            request_time: now,
            public_files: None,
            defaults: Defaults::Rupal,
        }
    }
}

/// What an install did.
#[derive(Debug, Clone, Default)]
pub struct InstallReport {
    /// The installed modules in install order (the profile last).
    pub modules: Vec<String>,
    /// The installed themes.
    pub themes: Vec<String>,
    /// The tables created.
    pub tables: Vec<String>,
    /// The config objects written (each once; the profile can write a
    /// module's config entity again).
    pub config: Vec<String>,
}

impl InstallReport {
    fn add_config(&mut self, names: Vec<String>) {
        for n in names {
            if !self.config.contains(&n) {
                self.config.push(n);
            }
        }
    }
}

/// `DefaultConfigMode`: which part of `config/install` a step writes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ConfigMode {
    /// Simple config and config entities (themes).
    All,
    /// `InstallSimple`: config objects that are not config entities.
    Simple,
    /// `InstallEntities`: config entities.
    Entities,
}

/// The themes of [`Defaults::Rupal`]: the default and the admin theme with
/// their base themes, base themes first.
#[must_use]
pub fn rupal_themes() -> Vec<String> {
    rupal_profile_themes("standard")
}

/// The themes of [`Defaults::Rupal`] for `profile`
/// ([`rupal_default_theme()`] and [`RUPAL_ADMIN_THEME`] with their base
/// themes, base themes first).
#[must_use]
pub fn rupal_profile_themes(profile: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for theme in [rupal_default_theme(profile), RUPAL_ADMIN_THEME] {
        for t in rupal_template::chain(theme).iter().rev() {
            if !out.iter().any(|o| o == t.name) {
                out.push(t.name.to_owned());
            }
        }
    }
    out
}

/// The database driver module (`_install_get_database_module_name()`).
fn driver_module(driver: Driver) -> &'static str {
    match driver {
        Driver::MySql => "mysql",
        Driver::PgSql => "pgsql",
        Driver::Sqlite => "sqlite",
    }
}

fn ext_weights(list: &[(String, i64)]) -> PhpArray {
    // ModuleWeight::sort(): weight, then name.
    let mut sorted = list.to_vec();
    sorted.sort_by(|(a, wa), (b, wb)| wa.cmp(wb).then_with(|| a.cmp(b)));
    let mut out = PhpArray::new();
    for (n, w) in sorted {
        out.insert(ArrayKey::php(n.as_bytes()), Value::Int(w));
    }
    out
}

/// One install run.
struct Installer<'c> {
    conn: &'c Connection,
    opts: &'c InstallOptions,
    extensions: ExtensionList,
    kv: KeyValueWriter<'c>,
    modules: Vec<(String, i64)>,
    themes: Vec<(String, i64)>,
    report: InstallReport,
    /// Post update functions of the modules of the running batch.
    pending_post_updates: Vec<(String, Vec<String>)>,
    /// The update facts of the extensions (schema versions, post updates).
    updates: modules::UpdateFacts,
    /// A module install on an installed site (`ModuleInstaller`), not
    /// `site:install`: optional config installs with each module.
    runtime: bool,
    /// A module or theme install while a recipe applies:
    /// `ConfigInstaller::setSyncing(TRUE)` with the recipe's config as the
    /// source (`RecipeOverrideConfigStorage`). Only the simple config of the
    /// extension (`<name>.*`) is created, the recipe's copy winning; no
    /// config entities, no optional config.
    sync: Option<SyncSource>,
}

/// The config source of an install while a recipe applies: the recipe's
/// config (`Recipe::$config->getConfigStorage()`), by name.
#[derive(Debug, Clone, Default)]
pub struct SyncSource {
    /// The recipe's config objects.
    pub recipe: indexmap::IndexMap<String, PhpArray>,
    /// The source of a configuration import (`ConfigImporter`) instead of a recipe: an extension's simple config is the
    /// source's objects with the prefix `<name>.` (`getConfigToCreate()`
    /// of the source storage), written without a default config hash.
    pub config_import: bool,
}

impl Installer<'_> {
    /// `UpdateRegistry::registerInvokedUpdates()` after a batch of modules:
    /// the modules of one `ModuleInstaller::install()` call in name order.
    async fn flush_post_updates(&mut self) -> Result<(), InstallError> {
        let mut pending = std::mem::take(&mut self.pending_post_updates);
        pending.sort_by(|a, b| a.0.cmp(&b.0));
        let functions: Vec<String> = pending.into_iter().flat_map(|(_, f)| f).collect();
        if functions.is_empty() {
            return Ok(());
        }
        let mut list = match self.kv.get("post_update", "existing_updates").await? {
            Some(Value::Array(a)) => a,
            _ => PhpArray::new(),
        };
        for f in functions {
            list.push(Value::str(&f));
        }
        self.kv
            .set("post_update", "existing_updates", &Value::Array(list))
            .await
    }

    async fn create_table(&mut self, name: &str, schema: &PhpArray) -> Result<(), InstallError> {
        let spec = schema::table_spec(schema)?;
        self.conn.create_table(name, &spec).await?;
        self.report.tables.push(name.to_owned());
        Ok(())
    }

    /// `WorkspacesHooks::modulePreinstall()` → `EntitySchemaSubscriber`:
    /// the `workspace` column and its index on the
    /// revision table of every installed supported entity type.
    async fn add_workspace_fields(&mut self) -> Result<(), InstallError> {
        for t in rupal_entity::entity_type::entity_types()
            .iter()
            .filter(|t| rupal_entity::workspaces::is_entity_type_supported(t))
        {
            let Some(revision_table) = t.revision_table else {
                continue;
            };
            if !self.conn.table_exists(revision_table).await? {
                continue;
            }
            let field = rupal_entity::workspaces::FIELD;
            let Some((_, schema)) = schema::entity_type_tables_ext(t, true)?
                .into_iter()
                .find(|(n, _)| n == revision_table)
            else {
                continue;
            };
            let spec = schema::table_spec(&schema)?;
            let Some(field_spec) = spec.field(field) else {
                continue;
            };
            self.conn
                .add_field(revision_table, field, field_spec, None)
                .await?;
            for (name, columns) in &spec.indexes {
                if columns.iter().any(|c| c.name == field) {
                    self.conn
                        .add_index(revision_table, name, columns, &spec)
                        .await?;
                }
            }
        }
        Ok(())
    }

    async fn save_core_extension(&self, factory: &ConfigFactory<'_>) -> Result<(), InstallError> {
        let mut c = factory.get_editable("core.extension").await?;
        c.set("module", Value::Array(ext_weights(&self.modules)))?;
        // `ThemeInstaller::install()` appends a theme (`set("theme.$key", 0)`)
        // and `ModuleInstaller` leaves the theme list as it is: on an
        // installed site the stored order stays.
        let themes = if self.runtime {
            let mut out = PhpArray::new();
            for (n, w) in &self.themes {
                out.insert(ArrayKey::php(n.as_bytes()), Value::Int(*w));
            }
            out
        } else {
            ext_weights(&self.themes)
        };
        c.set("theme", Value::Array(themes))?;
        c.save().await?;
        Ok(())
    }

    /// `ThemeInstaller::install([$theme])` while a recipe applies:
    /// `core.extension` with the theme appended, the theme's post update
    /// functions, its simple config from the sync source
    /// ([`Self::install_sync_config`]). `hook_themes_installed()` of block
    /// (`block_theme_initialize()`) does nothing while syncing.
    async fn install_theme_syncing(
        &mut self,
        factory: &ConfigFactory<'_>,
        installer: &ConfigInstaller<'_, '_>,
        theme: &str,
    ) -> Result<(), InstallError> {
        let t = self
            .extensions
            .get(theme)
            .filter(|t| t.kind == ExtensionKind::Theme)
            .cloned()
            .ok_or_else(|| InstallError::Data(format!("unknown theme {theme}")))?;
        if self.themes.iter().any(|(n, _)| n == theme) {
            return Ok(());
        }
        self.themes.push((theme.to_owned(), 0));
        self.save_core_extension(factory).await?;
        let _ = t;
        let post_updates = self.updates.post_update_functions(theme)?;
        self.pending_post_updates
            .push((theme.to_owned(), post_updates));
        self.flush_post_updates().await?;
        self.install_sync_config(installer, theme).await?;
        self.report.themes.push(theme.to_owned());
        Ok(())
    }

    /// `installDefaultConfig()`: the default config (`install`) of an
    /// extension; the profile's copy of a config object replaces the
    /// extension's. Objects that exist already are skipped (for the profile
    /// and themes).
    async fn install_default_config(
        &mut self,
        installer: &ConfigInstaller<'_, '_>,
        extension: &str,
        skip_existing: bool,
        mode: ConfigMode,
    ) -> Result<(), InstallError> {
        let profile_config = if extension == self.opts.profile
            || self.extensions.get(&self.opts.profile).is_none()
        {
            Vec::new()
        } else {
            default_config(&self.opts.profile, Collection::Install)?
        };
        let existing = installer.existing().await?;
        // With Rupal's defaults the profile's Drupal themes are not installed:
        // their config (`block.block.default_admin_login`) is left out.
        let skip_uninstalled_themes = !self.runtime
            && self.opts.defaults == Defaults::Rupal
            && extension == self.opts.profile;
        let mut config = Vec::new();
        for (name, data) in default_config(extension, Collection::Install)? {
            if skip_existing && existing.contains(&name) {
                continue;
            }
            if skip_uninstalled_themes
                && config::dependencies(&data, "theme")
                    .iter()
                    .any(|t| !self.themes.iter().any(|(n, _)| n == t))
            {
                continue;
            }
            let is_entity = installer.entity_type_of(&name).is_some();
            match mode {
                ConfigMode::Simple if is_entity => continue,
                ConfigMode::Entities if !is_entity => continue,
                _ => {}
            }
            let data = profile_config
                .iter()
                .find(|(n, _)| *n == name)
                .map_or(data, |(_, d)| d.clone());
            config.push((name, data));
        }
        let written = installer.create_configuration(config).await?;
        self.config_created(&written).await?;
        self.report.add_config(written);
        Ok(())
    }

    /// Rupal's additions after the profile: the profile's `rupal` default config, the block placements of the
    /// Rupal themes (the blocks of `theme:enable`, saved as default config:
    /// UUID, `_core.default_config_hash`, key store; a block whose module or
    /// menu is missing is left out) and `system.theme`.
    async fn install_rupal_defaults(
        &mut self,
        factory: &ConfigFactory<'_>,
        installer: &ConfigInstaller<'_, '_>,
        themes: &[String],
    ) -> Result<(), InstallError> {
        let additions = default_config(&self.opts.profile, Collection::Rupal)?;
        if !additions.is_empty() {
            let written = installer.create_configuration(additions).await?;
            self.config_created(&written).await?;
            self.report.add_config(written);
        }
        let more = rupal_profile_additions(&self.opts.profile);
        for (name, key, value) in more.settings {
            let mut config = factory.get_editable(name).await?;
            if config.is_new() {
                continue;
            }
            let value = match value {
                ProfileValue::Str(v) => Value::str(v),
                ProfileValue::Bool(v) => Value::Bool(*v),
            };
            config.set(key, value)?;
            config.save().await?;
        }
        for (role, permissions) in more.grants {
            let mut config = factory.get_editable(&format!("user.role.{role}")).await?;
            if config.is_new() {
                continue;
            }
            let mut list: Vec<String> = match config.get("permissions") {
                Some(Value::Array(a)) => a
                    .iter()
                    .filter_map(|(_, v)| v.as_str().map(str::to_owned))
                    .collect(),
                _ => Vec::new(),
            };
            for p in *permissions {
                if !list.iter().any(|x| x == p) {
                    list.push((*p).to_owned());
                }
            }
            // Role::preSave() sorts the permissions.
            list.sort();
            let mut out = PhpArray::new();
            for p in &list {
                out.push(Value::str(p));
            }
            config.set("permissions", Value::Array(out))?;
            config.save().await?;
        }
        let enabled = self.enabled_extensions();
        let existing = installer.existing().await?;
        let mut blocks = Vec::new();
        for theme in themes {
            for (name, mut data) in rupal_template::block_configs(theme, &mut String::new) {
                // The plugin's module and the menu (`system.menu.content` of
                // navigation, not in `minimal`) must exist.
                if existing.contains(&name)
                    || !config::dependencies_met(&name, &data, &enabled, &existing)
                {
                    continue;
                }
                // The entity storage makes the UUID.
                data.remove("uuid");
                blocks.push((name, data));
            }
        }
        let written = installer.create_configuration(blocks).await?;
        self.report.add_config(written);
        let mut system_theme = factory.get_editable("system.theme").await?;
        system_theme.set(
            "default",
            Value::str(rupal_default_theme(&self.opts.profile)),
        )?;
        system_theme.set("admin", Value::str(RUPAL_ADMIN_THEME))?;
        system_theme.save().await?;
        Ok(())
    }

    /// `installDefaultConfig()` while syncing (a recipe applies): the source
    /// storage's names with the prefix `<name>.` (the extension's
    /// `config/install` files, the recipe's copy of a file winning), then the
    /// profile's copies (`$profile_overrides + $data`); config entities are
    /// skipped (`createConfiguration()` does not create them while syncing).
    async fn install_sync_config(
        &mut self,
        installer: &ConfigInstaller<'_, '_>,
        name: &str,
    ) -> Result<(), InstallError> {
        let Some(sync) = self.sync.clone() else {
            return Ok(());
        };
        let mut profile_config = Vec::new();
        if name != self.opts.profile && self.extensions.get(&self.opts.profile).is_some() {
            profile_config.extend(default_config(&self.opts.profile, Collection::Install)?);
            profile_config.extend(default_config(&self.opts.profile, Collection::Optional)?);
        }
        let prefix = format!("{name}.");
        let mut config = Vec::new();
        if sync.config_import {
            // getConfigToCreate() of the import's source storage: its
            // simple config with the prefix, the profile's copies winning
            // (`$profile_overrides + $data` after the installation).
            for (n, data) in &sync.recipe {
                if !n.starts_with(&prefix) || installer.entity_type_of(n).is_some() {
                    continue;
                }
                let data = profile_config
                    .iter()
                    .find(|(p, _)| p == n)
                    .map_or_else(|| data.clone(), |(_, d)| d.clone());
                config.push((n.clone(), data));
            }
            let mut syncing = installer.clone_syncing();
            syncing.syncing = true;
            let written = syncing.create_configuration(config).await?;
            self.report.add_config(written);
            return Ok(());
        }
        for (n, data) in default_config(name, Collection::Install)? {
            if !n.starts_with(&prefix) || installer.entity_type_of(&n).is_some() {
                continue;
            }
            let data = sync.recipe.get(&n).cloned().unwrap_or(data);
            let data = profile_config
                .iter()
                .find(|(p, _)| *p == n)
                .map_or(data, |(_, d)| d.clone());
            config.push((n, data));
        }
        let written = installer.create_configuration(config).await?;
        self.config_created(&written).await?;
        self.report.add_config(written);
        Ok(())
    }

    /// The storage side of new config entities that the PHP entity classes
    /// and hooks do on save: `FieldStorageConfig::postSave()` creates the
    /// dedicated tables, `FieldConfig::postSave()` adds the field to
    /// `entity.definitions.bundle_field_map`, a `language.content_settings.*`
    /// with content translation enabled adds the `content_translation_*`
    /// columns of its entity type (`languageContentSettingsInsert()`).
    async fn config_created(&mut self, names: &[String]) -> Result<(), InstallError> {
        for name in names {
            if let Some(rest) = name.strip_prefix("field.storage.") {
                let Some((entity_type, _)) = rest.split_once('.') else {
                    continue;
                };
                let data = self.config_data(name).await?;
                for (table, spec) in schema::field_storage_tables(entity_type, name, &data)? {
                    self.create_table(&table, &spec).await?;
                }
            } else if let Some(rest) = name.strip_prefix("field.field.") {
                let mut parts = rest.splitn(3, '.');
                let (Some(entity_type), Some(bundle), Some(field)) =
                    (parts.next(), parts.next(), parts.next())
                else {
                    continue;
                };
                let data = self.config_data(name).await?;
                let field_type = data
                    .get("field_type")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_owned();
                add_bundle_field(&self.kv, entity_type, bundle, field, &field_type).await?;
            } else if name.starts_with(rupal_field::content_translation::SETTINGS_PREFIX) {
                // ContentTranslationHooks::languageContentSettingsInsert().
                let data = self.config_data(name).await?;
                rupal_field::content_translation::settings_saved(self.conn, name, None, &data)
                    .await
                    .map_err(|e| InstallError::Data(format!("{name}: {e}")))?;
            }
        }
        Ok(())
    }

    /// The stored data of a config object.
    async fn config_data(&self, name: &str) -> Result<PhpArray, InstallError> {
        let storage = DatabaseStorage::without_caches(self.conn);
        Ok(match storage.read("", name).await? {
            Some(Value::Array(a)) => a,
            _ => PhpArray::new(),
        })
    }

    /// `getEnabledExtensions()`: core, the modules and the themes.
    fn enabled_extensions(&self) -> Vec<String> {
        let mut enabled: Vec<String> = vec!["core".to_owned()];
        enabled.extend(self.modules.iter().map(|(n, _)| n.clone()));
        enabled.extend(self.themes.iter().map(|(n, _)| n.clone()));
        enabled
    }

    /// `ExtensionInstallStorage::getAllFolders()` of `config/optional`, as
    /// extension names: the profile first (when `include_profile`), core,
    /// the modules in `core.extension` order (weight, name; not the profile)
    /// and the themes.
    fn optional_sources(&self, include_profile: bool) -> Vec<String> {
        let mut folders: Vec<String> = Vec::new();
        if include_profile && self.extensions.get(&self.opts.profile).is_some() {
            folders.push(self.opts.profile.clone());
        }
        folders.push("core".to_owned());
        let ordered = ext_weights(&self.modules)
            .iter()
            .filter_map(|(k, _)| {
                let n = config::key_text(k);
                (n != self.opts.profile).then_some(n)
            })
            .chain(
                ext_weights(&self.themes)
                    .iter()
                    .map(|(k, _)| config::key_text(k)),
            )
            .collect::<Vec<_>>();
        for name in ordered {
            if self.extensions.get(&name).is_some() {
                folders.push(name);
            }
        }
        folders
    }

    /// The optional default config of the profile (overrides).
    fn profile_optional(&self) -> Result<Vec<(String, PhpArray)>, InstallError> {
        match self.extensions.get(&self.opts.profile) {
            Some(_) => default_config(&self.opts.profile, Collection::Optional),
            None => Ok(Vec::new()),
        }
    }

    /// `installOptionalConfig()` of the install: `config/optional` of all
    /// installed extensions (profile first and winning).
    async fn install_optional_config(
        &mut self,
        installer: &ConfigInstaller<'_, '_>,
    ) -> Result<(), InstallError> {
        let mut candidates: Vec<(String, PhpArray)> = Vec::new();
        for source in self.optional_sources(true) {
            for (name, data) in default_config(&source, Collection::Optional)? {
                if !candidates.iter().any(|(n, _)| *n == name) {
                    candidates.push((name, data));
                }
            }
        }
        self.create_optional_config(installer, candidates, None)
            .await
    }

    /// `installDefaultConfig(..., DefaultConfigMode::Optional)` of a module
    /// installed at runtime: its own `config/optional`, the profile's copy
    /// of a file winning.
    async fn install_module_optional_config(
        &mut self,
        installer: &ConfigInstaller<'_, '_>,
        module: &str,
    ) -> Result<(), InstallError> {
        if self.extensions.get(module).is_none() {
            return Ok(());
        }
        let profile = self.profile_optional()?;
        let candidates = default_config(module, Collection::Optional)?
            .into_iter()
            .map(|(n, d)| {
                let d = profile
                    .iter()
                    .find(|(p, _)| *p == n)
                    .map_or(d, |(_, pd)| pd.clone());
                (n, d)
            })
            .collect();
        self.create_optional_config(installer, candidates, None)
            .await
    }

    /// `installDefaultConfig(..., DefaultConfigMode::SiteOptional)` of a
    /// module installed at runtime: the `config/optional` of all installed
    /// extensions (without the profile folder, then the profile's files
    /// appended and winning) that depend on the module.
    async fn install_site_optional_config(
        &mut self,
        installer: &ConfigInstaller<'_, '_>,
        module: &str,
    ) -> Result<(), InstallError> {
        let mut candidates: Vec<(String, PhpArray)> = Vec::new();
        for source in self.optional_sources(false) {
            for (name, data) in default_config(&source, Collection::Optional)? {
                if !candidates.iter().any(|(n, _)| *n == name) {
                    candidates.push((name, data));
                }
            }
        }
        for (name, data) in self.profile_optional()? {
            match candidates.iter_mut().find(|(n, _)| *n == name) {
                Some(c) => c.1 = data,
                None => candidates.push((name, data)),
            }
        }
        self.create_optional_config(installer, candidates, Some(("module", module)))
            .await
    }

    /// The common part of `installOptionalConfig()`: only config entities
    /// that do not exist, sorted with `ConfigDependencyManager::sortAll()`,
    /// filtered with `validateDependencies()` in that order (a removed object
    /// removes its dependents) and, with a `dependency`, to the dependents of
    /// that extension; then created (sorted again in that order).
    async fn create_optional_config(
        &mut self,
        installer: &ConfigInstaller<'_, '_>,
        mut candidates: Vec<(String, PhpArray)>,
        dependency: Option<(&str, &str)>,
    ) -> Result<(), InstallError> {
        let existing = installer.existing().await?;
        let enabled = self.enabled_extensions();
        candidates.retain(|(n, _)| !existing.contains(n) && installer.entity_type_of(n).is_some());
        if candidates.is_empty() {
            return Ok(());
        }
        let values: Vec<(String, Value)> = candidates
            .iter()
            .map(|(n, d)| (n.clone(), Value::Array(d.clone())))
            .collect();
        let mut manager = rupal_config::entity::ConfigDependencyManager::default();
        manager.set_data(values.iter().map(|(n, v)| (n.clone(), v)));
        let order = manager.sort_all();
        let dependents: Option<Vec<String>> = match dependency {
            Some((kind, name)) => {
                let storage = DatabaseStorage::without_caches(self.conn);
                let mut active: Vec<(String, Value)> = storage
                    .read_multiple("", &existing)
                    .await?
                    .into_iter()
                    .collect();
                active.extend(values.iter().cloned());
                let mut m = rupal_config::entity::ConfigDependencyManager::default();
                m.set_data(active.iter().map(|(n, v)| (n.clone(), v)));
                Some(m.get_dependent_entities(kind, name))
            }
            None => None,
        };
        let mut all_config: Vec<String> = existing.clone();
        all_config.extend(candidates.iter().map(|(n, _)| n.clone()));
        let mut config = Vec::new();
        for name in order {
            let Some((_, data)) = candidates.iter().find(|(n, _)| *n == name) else {
                continue;
            };
            let keep = config::dependencies_met(&name, data, &enabled, &all_config)
                && dependents.as_ref().is_none_or(|d| d.contains(&name));
            if keep {
                config.push((name, data.clone()));
            } else {
                all_config.retain(|n| *n != name);
            }
        }
        let written = installer.create_configuration(config).await?;
        self.config_created(&written).await?;
        self.report.add_config(written);
        Ok(())
    }

    /// `ModuleInstaller::doInstall()` of one batch of modules: all modules
    /// in `core.extension`, then `hook_schema()` of each, the entity type
    /// tables of each, the simple config and the schema version of each, then
    /// for each module its config entities and `hook_install()`. The batch's
    /// post update functions are registered at the end (name order).
    async fn install_modules(
        &mut self,
        factory: &ConfigFactory<'_>,
        installer: &ConfigInstaller<'_, '_>,
        batch: &[String],
        weight: i64,
    ) -> Result<(), InstallError> {
        let mut exts = Vec::new();
        for module in batch {
            let ext = self
                .extensions
                .get(module)
                .cloned()
                .ok_or_else(|| InstallError::Data(format!("unknown module {module}")))?;
            self.modules.push((module.clone(), weight));
            exts.push(ext);
        }
        self.save_core_extension(factory).await?;
        for module in batch {
            for (table, spec) in modules::hook_schema(module)? {
                self.create_table(&table, &spec).await?;
            }
        }
        let with_workspace = self.modules.iter().any(|(m, _)| m == "workspaces");
        for module in batch {
            if module == "workspaces" {
                self.add_workspace_fields().await?;
            }
            for t in rupal_entity::entity_type::entity_types()
                .iter()
                .filter(|t| t.provider == module)
            {
                for (table, spec) in schema::entity_type_tables_ext(t, with_workspace)? {
                    self.create_table(&table, &spec).await?;
                }
            }
        }
        for ext in &exts {
            let skip_existing = ext.kind == ExtensionKind::Profile;
            if self.sync.is_some() {
                self.install_sync_config(installer, &ext.name).await?;
            } else {
                self.install_default_config(
                    installer,
                    &ext.name,
                    skip_existing,
                    ConfigMode::Simple,
                )
                .await?;
            }
            let version = self.updates.installed_schema_version(&ext.name)?;
            self.kv
                .set("system.schema", &ext.name, &Value::Int(version))
                .await?;
            let post_updates = self.updates.post_update_functions(&ext.name)?;
            self.pending_post_updates
                .push((ext.name.clone(), post_updates));
        }
        for ext in &exts {
            if self.sync.is_none() {
                self.install_default_config(installer, &ext.name, false, ConfigMode::Entities)
                    .await?;
            }
            modules::hook_install(
                &ext.name,
                &modules::InstallContext {
                    conn: self.conn,
                    factory,
                    kv: &self.kv,
                    opts: self.opts,
                },
            )
            .await?;
            // views_install() and content_translation_install():
            // ModuleWeight::set(<module>, 10).
            if matches!(ext.name.as_str(), "views" | "content_translation") {
                for (n, w) in &mut self.modules {
                    if *n == ext.name {
                        *w = 10;
                    }
                }
                self.save_core_extension(factory).await?;
            }
            self.report.modules.push(ext.name.clone());
        }
        if self.runtime && self.sync.is_none() {
            // After the install of the profile, optional config installs as
            // usual (install_install_profile() did it during site:install).
            for ext in &exts {
                self.install_module_optional_config(installer, &ext.name)
                    .await?;
            }
            for ext in &exts {
                self.install_site_optional_config(installer, &ext.name)
                    .await?;
            }
        }
        self.flush_post_updates().await
    }

    async fn run(mut self) -> Result<InstallReport, InstallError> {
        let opts = self.opts;
        let profile = self
            .extensions
            .get(&opts.profile)
            .filter(|p| p.kind == ExtensionKind::Profile)
            .cloned()
            .ok_or_else(|| InstallError::Data(format!("unknown profile {:?}", opts.profile)))?;
        let mut module_list = self
            .extensions
            .profile_modules(&opts.profile, Some(driver_module(self.conn.driver())))?;
        if opts.update_status_module && !module_list.iter().any(|m| m == "update") {
            module_list.push("update".into());
        }
        if opts.defaults == Defaults::Rupal {
            module_list.retain(|m| !RUPAL_SKIPPED_MODULES.contains(&m.as_str()));
            for m in rupal_profile_additions(&opts.profile).modules {
                if !module_list.iter().any(|x| x == m) {
                    module_list.push((*m).to_owned());
                }
            }
        }
        let mut all_modules = module_list.clone();
        all_modules.push(opts.profile.clone());
        if opts.defaults == Defaults::Drupal && RUPAL_ONLY_PROFILES.contains(&opts.profile.as_str())
        {
            return Err(InstallError::Refused(format!(
                "The {} profile installs only with Rupal's defaults: its Drupal theme is not part of Rupal.",
                opts.profile
            )));
        }
        let themes = match opts.defaults {
            Defaults::Drupal => profile.themes.clone(),
            Defaults::Rupal => rupal_profile_themes(&opts.profile),
        };
        let registry = SchemaRegistry::installed(Some(&opts.profile), &all_modules, &themes)
            .map_err(|e| InstallError::Data(format!("config schema: {e}")))?;

        // install_base_system()
        let storage = DatabaseStorage::without_caches(self.conn);
        if self.conn.table_exists("config").await? {
            return Err(InstallError::AlreadyInstalled);
        }
        storage.ensure_table().await?;
        self.report.tables.push("config".into());
        let factory = ConfigFactory::new(&storage).with_schema(&registry);
        let kv = self.kv;
        let installer = ConfigInstaller::new(&factory, &kv, &opts.langcode);
        let core_config = default_config("core", Collection::Install)?;
        let written = installer.create_configuration(core_config).await?;
        self.report.add_config(written);
        let mut ext = factory.get_editable("core.extension").await?;
        ext.set("profile", Value::str(&opts.profile))?;
        ext.save().await?;

        // install_profile_modules()
        let (before_update, update): (Vec<String>, Vec<String>) = module_list
            .into_iter()
            .partition(|m| m != "update" || !opts.update_status_module);
        for batch in self.extensions.install_batches(&before_update) {
            self.install_modules(&factory, &installer, &batch, 0)
                .await?;
        }
        // install_profile_themes()
        for theme in &themes {
            self.themes.push((theme.clone(), 0));
            self.save_core_extension(&factory).await?;
            if self.extensions.get(theme).is_some() {
                // UpdateRegistry::onConfigSave() registers the post updates
                // of themes too (`includeThemes()` for post_update).
                let post_updates = self.updates.post_update_functions(theme)?;
                self.pending_post_updates
                    .push((theme.clone(), post_updates));
                self.flush_post_updates().await?;
                self.install_default_config(&installer, theme, true, ConfigMode::All)
                    .await?;
            }
            self.report.themes.push(theme.clone());
        }
        // install_install_profile()
        self.install_optional_config(&installer).await?;
        self.install_modules(
            &factory,
            &installer,
            std::slice::from_ref(&opts.profile),
            1000,
        )
        .await?;
        if opts.defaults == Defaults::Rupal {
            self.install_rupal_defaults(&factory, &installer, &themes)
                .await?;
        }
        // install_configure_form()
        let mut site = factory.get_editable("system.site").await?;
        site.set("name", Value::str(&opts.site_name))?;
        site.set("mail", Value::str(&opts.site_mail))?;
        site.save().await?;
        let mut date = factory.get_editable("system.date").await?;
        let mut tz = match date.get("timezone") {
            Some(Value::Array(a)) => a.clone(),
            _ => PhpArray::new(),
        };
        tz.insert("default", Value::str(&opts.timezone));
        date.set("timezone", Value::Array(tz))?;
        date.save().await?;
        for m in &update {
            self.install_modules(&factory, &installer, std::slice::from_ref(m), 0)
                .await?;
            if opts.update_status_emails {
                let mut u = factory.get_editable("update.settings").await?;
                let mut n = match u.get("notification") {
                    Some(Value::Array(a)) => a.clone(),
                    _ => PhpArray::new(),
                };
                let mut emails = PhpArray::new();
                emails.push(Value::str(&opts.account_mail));
                n.insert("emails", Value::Array(emails));
                u.set("notification", Value::Array(n))?;
                u.save().await?;
            }
        }
        modules::configure_user_1(self.conn, opts).await?;
        // install_finished(): the router rebuild creates the router and
        // menu_tree tables (their rows are PHP runtime data).
        let embedded = schema::embedded_schema()?;
        for table in ["router", "menu_tree"] {
            if let Some(Value::Array(spec)) = embedded.get(table) {
                self.create_table(table, spec).await?;
            }
        }
        let profiles: Vec<(String, String)> = self
            .extensions
            .of_kind(ExtensionKind::Profile)
            .map(|p| (p.name.clone(), p.info_path.clone()))
            .collect();
        let mut files = PhpArray::new();
        for (n, p) in profiles {
            files.insert(ArrayKey::php(n.as_bytes()), Value::str(&p));
        }
        self.kv
            .set("state", "system.profile.files", &Value::Array(files))
            .await?;
        self.kv
            .set("state", "install_time", &Value::Int(opts.request_time))
            .await?;
        self.kv
            .set("state", "install_task", &Value::str("done"))
            .await?;
        self.report.tables.push("key_value".into());
        Ok(self.report)
    }
}

/// `drush site:install <profile>` into the empty database of `conn`.
///
/// # Errors
///
/// The database is not empty, the Drupal source is missing, or a step fails.
pub async fn install(
    conn: &Connection,
    opts: &InstallOptions,
) -> Result<InstallReport, InstallError> {
    let extensions = ExtensionList::declared();
    Installer {
        conn,
        opts,
        extensions,
        kv: KeyValueWriter::new(conn),
        modules: Vec::new(),
        themes: Vec::new(),
        report: InstallReport::default(),
        pending_post_updates: Vec::new(),
        updates: modules::UpdateFacts::collect()?,
        runtime: false,
        sync: None,
    }
    .run()
    .await
}

/// `FieldDefinitionListener::onFieldDefinitionCreate()`: the bundle of a new
/// configurable field in `entity.definitions.bundle_field_map` (PHP format).
///
/// # Errors
///
/// A database error.
pub async fn add_bundle_field(
    kv: &keyvalue::KeyValueWriter<'_>,
    entity_type: &str,
    bundle: &str,
    field: &str,
    field_type: &str,
) -> Result<(), InstallError> {
    let mut map = match kv
        .get("entity.definitions.bundle_field_map", entity_type)
        .await?
    {
        Some(Value::Array(a)) => a,
        _ => PhpArray::new(),
    };
    let mut entry = match map.get(field) {
        Some(Value::Array(a)) => a.clone(),
        _ => {
            let mut e = PhpArray::new();
            e.insert("type", Value::str(field_type));
            e.insert("bundles", Value::Array(PhpArray::new()));
            e
        }
    };
    let mut bundles = match entry.get("bundles") {
        Some(Value::Array(a)) => a.clone(),
        _ => PhpArray::new(),
    };
    bundles.insert(ArrayKey::php(bundle.as_bytes()), Value::str(bundle));
    entry.insert("bundles", Value::Array(bundles));
    map.insert(ArrayKey::php(field.as_bytes()), Value::Array(entry));
    kv.set(
        "entity.definitions.bundle_field_map",
        entity_type,
        &Value::Array(map),
    )
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `rupal site:install` without `--site-name` names the site "Rupal";
    /// with PHP Drupal's defaults it is drush's default.
    #[test]
    fn the_default_site_name_follows_the_defaults() {
        assert_eq!(InstallOptions::new("standard").site_name, "Rupal");
        assert_eq!(default_site_name(Defaults::Rupal), "Rupal");
        assert_eq!(default_site_name(Defaults::Drupal), "Drush Site-Install");
    }
}
