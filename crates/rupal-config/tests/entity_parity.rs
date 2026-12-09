//! Config entity parity with PHP Drupal 12.0.0-rc1 (golden fixtures from
//! `tests/fixtures/entity/generate.sh`):
//!
//! - the 27 core config entity type definitions (ids, prefixes, keys, export
//!   lists, lookup keys);
//! - `toArray()` of every config entity of the MySQL and PostgreSQL reference
//!   sites, and a save round trip into a scratch SQLite `config` table: the
//!   stored bytes equal PHP's;
//! - `ConfigDependencyManager::sortAll()` and `getDependentEntities()`.
//!
//! The save round trip uses the config schema of the Rust declarations:
//! it needs no Drupal source.

// Integration test helpers use unwrap.
#![allow(clippy::unwrap_used, clippy::panic)]

mod linked;

use base64::Engine;
use rupal_config::entity::{
    ConfigDependencyManager, ConfigEntity, ConfigEntityStorage, ConfigEntityType,
    core_config_entity_type, core_config_entity_types,
};
use rupal_config::schema::SchemaRegistry;
use rupal_config::{ConfigFactory, DatabaseStorage};
use rupal_database::{Connection, ConnectionOptions};
use rupal_php_compat::{PhpArray, Value, serialize, unserialize};
use serde_json::Value as Json;
use std::io::Read;
use std::path::Path;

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

fn b64_value(s: &Json) -> Value {
    unserialize(&b64_bytes(s)).unwrap()
}

fn pairs_json(pairs: &[(String, String)]) -> Json {
    Json::Array(
        pairs
            .iter()
            .map(|(k, v)| Json::Array(vec![Json::from(k.as_str()), Json::from(v.as_str())]))
            .collect(),
    )
}

/// One definition as the fixture writes it.
fn definition_json(t: &ConfigEntityType) -> Json {
    let export: Vec<Json> = t
        .config_export()
        .iter()
        .enumerate()
        .map(|(i, (k, v))| {
            let key = match k {
                Some(k) => Json::from(k.as_str()),
                None => Json::from(i),
            };
            Json::Array(vec![key, Json::from(v.as_str())])
        })
        .collect();
    serde_json::json!({
        "id": t.id(),
        "class": t.class(),
        "provider": t.provider(),
        "label": t.label(),
        "config_prefix_raw": t.declared_config_prefix(),
        "config_prefix": t.config_prefix().unwrap(),
        "entity_keys": pairs_json(t.keys()),
        "config_export": export,
        "properties_to_export": t.properties_to_export().map(|p| pairs_json(&p)),
        "lookup_keys": t.lookup_keys(),
        "static_cache": t.static_cache(),
    })
}

#[test]
fn core_definitions_match_php() {
    let golden = read_gz("types.json.gz");
    let golden = golden["types"].as_array().unwrap();
    let ours = core_config_entity_types();
    assert_eq!(ours.len(), 27);
    assert_eq!(golden.len(), 27);
    for (want, t) in golden.iter().zip(&ours) {
        assert_eq!(&definition_json(t), want, "{}", t.id());
    }
}

#[test]
fn site_definitions_match_core_table() {
    for site in ["site-mysql.json.gz", "site-postgres.json.gz"] {
        let golden = read_gz(site);
        let types = golden["types"].as_array().unwrap();
        assert!(types.len() >= 20, "{site}");
        for want in types {
            let id = want["id"].as_str().unwrap();
            let t = core_config_entity_type(id).unwrap();
            let mut ours = definition_json(&t);
            // hook_entity_type_alter() changes classes (layout_builder:
            // LayoutBuilderEntityViewDisplay); the rest must not change.
            if ours["class"] != want["class"] {
                println!("{site}: {id} class altered to {}", want["class"]);
                ours["class"] = want["class"].clone();
            }
            assert_eq!(&ours, want, "{site} {id}");
        }
    }
}

#[test]
fn to_array_matches_php() {
    for site in ["site-mysql.json.gz", "site-postgres.json.gz"] {
        let golden = read_gz(site);
        let mut n = 0;
        for e in golden["entities"].as_array().unwrap() {
            let t = core_config_entity_type(e["type"].as_str().unwrap()).unwrap();
            let Value::Array(stored) = b64_value(&e["stored"]) else {
                panic!("not an array");
            };
            let entity = ConfigEntity::from_values(&t, stored);
            assert_eq!(entity.id(&t).as_deref(), e["id"].as_str());
            assert_eq!(
                entity.config_dependency_name(&t).unwrap(),
                e["dependency_name"].as_str().unwrap()
            );
            let ours = serialize(&Value::Array(entity.to_array(&t).unwrap()));
            assert_eq!(
                String::from_utf8_lossy(&ours),
                String::from_utf8_lossy(&b64_bytes(&e["to_array"])),
                "{site} {}",
                e["name"]
            );
            n += 1;
        }
        println!("{site}: toArray() {n}/{n} identical");
        assert!(n > 80);
    }
}

async fn scratch_db(dir: &Path) -> Connection {
    let url = format!("sqlite://{}?mode=rwc", dir.join("config.sqlite").display());
    Connection::connect(&url, ConnectionOptions::default())
        .await
        .unwrap()
}

/// Load every config entity from a scratch SQLite copy of the site config,
/// save it with the schema cast, and compare the stored bytes with PHP's.
#[tokio::test]
async fn save_round_trip_is_byte_identical() {
    linked::assert_linked();
    for site in ["site-mysql.json.gz", "site-postgres.json.gz"] {
        let golden = read_gz(site);
        let tmp = tempfile::tempdir().unwrap();
        let conn = scratch_db(tmp.path()).await;
        let storage = DatabaseStorage::new(&conn);
        storage.ensure_table().await.unwrap();
        let mut extension = PhpArray::new();
        for row in golden["all_config"].as_array().unwrap() {
            let name = row[0].as_str().unwrap();
            let value = b64_value(&row[1]);
            // serialize(unserialize(x)) == x: the copy has PHP's bytes.
            assert_eq!(serialize(&value), b64_bytes(&row[1]), "{name}");
            if name == "core.extension"
                && let Value::Array(a) = &value
            {
                extension = a.clone();
            }
            storage.write("", name, &value).await.unwrap();
        }
        let keys = |k: &str| -> Vec<String> {
            extension
                .get(k)
                .and_then(Value::as_array)
                .map(|a| {
                    a.iter()
                        .map(|(k, _)| String::from_utf8_lossy(&k.to_php_string()).into_owned())
                        .collect()
                })
                .unwrap_or_default()
        };
        let profile = extension
            .get("profile")
            .and_then(Value::as_str)
            .map(str::to_string);
        let registry =
            SchemaRegistry::installed(profile.as_deref(), &keys("module"), &keys("theme")).unwrap();
        let factory = ConfigFactory::new(&storage).with_schema(&registry);
        let mut n = 0;
        let mut types_seen = 0;
        for t in golden["types"].as_array().unwrap() {
            let t = core_config_entity_type(t["id"].as_str().unwrap()).unwrap();
            let es = ConfigEntityStorage::new(t.clone(), &factory);
            let entities = es.load_multiple_override_free(None).await.unwrap();
            types_seen += 1;
            for entity in &entities {
                let name = entity.config_dependency_name(&t).unwrap();
                let before = storage.read_raw("", &name).await.unwrap().unwrap();
                // Reverse the top-level key order: save() must restore the
                // config_export / schema order.
                let mut items: Vec<_> = entity.values().iter().cloned().collect();
                items.reverse();
                let reversed: PhpArray = items.into_iter().collect();
                let mut entity = ConfigEntity::from_values(&t, reversed);
                let is_new = es.save(&mut entity).await.unwrap();
                assert!(!is_new);
                let after = storage.read_raw("", &name).await.unwrap().unwrap();
                assert_eq!(
                    String::from_utf8_lossy(&after),
                    String::from_utf8_lossy(&before),
                    "{site} {name}"
                );
                n += 1;
            }
        }
        let expected = golden["entities"].as_array().unwrap().len();
        assert_eq!(n, expected, "{site}");
        println!("{site}: {types_seen} types, save round trip {n}/{expected} byte-identical");
    }
}

#[tokio::test]
async fn dependency_manager_matches_php() {
    for site in ["site-mysql.json.gz", "site-postgres.json.gz"] {
        let golden = read_gz(site);
        let tmp = tempfile::tempdir().unwrap();
        let conn = scratch_db(tmp.path()).await;
        let storage = DatabaseStorage::new(&conn);
        storage.ensure_table().await.unwrap();
        for row in golden["all_config"].as_array().unwrap() {
            storage
                .write("", row[0].as_str().unwrap(), &b64_value(&row[1]))
                .await
                .unwrap();
        }
        let factory = ConfigFactory::new(&storage);
        let mut dm = ConfigDependencyManager::from_factory(&factory)
            .await
            .unwrap();
        let want: Vec<String> = golden["sort_all"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_str().unwrap().to_string())
            .collect();
        assert_eq!(dm.sort_all(), want, "{site} sortAll");
        let mut n = 0;
        for d in golden["dependents"].as_array().unwrap() {
            let (kind, name) = (d[0].as_str().unwrap(), d[1].as_str().unwrap());
            let want: Vec<String> = d[2]
                .as_array()
                .unwrap()
                .iter()
                .map(|v| v.as_str().unwrap().to_string())
                .collect();
            assert_eq!(
                dm.get_dependent_entities(kind, name),
                want,
                "{site} {kind} {name}"
            );
            n += 1;
        }
        println!(
            "{site}: sortAll {} names, getDependentEntities {n}/{n}",
            want.len()
        );
    }
}
