//! `rupal cache:rebuild` rebuilds the menu links like `drush cr`
//! (`MenuLinkManager::rebuild()`), `menu_link_content` links included.
//!
//! Golden: `tests/fixtures/menu_rebuild/` (`menu_rebuild.sh golden` on a
//! scratch `standard` site of PHP Drupal 12.0.0-rc1): the rows of
//! `menu_tree`, `menu_link_content` and `menu_link_content_data` after
//! `setup.php` (`before.json`) and after `drush cr` (`after.json`). PHP's
//! rebuild sets `discovered = 1` on the links that `MenuLinkContentDeriver`
//! rediscovers (`internal:` URIs) and keeps the others; a Rupal rebuild
//! removed the rediscovered ones (they had `discovered = 1` and no
//! definition) and put a rediscovered link under a link that is not
//! rediscovered at the top level.
//!
//! The PHP rows go into a Rupal-installed `standard` site with Drupal's
//! defaults (the same 66 discovered links), `rupal cache:rebuild` runs, and
//! every column of every `menu_tree` row must equal `after.json`.
//!
//! Needs no Drupal file.

// Integration test helpers may unwrap and panic.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use rupal_database::{Args, Connection, ConnectionOptions, Value};

const SERIALIZED: &[&str] = &[
    "route_parameters",
    "title",
    "description",
    "options",
    "metadata",
    "link__options",
];

fn fixture(name: &str) -> serde_json::Value {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/menu_rebuild")
        .join(name);
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

fn url(dir: &Path) -> String {
    format!("sqlite://{}/rupal.sqlite?mode=rwc", dir.display())
}

fn rupal(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_rupal"))
        .args(args)
        .current_dir(dir)
        .env("RUPAL_HASH_SALT", "menu-rebuild-test-salt-0123456789abcdef")
        .env("RUPAL_DATABASE_URL", url(dir))
        .output()
        .unwrap()
}

fn text(out: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}

fn install(name: &str) -> PathBuf {
    let dir =
        std::env::temp_dir().join(format!("rupal-menu-rebuild-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let out = rupal(
        &dir,
        &[
            "site:install",
            "standard",
            "--drupal-defaults",
            "--db-url",
            &url(&dir),
            "--account-pass",
            "admin",
        ],
    );
    assert!(out.status.success(), "site:install: {}", text(&out));
    assert!(text(&out).contains("menu_tree: 66 links"), "{}", text(&out));
    dir
}

/// Replaces the rows of the menu tables with the rows of `data`.
async fn load(conn: &Connection, data: &serde_json::Value) {
    for table in ["menu_tree", "menu_link_content", "menu_link_content_data"] {
        conn.query(&format!("DELETE FROM {{{table}}}"), &Args::default())
            .await
            .unwrap();
        for row in data[table].as_array().unwrap() {
            let row = row.as_object().unwrap();
            let names: Vec<&str> = row.keys().map(String::as_str).collect();
            let values: Vec<Value> = row
                .iter()
                .map(|(k, v)| match v {
                    serde_json::Value::Null => Value::Null,
                    serde_json::Value::String(s) if SERIALIZED.contains(&k.as_str()) => {
                        Value::Bytes(s.as_bytes().to_vec())
                    }
                    serde_json::Value::String(s) => Value::from(s.as_str()),
                    other => panic!("{table}.{k}: {other}"),
                })
                .collect();
            let mut q = conn.insert(table);
            q.fields(&names);
            q.values(values);
            conn.execute_insert(&q).await.unwrap();
        }
    }
}

/// The `menu_tree` rows as PHP strings, by `mlid`.
async fn rows(conn: &Connection) -> Vec<Vec<(String, Option<String>)>> {
    conn.fetch_all(
        "SELECT * FROM {menu_tree} ORDER BY [mlid]",
        &Args::default(),
    )
    .await
    .unwrap()
    .iter()
    .map(|r| {
        let mut v = r.to_strings();
        v.sort();
        v
    })
    .collect()
}

fn expected(data: &serde_json::Value) -> Vec<Vec<(String, Option<String>)>> {
    data["menu_tree"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| {
            let mut v: Vec<(String, Option<String>)> = r
                .as_object()
                .unwrap()
                .iter()
                .map(|(k, v)| (k.clone(), v.as_str().map(str::to_owned)))
                .collect();
            v.sort();
            v
        })
        .collect()
}

fn differences(
    got: &[Vec<(String, Option<String>)>],
    want: &[Vec<(String, Option<String>)>],
) -> Vec<String> {
    let id = |r: &[(String, Option<String>)]| {
        r.iter()
            .find(|(k, _)| k == "id")
            .and_then(|(_, v)| v.clone())
            .unwrap_or_default()
    };
    let mut out = Vec::new();
    for w in want {
        match got.iter().find(|g| id(g) == id(w)) {
            None => out.push(format!("{}: missing", id(w))),
            Some(g) => {
                for ((k, a), (_, b)) in g.iter().zip(w.iter()) {
                    if a != b {
                        out.push(format!("{} {k}: rupal {a:?}, php {b:?}", id(w)));
                    }
                }
            }
        }
    }
    for g in got {
        if !want.iter().any(|w| id(w) == id(g)) {
            out.push(format!("{}: extra", id(g)));
        }
    }
    out
}

async fn rebuild_from(name: &str, start: &str) {
    let dir = install(name);
    let conn = Connection::connect(&url(&dir), ConnectionOptions::default())
        .await
        .unwrap();
    load(&conn, &fixture(start)).await;
    let out = rupal(&dir, &["cache:rebuild"]);
    assert!(out.status.success(), "cache:rebuild: {}", text(&out));
    assert!(text(&out).contains("[OK] menu_tree:"), "{}", text(&out));
    let after = fixture("after.json");
    let diff = differences(&rows(&conn).await, &expected(&after));
    assert!(
        diff.is_empty(),
        "menu_tree after rupal cache:rebuild differs from drush cr ({} differences):\n{}",
        diff.len(),
        diff.join("\n")
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// The rows of `setup.php` (links saved by `postSave()`, `discovered = 0`):
/// the rebuild marks the rediscovered ones as discovered.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn cache_rebuild_discovers_the_rediscovered_menu_link_content_links() {
    rebuild_from("before", "before.json").await;
}

/// The rows after `drush cr` (`discovered = 1`): a second rebuild keeps them.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn cache_rebuild_keeps_the_rows_of_drush_cr() {
    rebuild_from("after", "after.json").await;
}
