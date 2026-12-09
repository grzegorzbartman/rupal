//! Transactions of concurrent requests.
//!
//! PHP Drupal has one database connection per request (per PHP process), so
//! a transaction of one request never contains the queries of another.
//! `rupal serve` shares one [`Connection`] between all requests; each request
//! runs in its own [`DatabaseScope`], which owns the transaction state.
//!
//! - SQLite runs always (temp file).
//! - MySQL, MariaDB and PostgreSQL run when `RUPAL_TEST_MYSQL_URL`,
//!   `RUPAL_TEST_MARIADB_URL`, `RUPAL_TEST_PGSQL_URL` are set (see
//!   `tests/live.rs`).
//!
//! The tests create and drop only tables named `rupal_test_dbtx_*`.

// Integration test helpers may unwrap and panic.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::sync::Arc;
use std::time::Duration;

use rupal_database::schema::{ColumnType, DefaultValue, FieldSpec, KeyColumn, TableSpec};
use rupal_database::{Connection, ConnectionOptions, DatabaseScope, Driver, args};

fn spec() -> TableSpec {
    TableSpec {
        fields: vec![(
            "id".into(),
            FieldSpec::of(ColumnType::Int)
                .not_null(true)
                .default_value(DefaultValue::Int(0)),
        )],
        primary_key: vec![KeyColumn::new("id")],
        ..TableSpec::default()
    }
}

async fn ids(c: &Connection, table: &str) -> Vec<i64> {
    c.fetch_all(
        &format!("SELECT [id] FROM {{{table}}} ORDER BY [id]"),
        &args![],
    )
    .await
    .unwrap()
    .iter()
    .map(|r| r.get_i64("id").unwrap())
    .collect()
}

async fn insert(c: &Connection, table: &str, id: i64) {
    let mut q = c.insert(table);
    q.set([("id", id)]);
    c.execute_insert(&q).await.unwrap();
}

async fn fresh_table(c: &Connection, table: &str) {
    if c.table_exists(table).await.unwrap() {
        c.drop_table(table).await.unwrap();
    }
    c.create_table(table, &spec()).await.unwrap();
}

/// Request A opens a transaction, writes, and rolls back. Request B writes
/// outside any transaction while A's transaction is open. B's row must stay.
async fn rollback_does_not_take_other_requests(c: Arc<Connection>) {
    let table = "rupal_test_dbtx_a";
    fresh_table(&c, table).await;
    let (opened_tx, opened_rx) = tokio::sync::oneshot::channel::<()>();
    let (written_tx, written_rx) = tokio::sync::oneshot::channel::<()>();

    let ca = Arc::clone(&c);
    let a = tokio::spawn(DatabaseScope::new().run(async move {
        let tx = ca.start_transaction(None).await.unwrap();
        insert(&ca, table, 1).await;
        opened_tx.send(()).unwrap();
        // MySQL and PostgreSQL: B writes at once. SQLite has one writer: B
        // waits for this transaction (busy timeout), so do not wait forever.
        let _ = tokio::time::timeout(Duration::from_millis(500), written_rx).await;
        assert!(ca.in_transaction().await, "A is in its transaction");
        tx.rollback(&ca).await.unwrap();
    }));
    let cb = Arc::clone(&c);
    let b = tokio::spawn(DatabaseScope::new().run(async move {
        opened_rx.await.unwrap();
        assert!(!cb.in_transaction().await, "B does not see A's transaction");
        insert(&cb, table, 2).await;
        let _ = written_tx.send(());
    }));
    a.await.unwrap();
    b.await.unwrap();
    let d = c.driver();
    assert_eq!(ids(&c, table).await, vec![2], "{d}: B's row persists");
    c.drop_table(table).await.unwrap();
}

/// Two requests with their own transactions: one commits, one rolls back.
/// Each sees its own uncommitted row only.
async fn two_transactions_are_isolated(c: Arc<Connection>) {
    if c.driver() == Driver::Sqlite {
        // One writer at a time: covered by the test above.
        return;
    }
    let table = "rupal_test_dbtx_b";
    fresh_table(&c, table).await;
    let barrier = Arc::new(tokio::sync::Barrier::new(2));
    let run = |id: i64, commit: bool| {
        let c = Arc::clone(&c);
        let barrier = Arc::clone(&barrier);
        tokio::spawn(DatabaseScope::new().run(async move {
            let tx = c.start_transaction(None).await.unwrap();
            insert(&c, table, id).await;
            barrier.wait().await;
            // Each request sees only its own uncommitted row.
            assert_eq!(ids(&c, table).await, vec![id]);
            assert_eq!(c.transaction_depth().await, 1);
            barrier.wait().await;
            if commit {
                tx.commit(&c).await.unwrap();
            } else {
                tx.rollback(&c).await.unwrap();
            }
        }))
    };
    let a = run(10, true);
    let b = run(20, false);
    a.await.unwrap();
    b.await.unwrap();
    assert_eq!(ids(&c, table).await, vec![10]);
    c.drop_table(table).await.unwrap();
}

/// A request that ends while a `Transaction` object was dropped without
/// commit: PHP 12 commits it (`Transaction::__destruct()`, deprecated; and
/// `Database::commitAllOnShutdown()`). A request future that is cancelled
/// (dropped) in the middle of a transaction rolls back: the pinned
/// connection is closed, never returned to the pool inside a transaction.
async fn scope_end_and_cancel(c: Arc<Connection>) {
    let table = "rupal_test_dbtx_c";
    fresh_table(&c, table).await;
    let cc = Arc::clone(&c);
    DatabaseScope::new()
        .run(async move {
            let _dropped = cc.start_transaction(None).await.unwrap();
            insert(&cc, table, 1).await;
        })
        .await;
    assert_eq!(ids(&c, table).await, vec![1], "dropped transaction commits");

    let cc = Arc::clone(&c);
    let (opened_tx, opened_rx) = tokio::sync::oneshot::channel::<()>();
    let task = tokio::spawn(DatabaseScope::new().run(async move {
        let tx = cc.start_transaction(None).await.unwrap();
        insert(&cc, table, 2).await;
        opened_tx.send(()).unwrap();
        std::future::pending::<()>().await;
        tx.commit(&cc).await.unwrap();
    }));
    opened_rx.await.unwrap();
    task.abort();
    assert!(task.await.unwrap_err().is_cancelled());
    // The pool must not hand out a connection with an open transaction.
    for _ in 0..4 {
        let rows = DatabaseScope::new().run(ids(&c, table)).await;
        assert_eq!(
            rows,
            vec![1],
            "{}: cancelled request rolled back",
            c.driver()
        );
    }
    // A savepoint inside a scope still works after that.
    let cc = Arc::clone(&c);
    DatabaseScope::new()
        .run(async move {
            let root = cc.start_transaction(None).await.unwrap();
            insert(&cc, table, 3).await;
            let sp = cc.start_transaction(None).await.unwrap();
            assert_eq!(sp.name(), "savepoint_1");
            insert(&cc, table, 4).await;
            sp.rollback(&cc).await.unwrap();
            root.commit(&cc).await.unwrap();
        })
        .await;
    assert_eq!(ids(&c, table).await, vec![1, 3]);
    c.drop_table(table).await.unwrap();
}

/// The scope counts the statements of its request.
async fn scope_counts_queries(c: Arc<Connection>) {
    let scope = DatabaseScope::new();
    let cc = Arc::clone(&c);
    Arc::clone(&scope)
        .run(async move {
            cc.fetch_all("SELECT 1 AS [one]", &args![]).await.unwrap();
            cc.query("SELECT 1", &args![]).await.unwrap();
        })
        .await;
    assert_eq!(scope.query_count(), 2);
}

async fn run(url: &str) {
    let opts = ConnectionOptions {
        max_connections: Some(4),
        ..ConnectionOptions::default()
    };
    let c = Arc::new(Connection::connect(url, opts).await.unwrap());
    rollback_does_not_take_other_requests(Arc::clone(&c)).await;
    two_transactions_are_isolated(Arc::clone(&c)).await;
    scope_end_and_cancel(Arc::clone(&c)).await;
    scope_counts_queries(Arc::clone(&c)).await;
    println!("{}: concurrent transaction checks pass", c.driver());
}

fn env_url(name: &str) -> Option<String> {
    rupal_test_support::env(name)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn concurrent_sqlite() {
    let dir = std::env::temp_dir().join(format!("dbtx-concurrent-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let url = format!("sqlite://{}", dir.join("test.sqlite").display());
    run(&url).await;
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn concurrent_mysql() {
    let Some(url) = env_url("RUPAL_TEST_MYSQL_URL") else {
        return;
    };
    run(&url).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn concurrent_mariadb() {
    let Some(url) = env_url("RUPAL_TEST_MARIADB_URL") else {
        return;
    };
    run(&url).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn concurrent_pgsql() {
    let Some(url) = env_url("RUPAL_TEST_PGSQL_URL") else {
        return;
    };
    run(&url).await;
}
