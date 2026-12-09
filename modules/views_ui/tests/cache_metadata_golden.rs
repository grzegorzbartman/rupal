//! Golden test: `View::addCacheMetadata()` of Rupal equals PHP's
//! `calculateCacheMetadata()` (+ the interface language, sorted) for every
//! display of the standard profile's views that Rupal calculates
//! (`fixtures/cache_metadata.json`, made by `fixtures/cache_metadata.php` on a
//! standard scratch site; the view configs are the site_views fixtures).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use rupal_module_views_ui::cache_metadata::calculate;
use rupal_php_compat::{PhpArray, Value};

fn view(id: &str) -> PhpArray {
    let path = format!(
        "{}/../views/tests/fixtures/site_views/views.view.{id}.yml",
        env!("CARGO_MANIFEST_DIR")
    );
    let raw = std::fs::read(&path).unwrap_or_else(|e| panic!("{path}: {e}"));
    match rupal_yaml::decode(&raw).unwrap() {
        Value::Array(a) => a,
        _ => panic!("not a map"),
    }
}

fn json_of(m: &PhpArray) -> serde_json::Value {
    let contexts: Vec<String> = match m.get("contexts") {
        Some(Value::Array(c)) => c.iter().map(|(_, v)| rupal_form::php::to_str(v)).collect(),
        _ => Vec::new(),
    };
    let max_age = match m.get("max-age") {
        Some(Value::Int(i)) => *i,
        _ => -2,
    };
    serde_json::json!({"max-age": max_age, "contexts": contexts, "tags": []})
}

#[test]
fn cache_metadata_equals_php() {
    let golden: serde_json::Value =
        serde_json::from_str(include_str!("fixtures/cache_metadata.json")).unwrap();
    let mut calculated = Vec::new();
    let mut diffs = Vec::new();
    for (id, displays) in golden.as_object().unwrap() {
        let v = view(id);
        for (display_id, php) in displays.as_object().unwrap() {
            let Some(m) = calculate(&v, display_id) else {
                continue;
            };
            let mut php = php.clone();
            let mut contexts: Vec<String> = php["contexts"]
                .as_array()
                .unwrap()
                .iter()
                .map(|c| c.as_str().unwrap().to_owned())
                .collect();
            contexts.sort();
            php["contexts"] = serde_json::json!(contexts);
            if json_of(&m) != php {
                diffs.push(format!("{id}/{display_id}: {} vs PHP {php}", json_of(&m)));
            }
            calculated.push(format!("{id}/{display_id}"));
        }
    }
    assert!(diffs.is_empty(), "{diffs:#?}");
    // The frontpage view is calculated (its displays use known plugins), and
    // the content admin view (table, bulk form, exposed filters, the author
    // relationship.
    for d in [
        "promoted_content/default",
        "promoted_content/page_1",
        "promoted_content/feed_1",
        "content/default",
        "content/page_1",
    ] {
        assert!(
            calculated.iter().any(|c| c == d),
            "{d} not calculated: {calculated:?}"
        );
    }
}

#[test]
fn a_new_entity_field_adds_the_content_language() {
    let mut v = view("promoted_content");
    if let Some(Value::Array(displays)) = v.get_mut("display")
        && let Some(Value::Array(default)) = displays.get_mut("default")
        && let Some(Value::Array(options)) = default.get_mut("display_options")
    {
        let mut field = PhpArray::new();
        field.insert("id", Value::str("title"));
        field.insert("plugin_id", Value::str("field"));
        let mut fields = PhpArray::new();
        fields.insert("title", Value::Array(field));
        options.insert("fields", Value::Array(fields));
    }
    let m = calculate(&v, "feed_1").unwrap();
    assert_eq!(
        json_of(&m)["contexts"],
        serde_json::json!([
            "languages:language_content",
            "languages:language_interface",
            "user.node_grants:view",
            "user.permissions"
        ])
    );
}
