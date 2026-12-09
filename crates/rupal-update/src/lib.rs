//! Rupal update system (`docs/guides/update.md`).
//!
//! - [`registry`]: typed registrations of `hook_update_N()`,
//!   `hook_post_update_NAME()`, `hook_removed_post_updates()`,
//!   `hook_update_last_removed()` and `hook_update_dependencies()`; module
//!   crates register them with [`hook_update_n!`], [`post_update!`],
//!   [`removed_post_updates!`], [`update_last_removed!`] and
//!   [`update_dependencies!`].
//! - [`list`]: `update_get_update_list()`, `update_resolve_dependencies()`
//!   (the order of `core/includes/update.inc`), pending post updates.
//! - [`bookkeeping`]: `system.schema`, `post_update`, `core.equivalent_updates`
//!   rows in PHP `serialize()` format (PHP reads them).
//! - [`requirements`]: `hook_requirements('update')` checks of the update system.
//! - [`updatedb`]: `drush updatedb:status` and `drush updatedb` (batch with
//!   `#finished` sandbox semantics, maintenance mode, cache flush).
//! - [`config_entity_updater`]: the port of `ConfigEntityUpdater`.
//! - [`flush`]: the Rupal form of `drupal_flush_all_caches()` (`rupal cache:rebuild`).

pub mod bookkeeping;
pub mod config_entity_updater;
pub mod context;
mod core_modules;
pub mod flush;
pub mod list;
pub mod registry;
pub mod requirements;
pub mod updatedb;

pub use context::{Sandbox, UpdateContext};
pub use inventory;
pub use registry::{
    Body, HookUpdateN, PostUpdate, Registry, RemovedPostUpdates, UpdateBody, UpdateDependencies,
    UpdateFuture, UpdateLastRemoved,
};

/// Errors of the update system.
#[derive(Debug, thiserror::Error)]
pub enum UpdateError {
    /// A database error.
    #[error("database: {0}")]
    Database(#[from] rupal_database::Error),
    /// A config error.
    #[error("config: {0}")]
    Config(#[from] rupal_config::ConfigError),
    /// A key/value error.
    #[error("key_value: {0}")]
    KeyValue(String),
    /// An update function that Rupal has not ported runs.
    #[error("not implemented in Rupal: {0}")]
    NotImplemented(String),
    /// An update function failed (the PHP exception message).
    #[error("{0}")]
    Failed(String),
    /// Bad registrations (a function registered twice).
    #[error("update registry: {0}")]
    Registration(String),
    /// `RemovedPostUpdateNameException`.
    #[error(
        "The following update is specified as removed in hook_removed_post_updates() but still exists in the code base: {0}"
    )]
    RemovedPostUpdateName(String),
    /// Site data that the update system cannot read.
    #[error("site: {0}")]
    Site(String),
}
