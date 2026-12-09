//! `hook_cron()` and `fetch()` against a local fixture server (no live
//! network) on a SQLite temp database: the stored rows are PHP
//! `serialize()` data, the interval is respected, a stored feed is read
//! without HTTP, a bad body is "Invalid format".

// Integration test helpers may unwrap and panic.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::sync::Arc;

use rupal_database::{Args, Connection, ConnectionOptions};
use rupal_module_announcements_feed::fetcher::{ExpirableStore, KeyValue, LogContext};
use rupal_module_announcements_feed::{FeedError, Fetcher, cron};
use rupal_php_compat::{PhpArray, Value};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

async fn sqlite(name: &str) -> Arc<Connection> {
    let dir = std::env::temp_dir().join(format!("rupal-af-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let url = format!("sqlite://{}", dir.join("t.sqlite").display());
    let conn = Arc::new(
        Connection::connect(&url, ConnectionOptions::default())
            .await
            .unwrap(),
    );
    // The tables (the stores of rupal-keyvalue make them on first write).
    rupal_keyvalue::DatabaseStorage::new(Arc::clone(&conn), "x")
        .delete_all()
        .await
        .unwrap();
    use rupal_keyvalue::KeyValueStore;
    rupal_keyvalue::DatabaseStorage::new(Arc::clone(&conn), "x")
        .set("x", &serde_json::json!(1))
        .await
        .unwrap();
    let time: Arc<dyn rupal_kernel::TimeInterface> = Arc::new(rupal_kernel::ManualTime::new(1));
    use rupal_keyvalue::KeyValueStoreExpirable;
    rupal_keyvalue::DatabaseStorageExpirable::new(Arc::clone(&conn), "x", time)
        .set_with_expire("x", &serde_json::json!(1), 10)
        .await
        .unwrap();
    let mut settings = PhpArray::new();
    settings.insert("max_age", Value::Int(86400));
    settings.insert("cron_interval", Value::Int(21600));
    settings.insert("limit", Value::Int(10));
    let storage = rupal_config::DatabaseStorage::without_caches(&conn);
    storage.ensure_table().await.unwrap();
    storage
        .write("", "announcements_feed.settings", &Value::Array(settings))
        .await
        .unwrap();
    conn
}

/// Serves `body` with `status` to every connection; returns the URL.
async fn serve(
    status: &'static str,
    body: Vec<u8>,
) -> (String, Arc<std::sync::atomic::AtomicUsize>) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let hits = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let counter = Arc::clone(&hits);
    tokio::spawn(async move {
        loop {
            let Ok((mut s, _)) = listener.accept().await else {
                return;
            };
            counter.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            let body = body.clone();
            tokio::spawn(async move {
                let mut buf = [0u8; 4096];
                let _ = s.read(&mut buf).await;
                let head = format!(
                    "HTTP/1.1 {status}\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n",
                    body.len()
                );
                let _ = s.write_all(head.as_bytes()).await;
                let _ = s.write_all(&body).await;
            });
        }
    });
    (format!("http://{addr}/announcements.json"), hits)
}

fn client() -> reqwest::Client {
    reqwest::Client::builder().no_proxy().build().unwrap()
}

async fn raw(conn: &Connection, table: &str, name: &str) -> Vec<u8> {
    let mut args = Args::new();
    args.add(":n", name);
    let sql = format!(
        "SELECT [value] FROM {{{table}}} WHERE [collection] = 'announcements_feed' AND [name] = :n"
    );
    match conn.fetch_field(&sql, &args).await.unwrap() {
        Some(rupal_database::Value::Bytes(b)) => b,
        Some(rupal_database::Value::Str(s)) => s.into_bytes(),
        other => panic!("no row {name}: {other:?}"),
    }
}

#[tokio::test]
async fn cron_fetches_once_per_interval_and_stores_php_data() {
    let conn = sqlite("cron").await;
    let feed = std::fs::read(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/feed.json"
    ))
    .unwrap();
    let (url, hits) = serve("200 OK", feed).await;
    let t0 = 1_800_000_000;
    assert!(cron(&conn, &client(), &url, t0).await.unwrap());
    assert_eq!(hits.load(std::sync::atomic::Ordering::SeqCst), 1);
    // `last_fetch` and the feed are PHP serialize() data.
    assert_eq!(
        raw(&conn, "key_value", "last_fetch").await,
        b"i:1800000000;"
    );
    let stored = raw(&conn, "key_value_expire", "announcements").await;
    let php = rupal_php_compat::unserialize(&stored).unwrap();
    let ids: Vec<String> = php
        .as_array()
        .unwrap()
        .iter()
        .map(|(k, v)| format!("{k:?}={}", v.get("id").and_then(Value::as_str).unwrap()))
        .collect();
    assert_eq!(
        ids,
        ["Int(0)=3001", "Int(1)=3002", "Int(4)=3005", "Int(5)=3006"]
    );
    // Within the interval: no request.
    assert!(!cron(&conn, &client(), &url, t0 + 21600).await.unwrap());
    assert_eq!(hits.load(std::sync::atomic::Ordering::SeqCst), 1);
    assert!(cron(&conn, &client(), &url, t0 + 21601).await.unwrap());
    assert_eq!(hits.load(std::sync::atomic::Ordering::SeqCst), 2);
    // fetch(FALSE) reads the stored feed (the server is not asked).
    let f = Fetcher {
        conn: Arc::clone(&conn),
        client: client(),
        feed_url: "http://127.0.0.1:9/unreachable".into(),
        request_time: t0 + 100,
        log: LogContext::default(),
    };
    let items = f.fetch(false).await.unwrap();
    assert_eq!(
        items.iter().map(|a| a.id.as_str()).collect::<Vec<_>>(),
        ["3002", "3005", "3001", "3006"]
    );
    assert_eq!(items[0].content(), "Meet the community.");
    // After max_age the row has expired: the unreachable URL fails.
    let late = Fetcher {
        request_time: t0 + 21601 + 86400,
        ..f.clone()
    };
    assert!(matches!(late.fetch(false).await, Err(FeedError::Http(_))));
    assert!(
        ExpirableStore::new(&conn, t0 + 21601 + 86400)
            .get("announcements")
            .await
            .unwrap()
            .is_none()
    );
    assert_eq!(
        KeyValue::new(&conn, "announcements_feed")
            .get("last_fetch")
            .await
            .unwrap(),
        Some(Value::Int(t0 + 21601))
    );
}

#[tokio::test]
async fn bad_feeds_fail_like_php() {
    let conn = sqlite("bad").await;
    let (url, _) = serve("200 OK", b"{\"version\":\"x\"}".to_vec()).await;
    let f = Fetcher {
        conn: Arc::clone(&conn),
        client: client(),
        feed_url: url,
        request_time: 1000,
        log: LogContext::default(),
    };
    assert!(matches!(
        f.fetch(false).await,
        Err(FeedError::InvalidFormat)
    ));
    let (url, _) = serve("404 Not Found", b"nope".to_vec()).await;
    let f = Fetcher { feed_url: url, ..f };
    match f.fetch(true).await {
        Err(FeedError::Http(m)) => assert!(m.contains("404 Not Found"), "{m}"),
        other => panic!("{other:?}"),
    }
}
