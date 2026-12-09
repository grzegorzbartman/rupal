//! `CachedStorage` over `cache_config`.
//!
//! - SQLite always; MySQL, MariaDB, PostgreSQL with `RUPAL_TEST_MYSQL_URL`,
//!   `RUPAL_TEST_MARIADB_URL`, `RUPAL_TEST_PGSQL_URL`. On those servers the
//!   tables have the prefix `rupal_test_dbtx_` (the reference site's own
//!   `config` and `cache_config` are only read, by the PHP row test).

// Integration test helpers may unwrap and panic.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::sync::Arc;

use rupal_config::{CACHE_CONFIG_TABLE, ConfigFactory, DatabaseStorage, LAST_WRITE_TIMESTAMP_CID};
use rupal_database::{Connection, ConnectionOptions, DatabaseScope, args};
use rupal_php_compat::{PhpArray, Value, serialize};

fn data(v: i64) -> Value {
    let mut a = PhpArray::new();
    a.insert("a", Value::Int(v));
    a.insert("name", Value::str("dbtx"));
    Value::Array(a)
}

async fn cache_row(c: &Connection, cid: &str) -> Option<(Vec<u8>, i64, String, String, i64)> {
    let rows = c
        .fetch_all(
            "SELECT [data], [serialized], [tags], [checksum], [expire] FROM {cache_config} WHERE [cid] = :cid",
            &args![":cid" => cid],
        )
        .await
        .unwrap();
    rows.into_iter().next().map(|r| {
        let d = match r.get("data").unwrap() {
            rupal_database::Value::Bytes(b) => b.clone(),
            rupal_database::Value::Str(s) => s.clone().into_bytes(),
            other => panic!("data {other:?}"),
        };
        (
            d,
            r.get_i64("serialized").unwrap(),
            r.get("tags")
                .and_then(|v| v.to_php_string())
                .unwrap_or_default(),
            r.get("checksum")
                .and_then(|v| v.to_php_string())
                .unwrap_or_default(),
            r.get_i64("expire").unwrap(),
        )
    })
}

/// Counts the statements of `f` with a [`DatabaseScope`].
async fn count<F: std::future::Future>(f: F) -> (F::Output, u64) {
    let scope = DatabaseScope::new();
    let out = Arc::clone(&scope).run(f).await;
    (out, scope.query_count())
}

async fn run(c: &Connection) {
    let d = c.driver();
    for t in ["config", CACHE_CONFIG_TABLE] {
        if c.table_exists(t).await.unwrap() {
            c.drop_table(t).await.unwrap();
        }
    }
    let raw = DatabaseStorage::new(c);
    raw.ensure_table().await.unwrap();
    let cached = DatabaseStorage::cached(c);

    // A write sets the cache item in PHP format (the bytes of the config
    // row) and marks the chained fast bin as outdated.
    raw.write("", "dbtx.one", &data(1)).await.unwrap();
    let (bytes, serialized, tags, checksum, expire) = cache_row(c, "dbtx.one").await.unwrap();
    assert_eq!(bytes, serialize(&data(1)), "{d}");
    assert_eq!(bytes, raw.read_raw("", "dbtx.one").await.unwrap().unwrap());
    assert_eq!(
        (serialized, tags.as_str(), checksum.as_str(), expire),
        (1, "", "0", -1)
    );
    let (ts, ..) = cache_row(c, LAST_WRITE_TIMESTAMP_CID).await.unwrap();
    assert!(
        ts.starts_with(b"d:"),
        "{d}: {}",
        String::from_utf8_lossy(&ts)
    );

    // A cached read is served by the cache: a change of the table behind
    // the storage's back is not seen (PHP CachedStorage does the same).
    c.query(
        "UPDATE {config} SET [data] = :d WHERE [name] = :n",
        &args![":d" => rupal_database::Value::Bytes(serialize(&data(99))), ":n" => "dbtx.one"],
    )
    .await
    .unwrap();
    assert_eq!(cached.read("", "dbtx.one").await.unwrap(), Some(data(1)));
    assert_eq!(raw.read("", "dbtx.one").await.unwrap(), Some(data(99)));

    // readMultiple: misses are read in one storage query and cached; a
    // missing object is cached as FALSE (`b:0;`).
    raw.write("", "dbtx.two", &data(2)).await.unwrap();
    c.query(
        "DELETE FROM {cache_config} WHERE [cid] = :n",
        &args![":n" => "dbtx.two"],
    )
    .await
    .unwrap();
    let names: Vec<String> = ["dbtx.two", "dbtx.missing", "dbtx.one"]
        .iter()
        .map(|s| (*s).to_owned())
        .collect();
    let (found, n) = count(cached.read_multiple("", &names)).await;
    let found = found.unwrap();
    assert_eq!(
        found,
        vec![("dbtx.one".into(), data(1)), ("dbtx.two".into(), data(2))],
        "{d}"
    );
    // Cache get, storage readMultiple, table check, cache setMultiple.
    assert_eq!(n, 4, "{d}: statements of a cold readMultiple");
    let (missing, ..) = cache_row(c, "dbtx.missing").await.unwrap();
    assert_eq!(missing, b"b:0;");
    // Warm: one query for all names.
    let (again, n) = count(cached.read_multiple("", &names)).await;
    assert_eq!(again.unwrap(), found);
    assert_eq!(n, 1, "{d}: statements of a warm readMultiple");
    assert_eq!(cached.read("", "dbtx.missing").await.unwrap(), None);

    // Config::save() through a cached factory updates the cache item.
    let factory = ConfigFactory::new(&cached);
    let mut e = factory.get_editable("dbtx.one").await.unwrap();
    e.set("a", Value::Int(3)).unwrap();
    e.save().await.unwrap();
    assert_eq!(
        factory.get("dbtx.one").await.unwrap().get("a"),
        Some(&Value::Int(3))
    );
    // Delete removes the item; the next read caches FALSE.
    e.delete().await.unwrap();
    assert!(cache_row(c, "dbtx.one").await.is_none(), "{d}");
    assert_eq!(cached.read("", "dbtx.one").await.unwrap(), None);
    assert_eq!(cache_row(c, "dbtx.one").await.unwrap().0, b"b:0;");

    // Collections use the prefix `<collection>:`.
    raw.write("language.fr", "dbtx.two", &data(5))
        .await
        .unwrap();
    assert!(cache_row(c, "language.fr:dbtx.two").await.is_some());
    assert_eq!(
        cached.read("language.fr", "dbtx.two").await.unwrap(),
        Some(data(5))
    );

    // Several prefixes in one query.
    let listed = raw
        .list_all_prefixes("", &["dbtx.t", "dbtx.o", "none."])
        .await
        .unwrap();
    assert_eq!(listed, vec!["dbtx.two".to_owned()]);

    // Inside a transaction the cache is not read (the table is the truth).
    let tx = c.start_transaction(None).await.unwrap();
    assert_eq!(cached.read("", "dbtx.two").await.unwrap(), Some(data(2)));
    tx.commit(c).await.unwrap();

    for t in ["config", CACHE_CONFIG_TABLE] {
        c.drop_table(t).await.unwrap();
    }
    println!("{d}: cached storage checks pass");
}

async fn connect(url: &str, prefix: &str) -> Connection {
    let opts = ConnectionOptions {
        prefix: prefix.into(),
        ..ConnectionOptions::default()
    };
    Connection::connect(url, opts).await.unwrap()
}

fn env_url(name: &str) -> Option<String> {
    rupal_test_support::env(name)
}

#[tokio::test]
async fn cached_storage_sqlite() {
    let tmp = tempfile::tempdir().unwrap();
    let url = format!(
        "sqlite://{}?mode=rwc",
        tmp.path().join("c.sqlite").display()
    );
    run(&connect(&url, "").await).await;
}

#[tokio::test]
async fn cached_storage_mysql() {
    let Some(url) = env_url("RUPAL_TEST_MYSQL_URL") else {
        return;
    };
    run(&connect(&url, "rupal_test_dbtx_").await).await;
    php_rows_are_config_bytes(&connect(&url, "").await).await;
}

#[tokio::test]
async fn cached_storage_mariadb() {
    let Some(url) = env_url("RUPAL_TEST_MARIADB_URL") else {
        return;
    };
    run(&connect(&url, "rupal_test_dbtx_").await).await;
}

#[tokio::test]
async fn cached_storage_pgsql() {
    let Some(url) = env_url("RUPAL_TEST_PGSQL_URL") else {
        return;
    };
    run(&connect(&url, "rupal_test_dbtx_").await).await;
    php_rows_are_config_bytes(&connect(&url, "").await).await;
}

/// Read only, on the reference site: every `cache_config` row that PHP
/// wrote for a config object holds the bytes of its `config` row (so the
/// rows that Rupal writes are the rows PHP writes), and a cached read
/// returns the same data as the table.
async fn php_rows_are_config_bytes(c: &Connection) {
    let rows = c
        .fetch_all(
            "SELECT c.[cid], c.[data] AS [cache], k.[data] AS [config] FROM {cache_config} c \
             INNER JOIN {config} k ON k.[name] = c.[cid] AND k.[collection] = '' \
             WHERE c.[serialized] = 1",
            &args![],
        )
        .await
        .unwrap();
    let bytes = |v: Option<&rupal_database::Value>| match v {
        Some(rupal_database::Value::Bytes(b)) => b.clone(),
        Some(rupal_database::Value::Str(s)) => s.clone().into_bytes(),
        other => panic!("{other:?}"),
    };
    let mut same = 0;
    for r in &rows {
        if bytes(r.get("cache")) == bytes(r.get("config")) {
            same += 1;
        }
    }
    println!(
        "{}: {same}/{} PHP cache_config rows equal their config rows",
        c.driver(),
        rows.len()
    );
    assert!(!rows.is_empty());
    assert_eq!(same, rows.len());
}

/// `write_generation()` changes with every write and delete (per-request
/// memos of config-derived values, such as `rupal-http`'s calculated
/// permissions, compare it), and not with reads.
#[tokio::test]
async fn write_generation_changes_with_writes() {
    let tmp = tempfile::tempdir().unwrap();
    let url = format!(
        "sqlite://{}?mode=rwc",
        tmp.path().join("g.sqlite").display()
    );
    let c = connect(&url, "").await;
    let raw = DatabaseStorage::new(&c);
    raw.ensure_table().await.unwrap();
    let cached = DatabaseStorage::cached(&c);
    let g0 = rupal_config::write_generation();
    cached
        .write("", "user.role.editor", &data(1))
        .await
        .unwrap();
    let g1 = rupal_config::write_generation();
    assert!(g1 > g0, "write: {g0} -> {g1}");
    let _ = cached.read("", "user.role.editor").await.unwrap();
    // Other tests of this binary may write meanwhile: a read itself adds
    // nothing, so compare after a delete only that it moved on.
    assert!(cached.delete("", "user.role.editor").await.unwrap());
    assert!(rupal_config::write_generation() > g1, "delete");
}
