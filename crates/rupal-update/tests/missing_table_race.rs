//! Reads of `key_value_expire` while another task makes the table (SQLite,
//! the one-connection pool of `rupal serve`).
//!
//! A new site has no `key_value_expire`: PHP and Rupal make it on the first
//! write. `rupal serve` runs automated cron after the first response, and the
//! update module's cron writes the table while the next request (`/admin`:
//! `update_page_top()` reads `update_available_releases`) reads it. The read
//! failed with "no such table", then `catchException()`'s `tableExists()`
//! found the table that cron had just made and returned the error: a 500 in
//! about 1 of 20 standalone checks.

// Integration test helpers may unwrap and panic.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::sync::Arc;

use rupal_database::{Connection, ConnectionOptions};
use rupal_php_compat::Value;
use rupal_update::bookkeeping::PhpKeyValueExpirable;

const ROUNDS: usize = 40;
const READERS: usize = 6;
const READS: usize = 30;

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn reads_while_cron_makes_the_table_find_nothing_instead_of_failing() {
    let dir = tempfile::tempdir().unwrap();
    let url = format!(
        "sqlite://{}?mode=rwc",
        dir.path().join("race.sqlite").display()
    );
    let conn = Arc::new(
        Connection::connect(&url, ConnectionOptions::default())
            .await
            .unwrap(),
    );
    let mut errors = Vec::new();
    for round in 0..ROUNDS {
        let _ = conn.drop_table("key_value_expire").await;
        let mut readers = Vec::new();
        for _ in 0..READERS {
            let conn = Arc::clone(&conn);
            readers.push(tokio::spawn(async move {
                let store = PhpKeyValueExpirable::new(&conn, "update_available_releases", 100);
                for _ in 0..READS {
                    if let Err(e) = store.get("drupal").await {
                        return Err(e.to_string());
                    }
                    if let Err(e) = store.get_all().await {
                        return Err(e.to_string());
                    }
                    tokio::task::yield_now().await;
                }
                Ok(())
            }));
        }
        // The cron run: makes the table with its first write, part-way
        // through the readers' work.
        let writer = {
            let conn = Arc::clone(&conn);
            tokio::spawn(async move {
                for _ in 0..(round % 7) * 3 {
                    tokio::task::yield_now().await;
                }
                PhpKeyValueExpirable::new(&conn, "update", 100)
                    .set_with_expire("fetch_failures", &Value::Int(1), 3600)
                    .await
                    .unwrap();
            })
        };
        for r in readers {
            if let Err(e) = r.await.unwrap() {
                errors.push(format!("round {round}: {e}"));
            }
        }
        writer.await.unwrap();
    }
    assert!(
        errors.is_empty(),
        "{} of {} readers failed; first: {}",
        errors.len(),
        ROUNDS * READERS,
        errors[0]
    );
}
