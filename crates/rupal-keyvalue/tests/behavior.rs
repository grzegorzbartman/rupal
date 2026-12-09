//! Behavior that the PHP parity sequence does not cover (SQLite temp file):
//! lock wait, concurrent queue claims, expirable rows written with `set()`,
//! a missing table on reads.

// Integration test helpers may unwrap and panic.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use rupal_database::{Connection, ConnectionOptions};
use rupal_kernel::{ManualTime, TimeInterface};
use rupal_keyvalue::{
    DatabaseFlood, DatabaseLockBackend, DatabaseQueue, DatabaseStorage, DatabaseStorageExpirable,
    KeyValueStore, KeyValueStoreExpirable, KeyValueStoreExt, State,
};
use serde_json::json;
use std::collections::HashSet;
use std::sync::Arc;

async fn sqlite(name: &str) -> (Arc<Connection>, std::path::PathBuf) {
    let dir = std::env::temp_dir().join(format!("rupal-kv-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let url = format!("sqlite://{}", dir.join("t.sqlite").display());
    let conn = Connection::connect(&url, ConnectionOptions::default())
        .await
        .unwrap();
    (Arc::new(conn), dir)
}

#[tokio::test]
async fn reads_on_missing_tables_are_empty() {
    let (conn, dir) = sqlite("missing").await;
    let time: Arc<dyn TimeInterface> = Arc::new(ManualTime::new(100));
    let kv = DatabaseStorage::new(conn.clone(), "c");
    assert!(!kv.has("a").await.unwrap());
    assert_eq!(kv.get("a").await.unwrap(), None);
    assert!(kv.get_all().await.unwrap().is_empty());
    kv.delete_all().await.unwrap();
    let q = DatabaseQueue::new(conn.clone(), "q", time.clone());
    assert_eq!(q.number_of_items().await.unwrap(), 0);
    assert_eq!(q.claim_item(30).await.unwrap(), None);
    let flood = DatabaseFlood::new(conn.clone(), time.clone());
    assert!(flood.is_allowed("e", 1, 3600, "x").await.unwrap());
    // isAllowed() made the table (PHP ensureTableExists()).
    assert!(conn.table_exists("flood").await.unwrap());
    let lock = DatabaseLockBackend::new(conn.clone(), time);
    assert!(lock.lock_may_be_available("l").await.unwrap());
    lock.release("l").await.unwrap();
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn lock_wait_returns_when_the_lock_expires() {
    let (conn, dir) = sqlite("wait").await;
    let time = Arc::new(ManualTime::new(100));
    let t: Arc<dyn TimeInterface> = time.clone();
    let a = DatabaseLockBackend::new(conn.clone(), t.clone());
    let b = DatabaseLockBackend::new(conn.clone(), t);
    assert_ne!(a.lock_id(), b.lock_id());
    assert!(a.acquire("x", 5.0).await.unwrap());
    assert!(!b.acquire("x", 5.0).await.unwrap());
    // Still held after 1 second of waiting (the clock does not move).
    assert!(b.wait("x", 1).await.unwrap());
    time.advance(10.0);
    assert!(!b.wait("x", 1).await.unwrap());
    assert!(b.acquire("x", 5.0).await.unwrap());
    // a lost the lock: extending it fails and forgets it.
    assert!(!a.acquire("x", 5.0).await.unwrap());
    b.release_all(None).await.unwrap();
    assert!(a.lock_may_be_available("x").await.unwrap());
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn concurrent_claims_take_each_item_once() {
    let (conn, dir) = sqlite("claim").await;
    let t: Arc<dyn TimeInterface> = Arc::new(ManualTime::new(100));
    let q = DatabaseQueue::new(conn.clone(), "q", t.clone());
    for i in 0..20 {
        q.create_item(&json!(i)).await.unwrap();
    }
    let mut tasks = Vec::new();
    for _ in 0..4 {
        let q = q.clone();
        tasks.push(tokio::spawn(async move {
            let mut ids = Vec::new();
            while let Some(item) = q.claim_item(60).await.unwrap() {
                ids.push(item.item_id);
            }
            ids
        }));
    }
    let mut all = Vec::new();
    for t in tasks {
        all.extend(t.await.unwrap());
    }
    let unique: HashSet<i64> = all.iter().copied().collect();
    assert_eq!(all.len(), 20);
    assert_eq!(unique.len(), 20);
    assert!(q.delay_item(1, -1).await.is_err());
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn expirable_set_keeps_the_default_expire_and_state_round_trips() {
    let (conn, dir) = sqlite("expire").await;
    let time = Arc::new(ManualTime::new(100));
    let kve = DatabaseStorageExpirable::new(conn.clone(), "c", time.clone());
    // set() without expire: the column default 2147483647 (never expires).
    kve.set("forever", &json!(1)).await.unwrap();
    time.set(2_000_000_000);
    assert_eq!(kve.get("forever").await.unwrap(), Some(json!(1)));

    let state = State::new(Arc::new(DatabaseStorage::new(
        conn.clone(),
        State::COLLECTION,
    )));
    state.set("system.cron_last", json!(1234)).await.unwrap();
    state.reset_cache();
    assert_eq!(
        state.get("system.cron_last").await.unwrap(),
        Some(json!(1234))
    );
    let kv = DatabaseStorage::new(conn.clone(), State::COLLECTION);
    assert_eq!(
        kv.get_as::<i64>("system.cron_last").await.unwrap(),
        Some(1234)
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// Reads of a missing table while another task makes it with its first
/// write (the after-response cron run of a new site): the reads find
/// nothing, never the "no such table" error that the table made after the
/// failed read used to turn into a 500 (`catchException()`).
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn reads_while_another_task_makes_the_table_find_nothing() {
    let (conn, dir) = sqlite("race").await;
    let time: Arc<dyn TimeInterface> = Arc::new(ManualTime::new(100));
    let mut errors = Vec::new();
    for round in 0..40usize {
        let _ = conn.drop_table("key_value_expire").await;
        let readers: Vec<_> = (0..6)
            .map(|_| {
                let kve = DatabaseStorageExpirable::new(conn.clone(), "c", time.clone());
                tokio::spawn(async move {
                    for _ in 0..30 {
                        kve.get("k").await.map_err(|e| e.to_string())?;
                        kve.get_all().await.map_err(|e| e.to_string())?;
                        tokio::task::yield_now().await;
                    }
                    Ok::<(), String>(())
                })
            })
            .collect();
        let kve = DatabaseStorageExpirable::new(conn.clone(), "c", time.clone());
        let writer = tokio::spawn(async move {
            for _ in 0..(round % 7) * 3 {
                tokio::task::yield_now().await;
            }
            kve.set_with_expire("k", &json!(1), 3600).await.unwrap();
        });
        for r in readers {
            if let Err(e) = r.await.unwrap() {
                errors.push(format!("round {round}: {e}"));
            }
        }
        writer.await.unwrap();
    }
    assert!(
        errors.is_empty(),
        "{} readers failed; first: {}",
        errors.len(),
        errors[0]
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// `EntityAutocomplete::processEntityAutocomplete()`: `has($key) ||
/// set($key, $settings)` of a collection in PHP format; the read accepts
/// the PHP row and a JSON row of the importer.
#[tokio::test]
async fn php_rows_set_if_missing_and_read() {
    use rupal_php_compat::{PhpArray, Value as P};
    let (conn, dir) = sqlite("php-rows").await;
    let mut settings = PhpArray::new();
    settings.insert("match_operator", P::str("CONTAINS"));
    settings.insert("match_limit", P::Int(10));
    let v = P::Array(settings.clone());
    assert_eq!(
        rupal_keyvalue::get_php(&conn, "entity_autocomplete", "k")
            .await
            .unwrap(),
        None
    );
    assert!(
        rupal_keyvalue::set_php_if_missing(&conn, "entity_autocomplete", "k", &v)
            .await
            .unwrap()
    );
    // A second set keeps the first row (PHP checks has() first).
    assert!(
        !rupal_keyvalue::set_php_if_missing(&conn, "entity_autocomplete", "k", &P::Int(1))
            .await
            .unwrap()
    );
    let raw = conn
        .fetch_field(
            "SELECT [value] FROM {key_value} WHERE [collection] = 'entity_autocomplete' AND [name] = 'k'",
            &rupal_database::Args::new(),
        )
        .await
        .unwrap()
        .and_then(|v| v.to_php_string())
        .unwrap();
    assert_eq!(
        raw,
        "a:2:{s:14:\"match_operator\";s:8:\"CONTAINS\";s:11:\"match_limit\";i:10;}"
    );
    assert_eq!(
        rupal_keyvalue::get_php(&conn, "entity_autocomplete", "k")
            .await
            .unwrap(),
        Some(v)
    );
    let _ = std::fs::remove_dir_all(&dir);
}
