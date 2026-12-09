//! Entity query parity: the 60 queries of
//! `tests/fixtures/save/query_cases.json` give the same IDs (in the same
//! order when sorted) or counts as PHP `\Drupal::entityQuery()->accessCheck(FALSE)`.
//! Read-only.
//!
//! Databases: the PHP scratch sites after the save scenario (the PHP side of
//! `RUPAL_SAVE_MYSQL` / `RUPAL_SAVE_PGSQL` / `RUPAL_SAVE_SQLITE`, see
//! `live_save.rs`; golden `query.<driver>.json`) and the MySQL reference site
//! (`RUPAL_REF_MYSQL_URL`; golden `query.reference-mysql.json`).

// Test helpers unwrap fixture data.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use rupal_database::{Connection, ConnectionOptions, Driver};
use rupal_entity::entity_type::entity_type;
use rupal_entity::query::{ConditionGroup, EntityQuery, QueryResult, query_value};
use rupal_entity::sql::SqlContentEntityStorage;
use rupal_php_compat::{PhpArray, Value};
use serde_json::{Value as J, json};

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
        J::Object(_) => panic!("object value"),
    }
}

fn apply(group: &mut ConditionGroup, conditions: &[J]) {
    for c in conditions {
        if let Some(sub) = c.get("or").or_else(|| c.get("and")) {
            let mut g = if c.get("or").is_some() {
                ConditionGroup::or()
            } else {
                ConditionGroup::and()
            };
            apply(&mut g, sub.as_array().unwrap());
            group.group(g);
        } else if let Some(f) = c.get("exists") {
            group.exists(f.as_str().unwrap());
        } else if let Some(f) = c.get("notExists") {
            group.not_exists(f.as_str().unwrap());
        } else {
            let a = c.as_array().unwrap();
            group.condition(
                a[0].as_str().unwrap(),
                query_value(&php_value(&a[1])),
                a.get(2).and_then(J::as_str).unwrap_or(""),
            );
        }
    }
}

async fn check(url: &str, golden: &str, label: &str) {
    let conn = Connection::connect(url, ConnectionOptions::default())
        .await
        .unwrap();
    let cases: J = serde_json::from_str(include_str!("fixtures/save/query_cases.json")).unwrap();
    let golden: J = serde_json::from_str(golden).unwrap();
    let mut failures = Vec::new();
    let total = cases["cases"].as_array().unwrap().len();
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
        let mut q = EntityQuery::new();
        q.access_check(false);
        let mut group = ConditionGroup::and();
        apply(&mut group, case["conditions"].as_array().unwrap());
        q.group(group);
        for s in case["sort"].as_array().unwrap() {
            q.sort(s[0].as_str().unwrap(), s[1].as_str().unwrap());
        }
        if let Some(r) = case["range"].as_array() {
            q.range(r[0].as_u64().unwrap(), r[1].as_u64().unwrap());
        }
        if case["count"].as_bool().unwrap_or(false) {
            q.count();
        }
        // Without a sort the row order is the database's plan. On MySQL
        // rupal-database sends PHP's statement text (emulated prepares), so the order is compared there too.
        let unordered =
            case["sort"].as_array().unwrap().is_empty() && conn.driver() != Driver::MySql;
        let rust = match q.execute(&storage).await {
            Ok(QueryResult::Count(n)) => json!({"count": n}),
            Ok(QueryResult::Ids(mut ids)) => {
                if unordered {
                    ids.sort_unstable();
                }
                json!({"ids": ids})
            }
            Err(e) => json!({"error": e.to_string()}),
        };
        let expected = if let Some(n) = php.get("count") {
            json!({"count": n})
        } else if let Some(ids) = php.get("ids") {
            let mut ids: Vec<i64> = ids
                .as_array()
                .unwrap()
                .iter()
                .map(|v| v.as_i64().unwrap())
                .collect();
            if unordered {
                ids.sort_unstable();
            }
            json!({"ids": ids})
        } else {
            // Without the exception class: `QueryException: 'body' not found`.
            let e = php["error"].as_str().unwrap();
            json!({"error": e.split_once(": ").map_or(e, |(_, m)| m)})
        };
        if rust != expected {
            let sql = q
                .build(&storage)
                .ok()
                .and_then(|s| s.to_sql().ok())
                .map(|(s, _)| s);
            failures.push(format!(
                "{name}:\n  PHP:  {expected}\n  Rust: {rust}\n  SQL:  {sql:?}"
            ));
        }
    }
    eprintln!("{label}: {}/{total} queries equal", total - failures.len());
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

async fn scratch(var: &str, golden: &str) {
    let Some(urls) = rupal_test_support::env(var) else {
        return;
    };
    let (php_url, _) = urls.split_once('|').unwrap();
    check(php_url, golden, var).await;
}

#[tokio::test]
async fn queries_equal_php_scratch_mysql() {
    scratch(
        "RUPAL_SAVE_MYSQL",
        include_str!("fixtures/save/query.mysql.json"),
    )
    .await;
}

#[tokio::test]
async fn queries_equal_php_scratch_pgsql() {
    scratch(
        "RUPAL_SAVE_PGSQL",
        include_str!("fixtures/save/query.pgsql.json"),
    )
    .await;
}

#[tokio::test]
async fn queries_equal_php_scratch_sqlite() {
    scratch(
        "RUPAL_SAVE_SQLITE",
        include_str!("fixtures/save/query.sqlite.json"),
    )
    .await;
}

#[tokio::test]
async fn queries_equal_php_reference_pgsql() {
    let Some(url) = rupal_test_support::env("RUPAL_REF_PGSQL_URL") else {
        return;
    };
    check(
        &url,
        include_str!("fixtures/save/query.reference-pgsql.json"),
        "RUPAL_REF_PGSQL_URL",
    )
    .await;
}

#[tokio::test]
async fn queries_equal_php_reference_mysql() {
    let Some(url) = rupal_test_support::env("RUPAL_REF_MYSQL_URL") else {
        return;
    };
    check(
        &url,
        include_str!("fixtures/save/query.reference-mysql.json"),
        "RUPAL_REF_MYSQL_URL",
    )
    .await;
}
