//! Config override parity with PHP Drupal 12.0.0-rc1
//! (`tests/fixtures/entity/overrides.json.gz`, see `generate.php` mode
//! `overrides`): `ConfigFactory::get()` / `getEditable()` with module
//! overrides (two priorities), the `language.fr` collection override and
//! `$config` settings overrides, and `\Drupal::config('system.site')` of the
//! reference site with a temporary `$config` override.

// Integration test helpers use unwrap.
#![allow(clippy::unwrap_used, clippy::panic)]

use base64::Engine;
use rupal_config::{
    ConfigFactory, DatabaseStorage, LanguageConfigOverride, SettingsOverrides, StaticOverride,
};
use rupal_database::{Connection, ConnectionOptions};
use rupal_php_compat::{PhpArray, Value, read_settings_php, serialize, unserialize};
use serde_json::Value as Json;
use std::io::Read;
use std::path::Path;
use std::sync::Arc;

fn read_gz(name: &str) -> Json {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/entity")
        .join(name);
    let mut s = String::new();
    flate2::read::GzDecoder::new(std::fs::File::open(path).unwrap())
        .read_to_string(&mut s)
        .unwrap();
    serde_json::from_str(&s).unwrap()
}

fn b64_bytes(s: &Json) -> Vec<u8> {
    base64::engine::general_purpose::STANDARD
        .decode(s.as_str().unwrap())
        .unwrap()
}

fn b64_array(s: &Json) -> PhpArray {
    match unserialize(&b64_bytes(s)).unwrap() {
        Value::Array(a) => a,
        other => panic!("not an array: {other:?}"),
    }
}

fn ser(v: Option<&Value>) -> String {
    String::from_utf8_lossy(&serialize(v.unwrap_or(&Value::Null))).into_owned()
}

fn want(s: &Json) -> String {
    String::from_utf8_lossy(&b64_bytes(s)).into_owned()
}

async fn scratch(dir: &Path) -> Connection {
    let url = format!("sqlite://{}?mode=rwc", dir.join("config.sqlite").display());
    Connection::connect(&url, ConnectionOptions::default())
        .await
        .unwrap()
}

#[tokio::test]
async fn config_factory_overrides_match_php() {
    let golden = read_gz("overrides.json.gz");
    let input = &golden["input"];
    let tmp = tempfile::tempdir().unwrap();
    let conn = scratch(tmp.path()).await;
    let storage = DatabaseStorage::new(&conn);
    storage.ensure_table().await.unwrap();
    for (name, data) in b64_array(&input["base"]).iter() {
        let name = String::from_utf8_lossy(&name.to_php_string()).into_owned();
        storage.write("", &name, data).await.unwrap();
    }
    for (name, data) in b64_array(&input["language_fr"]).iter() {
        let name = String::from_utf8_lossy(&name.to_php_string()).into_owned();
        storage.write("language.fr", &name, data).await.unwrap();
    }
    let high = Arc::new(StaticOverride(b64_array(&input["module_high"])));
    let low = Arc::new(StaticOverride(b64_array(&input["module_low"])));
    let language = Arc::new(LanguageConfigOverride {
        langcode: Some("fr".to_string()),
    });
    let settings = SettingsOverrides(b64_array(&input["settings"]));

    let factory_for = |variant: &str| {
        let mut f = ConfigFactory::new(&storage);
        match variant {
            "none" => {}
            "settings" => f = f.with_settings_overrides(settings.clone()),
            "modules" => {
                // Added in the other order: the priority decides.
                f.add_override(0, low.clone());
                f.add_override(10, high.clone());
            }
            "language" => f.add_override(-254, language.clone()),
            "all" => {
                f.add_override(-254, language.clone());
                f.add_override(0, low.clone());
                f.add_override(10, high.clone());
                f = f.with_settings_overrides(settings.clone());
            }
            other => panic!("variant {other}"),
        }
        f
    };

    let mut checked = 0;
    for case in golden["cases"].as_array().unwrap() {
        let variant = case["variant"].as_str().unwrap();
        let factory = factory_for(variant);
        if let Some(list) = case.get("load_multiple") {
            let mut want: Vec<String> = list
                .as_array()
                .unwrap()
                .iter()
                .map(|v| v.as_str().unwrap().to_string())
                .collect();
            let names = [
                "system.missing",
                "rupal.test",
                "node.settings",
                "system.performance",
                "system.site",
            ]
            .map(str::to_string);
            let mut got: Vec<String> = factory
                .load_multiple(&names)
                .await
                .unwrap()
                .iter()
                .map(|c| c.name().to_string())
                .collect();
            // PHP: storage order; Rust: name order.
            want.sort();
            got.sort();
            assert_eq!(got, want, "{variant} loadMultiple");
            continue;
        }
        let name = case["config"].as_str().unwrap();
        let c = factory.get(name).await.unwrap();
        let e = factory.get_editable(name).await.unwrap();
        let at = format!("{variant} {name}");
        assert_eq!(c.is_new(), case["is_new"].as_bool().unwrap(), "{at}");
        assert_eq!(
            ser(Some(&Value::Array(c.raw_data().clone()))),
            want(&case["raw"]),
            "{at} raw"
        );
        assert_eq!(
            ser(c.get_original("", false).as_ref()),
            want(&case["original_no_overrides"]),
            "{at}"
        );
        assert_eq!(
            ser(c.get_original("", true).as_ref()),
            want(&case["original"]),
            "{at}"
        );
        assert_eq!(
            c.has_overrides(""),
            case["has_overrides"].as_bool().unwrap(),
            "{at}"
        );
        assert_eq!(
            ser(Some(&Value::Array(e.data().clone()))),
            want(&case["editable_get"]),
            "{at} editable"
        );
        assert_eq!(e.is_new(), case["editable_is_new"].as_bool().unwrap());
        for pair in case["get"].as_array().unwrap() {
            let key = pair[0].as_str().unwrap();
            assert_eq!(ser(c.get(key)), want(&pair[1]), "{at} get({key:?})");
            checked += 1;
        }
        for pair in case["has_overrides_key"].as_array().unwrap() {
            let key = pair[0].as_str().unwrap();
            assert_eq!(
                c.has_overrides(key),
                pair[1].as_bool().unwrap(),
                "{at} hasOverrides({key:?})"
            );
            checked += 1;
        }
    }
    println!("{checked} get()/hasOverrides() checks identical");
    assert!(checked > 100);
}

/// `\Drupal::config('system.site')->get()` with `$config` in settings.php.
#[tokio::test]
async fn settings_php_override_of_system_site() {
    let golden = read_gz("overrides.json.gz");
    let site = &golden["site"];
    let php = read_settings_php(
        "<?php\n$settings['hash_salt'] = 'x';\n\
         $config['system.site']['name'] = 'Rupal override';\n\
         $config['system.site']['page']['front'] = '/override-front';\n",
    );
    let tmp = tempfile::tempdir().unwrap();
    let conn = scratch(tmp.path()).await;
    let storage = DatabaseStorage::new(&conn);
    storage.ensure_table().await.unwrap();
    storage
        .write("", "system.site", &Value::Array(b64_array(&site["stored"])))
        .await
        .unwrap();
    let factory = ConfigFactory::new(&storage)
        .with_settings_overrides(SettingsOverrides::from_settings_php(&php));
    let c = factory.get("system.site").await.unwrap();
    assert_eq!(
        ser(Some(&Value::Array(c.data().clone()))),
        want(&site["get"])
    );
    assert_eq!(
        c.get("name").and_then(Value::as_str),
        Some("Rupal override")
    );
    let e = factory.get_editable("system.site").await.unwrap();
    assert_eq!(
        ser(Some(&Value::Array(e.data().clone()))),
        want(&site["editable"])
    );
}

#[tokio::test]
async fn editable_config_set_save_delete() {
    let tmp = tempfile::tempdir().unwrap();
    let conn = scratch(tmp.path()).await;
    let storage = DatabaseStorage::new(&conn);
    storage.ensure_table().await.unwrap();
    let factory = ConfigFactory::new(&storage);
    let mut c = factory.get_editable("rupal.test").await.unwrap();
    assert!(c.is_new());
    c.set("a.b", Value::str("x")).unwrap();
    c.set("1", Value::Int(1)).unwrap();
    assert!(c.set("a.b.c", Value::Int(2)).is_err());
    c.save().await.unwrap();
    assert!(!c.is_new());
    let read = factory.get("rupal.test").await.unwrap();
    assert_eq!(read.get("a.b").and_then(Value::as_str), Some("x"));
    assert_eq!(read.get("1").and_then(Value::as_int), Some(1));
    // Keys with a dot cannot be saved without a schema.
    let mut bad = factory.get_editable("rupal.bad").await.unwrap();
    let mut inner = PhpArray::new();
    inner.insert("x.y", Value::Int(1));
    bad.set("k", Value::Array(inner)).unwrap();
    assert!(bad.save().await.is_err());
    assert!(
        factory
            .get_editable("nodot")
            .await
            .unwrap()
            .save()
            .await
            .is_err()
    );
    c.delete().await.unwrap();
    assert!(factory.get("rupal.test").await.unwrap().is_new());
}

rupal_hook::module!("rupal_config_test");

/// A module registers its override with the `config_factory_overrides` hook.
#[rupal_hook::hook(rupal_config::ConfigFactoryOverrides)]
fn config_factory_overrides(collector: &mut rupal_config::OverrideCollector) {
    let mut site = PhpArray::new();
    site.insert("name", Value::str("Hook name"));
    let mut all = PhpArray::new();
    all.insert("system.site", Value::Array(site));
    collector.add(5, Arc::new(StaticOverride(all)));
}

#[tokio::test]
async fn hook_registered_override() {
    let tmp = tempfile::tempdir().unwrap();
    let conn = scratch(tmp.path()).await;
    let storage = DatabaseStorage::new(&conn);
    storage.ensure_table().await.unwrap();
    let mut data = PhpArray::new();
    data.insert("name", Value::str("Stored"));
    storage
        .write("", "system.site", &Value::Array(data))
        .await
        .unwrap();
    let hooks = rupal_hook::HookRegistry::build(&[__RUPAL_MODULE]).unwrap();
    let factory = ConfigFactory::new(&storage).with_hook_overrides(&hooks);
    let c = factory.get("system.site").await.unwrap();
    assert_eq!(c.get("name").and_then(Value::as_str), Some("Hook name"));
    let e = factory.get_editable("system.site").await.unwrap();
    assert_eq!(e.get("name").and_then(Value::as_str), Some("Stored"));
    // Without the module, no override.
    let none = rupal_hook::HookRegistry::build(&[]).unwrap();
    let factory = ConfigFactory::new(&storage).with_hook_overrides(&none);
    let c = factory.get("system.site").await.unwrap();
    assert_eq!(c.get("name").and_then(Value::as_str), Some("Stored"));
}
