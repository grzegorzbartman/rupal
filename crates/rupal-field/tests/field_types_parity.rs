//! The field type registry equals `plugin.manager.field.field_type` of PHP
//! Drupal 12.0.0-rc1 (`tests/fixtures/field_types.json`, made by
//! `tests/fixtures/gen.sh field_types`): attribute values, default settings,
//! and for several storage settings per type the schema, the property
//! definitions, the main property and the item constraints.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::{diff, php, properties, schema_json, text};
use rupal_entity::base_field::{BaseFieldDefinition, FieldStorage};
use rupal_entity::field_type::{FIELD_TYPES, FieldTypeContext, FieldTypeDescription, field_type};
use rupal_php_compat::{ArrayKey, PhpArray, Value};
use rupal_typed_data::php::{from_json, to_json};
use serde_json::{Value as J, json};

fn fixture() -> J {
    serde_json::from_str(include_str!("fixtures/field_types.json")).unwrap()
}

fn key(k: &ArrayKey) -> String {
    String::from_utf8_lossy(&k.to_php_string()).into_owned()
}

/// Item constraints as `[{id, properties?}]`: the definition constraints,
/// then the class constraints, without the removed ones.
fn item_constraints(def: &BaseFieldDefinition) -> Vec<(String, Value)> {
    let item = def.item_definition();
    let mut out: Vec<(String, Value)> = item
        .get_constraints()
        .iter()
        .map(|(k, v)| (key(k), v.clone()))
        .collect();
    out.extend(item.class_constraints.iter().cloned());
    out.retain(|(n, _)| !item.class_removed_constraints.contains(n));
    out
}

/// Compares Rust constraints with the PHP objects: the IDs in order and,
/// for `ComplexData`, each option that Rust sets.
fn compare_constraints(errors: &mut Vec<String>, what: &str, rust: &[(String, Value)], php: &J) {
    let Some(php) = php.as_array() else {
        errors.push(format!("{what}: PHP {php}"));
        return;
    };
    let rust_ids: Vec<&str> = rust.iter().map(|(n, _)| n.as_str()).collect();
    let php_ids: Vec<&str> = php.iter().map(|c| c["id"].as_str().unwrap()).collect();
    if rust_ids != php_ids {
        errors.push(format!("{what}: ids rust {rust_ids:?} php {php_ids:?}"));
        return;
    }
    for ((name, options), p) in rust.iter().zip(php) {
        if name != "ComplexData" {
            continue;
        }
        let rust_props = to_json(options);
        for (prop, constraints) in rust_props["properties"].as_object().unwrap() {
            for (cname, copts) in constraints.as_object().unwrap() {
                let Some(copts) = copts.as_object() else {
                    continue;
                };
                for (opt, value) in copts {
                    let pv = &p["properties"][prop][cname][opt];
                    if text(value) != text(pv)
                        && value.to_string().trim_matches('"') != pv.to_string().trim_matches('"')
                    {
                        errors.push(format!(
                            "{what}: {prop}.{cname}.{opt} rust {value} php {pv}"
                        ));
                    }
                }
            }
        }
    }
}

#[test]
fn field_types_match_php() {
    let f = fixture();
    let php_types = f["field_types"].as_array().unwrap();
    let ids: Vec<&str> = php_types
        .iter()
        .map(|t| t["id"].as_str().unwrap())
        .collect();
    let rust_ids: Vec<&str> = FIELD_TYPES.iter().map(|t| t.id).collect();
    assert_eq!(rust_ids, ids, "field type IDs");
    let mut errors = Vec::new();
    let mut variants = 0;
    for p in php_types {
        let id = p["id"].as_str().unwrap();
        let t = field_type(id).unwrap();
        let description = match t.description {
            FieldTypeDescription::None => J::Null,
            FieldTypeDescription::Text(s) => json!(s),
            FieldTypeDescription::Lines(l) => json!(l),
        };
        let rust = json!({
            "provider": t.provider,
            "label": t.label,
            "description": description,
            "category": t.category,
            "weight": t.weight,
            "default_widget": t.default_widget,
            "default_formatter": t.default_formatter,
            "no_ui": t.no_ui,
            "list_class": t.list_class,
            "cardinality": t.cardinality,
            "constraints": php(&(t.constraints)()),
            "column_groups": php(&(t.column_groups)()),
            "storage_settings": php(&(t.storage_settings)()),
            "field_settings": php(&(t.field_settings)()),
            "main_property": t.main_property,
        });
        for k in rust.as_object().unwrap().keys() {
            diff(&mut errors, format!("{id}.{k}"), &rust[k], &p[k]);
        }
        for (n, v) in p["variants"].as_array().unwrap().iter().enumerate() {
            variants += 1;
            let settings = match from_json(&v["settings"]) {
                Value::Array(a) => a,
                _ => PhpArray::new(),
            };
            let storage =
                FieldStorage::configurable(&format!("field_rupal_{n}"), id, 1, &settings, "uuid");
            let what = format!("{id}[{n}]");
            diff(
                &mut errors,
                format!("{what}.merged_settings"),
                &php(&storage.settings),
                &v["merged_settings"],
            );
            let ctx = FieldTypeContext {
                settings: &storage.settings,
                label: None,
            };
            diff(
                &mut errors,
                format!("{what}.schema"),
                &schema_json(&php(&t.schema(ctx))),
                &schema_json(&v["schema"]),
            );
            diff(
                &mut errors,
                format!("{what}.properties"),
                &properties(&(t.properties)(ctx)),
                &v["properties"],
            );
            diff(
                &mut errors,
                format!("{what}.main_property"),
                &json!(t.main_property),
                &v["main_property"],
            );
            let mut base = BaseFieldDefinition::create(t.id)
                .name(&format!("field_rupal_{n}"))
                .label(&format!("Rupal {n}"));
            for (k, val) in settings.iter() {
                base = base.setting(&key(k), val.clone());
            }
            compare_constraints(
                &mut errors,
                &format!("{what}.item_constraints"),
                &item_constraints(&base),
                &v["item_constraints"],
            );
        }
    }
    assert!(
        errors.is_empty(),
        "{} differences:\n{}",
        errors.len(),
        errors.join("\n")
    );
    assert_eq!(ids.len(), 30);
    assert!(variants >= 40, "{variants} variants");
}

/// The `FieldType` plugins of the site's enabled modules are the PHP
/// definitions (`link` is registered by the `link` module crate, which this
/// test does not link).
#[test]
fn field_type_plugins_of_enabled_modules() {
    let f = fixture();
    let modules: Vec<&str> = f["modules"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| m.as_str().unwrap())
        .collect();
    // Link the registrations of `rupal-field` into this test binary.
    assert_eq!(rupal_field::field_types::REGISTERED.len(), 28);
    let mut rust: Vec<&str> = rupal_plugin::compiled_in::<rupal_entity::plugin::FieldType>()
        .filter(|r| r.module.as_str() == "core" || modules.contains(&r.module.as_str()))
        .map(|r| r.id)
        .collect();
    rust.sort_unstable();
    let php: Vec<&str> = f["field_types"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["id"].as_str().unwrap())
        .filter(|id| *id != "link" && *id != "comment")
        .collect();
    assert_eq!(rust, php);
    for r in rupal_plugin::compiled_in::<rupal_entity::plugin::FieldType>() {
        let t = field_type(r.id).unwrap();
        assert_eq!(r.module.as_str(), t.provider, "{}", r.id);
        assert_eq!(r.definition.label, t.label);
        assert_eq!(r.definition.default_formatter, t.default_formatter);
    }
}
