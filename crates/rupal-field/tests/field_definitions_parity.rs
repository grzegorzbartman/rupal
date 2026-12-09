//! `field_definitions()` built from the stored field config entities equals
//! `entity_field.manager->getFieldDefinitions()` of PHP Drupal 12.0.0-rc1
//! for every bundle of the MySQL and PostgreSQL reference sites
//! (`tests/fixtures/field_definitions[.postgres].json`, made by
//! `tests/fixtures/gen.sh field_definitions [rupal-ref-postgres]`).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::{diff, php, schema_json};
use rupal_field::definitions::{FieldConfigSet, FieldDefinition, field_definitions};
use rupal_php_compat::{PhpArray, Value};
use rupal_typed_data::php::from_json;
use serde_json::{Value as J, json};

fn rust_json(d: &FieldDefinition) -> J {
    let s = &d.storage;
    json!({
        "name": d.name,
        "kind": d.kind.php_class(),
        "type": d.field_type,
        "label": d.label,
        "description": d.description,
        "required": d.required,
        "translatable": d.translatable,
        "computed": d.computed,
        "read_only": d.read_only,
        "target_bundle": d.target_bundle,
        "settings": php(&d.settings),
        "default_value": php(&d.default_value),
        "default_value_callback": d.default_value_callback,
        "storage": {
            "provider": s.provider,
            "base_field": s.base_field,
            "cardinality": s.cardinality,
            "revisionable": s.revisionable,
            "translatable": s.translatable,
            "custom_storage": s.custom_storage,
            "unique_storage_id": s.unique_storage_id,
            "main_property": s.main_property,
            "property_names": s.property_names,
            "settings": php(&s.settings),
            "schema": s.schema.as_ref().map(|x| schema_json(&php(x))),
        },
    })
}

fn check(fixture: &str) -> (usize, usize) {
    let f: J = serde_json::from_str(fixture).unwrap();
    let config: Vec<(String, PhpArray)> = f["config"]
        .as_object()
        .unwrap()
        .iter()
        .map(|(name, data)| {
            let Value::Array(a) = from_json(data) else {
                panic!("{name}")
            };
            (name.clone(), a)
        })
        .collect();
    let set = FieldConfigSet::from_config(config.iter().map(|(n, a)| (n.as_str(), a))).unwrap();
    let mut errors = Vec::new();
    let (mut bundles, mut fields) = (0, 0);
    for t in f["entity_types"].as_array().unwrap() {
        let id = t["id"].as_str().unwrap();
        for b in t["bundles"].as_array().unwrap() {
            bundles += 1;
            let bundle = b["bundle"].as_str().unwrap();
            let rust = field_definitions(id, bundle, &set).unwrap();
            let php_fields = b["fields"].as_array().unwrap();
            let rust_names: Vec<&str> = rust.iter().map(|d| d.name.as_str()).collect();
            let php_names: Vec<&str> = php_fields
                .iter()
                .map(|x| x["name"].as_str().unwrap())
                .collect();
            if rust_names != php_names {
                errors.push(format!(
                    "{id}.{bundle}: rust {rust_names:?}\n   php {php_names:?}"
                ));
                continue;
            }
            for (d, p) in rust.iter().zip(php_fields) {
                fields += 1;
                let mut p = p.clone();
                if let Some(schema) = p["storage"]["schema"].as_object().cloned() {
                    p["storage"]["schema"] = schema_json(&J::Object(schema));
                }
                let r = rust_json(d);
                for k in r.as_object().unwrap().keys() {
                    if k == "storage" {
                        for sk in r["storage"].as_object().unwrap().keys() {
                            diff(
                                &mut errors,
                                format!("{id}.{bundle}.{}.storage.{sk}", d.name),
                                &r["storage"][sk],
                                &p["storage"][sk],
                            );
                        }
                    } else {
                        diff(
                            &mut errors,
                            format!("{id}.{bundle}.{}.{k}", d.name),
                            &r[k],
                            &p[k],
                        );
                    }
                }
            }
        }
    }
    assert!(
        errors.is_empty(),
        "{} differences:\n{}",
        errors.len(),
        errors.join("\n")
    );
    (bundles, fields)
}

#[test]
fn field_definitions_match_php_mysql() {
    let (bundles, fields) = check(include_str!("fixtures/field_definitions.json"));
    assert_eq!(bundles, 7);
    assert!(fields > 100, "{fields}");
}

#[test]
fn field_definitions_match_php_postgres() {
    let (bundles, fields) = check(include_str!("fixtures/field_definitions.postgres.json"));
    assert_eq!(bundles, 5);
    assert!(fields > 50, "{fields}");
}
