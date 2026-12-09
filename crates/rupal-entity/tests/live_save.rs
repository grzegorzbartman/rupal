//! Save parity: Rust runs `tests/fixtures/save/scenario.json` on a copy of
//! the scratch database on which PHP ran it, then every row of the entity
//! tables (and `taxonomy_index`, `file_usage`) is compared.
//!
//! Run `tests/fixtures/save/save_parity.sh <mysql|pgsql|sqlite>` first (as
//! root); it resets both scratch databases, runs PHP and prints the env var:
//! `RUPAL_SAVE_MYSQL`, `RUPAL_SAVE_PGSQL`, `RUPAL_SAVE_SQLITE` =
//! `<php url>|<rust url>`. Skips without them. Each run needs a fresh reset
//! (the test writes into the Rust copy).

// Test helpers unwrap fixture data.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::BTreeMap;

use rupal_database::{Args, Connection, ConnectionOptions, Value as DbValue};
use rupal_entity::entity_type::entity_type;
use rupal_entity::save::SaveContext;
use rupal_entity::sql::SqlContentEntityStorage;
use rupal_kernel::ManualTime;
use rupal_php_compat::{ArrayKey, PhpArray, Value};
use serde_json::Value as J;

fn php_value(j: &J, ids: &[i64], fids: &BTreeMap<String, i64>) -> Value {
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
                out.push(php_value(v, ids, fids));
            }
            Value::Array(out)
        }
        J::Object(o) => {
            if let Some(r) = o.get("$ref") {
                return Value::Int(ids[usize::try_from(r.as_u64().unwrap()).unwrap()]);
            }
            if let Some(uri) = o.get("$file") {
                return Value::Int(fids[uri.as_str().unwrap()]);
            }
            let mut out = PhpArray::new();
            for (k, v) in o {
                out.insert(ArrayKey::str(k), php_value(v, ids, fids));
            }
            Value::Array(out)
        }
    }
}

async fn run_scenario(conn: &Connection, scenario: &J) -> Vec<i64> {
    let time = ManualTime::new(0);
    let mut ids: Vec<i64> = Vec::new();
    let mut fids = BTreeMap::new();
    let mut args = Args::new();
    args.add(":uri", "public://rupal-parity.png");
    let fid = conn
        .fetch_field("SELECT fid FROM {file_managed} WHERE uri = :uri", &args)
        .await
        .unwrap()
        .and_then(|v| v.as_i64())
        .unwrap();
    fids.insert("public://rupal-parity.png".to_owned(), fid);
    for op in scenario["ops"].as_array().unwrap() {
        time.set(op["time"].as_i64().unwrap());
        let ctx = SaveContext {
            time: &time,
            current_user: 1,
            default_langcode: "en",
        };
        let t = entity_type(op["entity_type"].as_str().unwrap()).unwrap();
        let storage = SqlContentEntityStorage::new(conn, t).await.unwrap();
        let values: Vec<(String, Value)> = op["values"]
            .as_object()
            .unwrap()
            .iter()
            .map(|(k, v)| (k.clone(), php_value(v, &ids, &fids)))
            .collect();
        let mut entity = if op["op"] == "create" {
            storage.create(&values, &ctx).await.unwrap()
        } else {
            let target = ids[usize::try_from(op["target"].as_u64().unwrap()).unwrap()];
            let mut e = storage.load_entity(target).await.unwrap().unwrap();
            for (k, v) in &values {
                storage.set_php(&mut e, k, v);
            }
            if op["new_revision"].as_bool().unwrap_or(false) {
                e.set_new_revision(true);
            }
            e
        };
        let id = storage.save(&mut entity, &ctx).await.unwrap();
        ids.push(id);
    }
    ids
}

async fn table_rows(conn: &Connection, table: &str) -> Vec<Vec<(String, Option<String>)>> {
    let rows = conn
        .fetch_all(&format!("SELECT * FROM {{{table}}}"), &Args::new())
        .await
        .unwrap();
    let mut out: Vec<Vec<(String, Option<String>)>> = rows
        .iter()
        .map(|r| {
            let mut cols: Vec<(String, Option<String>)> = r
                .columns()
                .iter()
                .map(|(k, v)| (k.clone(), v.to_php_string()))
                .collect();
            cols.sort();
            cols
        })
        .collect();
    out.sort();
    out
}

async fn check(var: &str) {
    let Some(urls) = rupal_test_support::env(var) else {
        return;
    };
    let (php_url, rust_url) = urls.split_once('|').unwrap();
    let php = Connection::connect(php_url, ConnectionOptions::default())
        .await
        .unwrap();
    let rust = Connection::connect(rust_url, ConnectionOptions::default())
        .await
        .unwrap();
    let scenario: J = serde_json::from_str(include_str!("fixtures/save/scenario.json")).unwrap();
    let ids = run_scenario(&rust, &scenario).await;
    eprintln!("{var}: Rust ids {ids:?}");
    let mut failures = Vec::new();
    let mut rows = 0;
    let tables = scenario["tables"].as_array().unwrap();
    for t in tables {
        let t = t.as_str().unwrap();
        let a = table_rows(&php, t).await;
        let b = table_rows(&rust, t).await;
        rows += a.len();
        if a != b {
            failures.push(format!(
                "table {t}:\n  PHP:  {}\n  Rust: {}",
                serde_json::to_string(&a).unwrap(),
                serde_json::to_string(&b).unwrap()
            ));
        }
    }
    eprintln!(
        "{var}: {}/{} tables equal ({rows} PHP rows)",
        tables.len() - failures.len(),
        tables.len()
    );
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    let _ = DbValue::Null;
}

#[tokio::test]
async fn save_rows_equal_php_mysql() {
    check("RUPAL_SAVE_MYSQL").await;
}

#[tokio::test]
async fn save_rows_equal_php_pgsql() {
    check("RUPAL_SAVE_PGSQL").await;
}

#[tokio::test]
async fn save_rows_equal_php_sqlite() {
    check("RUPAL_SAVE_SQLITE").await;
}
