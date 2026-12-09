//! Config schema, typed config and config validation (tasks 2,
//! 3 and 6).
//!
//! - [`SchemaRegistry`]: all `*.schema.yml` types, resolved like
//!   `TypedConfigManager::getDefinition()` (inheritance with
//!   `NestedArray::mergeDeepArray()`, fallback names with `*`, dynamic types).
//! - [`TypedConfig`]: a config object with its resolved schema
//!   (`createFromNameAndData()`).
//! - [`validate()`]: the config validation constraints, with
//!   [`ValidationServices`] for the constraints that need runtime data.

mod cast;
pub mod declare;
mod declared;
mod registry;
mod resolve;
mod site;
mod typed;
mod validate;

pub use cast::cast_config;
pub use declare::{ExtensionKind, SchemaDeclaration};
pub use declared::SCHEMA_PROVIDERS;
pub use registry::{
    SchemaAlter, SchemaFile, SchemaRegistry, alters_for_modules, ckeditor5_schema_alter,
    config_translation_schema_alter,
};
pub use resolve::{ResolveContext, resolve_dynamic_type_name, resolve_expression};
pub use site::{SiteServices, THEME_DEFAULT_REGIONS};
pub use typed::{ElementClass, Node, NodeId, TypedConfig};
pub use validate::{
    ConstraintContext, ModuleChoices, ModuleConstraint, ValidationException, ValidationReport,
    ValidationServices, Violation, validate,
};

use rupal_php_compat::ArrayKey;

/// A config schema error.
#[derive(Debug, thiserror::Error)]
pub enum SchemaError {
    /// A schema file cannot be read.
    #[error("config schema {path}: {source}")]
    Io {
        /// The file or directory.
        path: String,
        /// The error.
        source: std::io::Error,
    },
    /// A schema file is not valid YAML.
    #[error("config schema {path}: {message}")]
    Yaml {
        /// The file.
        path: String,
        /// The parser message.
        message: String,
    },
    /// A core extension with config schema has no declarations in this
    /// binary: its crate is not linked (`rupal_kernel::link_modules!`).
    #[error("config schema of {0} is not declared: link its crate")]
    NotLinked(String),
    /// PHP throws a `LogicException` (invalid schema or dynamic type).
    #[error("{0}")]
    Logic(String),
}

/// An array key as PHP converts it to a string.
pub(crate) fn key_str(k: &ArrayKey) -> String {
    String::from_utf8_lossy(&k.to_php_string()).into_owned()
}
