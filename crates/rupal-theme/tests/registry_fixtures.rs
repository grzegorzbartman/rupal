//! The theme registry built in Rust from the `hook_theme()` data equals
//! PHP `theme.registry->get()` for default_admin and stark
//! (`tests/fixtures/registry.json`).

// Test helpers outside #[test] functions are not covered by clippy.toml allow-*-in-tests.
#![allow(clippy::unwrap_used)]
#![cfg_attr(not(feature = "drupal-themes"), allow(dead_code))]

mod common;

use rupal_php_compat::{ArrayKey, Value};

fn key_name(k: &ArrayKey) -> String {
    String::from_utf8_lossy(&k.to_php_string()).into_owned()
}

fn compare(theme: &str) -> (usize, Vec<String>) {
    let data = common::load("registry.json");
    let php = common::array(&data["themes"][theme]["registry"]);
    let rust = common::build_registry(theme);
    let rust = rust.to_php();
    let mut failures = Vec::new();
    let php_keys: Vec<String> = php.iter().map(|(k, _)| key_name(k)).collect();
    let rust_keys: Vec<String> = rust.iter().map(|(k, _)| key_name(k)).collect();
    if php_keys != rust_keys {
        let missing: Vec<_> = php_keys.iter().filter(|k| !rust_keys.contains(k)).collect();
        let extra: Vec<_> = rust_keys.iter().filter(|k| !php_keys.contains(k)).collect();
        failures.push(format!(
            "key order/set differs: missing {missing:?}, extra {extra:?}"
        ));
    }
    let mut same = 0;
    for (k, v) in php.iter() {
        let name = key_name(k);
        let r = rust.get(k.clone());
        if r == Some(v) {
            same += 1;
        } else {
            failures.push(format!(
                "{name}:\n  php  {}\n  rust {}",
                rupal_render::php_json::value_to_json(v),
                rupal_render::php_json::value_to_json(r.unwrap_or(&Value::Null))
            ));
        }
    }
    (same, failures)
}

#[test]
#[cfg(feature = "drupal-themes")]
fn registry_matches_php() {
    let mut all = Vec::new();
    for theme in ["default_admin", "stark"] {
        let (same, failures) = compare(theme);
        let total =
            common::array(&common::load("registry.json")["themes"][theme]["registry"]).len();
        println!("{theme}: {same}/{total} registry entries identical");
        for f in failures.iter().take(10) {
            println!("  {f}");
        }
        all.extend(failures);
    }
    assert!(all.is_empty(), "{} differences", all.len());
}

/// Template discovery on the copied default_admin templates finds the same
/// files as PHP `scanDirectory()` (as a set: the order is the file system's).
#[test]
#[cfg(feature = "drupal-themes")]
fn template_discovery_finds_the_copied_files() {
    let root = common::fixtures().join("drupal");
    let found = rupal_theme::discover_templates(&root, "core/themes/default_admin");
    let data = common::load("registry.json");
    let php: Vec<String> = data["themes"]["default_admin"]["templates"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["uri"].as_str().unwrap().to_owned())
        .collect();
    assert!(!found.is_empty());
    for t in &found {
        assert!(php.contains(&t.uri), "{} not found by PHP", t.uri);
    }
}
