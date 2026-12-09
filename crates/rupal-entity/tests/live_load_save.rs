//! Load/save parity of every core content entity type (Phase 3 exit
//! criterion "Rust loads and saves all core content entity types in a
//! PHP-created database"): Rust runs `tests/fixtures/load_save/scenario.json`
//! (each entity of `content.php` loaded by UUID and saved unchanged, then
//! with one change) on a copy of the PHP-created scratch database on which
//! PHP ran it (`load_save.php`), then every table is compared (runtime tables
//! skipped, see [`SKIP`]).
//!
//! Run `tests/fixtures/load_save/load_save.sh up` once and
//! `load_save.sh run` before each test run (as root); it prints
//! `RUPAL_LOAD_SAVE_MYSQL=<php url>|<rust url>`. Skips without it.

// Test helpers unwrap fixture data.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use rupal_database::{Args, Connection, ConnectionOptions, Value as DbValue};
use rupal_entity::entity_type::entity_type;
use rupal_entity::save::SaveContext;
use rupal_entity::sql::SqlContentEntityStorage;
use rupal_entity::workspace_storage;
use rupal_kernel::ManualTime;
use rupal_php_compat::Value;
use serde_json::Value as J;

/// Runtime tables: caches, cache tag counters, logs, sessions, locks. They
/// are not entity storage (PHP's `postSave()` cache tag invalidations are
/// done by the callers in Rupal).
const SKIP: &[&str] = &["cachetags", "watchdog", "sessions", "semaphore"];

/// Tables that PHP's entity classes write in `postSave()` outside the entity
/// storage; Rupal writes them in the module code that saves the entity
/// (`rupal_module_comment::statistics::update()`,
/// `rupal_module_menu_link_content` `post_save()` → `rupal_menu::links::save_link()`).
/// Compared and printed, not asserted.
const MODULE_POST_SAVE: &[&str] = &["comment_entity_statistics", "menu_tree"];

fn php_value(j: &J) -> Value {
    match j {
        J::Null => Value::Null,
        J::Bool(b) => Value::Bool(*b),
        J::Number(n) => n
            .as_i64()
            .map_or_else(|| Value::Float(n.as_f64().unwrap()), Value::Int),
        J::String(s) => Value::str(s),
        _ => panic!("unsupported value {j}"),
    }
}

async fn id_by_uuid(conn: &Connection, table: &str, id_key: &str, uuid: &str) -> DbValue {
    let mut args = Args::new();
    args.add(":u", uuid);
    conn.fetch_field(
        &format!("SELECT [{id_key}] FROM {{{table}}} WHERE [uuid] = :u"),
        &args,
    )
    .await
    .unwrap()
    .unwrap_or_else(|| panic!("no {table} row with uuid {uuid}"))
}

async fn run_scenario(conn: &Connection, scenario: &J) {
    let time = ManualTime::new(0);
    for op in scenario["ops"].as_array().unwrap() {
        let now = op["time"].as_i64().unwrap();
        time.set(now);
        let et = op["entity_type"].as_str().unwrap();
        let uuid = op["uuid"].as_str().unwrap();
        let values = op["values"].as_object().unwrap();
        if et == "workspace" {
            let id = id_by_uuid(conn, "workspace", "id", uuid).await;
            let id = id.to_php_string().unwrap();
            let mut ws = workspace_storage::load(conn, &id).await.unwrap().unwrap();
            if let Some(label) = values.get("label") {
                ws.label = label.as_str().unwrap().to_owned();
            }
            workspace_storage::save_revision(conn, &mut ws, now, false)
                .await
                .unwrap();
            continue;
        }
        let ctx = SaveContext {
            time: &time,
            current_user: 1,
            default_langcode: "en",
        };
        let storage_type = if et == "content_moderation_state" {
            "node"
        } else {
            et
        };
        let t = entity_type(storage_type).unwrap();
        let storage = SqlContentEntityStorage::new(conn, t).await.unwrap();
        let id = id_by_uuid(conn, t.base_table, t.key("id").unwrap(), uuid)
            .await
            .as_i64()
            .unwrap();
        let mut entity = if et == "content_moderation_state" {
            // ContentModerationState::save(): the moderated revision with
            // the state set on it, saved.
            let mut args = Args::new();
            args.add(":id", id);
            let row = conn
                .fetch_all(
                    "SELECT [content_entity_revision_id], [moderation_state] FROM {content_moderation_state_field_data} WHERE [content_entity_type_id] = 'node' AND [content_entity_id] = :id",
                    &args,
                )
                .await
                .unwrap();
            let row = &row[0];
            let rev = row
                .get("content_entity_revision_id")
                .unwrap()
                .as_i64()
                .unwrap();
            let current = row
                .get("moderation_state")
                .unwrap()
                .to_php_string()
                .unwrap();
            let mut e = storage.load_revision_entity(rev).await.unwrap().unwrap();
            let state = values
                .get("moderation_state")
                .map_or(current, |v| v.as_str().unwrap().to_owned());
            e.set_moderation_state(Some(state));
            e
        } else {
            let mut e = storage.load_entity(id).await.unwrap().unwrap();
            for (k, v) in values {
                storage.set_php(&mut e, k, &php_value(v));
            }
            e
        };
        storage.save(&mut entity, &ctx).await.unwrap();
    }
}

async fn tables(conn: &Connection) -> Vec<String> {
    conn.fetch_all("SHOW TABLES", &Args::new())
        .await
        .unwrap()
        .iter()
        .map(|r| r.columns()[0].1.to_php_string().unwrap())
        .filter(|t| !t.starts_with("cache") && !SKIP.contains(&t.as_str()))
        .collect()
}

async fn table_rows(conn: &Connection, table: &str) -> Vec<Vec<(String, Option<String>)>> {
    let rows = conn
        .fetch_all(&format!("SELECT * FROM {{{table}}}"), &Args::new())
        .await
        .unwrap();
    let mut out: Vec<Vec<(String, Option<String>)>> = rows
        .iter()
        .map(|r| {
            let mut cols: Vec<(String, Option<String>)> = r
                .columns()
                .iter()
                .map(|(k, v)| (k.clone(), v.to_php_string()))
                .collect();
            cols.sort();
            cols
        })
        .collect();
    out.sort();
    out
}

#[tokio::test]
async fn load_save_rows_equal_php_mysql() {
    let Some(urls) = rupal_test_support::env("RUPAL_LOAD_SAVE_MYSQL") else {
        return;
    };
    let (php_url, rust_url) = urls.split_once('|').unwrap();
    let php = Connection::connect(php_url, ConnectionOptions::default())
        .await
        .unwrap();
    let rust = Connection::connect(rust_url, ConnectionOptions::default())
        .await
        .unwrap();
    let scenario: J =
        serde_json::from_str(include_str!("fixtures/load_save/scenario.json")).unwrap();
    run_scenario(&rust, &scenario).await;
    let names = tables(&php).await;
    assert_eq!(names, tables(&rust).await, "table lists differ");
    let mut failures = Vec::new();
    let mut module_diffs = Vec::new();
    let mut rows = 0;
    for t in &names {
        let a = table_rows(&php, t).await;
        let b = table_rows(&rust, t).await;
        rows += a.len();
        if a != b {
            let msg = format!(
                "table {t}:\n  PHP:  {}\n  Rust: {}",
                serde_json::to_string(&a).unwrap(),
                serde_json::to_string(&b).unwrap()
            );
            if MODULE_POST_SAVE.contains(&t.as_str()) {
                module_diffs.push(msg);
            } else {
                failures.push(msg);
            }
        }
    }
    eprintln!(
        "load/save: {}/{} tables equal ({rows} PHP rows); {} module post-save tables differ (not asserted)",
        names.len() - failures.len() - module_diffs.len(),
        names.len(),
        module_diffs.len()
    );
    for d in &module_diffs {
        eprintln!("module post-save (expected, written by module code): {d}");
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
