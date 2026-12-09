//! The runtime tables have the PHP schema: `createTableSql()` of PHP Drupal
//! 12.0.0-rc1 (fixtures made by `tests/fixtures/generate.sh`) is equal to the
//! DDL of the Rust specs on MySQL, MariaDB, PostgreSQL and SQLite, with the
//! table prefix `rupal_test_`. No database needed.

// Integration test helpers may unwrap and panic.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use rupal_database::driver::{Driver, Prefix, preprocess};
use rupal_database::schema::{TableSpec, create_table_sql};
use serde_json::Value as J;

pub fn load(dir: &str) -> J {
    let path = format!(
        "{}/tests/fixtures/{dir}/runtime.json",
        env!("CARGO_MANIFEST_DIR")
    );
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

fn rust_specs() -> Vec<(&'static str, TableSpec)> {
    vec![
        (
            "cache_rupal",
            rupal_cache::DatabaseBackend::schema_definition(),
        ),
        (
            "cachetags",
            rupal_cache::DatabaseCacheTagsChecksum::schema_definition(),
        ),
        ("key_value", rupal_keyvalue::schema::key_value()),
        (
            "key_value_expire",
            rupal_keyvalue::schema::key_value_expire(),
        ),
        ("semaphore", rupal_keyvalue::schema::semaphore()),
        ("queue", rupal_keyvalue::schema::queue()),
        ("flood", rupal_keyvalue::schema::flood()),
        ("watchdog", rupal_logger::watchdog_schema()),
    ]
}

fn strings(v: &J) -> Vec<String> {
    v.as_array()
        .unwrap()
        .iter()
        .map(|s| s.as_str().unwrap().to_owned())
        .collect()
}

#[test]
fn runtime_tables_have_the_php_schema() {
    let mut passed = 0;
    for (dir, driver) in [
        ("mysql", Driver::MySql),
        ("mariadb", Driver::MySql),
        ("pgsql", Driver::PgSql),
        ("sqlite", Driver::Sqlite),
    ] {
        let fx = load(dir);
        let prefix = Prefix::new(driver, "rupal_test_");
        let tables = fx["tables"].as_object().unwrap();
        assert_eq!(tables.len(), rust_specs().len(), "{dir}: table count");
        for (name, spec) in rust_specs() {
            let case = &tables[name];
            let raw = create_table_sql(driver, &prefix, name, &spec).unwrap();
            assert_eq!(raw, strings(&case["statements"]), "{dir} {name} raw DDL");
            let sql: Vec<String> = raw
                .iter()
                .map(|s| preprocess(&prefix, s).unwrap())
                .collect();
            assert_eq!(sql, strings(&case["statements_sql"]), "{dir} {name} DDL");
            passed += 1;
        }
    }
    println!("runtime table DDL: {passed}/32 equal to PHP");
    assert_eq!(passed, 32);
}
