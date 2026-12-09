//! Import of a PHP Drupal 12 site into Rupal (`docs/guides/import.md`).
//!
//! - [`inspect`] reads the database of a PHP site (never writes) and returns
//!   a [`Report`]: the Drupal version, the enabled modules Rupal does not
//!   port, every table and every `key_value`/`key_value_expire`/`queue`
//!   collection with its class and action ([`rules`]), the rows Rupal cannot
//!   read or convert, and the managed files that are missing on disk.
//! - [`apply`] performs the safe steps on the database (run it on a copy):
//!   empty the cache bins, the cache tag counters, the locks and the batch
//!   table; delete the PHP sessions and the PHP form cache; convert `state`
//!   to JSON where the conversion is lossless; map the PHP themes and
//!   their block placements to Rupal's themes ([`themes`]).
//!   Every step is idempotent.
//!
//! The import is one-way (lead default): after it,
//! PHP Drupal may not boot on the database any more.

pub mod compare;
pub mod definitions;
pub mod files;
pub mod report;
pub mod rules;
pub mod tempstore;
pub mod themes;
pub mod values;
pub mod verify;

mod apply;
mod scan;

pub use apply::{ApplyOptions, apply};
pub use report::{
    CollectionReport, DefinitionsReport, FileCopyReport, FileProblem, FileReport, ModuleReport,
    Problem, Report, Severity, SourceReport, StepReport, TableReport, VersionReport,
};
pub use scan::{Inputs, app_root_of, inspect};

/// An error of the importer.
#[derive(Debug, thiserror::Error)]
pub enum ImportError {
    /// A database error.
    #[error("database: {0}")]
    Database(#[from] rupal_database::Error),
    /// The site cannot be imported (see the report's errors).
    #[error("{0}")]
    Refused(String),
    /// Invalid data (for example `core.extension`).
    #[error("{0}")]
    Data(String),
}

/// The result type of this crate.
pub type Result<T> = std::result::Result<T, ImportError>;
