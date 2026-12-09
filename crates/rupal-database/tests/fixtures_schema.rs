//! Golden Schema API fixtures from PHP Drupal 12.0.0-rc1 (no database needed):
//! `createTableSql()` statements per driver, with and without prefix, and
//! the DDL of `addField()` / `addIndex()`.

// Integration test helpers may unwrap and panic.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use rupal_database::driver::{Driver, Prefix, preprocess};
use rupal_database::schema::sql::{mysql_add_index_sql, pg_index_sql, sqlite_index_sql};
use rupal_database::schema::{
    ColumnType, DefaultValue, FieldSpec, KeyColumn, create_table_sql, field_sql,
};
use serde_json::Value as J;

fn load(dir: &str) -> J {
    let path = format!(
        "{}/tests/fixtures/{dir}/fixtures.json",
        env!("CARGO_MANIFEST_DIR")
    );
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

mod common;

use common::tables;

fn strings(v: &J) -> Vec<String> {
    v.as_array()
        .unwrap()
        .iter()
        .map(|s| s.as_str().unwrap().to_owned())
        .collect()
}

#[test]
fn create_table_statements_match_php() {
    let mut passed = 0;
    let mut total = 0;
    for (dir, driver) in [
        ("mysql", Driver::MySql),
        ("mariadb", Driver::MySql),
        ("pgsql", Driver::PgSql),
        ("sqlite", Driver::Sqlite),
    ] {
        let fx = load(dir);
        let none = Prefix::new(driver, "");
        let pfx = Prefix::new(driver, "pfx_");
        for (t, case) in tables().iter().zip(fx["schema"].as_array().unwrap()) {
            assert_eq!(t.name, case["table"].as_str().unwrap());
            t.validate().unwrap();
            let spec = t.to_spec();
            let raw = create_table_sql(driver, &none, &t.name, &spec).unwrap();
            assert_eq!(raw, strings(&case["statements"]), "{dir} {} raw", t.name);
            let sql: Vec<String> = raw.iter().map(|s| preprocess(&none, s).unwrap()).collect();
            assert_eq!(
                sql,
                strings(&case["statements_sql"]),
                "{dir} {} sql",
                t.name
            );
            let p: Vec<String> = create_table_sql(driver, &pfx, &t.name, &spec)
                .unwrap()
                .iter()
                .map(|s| preprocess(&pfx, s).unwrap())
                .collect();
            assert_eq!(
                p,
                strings(&case["statements_prefixed_sql"]),
                "{dir} {} prefixed",
                t.name
            );
            // The statements that PHP ran are the same text.
            let executed: Vec<String> = case["executed"]
                .as_array()
                .unwrap()
                .iter()
                .map(|e| e["sql"].as_str().unwrap().to_owned())
                .filter(|s| s.starts_with("CREATE") || s.starts_with("COMMENT"))
                .collect();
            assert_eq!(sql, executed, "{dir} {} executed", t.name);
            passed += 1;
            total += 1;
        }
    }
    println!("schema create fixtures: {passed}/{total} pass");
}

fn executed_ddl(fx: &J, op: &str) -> Vec<String> {
    let ops = fx["schema_ops"].as_array().unwrap();
    let o = ops.iter().find(|o| o["name"] == op).unwrap();
    o["executed"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["sql"].as_str().unwrap().to_owned())
        .filter(|s| {
            s.starts_with("ALTER") || s.starts_with("CREATE INDEX") || s.starts_with("DROP")
        })
        .collect()
}

#[test]
fn schema_operation_ddl_matches_php() {
    for (dir, driver) in [
        ("mysql", Driver::MySql),
        ("mariadb", Driver::MySql),
        ("pgsql", Driver::PgSql),
        ("sqlite", Driver::Sqlite),
    ] {
        let fx = load(dir);
        let p = Prefix::new(driver, "");
        let t = "rupal_test_schema_keys";
        let pre = |s: String| preprocess(&p, &s).unwrap();
        let add = match driver {
            Driver::MySql => "ALTER TABLE {rupal_test_schema_keys} ADD ",
            Driver::PgSql => "ALTER TABLE {rupal_test_schema_keys} ADD COLUMN ",
            Driver::Sqlite => "ALTER TABLE {rupal_test_schema_keys} ADD ",
        };
        let f_new = FieldSpec::of(ColumnType::Int)
            .not_null(false)
            .default_value(DefaultValue::Int(5));
        let ours = pre(format!(
            "{add}{}",
            field_sql(driver, &p, "f_new", &f_new).unwrap()
        ));
        assert_eq!(
            vec![ours],
            executed_ddl(&fx, "add_field"),
            "{dir} add_field"
        );
        let g_new = FieldSpec::of(ColumnType::Varchar)
            .length(20)
            .not_null(true)
            .default_value(DefaultValue::Str("x".into()));
        let ours = pre(format!(
            "{add}{}",
            field_sql(driver, &p, "g_new", &g_new).unwrap()
        ));
        assert_eq!(
            vec![ours],
            executed_ddl(&fx, "add_field_varchar"),
            "{dir} add_field_varchar"
        );

        let spec = tables()[1].to_spec();
        let mut spec_f = spec.clone();
        spec_f.fields.push(("f_new".into(), f_new));
        for (op, name, cols, sp) in [
            (
                "add_index",
                "f_new_idx",
                vec![KeyColumn::new("f_new")],
                &spec_f,
            ),
            (
                "add_index_prefix",
                "e_prefix",
                vec![KeyColumn::prefix("e", 10)],
                &spec,
            ),
        ] {
            let ours = match driver {
                Driver::MySql => vec![mysql_add_index_sql(t, name, &cols, sp).unwrap()],
                Driver::PgSql => vec![pg_index_sql(&p, t, name, &cols)],
                Driver::Sqlite => sqlite_index_sql(&p, t, &[], &[(name.to_owned(), cols)]),
            };
            let ours: Vec<String> = ours.into_iter().map(pre).collect();
            assert_eq!(ours, executed_ddl(&fx, op), "{dir} {op}");
        }
    }
}
