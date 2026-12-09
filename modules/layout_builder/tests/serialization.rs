//! Golden round trip of Layout Builder section data. `tests/fixtures/sections.tsv` holds, hex-encoded, rows that
//! PHP Drupal 12.0.0-rc1 wrote on the `lb-scratch` site
//! (`parity/layout_builder/setup.php`) and on its journey:
//! `node__layout_builder__layout` and `node_revision__layout_builder__layout`
//! (`serialize($section)`) and the Layout Builder view displays (`config`).
//!
//! - Field rows: `Section::unserialize()` (allowlist `Section`,
//!   `SectionComponent`) then `Section::serialize()` gives PHP's bytes.
//! - Config rows: the `sections` of `third_party_settings.layout_builder`
//!   read with `Section::from_array()` give the same arrays back with
//!   `to_array()`.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use rupal_module_layout_builder::section::{Section, sections_from_config};
use rupal_php_compat::{Value, unserialize};

fn hex(s: &str) -> Vec<u8> {
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).expect("hex"))
        .collect()
}

fn rows() -> Vec<(String, Vec<u8>)> {
    include_str!("fixtures/sections.tsv")
        .lines()
        .filter(|l| !l.is_empty())
        .map(|l| {
            let (k, v) = l.split_once('\t').expect("tab");
            (k.to_owned(), hex(v.trim()))
        })
        .collect()
}

#[test]
fn field_rows_round_trip_byte_equal() {
    let mut n = 0;
    for (key, bytes) in rows() {
        if key.starts_with("config:") {
            continue;
        }
        let section = Section::unserialize(&bytes).unwrap_or_else(|e| panic!("{key}: {e}"));
        assert_eq!(
            section.serialize(),
            bytes,
            "{key}: re-serialization differs"
        );
        n += 1;
    }
    assert!(n >= 4, "expected field rows, got {n}");
}

#[test]
fn config_sections_round_trip() {
    let mut n = 0;
    for (key, bytes) in rows() {
        if !key.starts_with("config:") {
            continue;
        }
        let data = unserialize(&bytes).expect("config row");
        let sections = data
            .get("third_party_settings")
            .and_then(|t| t.get("layout_builder"))
            .and_then(|lb| lb.get("sections"))
            .expect("sections");
        let parsed = sections_from_config(Some(sections)).expect("parse");
        let Value::Array(list) = sections else {
            panic!("sections not an array");
        };
        assert_eq!(parsed.len(), list.len());
        for ((_, original), section) in list.iter().zip(&parsed) {
            assert_eq!(&Value::Array(section.to_array()), original, "{key}");
        }
        n += parsed.len();
    }
    assert!(n >= 2, "expected config sections, got {n}");
}

#[test]
fn override_components_in_order() {
    let (_, bytes) = rows()
        .into_iter()
        .find(|(k, _)| k == "node__layout_builder__layout:1:0")
        .expect("node 1 delta 0");
    let section = Section::unserialize(&bytes).expect("section");
    assert_eq!(section.layout_id, "layout_twocol_section");
    let second: Vec<_> = section
        .components_by_region("second")
        .iter()
        .map(|c| c.plugin_id())
        .collect();
    assert_eq!(
        second,
        [
            "field_block:node:article:uid",
            "extra_field_block:node:article:links"
        ]
    );
    assert_eq!(
        section
            .third_party_setting("rupal_test", "note")
            .and_then(Value::as_str),
        Some("third party")
    );
}
