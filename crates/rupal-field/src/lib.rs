//! Rupal Field API (guide
//! `docs/guides/field.md`).
//!
//! - [`field_types`]: the core field types as `FieldType` plugins; their
//!   behavior is the registry `rupal_entity::field_type::FIELD_TYPES`.
//! - [`definitions`]: `FieldStorageDefinition`/`FieldDefinition` from the
//!   `field.storage.*` and `field.field.*` config entities, merged with the
//!   base fields (`entity_field.manager->getFieldDefinitions()`).
//! - [`schema`]: the dedicated tables of a configurable field storage
//!   (`SqlContentEntityStorageSchema::onFieldStorageDefinitionCreate()`).
//! - [`formatter`]: the core formatters (`viewElements()` render arrays).
//! - [`widget`]: the core widgets as `FieldWidget` plugins and the entity
//!   form displays.

pub mod content_translation;
pub mod crud;
pub mod definitions;
pub mod entity_view;
pub mod field_types;
pub mod formatter;
pub mod purge;
pub mod schema;
pub mod widget;
