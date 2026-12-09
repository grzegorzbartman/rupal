//! The dedicated tables of a new field storage equal PHP
//! `SqlContentEntityStorageSchema::getDedicatedTableSchema()` for every
//! field type with default settings on node, user and taxonomy_term
//! (`tests/fixtures/storage_schema.json`, made by
//! `tests/fixtures/gen.sh storage_schema`).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::{diff, php};
use rupal_entity::entity_type::entity_type;
use rupal_field::definitions::FieldStorageConfig;
use rupal_field::schema::dedicated_table_schema;
use rupal_php_compat::{PhpArray, Value};
use serde_json::Value as J;

#[test]
fn dedicated_tables_match_php() {
    let f: J = serde_json::from_str(include_str!("fixtures/storage_schema.json")).unwrap();
    let mut errors = Vec::new();
    let mut tables = 0;
    for c in f["cases"].as_array().unwrap() {
        let et = c["entity_type"].as_str().unwrap();
        let name = c["field_name"].as_str().unwrap();
        let mut data = PhpArray::new();
        data.insert("field_name", Value::str(name));
        data.insert("entity_type", Value::str(et));
        data.insert("type", Value::str(c["field_type"].as_str().unwrap()));
        data.insert("cardinality", Value::Int(-1));
        let storage = FieldStorageConfig::from_config("test", &data).unwrap();
        let rust = dedicated_table_schema(entity_type(et).unwrap(), &storage);
        let php_tables = c["tables"].as_object().unwrap();
        let rust_names: Vec<&str> = rust.iter().map(|(n, _)| n.as_str()).collect();
        let php_names: Vec<&str> = php_tables.keys().map(String::as_str).collect();
        if rust_names != php_names {
            errors.push(format!("{et}.{name}: {rust_names:?} != {php_names:?}"));
            continue;
        }
        for (table, schema) in &rust {
            tables += 1;
            diff(
                &mut errors,
                format!("{et}.{table}"),
                &php(schema),
                &php_tables[table],
            );
        }
    }
    assert!(
        errors.is_empty(),
        "{} differences:\n{}",
        errors.len(),
        errors.join("\n")
    );
    assert_eq!(tables, 26 * 2 + 26 + 26 * 2);
}
