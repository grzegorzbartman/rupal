//! PHP's `CacheTagsChecksumTrait::invalidateTags()` invalidates a tag at
//! most once per request (`$invalidatedTags`), until `getCurrentChecksum()`
//! (a cache write with the tag) forgets it. Inside a
//! `CacheTagsScope` (one request) `invalidate_tags_now()` and the checksum
//! services share that state; outside one every call increments.

// Integration test helpers may unwrap and panic.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use rupal_cache::{
    CACHE_PERMANENT, CacheBackend, CacheTagsChecksum, CacheTagsScope, DatabaseBackend,
    DatabaseCacheTagsChecksum, TagInvalidator, invalidate_tags_now,
};
use rupal_database::{Connection, ConnectionOptions};
use rupal_kernel::ManualTime;
use serde_json::json;
use std::sync::Arc;

fn s(v: &[&str]) -> Vec<String> {
    v.iter().map(|x| (*x).to_owned()).collect()
}

async fn count(conn: &Connection, tag: &str) -> i64 {
    conn.fetch_field(
        "SELECT [invalidations] FROM {cachetags} WHERE [tag] = :t",
        &rupal_database::args![":t" => tag],
    )
    .await
    .unwrap()
    .and_then(|v| v.as_i64())
    .unwrap_or(0)
}

async fn connect(name: &str) -> (Arc<Connection>, std::path::PathBuf) {
    let dir = std::env::temp_dir().join(format!("rupal-cache-once-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let url = format!("sqlite://{}", dir.join("t.sqlite").display());
    let conn = Connection::connect(&url, ConnectionOptions::default())
        .await
        .unwrap();
    for t in ["cache_t", "cachetags"] {
        conn.drop_table(t).await.unwrap();
    }
    // The first invalidation creates `cachetags` and counts nothing (PHP:
    // a new table has no checksums to change).
    invalidate_tags_now(&conn, &s(&["seed"])).await.unwrap();
    (Arc::new(conn), dir)
}

#[tokio::test]
async fn a_request_invalidates_a_tag_once() {
    let (conn, dir) = connect("req").await;
    // Outside a request scope (CLI): each call increments.
    invalidate_tags_now(&conn, &s(&["a"])).await.unwrap();
    invalidate_tags_now(&conn, &s(&["a", "a"])).await.unwrap();
    assert_eq!(count(&conn, "a").await, 2);

    let c = Arc::clone(&conn);
    CacheTagsScope::scope(async move {
        // The menu link delete: the tree save, the row delete and the
        // entity delete invalidate the same tags several times.
        invalidate_tags_now(&c, &s(&["a", "b"])).await.unwrap();
        invalidate_tags_now(&c, &s(&["a"])).await.unwrap();
        invalidate_tags_now(&c, &s(&["b", "c"])).await.unwrap();
        assert_eq!(count(&c, "a").await, 3);
        assert_eq!(count(&c, "b").await, 1);
        assert_eq!(count(&c, "c").await, 1);

        // A checksum service of the request shares the state: its own
        // invalidation of `a` is skipped too.
        let checksum = Arc::new(DatabaseCacheTagsChecksum::new(Arc::clone(&c)));
        checksum.invalidate_tags(&s(&["a"])).await.unwrap();
        assert_eq!(count(&c, "a").await, 3);

        // A cache write with `a` computes its checksum: the next
        // invalidation of `a` counts again (getCurrentChecksum()), and the
        // write's checksum reads the counter after the earlier increments.
        let bin = DatabaseBackend::new(
            Arc::clone(&c),
            Arc::clone(&checksum) as Arc<dyn CacheTagsChecksum>,
            "t",
            Arc::new(ManualTime::new(1_767_225_600)),
            None,
        );
        bin.set("x", json!(1), CACHE_PERMANENT, &s(&["a"]))
            .await
            .unwrap();
        assert!(bin.get("x", false).await.unwrap().is_some());
        invalidate_tags_now(&c, &s(&["a", "b"])).await.unwrap();
        assert_eq!(count(&c, "a").await, 4);
        assert_eq!(count(&c, "b").await, 1);
        // The request's counter cache forgot `a`: the item is invalid.
        assert!(bin.get("x", false).await.unwrap().is_none());
    })
    .await;

    // The next request starts with an empty state.
    let c = Arc::clone(&conn);
    CacheTagsScope::scope(async move {
        invalidate_tags_now(&c, &s(&["a", "b"])).await.unwrap();
        invalidate_tags_now(&c, &s(&["b"])).await.unwrap();
    })
    .await;
    assert_eq!(count(&conn, "a").await, 5);
    assert_eq!(count(&conn, "b").await, 2);
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn an_invalidation_in_a_rolled_back_transaction_is_dropped_once() {
    let (conn, dir) = connect("tx").await;
    let c = Arc::clone(&conn);
    let scope = rupal_database::DatabaseScope::new();
    scope
        .run(CacheTagsScope::scope(async move {
            // Committed: one increment, like rootTransactionEndCallback(TRUE).
            let tx = c.start_transaction(None).await.unwrap();
            invalidate_tags_now(&c, &s(&["t1"])).await.unwrap();
            invalidate_tags_now(&c, &s(&["t1"])).await.unwrap();
            tx.commit(&c).await.unwrap();
            assert_eq!(count(&c, "t1").await, 1);
            // Rolled back: dropped, and the tag stays invalidated for the
            // request (PHP keeps `$invalidatedTags[$tag]`).
            let tx = c.start_transaction(None).await.unwrap();
            invalidate_tags_now(&c, &s(&["t2"])).await.unwrap();
            tx.rollback(&c).await.unwrap();
            invalidate_tags_now(&c, &s(&["t2"])).await.unwrap();
            assert_eq!(count(&c, "t2").await, 0);
        }))
        .await;
    let _ = std::fs::remove_dir_all(&dir);
}
