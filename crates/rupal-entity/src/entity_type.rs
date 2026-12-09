//! Content entity type definitions (`ContentEntityType`): entity keys,
//! tables, flags and base fields of the core content entity types of the
//! enabled modules. Shortcut is not in Drupal 12; comment is not enabled on
//! the reference site (phase 5).

use rupal_php_compat::PhpArray;

use crate::base_field::BaseFieldDefinition;
use crate::definitions;

/// A content entity type.
#[derive(Debug)]
pub struct EntityTypeDefinition {
    /// The entity type ID.
    pub id: &'static str,
    /// The module.
    pub provider: &'static str,
    /// `getLabel()`.
    pub label: &'static str,
    /// `getKeys()` in PHP order (with the defaults `revision`, `bundle`,
    /// `default_langcode`, `revision_translation_affected`).
    pub keys: &'static [(&'static str, &'static str)],
    /// `getRevisionMetadataKeys()`.
    pub revision_metadata_keys: &'static [(&'static str, &'static str)],
    /// `getBaseTable()`.
    pub base_table: &'static str,
    /// `getDataTable()`.
    pub data_table: Option<&'static str>,
    /// `getRevisionTable()`.
    pub revision_table: Option<&'static str>,
    /// `getRevisionDataTable()`.
    pub revision_data_table: Option<&'static str>,
    /// `isTranslatable()`.
    pub translatable: bool,
    /// `isRevisionable()`.
    pub revisionable: bool,
    /// `getBundleEntityType()`.
    pub bundle_entity_type: Option<&'static str>,
    /// `getAdminPermission()`.
    pub admin_permission: Option<&'static str>,
    /// `getConstraints()` (entity level).
    pub constraints: fn() -> PhpArray,
    /// `baseFieldDefinitions()` after `hook_entity_base_field_info()` of the
    /// enabled modules (for example `path` adds `path` to node and term).
    pub base_fields: fn() -> Vec<BaseFieldDefinition>,
}

impl EntityTypeDefinition {
    /// `getKey($key)`: the field name, or `None` for an empty key.
    #[must_use]
    pub fn key(&self, key: &str) -> Option<&'static str> {
        self.keys
            .iter()
            .find(|(k, _)| *k == key)
            .map(|(_, v)| *v)
            .filter(|v| !v.is_empty())
    }

    /// `getRevisionMetadataKey($key)`.
    #[must_use]
    pub fn revision_metadata_key(&self, key: &str) -> Option<&'static str> {
        self.revision_metadata_keys
            .iter()
            .find(|(k, _)| *k == key)
            .map(|(_, v)| *v)
    }

    /// The base fields with their names and providers set.
    #[must_use]
    pub fn base_field_definitions(&self) -> Vec<BaseFieldDefinition> {
        (self.base_fields)()
    }

    /// One base field.
    #[must_use]
    pub fn base_field(&self, name: &str) -> Option<BaseFieldDefinition> {
        (self.base_fields)().into_iter().find(|f| f.name == name)
    }
}

/// The content entity types, sorted by ID.
#[must_use]
pub fn entity_types() -> &'static [EntityTypeDefinition] {
    definitions::ENTITY_TYPES
}

/// The content entity type with this ID.
#[must_use]
pub fn entity_type(id: &str) -> Option<&'static EntityTypeDefinition> {
    entity_types().iter().find(|t| t.id == id)
}
