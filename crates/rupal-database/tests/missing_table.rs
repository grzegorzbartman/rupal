//! `Error::is_missing_table()` and `Connection::missing_table()`: PHP's
//! `catchException()` decision ("the statement failed because its table does
//! not exist yet") taken from the error, not only from a later
//! `tableExists()`. Tables such as `key_value_expire` and the cache bins are
//! made on their first write; when another request or the after-response
//! cron run makes one between a read's failure and the check, the check
//! finds the table and the empty read became a 500.
//!
//! - SQLite runs always (temp file).
//! - MySQL, MariaDB and PostgreSQL run when `RUPAL_TEST_MYSQL_URL`,
//!   `RUPAL_TEST_MARIADB_URL`, `RUPAL_TEST_PGSQL_URL` are set (see
//!   `tests/live.rs`).
//!
//! The tests create and drop only the table `rupal_test_missing_t`.

// Integration test helpers may unwrap and panic.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use rupal_database::schema::{ColumnType, DefaultValue, FieldSpec, KeyColumn, TableSpec};
use rupal_database::{Connection, ConnectionOptions, args};

const TABLE: &str = "rupal_test_missing_t";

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

async fn run(c: &Connection) {
    let _ = c.drop_table(TABLE).await;
    let select = format!("SELECT [id] FROM {{{TABLE}}}");

    // A read of a missing table: the error says so.
    let missing = c.fetch_all(&select, &args![]).await.unwrap_err();
    assert!(missing.is_missing_table(), "{}: {missing}", c.driver());
    assert!(c.missing_table(TABLE, &missing).await.unwrap());

    // The race: another request makes the table after the read failed. The
    // read still found nothing; the decision must not depend on the table
    // existing now (before the fix: `tableExists()` only, an error → 500).
    c.create_table(TABLE, &spec()).await.unwrap();
    assert!(
        c.missing_table(TABLE, &missing).await.unwrap(),
        "{}: a table made after the failed read hides the missing-table error",
        c.driver()
    );

    // Other errors are not a missing table, whether the table exists or not.
    let syntax = c
        .fetch_all(&format!("SELECT FROM WHERE {{{TABLE}}}"), &args![])
        .await
        .unwrap_err();
    assert!(!syntax.is_missing_table(), "{}: {syntax}", c.driver());
    assert!(!c.missing_table(TABLE, &syntax).await.unwrap());
    // (An unknown function: SQLite reads an unknown quoted column as a
    // string literal.)
    let function = c
        .fetch_all(
            &format!("SELECT rupal_no_such_function([id]) FROM {{{TABLE}}}"),
            &args![],
        )
        .await
        .unwrap_err();
    assert!(!function.is_missing_table(), "{}: {function}", c.driver());
    assert!(!c.missing_table(TABLE, &function).await.unwrap());
    c.query(
        &format!("INSERT INTO {{{TABLE}}} ([id]) VALUES (1)"),
        &args![],
    )
    .await
    .unwrap();
    let duplicate = c
        .query(
            &format!("INSERT INTO {{{TABLE}}} ([id]) VALUES (1)"),
            &args![],
        )
        .await
        .unwrap_err();
    assert!(!duplicate.is_missing_table(), "{}: {duplicate}", c.driver());

    // An error that does not say, on a table that is missing: PHP's
    // `tableExists()` check still decides.
    c.drop_table(TABLE).await.unwrap();
    assert!(c.missing_table(TABLE, &syntax).await.unwrap());
    println!("{}: missing table checks pass", c.driver());
}

#[tokio::test]
async fn missing_table_sqlite() {
    let dir = std::env::temp_dir().join(format!("db-missing-table-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let url = format!("sqlite://{}", dir.join("t.sqlite").display());
    let c = Connection::connect(&url, ConnectionOptions::default())
        .await
        .unwrap();
    run(&c).await;
    drop(c);
    let _ = std::fs::remove_dir_all(&dir);
}

async fn live(name: &str) {
    let Some(url) = rupal_test_support::env(name) else {
        return;
    };
    let c = Connection::connect(&url, ConnectionOptions::default())
        .await
        .unwrap();
    run(&c).await;
}

#[tokio::test]
async fn missing_table_mysql() {
    live("RUPAL_TEST_MYSQL_URL").await;
}

#[tokio::test]
async fn missing_table_mariadb() {
    live("RUPAL_TEST_MARIADB_URL").await;
}

#[tokio::test]
async fn missing_table_pgsql() {
    live("RUPAL_TEST_PGSQL_URL").await;
}
