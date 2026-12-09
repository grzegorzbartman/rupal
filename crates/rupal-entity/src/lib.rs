//! Rupal Entity API.
//!
//! Phase 3 (guide
//! `docs/guides/entity-typed-data.md`):
//!
//! - [`entity_type`]: content entity type definitions and their base fields
//!   ([`base_field::BaseFieldDefinition`]), equal to PHP for the core types;
//! - [`field_type`]: the field type registry (settings, properties, columns,
//!   constraints) that builds the TypedData definitions of fields;
//! - [`table_mapping`]: `DefaultTableMapping` (tables and column names);
//! - [`sql`]: `SqlContentEntityStorage::load()` on `rupal-database`;
//! - [`save`]: `create()` and `save()` (new entities, new revisions,
//!   updates) with the rows of PHP Drupal;
//! - [`access`]: entity and field access control handlers, node access
//!   grants.

pub mod access;
pub mod base_field;
pub mod default_value;
mod definitions;
pub mod entity_type;
pub mod field;
pub mod field_type;
pub mod memory_cache;
pub mod moderation;
pub mod persistent_cache;
pub mod php_values;
pub mod plugin;
pub mod query;
pub mod save;
pub mod sql;
pub mod storage_schema;
pub mod table_mapping;
pub mod term_tree;
pub mod translation;
pub mod validation;
pub mod workspace_storage;
pub mod workspaces;

pub use field::{
    ColumnKind, EntityReferenceItem, FieldError, FieldItemType, FieldMap, FieldTypeDefinition,
    FieldValue, ImageItem, RawItem, TextLongItem, field_type_columns, field_type_definition,
};
