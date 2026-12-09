//! `rupal site:install standard`: the `menu_tree` rows of the install's
//! menu link rebuild equal those of `drush site:install standard` (golden
//! `crates/rupal-installer/tests/fixtures/standard.mysql.json`), mlids
//! included. The rest of the database is compared by the rupal-installer
//! parity test.
//!
//! Live: `RUPAL_INST_STD_DB_URL=mysql://root:root@127.0.0.1:<port>/std_rust`
//! (a scratch database whose name starts with `std_`; all its tables are
//! dropped first). Without the variable the test is
//! skipped.

// Test helpers unwrap fixture data.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::PathBuf;
use std::process::Command;

use rupal_database::{Args, Connection, ConnectionOptions};

#[tokio::test]
async fn standard_menu_tree_matches_php() {
    let Some(url) = rupal_test_support::env("RUPAL_INST_STD_DB_URL") else {
        return;
    };
    assert!(
        url.rsplit('/')
            .next()
            .unwrap_or_default()
            .starts_with("std_"),
        "scratch database names start with std_"
    );
    let conn = Connection::connect(&url, ConnectionOptions::default())
        .await
        .unwrap();
    for row in conn.fetch_all("SHOW TABLES", &Args::new()).await.unwrap() {
        let t = row.columns()[0].1.to_php_string().unwrap();
        conn.query(&format!("DROP TABLE `{t}`"), &Args::new())
            .await
            .unwrap();
    }
    let out = Command::new(env!("CARGO_BIN_EXE_rupal"))
        .args([
            "site:install",
            "standard",
            "--drupal-defaults",
            "--db-url",
            &url,
        ])
        .args(["--account-pass", "admin", "--site-name", "Rupal"])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let golden: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../rupal-installer/tests/fixtures/standard.mysql.json"),
        )
        .unwrap(),
    )
    .unwrap();
    let php = golden["rows"]["menu_tree"].as_array().unwrap();
    let rows = conn
        .fetch_all("SELECT * FROM menu_tree ORDER BY id", &Args::new())
        .await
        .unwrap();
    assert_eq!(rows.len(), php.len(), "menu_tree rows");
    let mut diffs = Vec::new();
    for row in &rows {
        let row = row.to_assoc();
        let id = row
            .iter()
            .find(|(c, _)| c == "id")
            .and_then(|(_, v)| v.clone())
            .unwrap();
        let p = php.iter().find(|p| p["id"] == id.as_str()).unwrap();
        for (col, v) in &row {
            let pv = match &p[col] {
                serde_json::Value::Null => None,
                serde_json::Value::String(s) => Some(s.clone()),
                x => Some(x.to_string()),
            };
            if *v != pv {
                diffs.push(format!("{id}.{col}: rupal {v:?}, php {pv:?}"));
            }
        }
    }
    assert!(diffs.is_empty(), "{}", diffs.join("\n"));
}
