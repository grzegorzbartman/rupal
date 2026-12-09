//! Golden fixture tests: PHP serialized data from the PHP reference site.
//!
//! Fixtures (hex-encoded, tab-separated) are in `tests/fixtures/`:
//! - `config.tsv`: all rows of the `config` table (`name`, `hex(data)`).
//! - `key_value.tsv`: all rows of `key_value` (`collection`, `name`, `hex(value)`).
//! - `cache.tsv`: a sample of `cache_*` rows (`bin`, `hex(cid)`, `serialized`, `hex(data)`).
//! - `php_edge_cases.tsv`: PHP 8.5 `serialize()` edge cases
//!   (`label`, `hex(serialize(v))`, float bits or `-`).
//!
//! Regenerate: see `reference/spikes/`.

// Helper functions outside `#[test]` are not covered by `allow-unwrap-in-tests`.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::{BTreeMap, BTreeSet};

use rupal_php_compat::{
    ClassAllowlist, UnserializeError, UnserializeOptions, Value, serialize, unserialize,
    unserialize_with,
};

fn hex(s: &str) -> Vec<u8> {
    assert!(s.len().is_multiple_of(2), "odd hex length");
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
        .collect()
}

fn rows(file: &str) -> Vec<Vec<String>> {
    let path = format!("{}/tests/fixtures/{file}", env!("CARGO_MANIFEST_DIR"));
    std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("{path}: {e}"))
        .lines()
        .filter(|l| !l.is_empty())
        .map(|l| l.split('\t').map(str::to_owned).collect())
        .collect()
}

/// Classes found in `key_value` of a `standard` install (spike S2).
const KEY_VALUE_CLASSES: &[&str] = &[
    "Drupal\\Core\\Config\\Entity\\ConfigEntityType",
    "Drupal\\Core\\Entity\\ContentEntityType",
    "Drupal\\Core\\Field\\BaseFieldDefinition",
    "Drupal\\Core\\Field\\TypedData\\FieldItemDataDefinition",
    "Drupal\\Core\\StringTranslation\\TranslatableMarkup",
    "Drupal\\field\\Entity\\FieldStorageConfig",
];

fn round_trip(label: &str, bytes: &[u8], opts: &UnserializeOptions) -> Value {
    let value = unserialize_with(bytes, opts).unwrap_or_else(|e| panic!("{label}: {e}"));
    let again = serialize(&value);
    assert!(
        again == bytes,
        "{label}: round trip differs\n php: {}\nrust: {}",
        String::from_utf8_lossy(bytes),
        String::from_utf8_lossy(&again)
    );
    value
}

#[test]
fn config_rows_round_trip_without_classes() {
    let rows = rows("config.tsv");
    assert!(rows.len() >= 100, "expected the full config table");
    let opts = UnserializeOptions::default();
    let mut bytes = 0;
    for row in &rows {
        let data = hex(&row[1]);
        bytes += data.len();
        let value = round_trip(&row[0], &data, &opts);
        assert!(value.as_array().is_some(), "{}: config is an array", row[0]);
    }
    eprintln!(
        "config: {} rows, {} bytes, all byte-exact",
        rows.len(),
        bytes
    );
}

#[test]
fn config_values_are_typed() {
    let rows = rows("config.tsv");
    let row = rows.iter().find(|r| r[0] == "system.site").unwrap();
    let value = unserialize(&hex(&row[1])).unwrap();
    assert!(value.get("uuid").and_then(Value::as_str).is_some());
    assert!(value.get("page").and_then(|p| p.get("front")).is_some());
}

#[test]
fn key_value_rows_round_trip_with_allowlist() {
    let rows = rows("key_value.tsv");
    let opts = UnserializeOptions {
        allowlist: ClassAllowlist::new(KEY_VALUE_CLASSES.iter().copied()),
        ..Default::default()
    };
    let mut by_collection: BTreeMap<&str, BTreeSet<String>> = BTreeMap::new();
    for row in &rows {
        let label = format!("{}/{}", row[0], row[1]);
        let value = round_trip(&label, &hex(&row[2]), &opts);
        let classes = by_collection.entry(&row[0]).or_default();
        classes.extend(value.classes().iter().map(|c| c.to_string()));
    }
    for (collection, classes) in &by_collection {
        if !classes.is_empty() {
            eprintln!("{collection}: {classes:?}");
        }
    }
    let all: BTreeSet<&str> = by_collection
        .values()
        .flatten()
        .map(String::as_str)
        .collect();
    let want: BTreeSet<&str> = KEY_VALUE_CLASSES.iter().copied().collect();
    assert_eq!(all, want, "classes in key_value changed");
}

#[test]
fn key_value_objects_fail_without_allowlist() {
    let rows = rows("key_value.tsv");
    let row = rows
        .iter()
        .find(|r| r[0] == "entity.definitions.installed" && r[1] == "node.entity_type")
        .unwrap();
    let err = unserialize(&hex(&row[2])).unwrap_err();
    assert!(
        matches!(err, UnserializeError::ClassNotAllowed { .. }),
        "{err}"
    );
}

#[test]
fn key_value_object_props_are_readable() {
    let rows = rows("key_value.tsv");
    let row = rows
        .iter()
        .find(|r| r[0] == "entity.definitions.installed" && r[1] == "node.entity_type")
        .unwrap();
    let opts = UnserializeOptions {
        allowlist: ClassAllowlist::new(KEY_VALUE_CLASSES.iter().copied()),
        ..Default::default()
    };
    let value = unserialize_with(&hex(&row[2]), &opts).unwrap();
    // Protected property `id` of ContentEntityType.
    assert_eq!(value.get("id").and_then(Value::as_str), Some("node"));
    assert_eq!(
        value.get("data_table").and_then(Value::as_str),
        Some("node_field_data")
    );
}

#[test]
fn cache_rows_round_trip() {
    let rows = rows("cache.tsv");
    let opts = UnserializeOptions {
        allowlist: ClassAllowlist::any_for_diagnostics(),
        ..Default::default()
    };
    let mut classes: BTreeMap<&str, BTreeSet<String>> = BTreeMap::new();
    let mut n = 0;
    for row in rows.iter().filter(|r| r[2] == "1") {
        let label = format!("{}/{}", row[0], String::from_utf8_lossy(&hex(&row[1])));
        let value = round_trip(&label, &hex(&row[3]), &opts);
        classes
            .entry(&row[0])
            .or_default()
            .extend(value.classes().iter().map(|c| c.to_string()));
        n += 1;
    }
    assert!(n >= 100, "expected a cache sample");
    for (bin, classes) in &classes {
        eprintln!("{bin}: {} classes: {classes:?}", classes.len());
    }
}

#[test]
fn php_edge_cases_round_trip() {
    let rows = rows("php_edge_cases.tsv");
    let opts = UnserializeOptions {
        allowlist: ClassAllowlist::new(["stdClass", "Point", "WithMagic", "Suit", "ArrayObject"]),
        ..Default::default()
    };
    for row in &rows {
        let value = round_trip(&row[0], &hex(&row[1]), &opts);
        if row[2] != "-" {
            let bits = u64::from_be_bytes(hex(&row[2]).try_into().unwrap());
            let Value::Float(f) = value else {
                panic!("{}: not a float", row[0])
            };
            if f.is_nan() {
                assert!(f64::from_bits(bits).is_nan(), "{}", row[0]);
            } else {
                assert_eq!(f.to_bits(), bits, "{}: float bits", row[0]);
            }
        }
    }
    assert!(rows.len() >= 50);
}

#[test]
fn php_edge_case_values() {
    let rows = rows("php_edge_cases.tsv");
    let get = |label: &str| {
        let row = rows.iter().find(|r| r[0] == label).unwrap();
        hex(&row[1])
    };
    let any = UnserializeOptions {
        allowlist: ClassAllowlist::any_for_diagnostics(),
        ..Default::default()
    };
    let v = unserialize(&get("s_multibyte")).unwrap();
    assert_eq!(v.as_str(), Some("Grüße 日本 🦀"));
    let v = unserialize(&get("i_min")).unwrap();
    assert_eq!(v, Value::Int(i64::MIN));
    let v = unserialize(&get("ref_R")).unwrap();
    assert_eq!(v.as_array().unwrap().get(2), Some(&Value::Reference(2)));
    let v = unserialize_with(&get("o_visibility"), &any).unwrap();
    assert_eq!(v.get("z"), Some(&Value::Int(3)));
    let v = unserialize_with(&get("o_enum"), &any).unwrap();
    assert!(matches!(
        v.as_array().unwrap().get(0),
        Some(Value::Enum { class, case }) if class.as_str() == "Suit" && case == "Hearts"
    ));
    // Enums need the allowlist too.
    assert!(unserialize(&get("o_enum")).is_err());
}

#[test]
fn layout_builder_sections_round_trip() {
    // Layout Builder sections stay in PHP format with a class allowlist.
    let rows = rows("layout_section.tsv");
    let opts = UnserializeOptions {
        allowlist: ClassAllowlist::new([
            "Drupal\\layout_builder\\Section",
            "Drupal\\layout_builder\\SectionComponent",
        ]),
        ..Default::default()
    };
    for row in &rows {
        round_trip(&row[0], &hex(&row[1]), &opts);
    }
    let v = unserialize_with(&hex(&rows[0][1]), &opts).unwrap();
    assert_eq!(
        v.get("layoutId").and_then(Value::as_str),
        Some("layout_twocol_section")
    );
    let components = v.get("components").and_then(Value::as_array).unwrap();
    assert_eq!(components.len(), 2);
    let first = components.iter().next().unwrap();
    assert_eq!(first.1.get("region").and_then(Value::as_str), Some("first"));
}
