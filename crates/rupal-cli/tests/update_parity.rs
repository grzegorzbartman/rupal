//! `rupal updatedb:status` / `rupal updatedb` parity with Drush 14 on PHP
//! Drupal 12.0.0-rc1. Goldens: `crates/rupal-update/tests/fixtures/`
//! (`php_status.txt`, `php_status.json`, `php_rows_after.json`), made on a
//! PHP minimal install with the edits of `simulate.py`.
//!
//! Prepare a Rupal-installed database with the same edits:
//! `crates/rupal-update/tests/fixtures/parity.sh <rupal binary>` prints
//! `RUPAL_UPD_MYSQL=...`. Without the variable the test is skipped. It writes
//! that scratch database only.

// Test helpers unwrap fixture data.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::sync::Arc;

use regex::Regex;
use rupal_database::{Args, Connection, ConnectionOptions};
use rupal_update::updatedb::{Site, UpdateDbOptions, status, status_json, status_table, updatedb};

// Link the module crates that register updates.
use rupal_module_block as _;
use rupal_module_filter as _;
use rupal_module_node as _;
use rupal_module_system as _;
use rupal_module_user as _;

const FIXTURES: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../rupal-update/tests/fixtures"
);

fn fixture(name: &str) -> String {
    std::fs::read_to_string(format!("{FIXTURES}/{name}")).unwrap()
}

async fn rows(conn: &Connection) -> serde_json::Value {
    let text = |sql: &str| {
        let sql = sql.to_owned();
        async move {
            conn.fetch_all(&sql, &Args::new())
                .await
                .unwrap()
                .into_iter()
                .map(|r| {
                    let mut c = r
                        .to_strings()
                        .into_iter()
                        .map(|(_, v)| v.unwrap_or_default());
                    (c.next().unwrap(), c.next().unwrap())
                })
                .collect::<Vec<_>>()
        }
    };
    let mut kv = serde_json::Map::new();
    for coll in ["system.schema", "post_update", "core.equivalent_updates"] {
        let m: serde_json::Map<_, _> = text(&format!(
            "SELECT name, value FROM {{key_value}} WHERE collection = '{coll}' ORDER BY name"
        ))
        .await
        .into_iter()
        .map(|(k, v)| (k, v.into()))
        .collect();
        kv.insert(coll.into(), m.into());
    }
    let state: serde_json::Map<_, _> = text("SELECT name, value FROM {key_value} WHERE collection = 'state' AND name IN ('install_task', 'routing.non_admin_routes', 'system.maintenance_mode') ORDER BY name")
        .await
        .into_iter()
        .map(|(k, v)| (k, v.into()))
        .collect();
    kv.insert("state".into(), state.into());
    let uuid = Regex::new(r#"s:4:"uuid";s:36:"[0-9a-f-]{36}";"#).unwrap();
    let config: serde_json::Map<_, _> = text("SELECT name, data FROM {config} WHERE collection = '' AND name IN ('system.performance', 'system.site', 'field.settings') ORDER BY name")
        .await
        .into_iter()
        .map(|(k, v)| (k, uuid.replace(&v, r#"s:4:"uuid";s:36:"<uuid>";"#).into_owned().into()))
        .collect();
    let sequences = conn.table_exists("sequences").await.unwrap();
    serde_json::json!({"key_value": kv, "config": config, "sequences_table": sequences})
}

#[tokio::test(flavor = "multi_thread")]
async fn updatedb_matches_drush() {
    let Some(url) = rupal_test_support::env("RUPAL_UPD_MYSQL") else {
        return;
    };
    let conn = Connection::connect(&url, ConnectionOptions::default())
        .await
        .unwrap();
    let site = Site {
        conn: Arc::new(conn),
        settings: Default::default(),
    };
    let registry = rupal_update::Registry::collect().unwrap();
    let st = status(&site, &registry).await.unwrap();
    assert_eq!(status_table(&st.rows), fixture("php_status.txt"));
    assert_eq!(
        format!("{}\n", status_json(&st.rows)),
        fixture("php_status.json")
    );
    let report = updatedb(&site, &registry, UpdateDbOptions::default())
        .await
        .unwrap();
    assert!(report.success, "{:?}", report.log);
    assert_eq!(report.completed.len(), 15);
    let golden: serde_json::Value = serde_json::from_str(&fixture("php_rows_after.json")).unwrap();
    assert_eq!(rows(&site.conn).await, golden);
    assert!(status(&site, &registry).await.unwrap().rows.is_empty());
}
