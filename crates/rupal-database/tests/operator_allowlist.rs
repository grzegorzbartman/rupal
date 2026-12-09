//! Security review S-01 (docs/security/review-2026-12.md): a condition
//! operator is SQL text. PHP's `Condition::compile()` only refuses some
//! characters, so `= 0 OR 1 =` (none of them) reached the SQL of a JSON:API
//! filter. Rupal refuses every operator that is not a comparison operator.

// Integration test helpers may unwrap and panic.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use rupal_database::driver::Driver;
use rupal_database::query::Select;

fn compile(driver: Driver, operator: &str) -> Result<String, String> {
    let mut q = Select::new(driver, "node_field_data", Some("n"));
    q.add_field("n", "nid", None);
    q.condition("n.title", "x", operator);
    q.to_sql().map(|(sql, _)| sql).map_err(|e| e.to_string())
}

#[test]
fn injected_operators_are_refused() {
    for driver in [Driver::MySql, Driver::PgSql, Driver::Sqlite] {
        for op in [
            "= 0 OR 1 =",
            "IS NULL OR 1 =",
            "IS NULL OR pass LIKE",
            "= :x OR \"n\".\"nid\" >",
            "LIKE # comment",
            "= /* c */",
            "NOPE",
        ] {
            let r = compile(driver, op);
            assert!(r.is_err(), "{driver:?} {op:?} compiled: {r:?}");
        }
    }
}

#[test]
fn comparison_operators_compile() {
    for driver in [Driver::MySql, Driver::PgSql, Driver::Sqlite] {
        for op in [
            "=", "<>", "!=", "<", ">", "<=", ">=", "LIKE", "like", "NOT LIKE", "REGEXP",
        ] {
            let r = compile(driver, op);
            assert!(r.is_ok(), "{driver:?} {op:?}: {r:?}");
        }
    }
}
