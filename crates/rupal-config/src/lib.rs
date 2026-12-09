//! Rupal config system.
//!
//! This part has the config storages and export/import of a sync directory:
//! - [`DatabaseStorage`]: the `config` table (collection, name, data). Data is
//!   PHP `serialize()` of arrays and scalars, the same bytes as PHP Drupal.
//! - [`FileStorage`]: one `<name>.yml` file for each config object. Collections
//!   are subdirectories (`language.fr` is `language/fr/`). YAML from `rupal-yaml`
//!   is byte-identical to Drupal 12 (Symfony YAML 8.2).
//! - [`MemoryStorage`]: config in memory; [`SyncStorage`] is the trait of the
//!   sync side (files, memory, archives).
//! - [`export`] and [`import`]: copy all collections between storages, like
//!   `drush config:export` / `config:import` (without the config events).
//! - [`archive`]: the `config.tar.gz` of the config module's export page.
//! - [`ConfigFactory`]: `get()` with module, language and `settings.php`
//!   overrides, `getEditable()` without them.
//! - [`entity`]: config entity types, config entities, their storage and the
//!   config dependency manager.

pub mod archive;
mod cached;
pub mod changes;
mod database;
pub mod default_config;
pub mod entity;
mod factory;
mod file;
mod memo;
mod memory;
pub mod schema;

pub use cached::{CACHE_CONFIG_TABLE, LAST_WRITE_TIMESTAMP_CID};
pub use changes::{ConfigChange, ConfigChanges};
pub use database::{DatabaseStorage, write_generation};
pub use factory::{
    BoxFuture, Config, ConfigFactory, ConfigFactoryOverride, ConfigFactoryOverrides,
    ImmutableConfig, LanguageConfigOverride, OverrideCollector, SettingsOverrides, StaticOverride,
    validate_name,
};
pub use file::FileStorage;
pub use memo::ConfigMemo;
pub use memory::{MemoryStorage, SyncStorage};

use rupal_php_compat::Value;

/// The default collection name (`StorageInterface::DEFAULT_COLLECTION`).
pub const DEFAULT_COLLECTION: &str = "";

/// A config error.
#[derive(Debug, thiserror::Error)]
pub enum ConfigError {
    /// Database error.
    #[error("config database: {0}")]
    Database(#[from] rupal_database::Error),
    /// File system error.
    #[error("config file {path}: {source}")]
    Io {
        /// The file or directory.
        path: String,
        /// The error.
        source: std::io::Error,
    },
    /// The data cannot be decoded.
    #[error("config {name}: cannot decode: {reason}")]
    Decode {
        /// Config name.
        name: String,
        /// Why.
        reason: String,
    },
    /// Invalid config name, key or value (PHP `ConfigNameException`,
    /// `ConfigValueException`, `TypeError`).
    #[error("config {name}: {reason}")]
    Invalid {
        /// Config name.
        name: String,
        /// Why.
        reason: String,
    },
    /// The data cannot be encoded.
    #[error("config {name}: cannot encode: {reason}")]
    Encode {
        /// Config name.
        name: String,
        /// Why.
        reason: String,
    },
}

/// Result type of this crate.
pub type Result<T, E = ConfigError> = std::result::Result<T, E>;

/// What [`export`] and [`import`] did.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct CopyReport {
    /// (collection, name) pairs written to the target.
    pub written: Vec<(String, String)>,
    /// (collection, name) pairs deleted from the target.
    pub deleted: Vec<(String, String)>,
}

/// Exports the active config (all collections) to a sync directory.
/// Files in the directory that do not exist in the active storage are deleted
/// (`StorageCopyTrait::replaceStorageContents`).
pub async fn export(
    active: &DatabaseStorage<'_>,
    sync: &mut impl SyncStorage,
) -> Result<CopyReport> {
    let mut report = CopyReport::default();
    let mut collections = vec![DEFAULT_COLLECTION.to_string()];
    collections.extend(active.all_collection_names().await?);
    // Remove all old files first (Drupal deletes the target contents first).
    let mut old = vec![DEFAULT_COLLECTION.to_string()];
    old.extend(sync.all_collection_names()?);
    for collection in &old {
        for name in sync.list_all(collection, "")? {
            sync.delete(collection, &name)?;
            report.deleted.push((collection.clone(), name));
        }
    }
    for collection in &collections {
        for name in active.list_all(collection, "").await? {
            if let Some(data) = active.read(collection, &name).await? {
                sync.write(collection, &name, &data)?;
                report.written.push((collection.clone(), name));
            }
        }
    }
    report.deleted.retain(|d| !report.written.contains(d));
    Ok(report)
}

/// Imports a sync directory into the active storage (data only: no config
/// events, no module install; those come with the config importer).
pub async fn import(sync: &impl SyncStorage, active: &DatabaseStorage<'_>) -> Result<CopyReport> {
    let mut report = CopyReport::default();
    let mut collections = vec![DEFAULT_COLLECTION.to_string()];
    collections.extend(sync.all_collection_names()?);
    let mut active_collections = vec![DEFAULT_COLLECTION.to_string()];
    active_collections.extend(active.all_collection_names().await?);
    for collection in &collections {
        for name in sync.list_all(collection, "")? {
            let data = sync.read(collection, &name)?;
            if let Some(data) = data
                && active.read(collection, &name).await?.as_ref() != Some(&data)
            {
                active.write(collection, &name, &data).await?;
                report.written.push((collection.clone(), name));
            }
        }
    }
    for collection in &active_collections {
        let wanted = sync.list_all(collection, "").unwrap_or_default();
        for name in active.list_all(collection, "").await? {
            if !wanted.contains(&name) {
                active.delete(collection, &name).await?;
                report.deleted.push((collection.clone(), name));
            }
        }
    }
    Ok(report)
}

/// Encodes config data for the `config` table (PHP `serialize()`).
pub fn encode_php(data: &Value) -> Vec<u8> {
    rupal_php_compat::serialize(data)
}

/// Re-exports for the declaration macros. Not a stable API.
#[doc(hidden)]
pub mod __private {
    pub use inventory;
    pub use rupal_php_compat::{PhpArray, Value};
}
