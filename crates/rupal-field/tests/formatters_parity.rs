//! The core formatters equal PHP `getSettings()`, `settingsSummary()` and
//! `viewElements()` (`tests/fixtures/formatters.json`, made by
//! `tests/fixtures/gen.sh formatters`). PHP objects in render arrays are
//! normalized by the fixture script; keys whose value is a PHP object
//! (`#entity`, `options.entity`, `options.language`) are dropped before the
//! comparison.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::{diff, php};
use rupal_field::definitions::array_union;
use rupal_field::formatter::{
    FormatterContext, FormatterEnvironment, ReferencedEntity, settings, settings_summary,
    view_elements,
};
use rupal_php_compat::{PhpArray, Value};
use rupal_typed_data::php::from_json;
use serde_json::{Value as J, json};

/// User 1 (`admin`) of the reference site, seen by user 1.
#[derive(Debug)]
struct Site;

impl FormatterEnvironment for Site {
    fn referenced_entity(&self, entity_type: &str, id: &str) -> Option<ReferencedEntity> {
        (entity_type == "user" && id == "1").then(|| ReferencedEntity {
            label: "admin".to_owned(),
            cache_tags: vec!["user:1".to_owned()],
            access: true,
            access_contexts: Vec::new(),
            link_contexts: vec!["user.permissions".to_owned()],
            uri: "route:entity.user.canonical;user=1".to_owned(),
            langcode: "en".to_owned(),
        })
    }
}

fn drop_objects(v: &J) -> J {
    match v {
        J::Object(m) => J::Object(
            m.iter()
                .filter(|(_, x)| !x.get("__class").is_some())
                .map(|(k, x)| (k.clone(), drop_objects(x)))
                .collect(),
        ),
        J::Array(a) => J::Array(a.iter().map(drop_objects).collect()),
        other => other.clone(),
    }
}

/// [`drop_objects`] on the Rust side: object values (the `language` URL
/// option of `toUrl()`, which the fixture drops too) are left out.
fn strip_objects(a: &PhpArray) -> PhpArray {
    let mut out = PhpArray::new();
    for (k, v) in a.iter() {
        match v {
            Value::Object(_) => {}
            Value::Array(inner) => {
                out.insert(k.clone(), Value::Array(strip_objects(inner)));
            }
            other => {
                out.insert(k.clone(), other.clone());
            }
        }
    }
    out
}

fn arr(v: &J) -> PhpArray {
    match from_json(v) {
        Value::Array(a) => a,
        _ => PhpArray::new(),
    }
}

/// The field type defaults the fixture's BaseFieldDefinition merged in.
fn field_settings(field_type: &str, storage: &PhpArray, field: &PhpArray) -> PhpArray {
    let t = rupal_entity::field_type::field_type(field_type).unwrap();
    let defaults = array_union(&(t.storage_settings)(), &(t.field_settings)());
    array_union(&array_union(storage, field), &defaults)
}

#[test]
fn formatters_match_php() {
    let f: J = serde_json::from_str(include_str!("fixtures/formatters.json")).unwrap();
    let mut errors = Vec::new();
    let mut compared = 0;
    let mut skipped = Vec::new();
    for (n, c) in f["cases"].as_array().unwrap().iter().enumerate() {
        let id = c["formatter"].as_str().unwrap();
        let what = format!("{n}:{id}");
        if c.get("exception").is_some() {
            // The PHP fixture could not run the formatter on a field that
            // the host entity does not have (list_default needs the options
            // provider of a field on the entity).
            skipped.push(what);
            continue;
        }
        let stored = arr(&c["settings"]);
        let fs = field_settings(
            c["field_type"].as_str().unwrap(),
            &arr(&c["storage_settings"]),
            &arr(&c["field_settings"]),
        );
        diff(
            &mut errors,
            format!("{what}.settings"),
            &php(&settings(id, &stored).unwrap()),
            &c["merged_settings"],
        );
        diff(
            &mut errors,
            format!("{what}.summary"),
            &json!(settings_summary(id, &stored, &fs).unwrap()),
            &c["summary"],
        );
        let items: Vec<PhpArray> = c["values"].as_array().unwrap().iter().map(arr).collect();
        let ctx = FormatterContext {
            field_type: c["field_type"].as_str().unwrap(),
            field_settings: &fs,
            item_langcode: "und",
            entity_is_new: true,
            env: &Site,
        };
        let rust = view_elements(id, &stored, ctx, &items).unwrap();
        // The fixture calls viewElements() on items without `_attributes`
        // (set by EntityViewDisplay::buildMultiple()), so PHP adds no
        // `content` attribute; the Rust item attributes are checked by
        // `numeric_content_attribute` below.
        let mut stripped = PhpArray::new();
        for (k, e) in rust.iter() {
            let mut e = e.clone();
            if let Value::Array(a) = &mut e {
                a.remove(rupal_field::formatter::ITEM_ATTRIBUTES);
            }
            stripped.insert(k.clone(), e);
        }
        let rust = strip_objects(&stripped);
        diff(
            &mut errors,
            format!("{what}.elements"),
            &drop_objects(&php(&rust)),
            &drop_objects(&c["elements"]),
        );
        compared += 1;
    }
    assert!(
        errors.is_empty(),
        "{} differences:\n{}",
        errors.len(),
        errors.join("\n")
    );
    assert_eq!(skipped, ["17:list_default", "19:list_default"]);
    assert_eq!(compared, 22);
}
