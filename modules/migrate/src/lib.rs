//! Rupal port of the Drupal core module `migrate` (docs/guides/modules/migrate.md): migration plugins from the
//! `migrations/*.yml` files of the installed modules, `MigrateExecutable`
//! (import, rollback, high water, track changes, stubs), the `sql` ID map
//! with PHP's `migrate_map_*` and `migrate_message_*` tables, the source,
//! process and destination plugins of core, and drush's `migrate:*`
//! commands (`rupal migrate:*`).

rupal_hook::module!("migrate");

pub mod definition;
pub mod destination;
pub mod drush;
pub mod error;
pub mod executable;
pub mod help;
pub mod hooks;
pub mod id_map;
pub mod php;
pub mod process;
pub mod row;
pub mod site;
pub mod source;
pub mod structure;
mod updates;

pub use error::{MigrateError, Result};
pub use site::MigrateSite;
pub use source::{SqlSource, SqlSourceRegistration};
