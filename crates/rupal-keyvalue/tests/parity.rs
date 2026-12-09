//! Parity with PHP Drupal 12.0.0-rc1: the operation sequence of
//! `tests/fixtures/generate.php` (key_value, key_value_expire, semaphore,
//! queue, flood, cache_<bin> + cachetags, watchdog) runs on a real database
//! and the results and the final table rows are compared with the rows that
//! PHP left on the same driver.
//!
//! SQLite always runs (temp file). MySQL, MariaDB and PostgreSQL run when
//! `RUPAL_TEST_MYSQL_URL`, `RUPAL_TEST_MARIADB_URL`, `RUPAL_TEST_PGSQL_URL`
//! are set. Tables get the prefix `rupal_test_kv_` and are dropped.
//!
//! Accepted differences: values are JSON, not PHP
//! `serialize()` (rows are compared as decoded values); cache rows with
//! non-string data have `serialized = 2` in Rupal, `1` in PHP; lock IDs are
//! random (rows are compared by owner).

// Integration test helpers may unwrap and panic.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use base64::Engine;
use rupal_cache::{
    CACHE_PERMANENT, CacheBackend, CacheSet, DatabaseBackend, DatabaseCacheTagsChecksum,
    TagInvalidator,
};
use rupal_database::{Connection, ConnectionOptions, Row, Value};
use rupal_kernel::{ManualTime, TimeInterface};
use rupal_keyvalue::{
    DatabaseFlood, DatabaseLockBackend, DatabaseQueue, DatabaseStorage, DatabaseStorageExpirable,
    KeyValueStore, KeyValueStoreExpirable,
};
use rupal_logger::{DbLog, LogMeta, LogValue, RfcLogLevel};
use serde_json::{Value as J, json};
use std::sync::Arc;

const T0: i64 = 1_767_225_600;
const PREFIX: &str = "rupal_test_kv_";
const TABLES: [&str; 8] = [
    "cache_rupal",
    "cachetags",
    "key_value",
    "key_value_expire",
    "semaphore",
    "queue",
    "flood",
    "watchdog",
];

fn load(dir: &str) -> J {
    let path = format!(
        "{}/tests/fixtures/{dir}/runtime.json",
        env!("CARGO_MANIFEST_DIR")
    );
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

fn s(v: &[&str]) -> Vec<String> {
    v.iter().map(|x| (*x).to_owned()).collect()
}

/// A PHP associative array as JSON: `[]` when empty.
fn assoc(pairs: Vec<(String, J)>) -> J {
    if pairs.is_empty() {
        return json!([]);
    }
    J::Object(pairs.into_iter().collect())
}

fn sorted(mut pairs: Vec<(String, J)>) -> Vec<(String, J)> {
    pairs.sort_by(|a, b| a.0.cmp(&b.0));
    pairs
}

#[derive(Default)]
struct Results(Vec<J>);

impl Results {
    fn r(&mut self, op: &str, v: J) {
        self.0.push(json!([op, v]));
    }
}

fn str_of(v: Option<&Value>) -> J {
    match v {
        None | Some(Value::Null) => J::Null,
        Some(Value::Bytes(b)) => J::String(String::from_utf8_lossy(b).into_owned()),
        Some(v) => J::String(v.to_php_string().unwrap_or_default()),
    }
}

fn int_of(v: Option<&Value>) -> J {
    json!(v.and_then(Value::as_i64).unwrap())
}

fn json_of(v: Option<&Value>) -> J {
    match v {
        Some(Value::Bytes(b)) => serde_json::from_slice(b).unwrap(),
        Some(Value::Str(s)) => serde_json::from_str(s).unwrap(),
        other => panic!("not a JSON blob: {other:?}"),
    }
}

async fn fetch(conn: &Connection, sql: &str) -> Vec<Row> {
    conn.fetch_all(sql, &rupal_database::Args::new())
        .await
        .unwrap()
}

async fn drop_tables(conn: &Connection) {
    for t in TABLES {
        conn.drop_table(t).await.unwrap();
    }
}

async fn run_sequence(conn: Arc<Connection>) -> (Vec<J>, serde_json::Map<String, J>) {
    let time = Arc::new(ManualTime::new(T0));
    let t: Arc<dyn TimeInterface> = time.clone();
    let mut res = Results::default();

    // --- key_value ---------------------------------------------------------
    let kv = DatabaseStorage::new(conn.clone(), "rupal_c1");
    kv.set("a", &json!(1)).await.unwrap();
    kv.set("b", &json!({"x": "y", "n": [1, 2]})).await.unwrap();
    kv.set_multiple(&[("c".into(), json!("str")), ("d".into(), json!(true))])
        .await
        .unwrap();
    res.r(
        "kv.setIfNotExists(a)",
        json!(kv.set_if_not_exists("a", &json!(5)).await.unwrap()),
    );
    res.r(
        "kv.setIfNotExists(e)",
        json!(kv.set_if_not_exists("e", &J::Null).await.unwrap()),
    );
    kv.rename("b", "b2").await.unwrap();
    kv.delete("c").await.unwrap();
    res.r("kv.has(a)", json!(kv.has("a").await.unwrap()));
    res.r("kv.has(c)", json!(kv.has("c").await.unwrap()));
    res.r("kv.get(a)", kv.get("a").await.unwrap().unwrap_or(J::Null));
    res.r(
        "kv.get(zz, default)",
        kv.get("zz").await.unwrap().unwrap_or(json!("dflt")),
    );
    res.r(
        "kv.getMultiple",
        assoc(kv.get_multiple(&s(&["a", "b2", "zz", "e"])).await.unwrap()),
    );
    res.r("kv.getAll", assoc(sorted(kv.get_all().await.unwrap())));
    let mut keys = kv.get_all_keys().await.unwrap();
    keys.sort();
    res.r("kv.getAllKeys", json!(keys));
    let kv2 = DatabaseStorage::new(conn.clone(), "rupal_c2");
    kv2.set("a", &json!("other")).await.unwrap();
    kv2.set("q", &json!("gone")).await.unwrap();
    kv2.delete_multiple(&s(&["q"])).await.unwrap();
    let kv3 = DatabaseStorage::new(conn.clone(), "rupal_c3");
    kv3.set_multiple(&[("x".into(), json!(1)), ("y".into(), json!(2))])
        .await
        .unwrap();
    kv3.delete_all().await.unwrap();
    res.r("kv3.getAll", assoc(kv3.get_all().await.unwrap()));

    // --- key_value_expire --------------------------------------------------
    time.set(T0);
    let kve = DatabaseStorageExpirable::new(conn.clone(), "rupal_e", t.clone());
    kve.set_with_expire("a", &json!("v"), 100).await.unwrap();
    kve.set_with_expire("b", &json!("w"), 10).await.unwrap();
    res.r(
        "kve.setWithExpireIfNotExists(a)",
        json!(
            kve.set_with_expire_if_not_exists("a", &json!("z"), 100)
                .await
                .unwrap()
        ),
    );
    kve.set_multiple_with_expire(&[("c".into(), json!(1)), ("d".into(), json!(2))], 50)
        .await
        .unwrap();
    time.set(T0 + 20);
    res.r("kve.has(b)", json!(kve.has("b").await.unwrap()));
    res.r("kve.has(a)", json!(kve.has("a").await.unwrap()));
    res.r("kve.getAll", assoc(sorted(kve.get_all().await.unwrap())));
    res.r(
        "kve.getMultiple",
        assoc(kve.get_multiple(&s(&["a", "b", "c"])).await.unwrap()),
    );
    res.r(
        "kve.setWithExpireIfNotExists(b)",
        json!(
            kve.set_with_expire_if_not_exists("b", &json!("new"), 5)
                .await
                .unwrap()
        ),
    );
    time.set(T0 + 60);
    let mut keys = kve.get_all_keys().await.unwrap();
    keys.sort();
    res.r("kve.getAllKeys", json!(keys));
    DatabaseStorageExpirable::garbage_collection(&conn, t.as_ref())
        .await
        .unwrap();

    // --- semaphore ---------------------------------------------------------
    let lock1 = DatabaseLockBackend::new(conn.clone(), t.clone());
    let lock2 = DatabaseLockBackend::new(conn.clone(), t.clone());
    res.r(
        "lock1.acquire(a)",
        json!(lock1.acquire("a", 30.0).await.unwrap()),
    );
    res.r(
        "lock1.acquire(a) again",
        json!(lock1.acquire("a", 60.0).await.unwrap()),
    );
    res.r(
        "lock2.acquire(a)",
        json!(lock2.acquire("a", 30.0).await.unwrap()),
    );
    res.r(
        "lock2.lockMayBeAvailable(a)",
        json!(lock2.lock_may_be_available("a").await.unwrap()),
    );
    res.r(
        "lock1.acquire(b, 0)",
        json!(lock1.acquire("b", 0.0).await.unwrap()),
    );
    time.advance(0.02);
    res.r(
        "lock2.lockMayBeAvailable(b)",
        json!(lock2.lock_may_be_available("b").await.unwrap()),
    );
    res.r(
        "lock2.acquire(b)",
        json!(lock2.acquire("b", 30.0).await.unwrap()),
    );
    lock1.release("a").await.unwrap();
    res.r(
        "lock2.acquire(a)",
        json!(lock2.acquire("a", 30.0).await.unwrap()),
    );
    let long = "long-lock-name-".repeat(20);
    res.r(
        "lock1.acquire(long)",
        json!(lock1.acquire(&long, 30.0).await.unwrap()),
    );
    res.r(
        "lock1.acquire(non-ascii)",
        json!(lock1.acquire("lock-ü", 30.0).await.unwrap()),
    );
    res.r(
        "lock1.acquire(c)",
        json!(lock1.acquire("c", 30.0).await.unwrap()),
    );
    lock2.release_all(None).await.unwrap();

    // --- queue -------------------------------------------------------------
    time.set(T0);
    let q = DatabaseQueue::new(conn.clone(), "rupal_q", t.clone());
    let i1 = q.create_item(&json!({"a": 1})).await.unwrap();
    let i2 = q.create_item(&json!("s")).await.unwrap();
    let i3 = q.create_item(&json!(3)).await.unwrap();
    let b = DatabaseQueue::new(conn.clone(), "drupal_batch:7", t.clone());
    b.create_item(&json!({"batch": true})).await.unwrap();
    res.r(
        "queue.ids",
        json!([i1.to_string(), i2.to_string(), i3.to_string()]),
    );
    res.r(
        "queue.numberOfItems",
        json!(q.number_of_items().await.unwrap()),
    );
    let c1 = q.claim_item(30).await.unwrap().unwrap();
    res.r(
        "queue.claim1",
        json!([c1.item_id.to_string(), c1.data, c1.created.to_string()]),
    );
    let c2 = q.claim_item(60).await.unwrap().unwrap();
    res.r(
        "queue.claim2",
        json!([c2.item_id.to_string(), c2.data, c2.created.to_string()]),
    );
    res.r(
        "queue.releaseItem",
        json!(q.release_item(c1.item_id).await.unwrap()),
    );
    let c3 = q.claim_item(10).await.unwrap().unwrap();
    res.r("queue.claim3", json!([c3.item_id.to_string(), c3.data]));
    q.delete_item(c2.item_id).await.unwrap();
    time.set(T0 + 20);
    q.garbage_collection().await.unwrap();
    res.r(
        "queue.delayItem",
        json!(q.delay_item(i3, 500).await.unwrap()),
    );
    res.r(
        "queue.numberOfItems after",
        json!(q.number_of_items().await.unwrap()),
    );
    let q2 = DatabaseQueue::new(conn.clone(), "rupal_q2", t.clone());
    q2.create_item(&json!("x")).await.unwrap();
    q2.delete_queue().await.unwrap();
    res.r(
        "queue2.numberOfItems",
        json!(q2.number_of_items().await.unwrap()),
    );
    time.set(T0 + 864_001 + 10);
    q.garbage_collection().await.unwrap();
    let c4 = q.claim_item(30).await.unwrap().unwrap();
    res.r("queue.claim4", json!([c4.item_id.to_string(), c4.data]));

    // --- flood -------------------------------------------------------------
    time.set(T0);
    let flood = DatabaseFlood::new(conn.clone(), t.clone());
    for _ in 0..3 {
        flood.register("ev", 3600, "id1").await.unwrap();
    }
    flood.register("ev", 60, "id2").await.unwrap();
    flood.register("other", 3600, "pfx-1").await.unwrap();
    flood.register("other", 3600, "pfx-2").await.unwrap();
    flood.register("other", 3600, "pfxno").await.unwrap();
    res.r(
        "flood.isAllowed(ev, 3)",
        json!(flood.is_allowed("ev", 3, 3600, "id1").await.unwrap()),
    );
    res.r(
        "flood.isAllowed(ev, 4)",
        json!(flood.is_allowed("ev", 4, 3600, "id1").await.unwrap()),
    );
    time.set(T0 + 120);
    res.r(
        "flood.isAllowed(ev, 1, 60, id2)",
        json!(flood.is_allowed("ev", 1, 60, "id2").await.unwrap()),
    );
    res.r(
        "flood.isAllowed(ev, 1, 3600, id2)",
        json!(flood.is_allowed("ev", 1, 3600, "id2").await.unwrap()),
    );
    flood.clear("ev", "id1").await.unwrap();
    flood.clear_by_prefix("other", "pfx").await.unwrap();
    flood.register("ev", 10, "id3").await.unwrap();
    time.set(T0 + 3000);
    flood.garbage_collection().await.unwrap();

    // --- cache -------------------------------------------------------------
    time.set(T0);
    let checksum = Arc::new(DatabaseCacheTagsChecksum::new(conn.clone()));
    let cache = DatabaseBackend::new(
        conn.clone(),
        checksum.clone(),
        "rupal",
        t.clone(),
        Some(rupal_cache::storage::DEFAULT_MAX_ROWS),
    );
    let long_cid = "cid-".repeat(80);
    cache
        .set("a", json!("string data"), CACHE_PERMANENT, &[])
        .await
        .unwrap();
    cache
        .set(
            "b",
            json!({"x": 1}),
            T0 + 100,
            &s(&["tag2", "tag1", "tag1"]),
        )
        .await
        .unwrap();
    cache
        .set("c", json!(5), CACHE_PERMANENT, &s(&["tag1"]))
        .await
        .unwrap();
    cache
        .set(&long_cid, json!("long"), CACHE_PERMANENT, &[])
        .await
        .unwrap();
    cache
        .set("cid-ü", json!("unicode"), CACHE_PERMANENT, &[])
        .await
        .unwrap();
    cache
        .set("sp ", json!("space"), CACHE_PERMANENT, &[])
        .await
        .unwrap();
    cache
        .set_multiple(vec![
            ("m1".into(), CacheSet::new("one").tags(&["tag3"])),
            ("m2".into(), CacheSet::new("two").expire(T0 + 5)),
        ])
        .await
        .unwrap();
    let get = |cid: String, allow: bool| {
        let cache = &cache;
        async move {
            match cache.get(&cid, allow).await.unwrap() {
                Some(i) => {
                    json!({"cid": i.cid, "data": i.data, "expire": i.expire, "tags": i.tags, "valid": i.valid, "checksum": i.checksum})
                }
                None => json!(false),
            }
        }
    };
    res.r("cache.get(a)", get("a".into(), false).await);
    res.r("cache.get(b)", get("b".into(), false).await);
    res.r("cache.get(long)", get(long_cid.clone(), false).await);
    res.r("cache.get(unicode)", get("cid-ü".into(), false).await);
    res.r("cache.get(sp )", get("sp ".into(), false).await);
    checksum.invalidate_tags(&s(&["tag1"])).await.unwrap();
    checksum.invalidate_tags(&s(&["tag1"])).await.unwrap();
    TagInvalidator::reset(checksum.as_ref());
    checksum
        .invalidate_tags(&s(&["tag1", "tag3"]))
        .await
        .unwrap();
    res.r("cache.get(c)", get("c".into(), false).await);
    res.r("cache.get(c, allow_invalid)", get("c".into(), true).await);
    cache
        .set("d", json!("after"), CACHE_PERMANENT, &s(&["tag1"]))
        .await
        .unwrap();
    res.r("cache.get(d)", get("d".into(), false).await);
    cache.invalidate("a").await.unwrap();
    res.r("cache.get(a) invalidated", get("a".into(), false).await);
    let mut cids = s(&["a", "b", "zz", "m1"]);
    let found = cache.get_multiple(&mut cids, false).await.unwrap();
    res.r(
        "cache.getMultiple found",
        json!(found.iter().map(|i| i.cid.clone()).collect::<Vec<_>>()),
    );
    res.r("cache.getMultiple misses", json!(cids));
    time.set(T0 + 200);
    res.r("cache.get(b) expired", get("b".into(), false).await);
    cache.garbage_collection().await.unwrap();
    cache.delete("sp ").await.unwrap();
    cache.delete_multiple(&s(&["m1"])).await.unwrap();

    // --- watchdog ----------------------------------------------------------
    let dblog = DbLog::new(conn.clone());
    dblog.install().await.unwrap();
    let base = LogMeta {
        channel: "rupal_test".into(),
        link: String::new(),
        uid: 3,
        request_uri: "http://example.com/x?y=1".into(),
        referer: String::new(),
        ip: "127.0.0.1".into(),
        timestamp: T0,
    };
    let ctx = |pairs: Vec<(&str, LogValue)>| -> Vec<(String, LogValue)> {
        pairs.into_iter().map(|(k, v)| (k.to_owned(), v)).collect()
    };
    dblog
        .log(
            RfcLogLevel::Error,
            "User {name} did %thing with @x and :url",
            &ctx(vec![
                ("name", "bob".into()),
                ("%thing", "stuff".into()),
                ("@x", 5i64.into()),
                ("not", "ignored".into()),
                (":url", "http://x.example/".into()),
                ("@b", true.into()),
                ("@n", LogValue::Null),
                ("@f", 1.5f64.into()),
            ]),
            &base,
        )
        .await
        .unwrap();
    let meta2 = LogMeta {
        channel: "c".repeat(70),
        link: "<a href=\"/x\">view</a>".into(),
        ..base.clone()
    };
    dblog
        .log(
            RfcLogLevel::Notice,
            "Plain @a message",
            &ctx(vec![("@a", "ü".into())]),
            &meta2,
        )
        .await
        .unwrap();
    let meta3 = LogMeta {
        uid: 0,
        ..base.clone()
    };
    dblog
        .log(
            RfcLogLevel::Debug,
            "No placeholders {a",
            &ctx(vec![("a", "x".into())]),
            &meta3,
        )
        .await
        .unwrap();

    // --- final rows --------------------------------------------------------
    let owners = [
        (lock1.lock_id().to_owned(), "lock1"),
        (lock2.lock_id().to_owned(), "lock2"),
    ];
    let mut rows = serde_json::Map::new();
    let mut put = |t: &str, v: Vec<J>| {
        if !v.is_empty() {
            rows.insert(t.to_owned(), J::Array(v));
        }
    };
    put(
        "key_value",
        fetch(
            &conn,
            "SELECT [collection], [name], [value] FROM {key_value} ORDER BY [collection], [name]",
        )
        .await
        .iter()
        .map(|r| {
            json!([
                str_of(r.get("collection")),
                str_of(r.get("name")),
                json_of(r.get("value"))
            ])
        })
        .collect(),
    );
    put(
        "key_value_expire",
        fetch(&conn, "SELECT [collection], [name], [value], [expire] FROM {key_value_expire} ORDER BY [collection], [name]")
            .await
            .iter()
            .map(|r| json!([str_of(r.get("collection")), str_of(r.get("name")), json_of(r.get("value")), int_of(r.get("expire"))]))
            .collect(),
    );
    put(
        "semaphore",
        fetch(
            &conn,
            "SELECT [name], [value] FROM {semaphore} ORDER BY [name]",
        )
        .await
        .iter()
        .map(|r| {
            let v = r.get_str("value").unwrap();
            let owner = owners.iter().find(|(id, _)| id == v).map_or(v, |(_, o)| o);
            json!([str_of(r.get("name")), owner])
        })
        .collect(),
    );
    put(
        "queue",
        fetch(
            &conn,
            "SELECT [item_id], [name], [data], [expire], [created] FROM {queue} ORDER BY [item_id]",
        )
        .await
        .iter()
        .map(|r| {
            json!([
                int_of(r.get("item_id")),
                str_of(r.get("name")),
                json_of(r.get("data")),
                int_of(r.get("expire")),
                int_of(r.get("created"))
            ])
        })
        .collect(),
    );
    put(
        "flood",
        fetch(&conn, "SELECT [fid], [event], [identifier], [timestamp], [expiration] FROM {flood} ORDER BY [fid]")
            .await
            .iter()
            .map(|r| json!([int_of(r.get("fid")), str_of(r.get("event")), str_of(r.get("identifier")), int_of(r.get("timestamp")), int_of(r.get("expiration"))]))
            .collect(),
    );
    put(
        "cache_rupal",
        fetch(&conn, "SELECT [cid], [data], [expire], [serialized], [tags], [checksum] FROM {cache_rupal} ORDER BY [cid]")
            .await
            .iter()
            .map(|r| {
                let serialized = r.get_i64("serialized").unwrap();
                // Rupal JSON (2) stands where PHP has serialize() data (1).
                let (data, php_serialized) = match serialized {
                    0 => (str_of(r.get("data")), 0),
                    2 => (J::Null, 1),
                    other => panic!("unexpected serialized = {other}"),
                };
                json!([str_of(r.get("cid")), data, int_of(r.get("expire")), php_serialized, str_of(r.get("tags")), str_of(r.get("checksum"))])
            })
            .collect(),
    );
    put(
        "cachetags",
        fetch(
            &conn,
            "SELECT [tag], [invalidations] FROM {cachetags} ORDER BY [tag]",
        )
        .await
        .iter()
        .map(|r| json!([str_of(r.get("tag")), int_of(r.get("invalidations"))]))
        .collect(),
    );
    let b64 = base64::engine::general_purpose::STANDARD;
    put(
        "watchdog",
        fetch(&conn, "SELECT * FROM {watchdog} ORDER BY [wid]")
            .await
            .iter()
            .map(|r| {
                let vars = match r.get("variables") {
                    Some(Value::Bytes(b)) => b.clone(),
                    Some(Value::Str(s)) => s.clone().into_bytes(),
                    other => panic!("variables: {other:?}"),
                };
                json!([
                    int_of(r.get("wid")),
                    int_of(r.get("uid")),
                    str_of(r.get("type")),
                    str_of(r.get("message")),
                    b64.encode(vars),
                    int_of(r.get("severity")),
                    str_of(r.get("link")),
                    str_of(r.get("location")),
                    str_of(r.get("referer")),
                    str_of(r.get("hostname")),
                    int_of(r.get("timestamp")),
                ])
            })
            .collect(),
    );
    (res.0, rows)
}

async fn run_driver(url: &str, dir: &str) {
    let conn = Arc::new(
        Connection::connect(
            url,
            ConnectionOptions {
                prefix: PREFIX.into(),
                ..ConnectionOptions::default()
            },
        )
        .await
        .unwrap(),
    );
    drop_tables(&conn).await;
    let (results, rows) = run_sequence(conn.clone()).await;
    drop_tables(&conn).await;

    let fx = load(dir);
    let php_results = fx["results"].as_array().unwrap();
    assert_eq!(results.len(), php_results.len(), "{dir}: result count");
    let mut ok = 0;
    for (ours, php) in results.iter().zip(php_results) {
        assert_eq!(ours, php, "{dir}: result {}", php[0]);
        ok += 1;
    }
    let php_rows = fx["rows"].as_object().unwrap();
    let mut tables = 0;
    for t in TABLES {
        assert_eq!(rows.get(t), php_rows.get(t), "{dir}: final rows of {t}");
        tables += 1;
    }
    println!(
        "{dir}: {ok}/{} results and {tables}/8 tables equal to PHP",
        php_results.len()
    );
}

fn env_url(name: &str) -> Option<String> {
    rupal_test_support::env(name)
}

#[tokio::test]
async fn parity_sqlite() {
    let dir = std::env::temp_dir().join(format!("rupal-kv-parity-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("test.sqlite");
    run_driver(&format!("sqlite://{}", file.display()), "sqlite").await;
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn parity_mysql() {
    if let Some(url) = env_url("RUPAL_TEST_MYSQL_URL") {
        run_driver(&url, "mysql").await;
    }
}

#[tokio::test]
async fn parity_mariadb() {
    if let Some(url) = env_url("RUPAL_TEST_MARIADB_URL") {
        run_driver(&url, "mariadb").await;
    }
}

#[tokio::test]
async fn parity_pgsql() {
    if let Some(url) = env_url("RUPAL_TEST_PGSQL_URL") {
        run_driver(&url, "pgsql").await;
    }
}

/// Reads the `state` collection of a PHP Drupal site (read only): values that
/// PHP wrote with `serialize()` decode through the PHP read fallback.
async fn read_php_state(url: &str, name: &str) {
    let conn = Arc::new(
        Connection::connect(url, ConnectionOptions::default())
            .await
            .unwrap(),
    );
    let state = DatabaseStorage::new(conn, "state");
    let all = state.get_all().await.unwrap();
    assert!(!all.is_empty(), "{name}: the site has state values");
    let get = |k: &str| all.iter().find(|(n, _)| n == k).map(|(_, v)| v.clone());
    assert_eq!(get("install_task"), Some(json!("done")), "{name}");
    assert!(get("install_time").unwrap().is_i64(), "{name}");
    let roots = get("router.path_roots").unwrap();
    assert!(
        roots.as_array().unwrap().iter().all(J::is_string),
        "{name}: router.path_roots is a list"
    );
    println!("{name}: {} PHP state values read", all.len());
}

#[tokio::test]
async fn php_state_values_are_readable() {
    for (var, name) in [
        ("RUPAL_TEST_MYSQL_URL", "mysql"),
        ("RUPAL_TEST_MARIADB_URL", "mariadb"),
        ("RUPAL_TEST_PGSQL_URL", "pgsql"),
    ] {
        if let Some(url) = env_url(var) {
            read_php_state(&url, name).await;
        }
    }
}
