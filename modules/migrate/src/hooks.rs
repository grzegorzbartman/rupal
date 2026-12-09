//! The hooks of migrate (`migrate.api.php`) as typed hooks:
//! `hook_migration_plugins_alter()` ([`MigrationPluginsAlter`]) and
//! `hook_migrate_prepare_row()` ([`MigratePrepareRow`]).
//!
//! PHP's `hook_migrate_MIGRATION_ID_prepare_row()` has a name built at run
//! time; Rupal's hooks are typed, so an implementation of
//! [`MigratePrepareRow`] reads [`MigratePrepareRowArgs::migration_id`]
//! instead.

use indexmap::IndexMap;
use rupal_php_compat::PhpArray;

use crate::error::Result;
use crate::row::Row;

/// The context of `hook_migration_plugins_alter(array &$migrations)`.
#[derive(Debug)]
pub struct MigrationPluginsAlterArgs<'a> {
    /// The YAML definitions by migration ID (the ones without a source
    /// plugin are already left out, like PHP's `NoSourcePluginDecorator`).
    pub migrations: &'a mut IndexMap<String, PhpArray>,
}

rupal_hook::declare_hook! {
    /// `hook_migration_plugins_alter()`.
    pub struct MigrationPluginsAlter: "migration_plugins_alter" {
        context<'a> = MigrationPluginsAlterArgs<'a>;
        output = ();
    }
}

/// The context of `hook_migrate_prepare_row(Row $row, MigrateSourceInterface
/// $source, MigrationInterface $migration)`.
#[derive(Debug)]
pub struct MigratePrepareRowArgs<'a> {
    /// `$row`.
    pub row: &'a mut Row,
    /// `$source->getPluginId()`.
    pub source_plugin: &'a str,
    /// `$migration->id()` (also the `MIGRATION_ID` of the named hook).
    pub migration_id: &'a str,
}

rupal_hook::declare_hook! {
    /// `hook_migrate_prepare_row()` and
    /// `hook_migrate_MIGRATION_ID_prepare_row()`: `Ok(false)` skips the row
    /// (saved to the map as ignored), `Err(MigrateError::SkipRow { .. })`
    /// is PHP's `MigrateSkipRowException`.
    pub struct MigratePrepareRow: "migrate_prepare_row" {
        context<'a> = MigratePrepareRowArgs<'a>;
        output = Result<bool>;
    }
}
