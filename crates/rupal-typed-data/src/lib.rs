//! Rupal TypedData and validation (Drupal `Drupal\Core\TypedData`,
//! `Drupal\Core\Validation`).
//! guide
//! `docs/guides/entity-typed-data.md`.
//!
//! - [`DataDefinition`]: data, list and complex (map) definitions;
//! - [`data_type`]: the data type registry (core types here, `field_item:*`
//!   and `entity:*` from `rupal-entity`) and the PHP casting rules;
//! - [`TypedData`] / [`TypedDataManager::create`]: typed values over PHP
//!   values ([`rupal_php_compat::Value`]);
//! - [`validate`]: the recursive validator with the [`Constraint`] plugin
//!   type and the core constraints in [`constraints`].
//!
//! ```
//! use rupal_php_compat::{PhpArray, Value};
//! use rupal_typed_data::{DataDefinition, NoEnvironment, TypedDataManager, validate};
//!
//! let mut max = PhpArray::new();
//! max.insert("max", Value::Int(3));
//! let def = DataDefinition::create("string").constraint("Length", Value::Array(max));
//! let data = TypedDataManager::create(&def, Value::str("abcd")).unwrap();
//! let report = validate(&data, &NoEnvironment).unwrap();
//! assert_eq!(
//!     report.violations[0].message,
//!     "This value is too long. It should have <em class=\"placeholder\">3</em> characters or less."
//! );
//! ```

pub mod constraints;
pub mod data_type;
mod definition;
pub mod php;
mod typed_data;
mod validation;

pub use data_type::{DataTypeInfo, DataTypeKind, PrimitiveKind, data_types};
pub use definition::{DataDefinition, DefinitionKind};
pub use typed_data::{Data, Name, TypedData, TypedDataError, TypedDataManager};
pub use validation::{
    Constraint, ConstraintDefinition, ConstraintPlugin, ExecutionContext, NoEnvironment,
    ValidationEnvironment, ValidationError, ValidationReport, Violation, append_path,
    canonical_is_object, create_constraint, node_constraints, validate,
};

/// Items that the macros use. Not part of the public API.
#[doc(hidden)]
pub mod __private {
    pub use inventory;
}
