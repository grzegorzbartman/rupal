//! Entity validation parity: `$entity->validate()` of 74 node, user and term
//! cases (`tests/fixtures/save/validation_cases.json`) on the PHP scratch
//! database after the save scenario, compared with PHP
//! (`validation.mysql.json`, made by `save_parity.sh mysql`). Read-only.
//!
//! Uses the PHP side of `RUPAL_SAVE_MYSQL` / `RUPAL_SAVE_PGSQL` /
//! `RUPAL_SAVE_SQLITE` (see `live_save.rs`); skips without them.

// Test helpers unwrap fixture data.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use rupal_database::{Connection, ConnectionOptions};
use rupal_entity::entity_type::entity_type;
use rupal_entity::save::SaveContext;
use rupal_entity::sql::SqlContentEntityStorage;
use rupal_entity::validation::{EntityValidationEnvironment, validate_entity};
use rupal_kernel::ManualTime;
use rupal_php_compat::{ArrayKey, PhpArray, Value};
use serde_json::Value as J;

fn php_value(j: &J) -> Value {
    match j {
        J::Null => Value::Null,
        J::Bool(b) => Value::Bool(*b),
        J::Number(n) => n
            .as_i64()
            .map_or_else(|| Value::Float(n.as_f64().unwrap()), Value::Int),
        J::String(s) => Value::str(s),
        J::Array(a) => {
            let mut out = PhpArray::new();
            for v in a {
                out.push(php_value(v));
            }
            Value::Array(out)
        }
        J::Object(o) => {
            let mut out = PhpArray::new();
            for (k, v) in o {
                out.insert(ArrayKey::str(k), php_value(v));
            }
            Value::Array(out)
        }
    }
}

async fn check(var: &str) {
    let Some(urls) = rupal_test_support::env(var) else {
        return;
    };
    let (php_url, _) = urls.split_once('|').unwrap();
    let conn = Connection::connect(php_url, ConnectionOptions::default())
        .await
        .unwrap();
    let cases: J =
        serde_json::from_str(include_str!("fixtures/save/validation_cases.json")).unwrap();
    let golden: J =
        serde_json::from_str(include_str!("fixtures/save/validation.mysql.json")).unwrap();
    let time = ManualTime::new(1_767_225_700);
    let ctx = SaveContext {
        time: &time,
        current_user: 1,
        default_langcode: "en",
    };
    let mut failures = Vec::new();
    let mut unsupported = std::collections::BTreeSet::new();
    let total = cases["cases"].as_array().unwrap().len();
    let mut violations = 0;
    for (case, php) in cases["cases"]
        .as_array()
        .unwrap()
        .iter()
        .zip(golden.as_array().unwrap())
    {
        let name = case["name"].as_str().unwrap();
        assert_eq!(name, php["name"].as_str().unwrap());
        let t = entity_type(case["entity_type"].as_str().unwrap()).unwrap();
        let storage = SqlContentEntityStorage::new(&conn, t).await.unwrap();
        let values: Vec<(String, Value)> = case["values"]
            .as_object()
            .unwrap()
            .iter()
            .map(|(k, v)| (k.clone(), php_value(v)))
            .collect();
        let entity = if let Some(id) = case["load"].as_i64() {
            let mut e = storage.load_entity(id).await.unwrap().unwrap();
            for (k, v) in &values {
                storage.set_php(&mut e, k, v);
            }
            e
        } else {
            storage.create(&values, &ctx).await.unwrap()
        };
        let env = EntityValidationEnvironment::prepare(&storage, &entity, 1, "en")
            .await
            .unwrap();
        let rust: J = match validate_entity(&storage, &entity, &env).await.unwrap() {
            Ok(report) => {
                unsupported.extend(report.unsupported.iter().cloned());
                J::Array(
                    report
                        .violations
                        .iter()
                        .map(|v| serde_json::json!([v.property_path, v.message]))
                        .collect(),
                )
            }
            Err(e) => serde_json::json!({"error": e.0}),
        };
        let expected = if php["error"].is_null() {
            php["violations"].clone()
        } else {
            // The PHP message lists every data type plugin ID after this.
            let e = php["error"].as_str().unwrap();
            serde_json::json!({"error": e.split(" Valid plugin IDs").next().unwrap()})
        };
        violations += expected.as_array().map_or(0, Vec::len);
        if rust != expected {
            failures.push(format!("{name}:\n  PHP:  {expected}\n  Rust: {rust}"));
        }
    }
    eprintln!(
        "{var}: {}/{total} cases equal ({violations} PHP violations); unsupported: {unsupported:?}",
        total - failures.len()
    );
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[tokio::test]
async fn validation_equals_php_mysql() {
    check("RUPAL_SAVE_MYSQL").await;
}

#[tokio::test]
async fn validation_equals_php_pgsql() {
    check("RUPAL_SAVE_PGSQL").await;
}

#[tokio::test]
async fn validation_equals_php_sqlite() {
    check("RUPAL_SAVE_SQLITE").await;
}
