//! Golden SQL fixtures from PHP Drupal 12.0.0-rc1 (no database needed).
//!
//! `tests/fixtures/<driver>/fixtures.json` comes from `generate.php`. Each
//! query case is built again here with the Rust builders; the SQL text
//! (`(string) $query`), the final SQL (`preprocessStatement()`) and the
//! arguments must be equal.

// Integration test helpers may unwrap and panic.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use rupal_database::driver::{Driver, Prefix, preprocess};
use rupal_database::{Args, Value, escape_alias, escape_field, escape_like, escape_table};
use serde_json::Value as J;

fn load(dir: &str) -> J {
    let path = format!(
        "{}/tests/fixtures/{dir}/fixtures.json",
        env!("CARGO_MANIFEST_DIR")
    );
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

fn jv(v: &J) -> Value {
    match v {
        J::Null => Value::Null,
        J::Number(n) if n.is_i64() => Value::Int(n.as_i64().unwrap()),
        J::Number(n) => Value::Float(n.as_f64().unwrap()),
        J::String(s) => Value::Str(s.clone()),
        J::Bool(b) => Value::Int(i64::from(*b)),
        other => panic!("unexpected arg {other}"),
    }
}

fn json_args(v: &J) -> Vec<(String, Value)> {
    v.as_array()
        .map(|a| {
            a.iter()
                .map(|p| (p[0].as_str().unwrap().to_owned(), jv(&p[1])))
                .collect()
        })
        .unwrap_or_default()
}

fn our_args(a: &Args) -> Vec<(String, Value)> {
    a.iter().cloned().collect()
}

mod common;

use common::{Built, build};

struct Report {
    total: usize,
    passed: usize,
    failures: Vec<String>,
}

fn check_eq(r: &mut Vec<String>, case: &str, what: &str, ours: &str, php: &str) {
    if ours != php {
        r.push(format!("{case} {what}:\n  rust: {ours:?}\n  php:  {php:?}"));
    }
}

fn check_args(
    r: &mut Vec<String>,
    case: &str,
    what: &str,
    ours: &[(String, Value)],
    php: &[(String, Value)],
    exact: bool,
) {
    // The pgsql driver logs integer arguments as strings ("1").
    let text = |a: &[(String, Value)]| -> Vec<(String, Option<String>)> {
        a.iter()
            .map(|(n, v)| (n.clone(), v.to_php_string()))
            .collect()
    };
    let ok = if exact && what != "args" {
        text(ours) == text(php)
    } else if exact {
        ours == php
    } else {
        php.iter().all(|p| ours.contains(p))
    };
    if !ok {
        r.push(format!("{case} {what}:\n  rust: {ours:?}\n  php:  {php:?}"));
    }
}

fn run(dir: &str, driver: Driver) -> Report {
    let fx = load(dir);
    let mut rep = Report {
        total: 0,
        passed: 0,
        failures: Vec::new(),
    };
    for case in fx["queries"].as_array().unwrap() {
        let name = case["name"].as_str().unwrap();
        let prefixed = name.ends_with("_prefixed") || name.ends_with("_prefixed_join");
        let prefix = Prefix::new(driver, if prefixed { "pfx_" } else { "" });
        let Some(built) = build(driver, name) else {
            rep.failures.push(format!("{name}: no Rust case"));
            rep.total += 1;
            continue;
        };
        let mut f = Vec::new();
        let php_raw = case["raw"].as_str();
        let php_sql = case["sql"].as_str();
        let exec = case["executed"].as_array().cloned().unwrap_or_default();
        // Executed statements with arguments (PDO bound by execute()); the
        // pgsql driver binds with bindParam(), so its log has no arguments.
        let exec_args = |i: usize| -> Option<Vec<(String, Value)>> {
            let e = exec.get(i)?;
            let a = json_args(&e["args"]);
            if a.is_empty() && driver == Driver::PgSql {
                None
            } else {
                Some(a)
            }
        };
        match built {
            Built::Select(q) => {
                let (sql, a) = q.to_sql().unwrap();
                check_eq(&mut f, name, "raw", &sql, php_raw.unwrap());
                check_eq(
                    &mut f,
                    name,
                    "sql",
                    &preprocess(&prefix, &sql).unwrap(),
                    php_sql.unwrap(),
                );
                check_args(
                    &mut f,
                    name,
                    "args",
                    &our_args(&a),
                    &json_args(&case["args"]),
                    true,
                );
                let tags: Vec<String> = case["tags"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|t| t.as_str().unwrap().to_owned())
                    .collect();
                let ours: Vec<String> = ["rupal_tag", "node_access", "entity_query"]
                    .iter()
                    .filter(|t| q.has_tag(t))
                    .map(|t| (*t).to_owned())
                    .collect();
                if tags != ours {
                    f.push(format!("{name} tags: {ours:?} vs {tags:?}"));
                }
            }
            Built::Insert(q) => {
                let s = q.to_sql().unwrap();
                check_eq(&mut f, name, "raw", &s.sql, php_raw.unwrap());
                check_eq(
                    &mut f,
                    name,
                    "sql",
                    &preprocess(&prefix, &s.sql).unwrap(),
                    php_sql.unwrap(),
                );
                for (i, a) in s.args.iter().enumerate() {
                    if let Some(php) = exec_args(i) {
                        check_args(&mut f, name, "exec args", &our_args(a), &php, true);
                    }
                }
            }
            Built::Update(q) => {
                let (sql, a) = q.to_sql().unwrap();
                check_eq(&mut f, name, "raw", &sql, php_raw.unwrap());
                check_eq(
                    &mut f,
                    name,
                    "sql",
                    &preprocess(&prefix, &sql).unwrap(),
                    php_sql.unwrap(),
                );
                if case.get("args").is_some() {
                    check_args(
                        &mut f,
                        name,
                        "args",
                        &our_args(&a),
                        &json_args(&case["args"]),
                        false,
                    );
                }
                if let Some(php) = exec_args(0) {
                    check_args(&mut f, name, "exec args", &our_args(&a), &php, true);
                }
            }
            Built::Delete(q) => {
                let (sql, a) = q.to_sql().unwrap();
                check_eq(&mut f, name, "raw", &sql, php_raw.unwrap());
                check_eq(
                    &mut f,
                    name,
                    "sql",
                    &preprocess(&prefix, &sql).unwrap(),
                    php_sql.unwrap(),
                );
                if let Some(php) = exec_args(0) {
                    check_args(&mut f, name, "exec args", &our_args(&a), &php, true);
                }
            }
            Built::Truncate(q) => {
                let sql = q.to_sql(false);
                check_eq(&mut f, name, "raw", &sql, php_raw.unwrap());
                check_eq(
                    &mut f,
                    name,
                    "sql",
                    &preprocess(&prefix, &sql).unwrap(),
                    php_sql.unwrap(),
                );
            }
            Built::Upsert(q) => {
                let (sql, a) = q.to_sql().unwrap();
                check_eq(&mut f, name, "raw", &sql, php_raw.unwrap());
                check_eq(
                    &mut f,
                    name,
                    "sql",
                    &preprocess(&prefix, &sql).unwrap(),
                    php_sql.unwrap(),
                );
                if let Some(php) = exec_args(0) {
                    check_args(&mut f, name, "exec args", &our_args(&a), &php, true);
                }
            }
            Built::Merge(q) => {
                // pgsql: native MERGE unless a serial field is in the insert
                // fields (rupal_test_node.nid); others: SELECT, then INSERT or UPDATE.
                let serial = name == "merge_expression";
                if driver == Driver::PgSql && q.is_native() && !serial {
                    let (sql, _) = q.native_sql().unwrap();
                    check_eq(&mut f, name, "raw", &sql, php_raw.unwrap());
                    check_eq(
                        &mut f,
                        name,
                        "sql",
                        &preprocess(&prefix, &sql).unwrap(),
                        php_sql.unwrap(),
                    );
                } else {
                    let (ssql, sargs) = q.select_query().unwrap().to_sql().unwrap();
                    let e0 = exec[0]["sql"].as_str().unwrap();
                    check_eq(
                        &mut f,
                        name,
                        "select",
                        &preprocess(&prefix, &ssql).unwrap(),
                        e0,
                    );
                    if let Some(php) = exec_args(0) {
                        check_args(&mut f, name, "select args", &our_args(&sargs), &php, true);
                    }
                    let e1 = exec[1]["sql"].as_str().unwrap();
                    let (sql2, a2) = if e1.starts_with("INSERT") {
                        let s = q.insert_query().to_sql().unwrap();
                        (s.sql, s.args.into_iter().next().unwrap())
                    } else {
                        q.update_query().unwrap().to_sql().unwrap()
                    };
                    check_eq(
                        &mut f,
                        name,
                        "statement 2",
                        &preprocess(&prefix, &sql2).unwrap(),
                        e1,
                    );
                    if let Some(php) = exec_args(1) {
                        check_args(&mut f, name, "statement 2 args", &our_args(&a2), &php, true);
                    }
                }
            }
        }
        rep.total += 1;
        if f.is_empty() {
            rep.passed += 1;
        } else {
            rep.failures.extend(f);
        }
    }
    rep
}

fn assert_driver(dir: &str, driver: Driver) {
    let r = run(dir, driver);
    println!("{dir}: {}/{} query fixtures pass", r.passed, r.total);
    assert!(
        r.failures.is_empty(),
        "{dir}: {} failures:\n{}",
        r.failures.len(),
        r.failures.join("\n")
    );
}

#[test]
fn mysql_query_fixtures() {
    assert_driver("mysql", Driver::MySql);
}

#[test]
fn mariadb_query_fixtures() {
    assert_driver("mariadb", Driver::MySql);
}

#[test]
fn pgsql_query_fixtures() {
    assert_driver("pgsql", Driver::PgSql);
}

#[test]
fn sqlite_query_fixtures() {
    assert_driver("sqlite", Driver::Sqlite);
}

#[test]
fn escape_and_prefix_fixtures() {
    for (dir, driver) in [
        ("mysql", Driver::MySql),
        ("pgsql", Driver::PgSql),
        ("sqlite", Driver::Sqlite),
    ] {
        let fx = load(dir);
        for e in fx["escape"].as_array().unwrap() {
            let input = e["input"].as_str().unwrap();
            assert_eq!(
                escape_table(input),
                e["escapeTable"].as_str().unwrap(),
                "{dir} table {input}"
            );
            assert_eq!(
                escape_field(input),
                e["escapeField"].as_str().unwrap(),
                "{dir} field {input}"
            );
            assert_eq!(
                escape_alias(input),
                e["escapeAlias"].as_str().unwrap(),
                "{dir} alias {input}"
            );
        }
        for e in fx["like"].as_array().unwrap() {
            assert_eq!(
                escape_like(e["input"].as_str().unwrap()),
                e["escaped"].as_str().unwrap()
            );
        }
        let p = &fx["prefix_tables"];
        let sql = "SELECT * FROM {node} n JOIN {users} u";
        assert_eq!(
            Prefix::new(driver, "").prefix_tables(sql),
            p["plain"].as_str().unwrap()
        );
        assert_eq!(
            Prefix::new(driver, "pfx_").prefix_tables(sql),
            p["prefixed"].as_str().unwrap()
        );
        assert_eq!(
            rupal_database::driver::quote_identifiers("SELECT [a].[b] FROM [c]"),
            p["quote_identifiers"].as_str().unwrap()
        );
    }
}
