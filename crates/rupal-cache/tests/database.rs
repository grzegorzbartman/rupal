//! DatabaseBackend and DatabaseCacheTagsChecksum on a real database: the
//! cases that the PHP parity sequence (rupal-keyvalue `tests/parity.rs`) does
//! not cover. SQLite always runs; MySQL, MariaDB and PostgreSQL run when
//! `RUPAL_TEST_MYSQL_URL`, `RUPAL_TEST_MARIADB_URL`, `RUPAL_TEST_PGSQL_URL`
//! are set. Tables get the prefix `rupal_test_cache_`.

// Integration test helpers may unwrap and panic.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use rupal_cache::{
    CACHE_PERMANENT, CacheBackend, CacheSet, CacheTagsInvalidator, DatabaseBackend,
    DatabaseCacheTagsChecksum, MemoryBackend, TagInvalidator,
};
use rupal_database::{Args, Connection, ConnectionOptions, Value};
use rupal_kernel::{ManualTime, TimeInterface};
use serde_json::json;
use std::sync::Arc;

const T0: i64 = 1_767_225_600;

fn s(v: &[&str]) -> Vec<String> {
    v.iter().map(|x| (*x).to_owned()).collect()
}

async fn connect(url: &str) -> Arc<Connection> {
    let conn = Connection::connect(
        url,
        ConnectionOptions {
            prefix: "rupal_test_cache_".into(),
            ..ConnectionOptions::default()
        },
    )
    .await
    .unwrap();
    for t in ["cache_t", "cache_small", "cachetags"] {
        conn.drop_table(t).await.unwrap();
    }
    Arc::new(conn)
}

async fn count(conn: &Connection, table: &str) -> i64 {
    conn.fetch_field(&format!("SELECT COUNT(*) FROM {{{table}}}"), &Args::new())
        .await
        .unwrap()
        .and_then(|v| v.as_i64())
        .unwrap()
}

async fn run(url: &str) -> usize {
    let conn = connect(url).await;
    let time = Arc::new(ManualTime::new(T0));
    let t: Arc<dyn TimeInterface> = time.clone();
    let checksum = Arc::new(DatabaseCacheTagsChecksum::new(conn.clone()));
    let bin = DatabaseBackend::new(conn.clone(), checksum.clone(), "t", t.clone(), Some(5000));
    let mut checks = 0;

    // Operations on a missing table do not fail (PHP ensureBinExists()).
    assert!(bin.get("x", false).await.unwrap().is_none());
    bin.delete("x").await.unwrap();
    bin.invalidate("x").await.unwrap();
    bin.garbage_collection().await.unwrap();
    bin.delete_all().await.unwrap();
    assert!(conn.table_exists("cache_t").await.unwrap());
    checks += 1;

    // More items than MAX_ITEMS_PER_CACHE_SET in one call.
    let items: Vec<(String, CacheSet)> = (0..250)
        .map(|i| {
            (
                format!("item:{i}"),
                CacheSet::new(json!({"i": i})).tags(&["many"]),
            )
        })
        .collect();
    bin.set_multiple(items).await.unwrap();
    assert_eq!(count(&conn, "cache_t").await, 250);
    let mut cids: Vec<String> = (0..300).map(|i| format!("item:{i}")).collect();
    let found = bin.get_multiple(&mut cids, false).await.unwrap();
    assert_eq!(found.len(), 250);
    assert_eq!(cids.len(), 50);
    assert_eq!(
        found[0].data["i"],
        json!(found[0].cid[5..].parse::<i64>().unwrap())
    );
    checks += 1;

    // The created column has millisecond precision.
    time.set_micro(T0 as f64 + 0.123_456);
    bin.set("ms", json!("v"), CACHE_PERMANENT, &[])
        .await
        .unwrap();
    let item = bin.get("ms", false).await.unwrap().unwrap();
    assert!(
        (item.created - (T0 as f64 + 0.123)).abs() < 1e-6,
        "{}",
        item.created
    );
    time.set(T0);
    checks += 1;

    // invalidate_all(): all items expire at request time - 1.
    bin.invalidate_all().await.unwrap();
    assert!(bin.get("ms", false).await.unwrap().is_none());
    assert_eq!(bin.get("ms", true).await.unwrap().unwrap().expire, T0 - 1);
    bin.delete_all().await.unwrap();
    assert_eq!(count(&conn, "cache_t").await, 0);
    checks += 1;

    // A row with PHP serialize() data (serialized = 1) is a miss for Rupal.
    let mut ins = conn.insert("cache_t");
    ins.set([
        ("cid", Value::from("php")),
        ("data", Value::Bytes(b"a:1:{s:1:\"x\";i:1;}".to_vec())),
        ("expire", Value::Int(-1)),
        ("created", Value::Float(T0 as f64)),
        ("serialized", Value::Int(1)),
        ("tags", Value::from("")),
        ("checksum", Value::from("0")),
    ]);
    conn.execute_insert(&ins).await.unwrap();
    assert!(bin.get("php", true).await.unwrap().is_none());
    checks += 1;

    // Bounded bin: garbage collection keeps the newest max_rows rows.
    let small = DatabaseBackend::new(conn.clone(), checksum.clone(), "small", t.clone(), Some(3));
    for i in 0..6 {
        time.set_micro(T0 as f64 + f64::from(i));
        small
            .set(&format!("s{i}"), json!(i), CACHE_PERMANENT, &[])
            .await
            .unwrap();
    }
    small.garbage_collection().await.unwrap();
    let mut cids = s(&["s0", "s1", "s2", "s3", "s4", "s5"]);
    let found = small.get_multiple(&mut cids, false).await.unwrap();
    // PHP deletes created <= the created time of row max_rows + 1 (newest first).
    assert_eq!(cids, s(&["s0", "s1", "s2"]));
    assert_eq!(found.len(), 3);
    small.remove_bin().await.unwrap();
    assert!(!conn.table_exists("cache_small").await.unwrap());
    small.remove_bin().await.unwrap();
    time.set(T0);
    checks += 1;

    // Tag invalidation inside a transaction is delayed until the commit.
    bin.set("tx", json!(1), CACHE_PERMANENT, &s(&["txtag"]))
        .await
        .unwrap();
    let tx = conn.start_transaction(None).await.unwrap();
    checksum.invalidate_tags(&s(&["txtag"])).await.unwrap();
    // While delayed, items with the tag are invalid and are not written.
    assert!(bin.get("tx", false).await.unwrap().is_none());
    bin.set("tx2", json!(2), CACHE_PERMANENT, &s(&["txtag"]))
        .await
        .unwrap();
    tx.commit(&conn).await.unwrap();
    assert_eq!(
        conn.fetch_field("SELECT COUNT(*) FROM {cachetags}", &Args::new())
            .await
            .unwrap()
            .and_then(|v| v.as_i64()),
        Some(0)
    );
    checksum.root_transaction_end(true).await.unwrap();
    assert!(bin.get("tx2", true).await.unwrap().is_none());
    assert!(bin.get("tx", false).await.unwrap().is_none());
    assert!(!bin.get("tx", true).await.unwrap().unwrap().valid);
    checks += 1;

    // purge() empties cachetags: old checksums match again.
    checksum.purge().await.unwrap();
    assert!(bin.get("tx", false).await.unwrap().is_some());
    checks += 1;

    // The invalidator service: checksum providers and memory bins.
    let memory = Arc::new(MemoryBackend::new(t.clone()));
    memory
        .set("m", json!(1), CACHE_PERMANENT, &s(&["mt"]))
        .await
        .unwrap();
    bin.set("d", json!(1), CACHE_PERMANENT, &s(&["mt"]))
        .await
        .unwrap();
    let mut inv = CacheTagsInvalidator::new();
    inv.add_invalidator(checksum.clone())
        .add_bin(memory.clone());
    inv.invalidate_tags(&s(&["mt"])).await.unwrap();
    assert!(memory.get("m", false).await.unwrap().is_none());
    assert!(bin.get("d", false).await.unwrap().is_none());
    inv.reset_checksums();
    inv.purge().await.unwrap();
    assert!(bin.get("d", false).await.unwrap().is_some());
    checks += 1;

    bin.remove_bin().await.unwrap();
    conn.drop_table("cachetags").await.unwrap();
    checks
}

fn env_url(name: &str) -> Option<String> {
    rupal_test_support::env(name)
}

#[tokio::test]
async fn database_backend_sqlite() {
    let dir = std::env::temp_dir().join(format!("rupal-cache-db-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let n = run(&format!("sqlite://{}", dir.join("t.sqlite").display())).await;
    println!("sqlite: {n}/9 cache backend checks");
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn database_backend_live() {
    for (var, name) in [
        ("RUPAL_TEST_MYSQL_URL", "mysql"),
        ("RUPAL_TEST_MARIADB_URL", "mariadb"),
        ("RUPAL_TEST_PGSQL_URL", "pgsql"),
    ] {
        if let Some(url) = env_url(var) {
            let n = run(&url).await;
            println!("{name}: {n}/9 cache backend checks");
        }
    }
}
