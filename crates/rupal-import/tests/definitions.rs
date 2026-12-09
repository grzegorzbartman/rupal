//! The installed entity and field definitions of the reference site
//! (`tests/fixtures/entity_definitions.tsv`: every `entity.definitions.installed`
//! and `entity.storage_schema.sql` row of rupal-ref, standard profile with
//! content, PHP Drupal 12.0.0-rc1; hex values) read with the class
//! allowlist, converted to Rupal's JSON, and compared with the definitions
//! Rupal computes.

// Test helpers unwrap fixture data.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use rupal_import::compare::compare;
use rupal_import::definitions::{
    FieldStorageKind, InstalledDefinition, convert, decode, parse_php,
};
use rupal_import::values::lossless_json;
use std::collections::BTreeMap;

fn hex(s: &str) -> Vec<u8> {
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
        .collect()
}

fn rows() -> Vec<(String, String, Vec<u8>)> {
    include_str!("fixtures/entity_definitions.tsv")
        .lines()
        .map(|l| {
            let mut it = l.split('\t');
            (
                it.next().unwrap().to_owned(),
                it.next().unwrap().to_owned(),
                hex(it.next().unwrap()),
            )
        })
        .collect()
}

#[test]
fn every_row_parses_converts_and_reads_back() {
    let rows = rows();
    let defs: Vec<_> = rows
        .iter()
        .filter(|(c, _, _)| c == "entity.definitions.installed")
        .collect();
    assert_eq!(defs.len(), 34);
    let (mut types, mut base, mut config) = (0, 0, 0);
    for (_, name, bytes) in &defs {
        let parsed = parse_php(name, bytes).unwrap_or_else(|e| panic!("{name}: {e}"));
        let json = convert(name, bytes).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_eq!(decode(name, &json).unwrap(), parsed, "{name}");
        match parsed {
            InstalledDefinition::EntityType(_) => types += 1,
            InstalledDefinition::FieldStorageDefinitions(list) => {
                for f in list {
                    match f.kind {
                        FieldStorageKind::Base => base += 1,
                        FieldStorageKind::Config => config += 1,
                    }
                }
            }
        }
    }
    assert_eq!((types, base, config), (27, 108, 5));
    // entity.storage_schema.sql: arrays only, each with a lossless JSON form.
    let schema: Vec<_> = rows
        .iter()
        .filter(|(c, _, _)| c == "entity.storage_schema.sql")
        .collect();
    assert_eq!(schema.len(), 120);
    for (_, name, bytes) in schema {
        lossless_json(bytes).unwrap_or_else(|e| panic!("{name}: {e}"));
    }
}

#[test]
fn installed_definitions_equal_rupal() {
    let rows = rows();
    let defs: Vec<(String, InstalledDefinition)> = rows
        .iter()
        .filter(|(c, _, _)| c == "entity.definitions.installed")
        .map(|(_, n, b)| (n.clone(), parse_php(n, b).unwrap()))
        .collect();
    let schema: BTreeMap<String, serde_json::Value> = rows
        .iter()
        .filter(|(c, _, _)| c == "entity.storage_schema.sql")
        .map(|(_, n, b)| (n.clone(), rupal_keyvalue::decode_stored(b).unwrap()))
        .collect();
    let c = compare(&defs, &schema);
    for m in &c.mismatches {
        eprintln!("mismatch: {m}");
    }
    for m in &c.not_in_rupal {
        eprintln!("not in rupal: {m}");
    }
    eprintln!(
        "compared: {} entity types, {} field storages, {} schema rows",
        c.entity_types, c.field_storages, c.schema_rows
    );
    assert_eq!(
        (c.entity_types, c.field_storages, c.schema_rows),
        (27, 113, 120)
    );
    assert!(c.not_in_rupal.is_empty(), "{:?}", c.not_in_rupal);
    // The only differences: rupal-entity drops the `indexes` key that
    // TermStorageSchema empties in the term data table (same DDL).
    assert_eq!(
        c.mismatches,
        [
            "storage schema taxonomy_term.field_schema_data.description: tables: /taxonomy_term_field_data/indexes: rupal missing, installed []",
            "storage schema taxonomy_term.field_schema_data.vid: tables: /taxonomy_term_field_data/indexes: rupal missing, installed []",
        ]
    );
}
