//! Table and column names of `DefaultTableMapping` (PHP:
//! `core/lib/Drupal/Core/Entity/Sql/DefaultTableMapping.php`).

use sha2::{Digest, Sha256};

use crate::base_field::FieldStorage;
use crate::entity_type::EntityTypeDefinition;

/// Maximum length of an entity type ID (`EntityTypeInterface::ID_MAX_LENGTH`).
pub const ENTITY_TYPE_ID_MAX_LENGTH: usize = 32;

/// Columns of a dedicated field table that are not prefixed with the field
/// name (`DefaultTableMapping::getReservedColumns()`).
pub const RESERVED_COLUMNS: &[&str] = &["deleted"];

/// The name of a dedicated field table: `<entity>__<field>` or
/// `<entity>_revision__<field>`.
///
/// If the name is longer than 48 characters, PHP uses a shorter separator
/// and the first 10 hex characters of `sha256(unique_storage_id)`. The
/// unique storage ID is the UUID of a `FieldStorageConfig`, or
/// `<entity_type>-<field>` for a base field.
pub fn dedicated_table_name(
    prefix: &str,
    entity_type_id: &str,
    field_name: &str,
    unique_storage_id: &str,
    revision: bool,
) -> String {
    let entity_type_id = truncate(entity_type_id, ENTITY_TYPE_ID_MAX_LENGTH);
    let separator = if revision { "_revision__" } else { "__" };
    let table = format!("{prefix}{entity_type_id}{separator}{field_name}");
    if table.len() <= 48 {
        return table;
    }
    let separator = if revision { "_r__" } else { "__" };
    let hash = sha256_hex(unique_storage_id);
    let field_hash = &hash[..10];
    let table = format!("{prefix}{entity_type_id}{separator}{field_hash}");
    if table.len() <= 48 {
        return table;
    }
    // PHP: substr($this->prefix, 0, 34) . $separator . $field_hash. The
    // "prefix" here is the table mapping prefix, not the entity type ID.
    format!("{}{separator}{field_hash}", truncate(prefix, 34))
}

/// The column of a property in a dedicated field table:
/// `<field>_<property>`, except reserved columns.
pub fn dedicated_column_name(field_name: &str, property: &str) -> String {
    if RESERVED_COLUMNS.contains(&property) {
        property.to_owned()
    } else {
        format!("{field_name}_{property}")
    }
}

fn truncate(s: &str, max: usize) -> &str {
    // Entity type IDs and prefixes are ASCII; `get` returns None on a char boundary problem.
    s.get(..max.min(s.len())).unwrap_or(s)
}

fn sha256_hex(s: &str) -> String {
    Sha256::digest(s.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// Extra columns of a dedicated field table.
pub const DEDICATED_EXTRA_COLUMNS: &[&str] = &[
    "bundle",
    "deleted",
    "entity_id",
    "revision_id",
    "langcode",
    "delta",
];

/// One table of a [`TableMapping`]: its fields in order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MappedTable {
    /// The table name.
    pub name: String,
    /// The field names stored in the table, in PHP order.
    pub fields: Vec<String>,
    /// `getExtraColumns()`.
    pub extra_columns: Vec<String>,
}

/// `DefaultTableMapping`: which fields go to which table, and the column
/// name of each field property.
#[derive(Debug, Clone, PartialEq)]
pub struct TableMapping {
    prefix: String,
    entity_type_id: String,
    tables: Vec<MappedTable>,
    storages: Vec<FieldStorage>,
}

fn diff(a: &[String], remove: &[&[String]]) -> Vec<String> {
    a.iter()
        .filter(|x| !remove.iter().any(|r| r.contains(x)))
        .cloned()
        .collect()
}

fn unique(a: Vec<String>) -> Vec<String> {
    let mut out: Vec<String> = Vec::with_capacity(a.len());
    for x in a {
        if !out.contains(&x) {
            out.push(x);
        }
    }
    out
}

impl TableMapping {
    /// `DefaultTableMapping::create($entity_type, $storage_definitions, $prefix)`.
    #[must_use]
    pub fn create(
        entity_type: &EntityTypeDefinition,
        storages: Vec<FieldStorage>,
        prefix: &str,
    ) -> Self {
        let mut mapping = Self {
            prefix: prefix.to_owned(),
            entity_type_id: entity_type.id.to_owned(),
            tables: Vec::new(),
            storages,
        };
        let key = |k: &str| entity_type.key(k).map(str::to_owned);
        let id_key = key("id").unwrap_or_default();
        let revision_key = key("revision").unwrap_or_default();
        let uuid: Vec<String> = key("uuid").into_iter().collect();
        let langcode_key = key("langcode").unwrap_or_default();
        let shared: Vec<&FieldStorage> = mapping
            .storages
            .iter()
            .filter(|s| allows_shared_table_storage(s))
            .collect();
        let key_fields: Vec<String> = unique(
            ["id", "revision", "bundle", "uuid", "langcode"]
                .iter()
                .filter_map(|k| key(k))
                .collect(),
        );
        let all: Vec<String> = shared.iter().map(|s| s.name.clone()).collect();
        let revisionable_fields: Vec<String> = shared
            .iter()
            .filter(|s| s.revisionable)
            .map(|s| s.name.clone())
            .collect();
        let mut all_fields = key_fields.clone();
        all_fields.extend(diff(&all, &[&key_fields]));
        let storage_names: Vec<String> = mapping.storages.iter().map(|s| s.name.clone()).collect();
        let revision_metadata_fields: Vec<String> = if entity_type.revisionable {
            let mut keys: Vec<String> = entity_type
                .revision_metadata_keys
                .iter()
                .map(|(_, v)| (*v).to_owned())
                .filter(|v| storage_names.contains(v))
                .collect();
            // The `workspace` key of `EntityTypeInfo::entityTypeAlter()`,
            // when its storage is installed.
            let ws = crate::workspaces::FIELD.to_owned();
            if crate::workspaces::is_entity_type_supported(entity_type)
                && storage_names.contains(&ws)
            {
                keys.push(ws);
            }
            keys
        } else {
            Vec::new()
        };
        let p = |t: Option<&str>| format!("{prefix}{}", t.unwrap_or_default());
        let base = p(Some(entity_type.base_table));
        match (entity_type.revisionable, entity_type.translatable) {
            (false, false) => mapping.set(&base, all_fields),
            (true, false) => {
                mapping.set(&base, diff(&all_fields, &[&revision_metadata_fields]));
                let mut fields = vec![id_key.clone(), revision_key.clone()];
                fields.extend(revisionable_fields);
                mapping.set(&p(entity_type.revision_table), fields);
            }
            (false, true) => {
                mapping.set(&base, key_fields);
                let mut fields = vec![id_key.clone()];
                fields.extend(diff(&all_fields, &[&uuid]));
                mapping.set(&p(entity_type.data_table), unique(fields));
            }
            (true, true) => {
                mapping.set(&base, key_fields);
                let mut data = vec![id_key.clone()];
                data.extend(diff(&all_fields, &[&uuid, &revision_metadata_fields]));
                mapping.set(&p(entity_type.data_table), unique(data));
                let mut revision = vec![id_key.clone(), revision_key.clone(), langcode_key.clone()];
                revision.extend(revision_metadata_fields.iter().cloned());
                mapping.set(&p(entity_type.revision_table), revision);
                let mut revision_data = vec![id_key, revision_key, langcode_key.clone()];
                revision_data.extend(diff(
                    &revisionable_fields,
                    &[&revision_metadata_fields, &[langcode_key]],
                ));
                mapping.set(&p(entity_type.revision_data_table), revision_data);
            }
        }
        let dedicated: Vec<FieldStorage> = mapping
            .storages
            .iter()
            .filter(|s| requires_dedicated_table_storage(s))
            .cloned()
            .collect();
        for s in &dedicated {
            let mut tables = vec![mapping.dedicated_data_table_name(s)];
            if entity_type.revisionable && s.revisionable {
                tables.push(mapping.dedicated_revision_table_name(s));
            }
            for t in tables {
                mapping.tables.push(MappedTable {
                    name: t,
                    fields: vec![s.name.clone()],
                    extra_columns: DEDICATED_EXTRA_COLUMNS
                        .iter()
                        .map(|c| (*c).to_owned())
                        .collect(),
                });
            }
        }
        mapping
    }

    fn set(&mut self, table: &str, fields: Vec<String>) {
        self.tables.push(MappedTable {
            name: table.to_owned(),
            fields,
            extra_columns: Vec::new(),
        });
    }

    /// `getTableNames()` with the fields of each table.
    #[must_use]
    pub fn tables(&self) -> &[MappedTable] {
        &self.tables
    }

    /// One table.
    #[must_use]
    pub fn table(&self, name: &str) -> Option<&MappedTable> {
        self.tables.iter().find(|t| t.name == name)
    }

    /// The field storage definitions.
    #[must_use]
    pub fn storages(&self) -> &[FieldStorage] {
        &self.storages
    }

    /// One field storage definition.
    #[must_use]
    pub fn storage(&self, field: &str) -> Option<&FieldStorage> {
        self.storages.iter().find(|s| s.name == field)
    }

    /// `getDedicatedDataTableName()`.
    #[must_use]
    pub fn dedicated_data_table_name(&self, s: &FieldStorage) -> String {
        dedicated_table_name(
            &self.prefix,
            &self.entity_type_id,
            &s.name,
            &s.unique_storage_id,
            false,
        )
    }

    /// `getDedicatedRevisionTableName()`.
    #[must_use]
    pub fn dedicated_revision_table_name(&self, s: &FieldStorage) -> String {
        dedicated_table_name(
            &self.prefix,
            &self.entity_type_id,
            &s.name,
            &s.unique_storage_id,
            true,
        )
    }

    /// `getColumnNames($field_name)`: (property, column) pairs.
    #[must_use]
    pub fn column_names(&self, field: &str) -> Vec<(String, String)> {
        let Some(s) = self.storage(field) else {
            return Vec::new();
        };
        if s.custom_storage {
            return Vec::new();
        }
        let props = s.column_names();
        let shared = allows_shared_table_storage(s);
        let single = props.len() == 1;
        props
            .into_iter()
            .map(|p| {
                let column = if !shared {
                    dedicated_column_name(&s.name, &p)
                } else if single {
                    s.name.clone()
                } else {
                    format!("{}__{p}", s.name)
                };
                (p, column)
            })
            .collect()
    }

    /// `getAllColumns($table)`: shared tables have the field columns, then
    /// the extra columns; dedicated tables the extra columns first.
    #[must_use]
    pub fn all_columns(&self, table: &str) -> Vec<String> {
        let Some(t) = self.table(table) else {
            return Vec::new();
        };
        let fields: Vec<String> = t
            .fields
            .iter()
            .flat_map(|f| self.column_names(f).into_iter().map(|(_, c)| c))
            .collect();
        let dedicated = t
            .fields
            .last()
            .and_then(|f| self.storage(f))
            .is_some_and(requires_dedicated_table_storage);
        if dedicated {
            t.extra_columns.iter().cloned().chain(fields).collect()
        } else {
            fields
                .into_iter()
                .chain(t.extra_columns.iter().cloned())
                .collect()
        }
    }
}

/// `allowsSharedTableStorage()`.
#[must_use]
pub fn allows_shared_table_storage(s: &FieldStorage) -> bool {
    !s.custom_storage && s.base_field && !s.is_multiple()
}

/// `requiresDedicatedTableStorage()`.
#[must_use]
pub fn requires_dedicated_table_storage(s: &FieldStorage) -> bool {
    !s.custom_storage && !allows_shared_table_storage(s)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Golden cases from PHP `DefaultTableMapping` (reference/spikes/s3-setup.php):
    /// entity type, field, unique storage ID, data table, revision table.
    const PHP_CASES: &[(&str, &str, &str, &str, &str)] = &[
        (
            "node",
            "field_tags",
            "node-field_tags",
            "node__field_tags",
            "node_revision__field_tags",
        ),
        (
            "a_long_entity_type_id_for_tests",
            "field_with_a_long_name",
            "a_long_entity_type_id_for_tests-field_with_a_long_name",
            "a_long_entity_type_id_for_tests__4fe4eb4eab",
            "a_long_entity_type_id_for_tests_r__4fe4eb4eab",
        ),
        (
            "a_very_long_entity_type_id_32chr",
            "field_x",
            "a_very_long_entity_type_id_32chr-field_x",
            "a_very_long_entity_type_id_32chr__field_x",
            "a_very_long_entity_type_id_32chr_r__b102d09171",
        ),
        (
            "taxonomy_term",
            "field_something_long_enough_x",
            "taxonomy_term-field_something_long_enough_x",
            "taxonomy_term__field_something_long_enough_x",
            "taxonomy_term_r__c6dc61ea46",
        ),
        (
            "node",
            "body",
            "a0b37e86-fa8b-4c0d-bf08-39e5b31668ee",
            "node__body",
            "node_revision__body",
        ),
    ];

    #[test]
    fn table_names_match_php() {
        for (et, field, id, data, revision) in PHP_CASES {
            assert_eq!(dedicated_table_name("", et, field, id, false), *data);
            assert_eq!(dedicated_table_name("", et, field, id, true), *revision);
        }
    }

    #[test]
    fn column_names() {
        assert_eq!(dedicated_column_name("body", "value"), "body_value");
        assert_eq!(dedicated_column_name("field_tags", "deleted"), "deleted");
    }
}
