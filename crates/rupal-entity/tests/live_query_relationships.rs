//! Entity queries through relationships (`Tables::addField()` with entity
//! reference specifiers): for each case of
//! `tests/fixtures/relationship_query/cases.json`, the SQL text, its
//! arguments and the result IDs (in order, also without a sort) equal PHP's (`golden.json`, made by
//! `golden.php` on the JSON:API scratch site). Read-only.
//!
//! Database: `RUPAL_JSONAPI_SCRATCH_URL` (the scratch site of
//! `parity/jsonapi`, `mysql://root:root@127.0.0.1:<db port>/jsonapi_scratch`).

// Test helpers unwrap fixture data.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use rupal_database::{Connection, ConnectionOptions};
use rupal_entity::entity_type::entity_type;
use rupal_entity::query::{ConditionGroup, EntityQuery, QueryResult, query_value};
use rupal_entity::sql::SqlContentEntityStorage;
use rupal_php_compat::Value;
use serde_json::{Value as J, json};

fn php_value(j: &J) -> Value {
    match j {
        J::Null => Value::Null,
        J::Bool(b) => Value::Bool(*b),
        J::Number(n) => Value::Int(n.as_i64().unwrap()),
        J::String(s) => Value::str(s),
        other => panic!("value {other}"),
    }
}

enum Item {
    Group(ConditionGroup),
    Exists(String),
    NotExists(String),
    Cond(String, Value, String),
}

fn item(c: &J) -> Item {
    if let Some(sub) = c.get("or").or_else(|| c.get("and")) {
        let mut g = if c.get("or").is_some() {
            ConditionGroup::or()
        } else {
            ConditionGroup::and()
        };
        for x in sub.as_array().unwrap() {
            match item(x) {
                Item::Group(n) => {
                    g.group(n);
                }
                Item::Exists(f) => {
                    g.exists(&f);
                }
                Item::NotExists(f) => {
                    g.not_exists(&f);
                }
                Item::Cond(f, v, op) => {
                    g.condition(&f, query_value(&v), &op);
                }
            }
        }
        Item::Group(g)
    } else if let Some(f) = c.get("exists") {
        Item::Exists(f.as_str().unwrap().to_owned())
    } else if let Some(f) = c.get("notExists") {
        Item::NotExists(f.as_str().unwrap().to_owned())
    } else {
        let a = c.as_array().unwrap();
        Item::Cond(
            a[0].as_str().unwrap().to_owned(),
            php_value(&a[1]),
            a.get(2).and_then(J::as_str).unwrap_or("").to_owned(),
        )
    }
}

fn args_json(args: &rupal_database::Args) -> J {
    let mut m = serde_json::Map::new();
    for (k, v) in args.iter() {
        m.insert(k.clone(), J::from(v.to_php_string().unwrap_or_default()));
    }
    J::Object(m)
}

#[tokio::test]
async fn relationship_queries_equal_php() {
    let Some(url) = rupal_test_support::env("RUPAL_JSONAPI_SCRATCH_URL") else {
        return;
    };
    let conn = Connection::connect(&url, ConnectionOptions::default())
        .await
        .unwrap();
    let cases: J =
        serde_json::from_str(include_str!("fixtures/relationship_query/cases.json")).unwrap();
    let golden: J =
        serde_json::from_str(include_str!("fixtures/relationship_query/golden.json")).unwrap();
    let mut failures = Vec::new();
    let mut sql_equal = 0;
    let cases = cases["cases"].as_array().unwrap();
    for (case, php) in cases.iter().zip(golden.as_array().unwrap()) {
        let name = case["name"].as_str().unwrap();
        assert_eq!(name, php["name"].as_str().unwrap());
        let t = entity_type(case["entity_type"].as_str().unwrap()).unwrap();
        let storage = SqlContentEntityStorage::new(&conn, t).await.unwrap();
        let mut q = EntityQuery::new();
        q.access_check(false);
        // Like golden.php: the conditions go to the query itself.
        for c in case["conditions"].as_array().unwrap() {
            match item(c) {
                Item::Group(g) => {
                    q.group(g);
                }
                Item::Exists(f) => {
                    q.exists(&f);
                }
                Item::NotExists(f) => {
                    q.not_exists(&f);
                }
                Item::Cond(f, v, op) => {
                    q.condition(&f, query_value(&v), &op);
                }
            }
        }
        for s in case["sort"].as_array().unwrap() {
            q.sort(s[0].as_str().unwrap(), s[1].as_str().unwrap());
        }
        if let Some(r) = case["range"].as_array() {
            q.range(r[0].as_u64().unwrap(), r[1].as_u64().unwrap());
        }
        if case["count"].as_bool().unwrap_or(false) {
            q.count();
        }
        // Without a sort the row order is MySQL's plan. rupal-database sends
        // the same statement text as PHP's emulated prepares, so the order is compared too.
        let built = match q.related_storages(&storage).await {
            Ok(related) => q.build_with(&storage, &related),
            Err(e) => Err(e),
        };
        let (rust, rust_sql) = match built {
            Err(e) => (json!({"error": e.to_string()}), None),
            Ok(select) => {
                let (sql, args) = select.to_sql().unwrap();
                let result = match q.execute(&storage).await.unwrap() {
                    QueryResult::Count(n) => json!({"count": n}),
                    QueryResult::Ids(ids) => json!({"ids": ids}),
                };
                (result, Some((sql, args_json(&args))))
            }
        };
        let expected = if let Some(n) = php.get("count") {
            json!({"count": n})
        } else if let Some(ids) = php.get("ids") {
            let ids: Vec<i64> = ids
                .as_array()
                .unwrap()
                .iter()
                .map(|v| v.as_i64().unwrap())
                .collect();
            json!({"ids": ids})
        } else {
            let e = php["error"].as_str().unwrap();
            json!({"error": e.split_once(": ").map_or(e, |(_, m)| m)})
        };
        if rust != expected {
            failures.push(format!(
                "{name}: result\n  PHP:  {expected}\n  Rust: {rust}"
            ));
        }
        if let (Some((sql, args)), Some(php_sql)) = (&rust_sql, php.get("sql")) {
            if sql == php_sql.as_str().unwrap() && *args == php["args"] {
                sql_equal += 1;
            } else {
                failures.push(format!(
                    "{name}: SQL\n  PHP:  {php_sql} {}\n  Rust: {sql:?} {args}",
                    php["args"]
                ));
            }
        } else if php.get("sql").is_some() || rust_sql.is_some() {
            failures.push(format!("{name}: SQL on one side only"));
        }
    }
    eprintln!(
        "relationship queries: {} cases, {sql_equal} with equal SQL, {} failures",
        cases.len(),
        failures.len()
    );
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
