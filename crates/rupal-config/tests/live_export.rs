//! Live test: export of the active config must be byte-identical to `drush config:export`.
//!
//! Set `RUPAL_TEST_MYSQL_URL` (or `RUPAL_TEST_PGSQL_URL`) and `RUPAL_TEST_CEX_DIR`
//! (a directory written by `drush config:export` from the same database).
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use rupal_config::{DatabaseStorage, FileStorage, export};
use rupal_database::{Connection, ConnectionOptions};
use std::path::Path;

fn files(dir: &Path) -> Vec<String> {
    let mut out = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).unwrap() {
            let p = e.unwrap().path();
            if p.is_dir() {
                stack.push(p);
            } else {
                out.push(p.strip_prefix(dir).unwrap().display().to_string());
            }
        }
    }
    out.sort();
    out
}

#[tokio::test]
async fn export_matches_drush() {
    let url = std::env::var("RUPAL_TEST_MYSQL_URL")
        .ok()
        .filter(|v| !v.is_empty())
        .or_else(|| rupal_test_support::env("RUPAL_TEST_PGSQL_URL"));
    let (Some(url), Some(expected)) = (url, rupal_test_support::env("RUPAL_TEST_CEX_DIR")) else {
        return;
    };
    let conn = Connection::connect(&url, ConnectionOptions::default())
        .await
        .unwrap();
    let dir = tempfile::tempdir().unwrap();
    let report = export(
        &DatabaseStorage::new(&conn),
        &mut FileStorage::new(dir.path()),
    )
    .await
    .unwrap();
    let expected = Path::new(&expected);
    let want = files(expected);
    assert_eq!(files(dir.path()), want);
    for f in &want {
        let a = std::fs::read(expected.join(f)).unwrap();
        let b = std::fs::read(dir.path().join(f)).unwrap();
        assert!(a == b, "{f} differs");
    }
    println!(
        "export: {} objects, {} files byte-identical to drush",
        report.written.len(),
        want.len()
    );
}

/// export from PHP, import into Rupal (a new SQLite
/// database made by Rupal), export again from Rupal: the files must be identical.
#[tokio::test]
async fn php_export_round_trips_through_a_rupal_database() {
    let Some(expected) = rupal_test_support::env("RUPAL_TEST_CEX_DIR") else {
        return;
    };
    let tmp = tempfile::tempdir().unwrap();
    let db = tmp.path().join("rupal.sqlite");
    let url = format!("sqlite://{}?mode=rwc", db.display());
    let conn = Connection::connect(&url, ConnectionOptions::default())
        .await
        .unwrap();
    let active = DatabaseStorage::new(&conn);
    active.ensure_table().await.unwrap();
    let imported = rupal_config::import(&FileStorage::new(&expected), &active)
        .await
        .unwrap();
    let out = tmp.path().join("export");
    export(&active, &mut FileStorage::new(&out)).await.unwrap();
    let expected = Path::new(&expected);
    let want = files(expected);
    assert_eq!(files(&out), want);
    for f in &want {
        assert!(
            std::fs::read(expected.join(f)).unwrap() == std::fs::read(out.join(f)).unwrap(),
            "{f} differs"
        );
    }
    println!(
        "round trip via Rupal SQLite: {} imported, {} files identical",
        imported.written.len(),
        want.len()
    );
}
