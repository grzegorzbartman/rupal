//! Live tests against real databases: the same query sequence as
//! `generate.php` runs with the Rust builders; result rows, final table
//! contents, schema introspection and schema operation results must equal the
//! PHP results in the golden fixtures.
//!
//! - SQLite runs always (temp file).
//! - MySQL, MariaDB and PostgreSQL run only when these variables are set:
//!   `RUPAL_TEST_MYSQL_URL=mysql://db:db@127.0.0.1:<port>/db`,
//!   `RUPAL_TEST_MARIADB_URL=mysql://db:db@127.0.0.1:<port>/db`,
//!   `RUPAL_TEST_PGSQL_URL=postgres://db:db@127.0.0.1:<port>/db`.
//!   Port: `su - dev -c "cd ~/rupal-ref && ddev describe -j"` ->
//!   `raw.dbinfo.published_port` (see `docs/guides/database.md`).
//!
//! The tests create and drop only tables named `rupal_test_*`.

// Integration test helpers may unwrap and panic.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::{Built, build};
use rupal_database::schema::{
    ColumnSize, ColumnType, DefaultValue, FieldSpec, KeyColumn, TableSpec,
};
use rupal_database::{Connection, ConnectionOptions, Driver, Error, MergeStatus, Row, args};
use serde_json::Value as J;

fn load(dir: &str) -> J {
    let path = format!(
        "{}/tests/fixtures/{dir}/fixtures.json",
        env!("CARGO_MANIFEST_DIR")
    );
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

fn f(t: ColumnType) -> FieldSpec {
    FieldSpec::of(t)
}

/// The test tables of `generate.php` (array form).
fn test_tables() -> Vec<(&'static str, TableSpec)> {
    use DefaultValue as D;
    vec![
        (
            "rupal_test_node",
            TableSpec {
                fields: vec![
                    (
                        "nid".into(),
                        f(ColumnType::Serial).unsigned(true).not_null(true),
                    ),
                    (
                        "type".into(),
                        f(ColumnType::VarcharAscii)
                            .length(32)
                            .not_null(true)
                            .default_value(D::Str(String::new())),
                    ),
                    (
                        "title".into(),
                        f(ColumnType::Varchar)
                            .length(255)
                            .not_null(true)
                            .default_value(D::Str(String::new())),
                    ),
                    (
                        "uid".into(),
                        f(ColumnType::Int)
                            .unsigned(true)
                            .not_null(true)
                            .default_value(D::Int(0)),
                    ),
                    (
                        "status".into(),
                        f(ColumnType::Int)
                            .size(ColumnSize::Tiny)
                            .not_null(true)
                            .default_value(D::Int(1)),
                    ),
                    (
                        "created".into(),
                        f(ColumnType::Int).not_null(true).default_value(D::Int(0)),
                    ),
                ],
                primary_key: vec![KeyColumn::new("nid")],
                indexes: vec![("node_type".into(), vec![KeyColumn::new("type")])],
                ..TableSpec::default()
            },
        ),
        (
            "rupal_test_users",
            TableSpec {
                fields: vec![
                    (
                        "uid".into(),
                        f(ColumnType::Int)
                            .unsigned(true)
                            .not_null(true)
                            .default_value(D::Int(0)),
                    ),
                    (
                        "name".into(),
                        f(ColumnType::Varchar)
                            .length(60)
                            .not_null(true)
                            .default_value(D::Str(String::new())),
                    ),
                ],
                primary_key: vec![KeyColumn::new("uid")],
                unique_keys: vec![("name".into(), vec![KeyColumn::new("name")])],
                ..TableSpec::default()
            },
        ),
        (
            "rupal_test_kv",
            TableSpec {
                fields: vec![
                    (
                        "collection".into(),
                        f(ColumnType::VarcharAscii)
                            .length(128)
                            .not_null(true)
                            .default_value(D::Str(String::new())),
                    ),
                    (
                        "name".into(),
                        f(ColumnType::VarcharAscii)
                            .length(128)
                            .not_null(true)
                            .default_value(D::Str(String::new())),
                    ),
                    (
                        "value".into(),
                        f(ColumnType::Blob).size(ColumnSize::Big).not_null(true),
                    ),
                ],
                primary_key: vec![KeyColumn::new("collection"), KeyColumn::new("name")],
                ..TableSpec::default()
            },
        ),
        (
            "rupal_test_copy",
            TableSpec {
                fields: vec![
                    (
                        "nid".into(),
                        f(ColumnType::Int)
                            .unsigned(true)
                            .not_null(true)
                            .default_value(D::Int(0)),
                    ),
                    (
                        "title".into(),
                        f(ColumnType::Varchar)
                            .length(255)
                            .not_null(true)
                            .default_value(D::Str(String::new())),
                    ),
                ],
                ..TableSpec::default()
            },
        ),
    ]
}

fn strings(rows: &[Row]) -> Vec<Vec<(String, Option<String>)>> {
    rows.iter().map(Row::to_assoc).collect()
}

fn php_rows(v: &J) -> Vec<Vec<(String, Option<String>)>> {
    v.as_array()
        .unwrap()
        .iter()
        .map(|r| {
            r.as_object()
                .unwrap()
                .iter()
                .map(|(k, v)| (k.clone(), v.as_str().map(str::to_owned)))
                .collect()
        })
        .collect()
}

struct Outcome {
    passed: usize,
    total: usize,
    failures: Vec<String>,
}

impl Outcome {
    fn check(&mut self, ok: bool, msg: impl FnOnce() -> String) {
        self.total += 1;
        if ok {
            self.passed += 1;
        } else {
            self.failures.push(msg());
        }
    }
}

async fn drop_all(c: &Connection) {
    for t in [
        "rupal_test_node",
        "rupal_test_users",
        "rupal_test_kv",
        "rupal_test_copy",
        "rupal_test_schema_types",
        "rupal_test_schema_keys",
        "rupal_test_schema_big",
        "rupal_test_tx",
    ] {
        c.drop_table(t).await.unwrap();
    }
}

async fn run_queries(c: &Connection, fx: &J, out: &mut Outcome) {
    let d = c.driver();
    for case in fx["queries"].as_array().unwrap() {
        let name = case["name"].as_str().unwrap();
        // Cases that PHP only converted to a string.
        if case.get("executed").is_none() {
            continue;
        }
        let built = build(d, name).unwrap();
        let php_error = case.get("exec_error").and_then(J::as_str);
        let result: Result<Option<Vec<Row>>, Error> = match built {
            Built::Select(q) => c.execute_select(&q).await.map(Some),
            Built::Insert(q) => c.execute_insert(&q).await.map(|_| None),
            Built::Update(q) => c.execute_update(&q).await.map(|_| None),
            Built::Delete(q) => c.execute_delete(&q).await.map(|_| None),
            Built::Truncate(q) => c.execute_truncate(&q).await.map(|_| None),
            Built::Upsert(q) => c.execute_upsert(&q).await.map(|_| None),
            Built::Merge(q) => {
                let r = c.execute_merge(&q).await;
                if let (Ok(status), Some(php)) = (&r, case["result"].as_str()) {
                    let ours = match status {
                        Some(MergeStatus::Insert) => "1",
                        Some(MergeStatus::Update) => "2",
                        None => "",
                    };
                    out.check(ours == php, || {
                        format!("{d} {name}: merge status {ours} vs {php}")
                    });
                }
                r.map(|_| None)
            }
        };
        match (result, php_error) {
            (Ok(rows), None) => {
                if let (Some(rows), Some(php)) = (rows, case.get("rows")) {
                    let mut ours = strings(&rows);
                    let mut php = php_rows(php);
                    let ordered = case["raw"].as_str().is_some_and(|s| s.contains("ORDER BY"));
                    if !ordered {
                        ours.sort();
                        php.sort();
                    }
                    out.check(ours == php, || {
                        format!("{d} {name}: rows\n  rust: {ours:?}\n  php:  {php:?}")
                    });
                } else {
                    out.check(true, String::new);
                }
            }
            (Err(e), Some(p)) => {
                // PHP failed too: the error class must match for integrity
                // violations; other errors (for example SQLite "ESCAPE
                // expression must be a single character") just must fail.
                let integrity = p.contains("IntegrityConstraintViolation");
                out.check(
                    !integrity || matches!(e, Error::IntegrityConstraintViolation(_)),
                    || format!("{d} {name}: PHP {p}, Rust {e}"),
                );
            }
            (Ok(_), Some(p)) => out.check(false, || {
                format!("{d} {name}: PHP failed ({p}), Rust did not")
            }),
            (Err(e), None) => out.check(false, || format!("{d} {name}: {e}")),
        }
    }
    for (table, php) in fx["final_rows"].as_object().unwrap() {
        let order = match table.as_str() {
            "rupal_test_node" | "rupal_test_copy" => "nid",
            "rupal_test_users" => "uid",
            _ => "name",
        };
        let rows = c
            .fetch_all(
                &format!("SELECT * FROM {{{table}}} ORDER BY [{order}]"),
                &args![],
            )
            .await
            .unwrap();
        let ours = strings(&rows);
        let php = php_rows(php);
        out.check(ours == php, || {
            format!("{d} final rows {table}\n  rust: {ours:?}\n  php:  {php:?}")
        });
    }
}

fn introspection(rows: &[Row]) -> Vec<Vec<(String, Option<String>)>> {
    strings(rows)
}

async fn run_schema(c: &Connection, fx: &J, out: &mut Outcome) {
    let d = c.driver();
    for (t, case) in common::tables()
        .iter()
        .zip(fx["schema"].as_array().unwrap())
    {
        c.create_table_from_definition(t).await.unwrap();
        let cols = c.introspect_columns(&t.name).await.unwrap();
        let ours = introspection(&cols);
        let php = php_rows(&case["introspection"]["columns"]);
        out.check(ours == php, || {
            format!("{d} {} columns\n  rust: {ours:?}\n  php:  {php:?}", t.name)
        });
    }
    let t = "rupal_test_schema_keys";
    let spec = common::tables()[1].to_spec();
    for op in fx["schema_ops"].as_array().unwrap() {
        let name = op["name"].as_str().unwrap();
        let ours: Option<bool> = match name {
            "table_exists_true" => Some(c.table_exists(t).await.unwrap()),
            "table_exists_false" => Some(c.table_exists("rupal_test_missing").await.unwrap()),
            "field_exists_true" => Some(c.field_exists(t, "c").await.unwrap()),
            "field_exists_false" => Some(c.field_exists(t, "zz").await.unwrap()),
            "index_exists_true" => Some(c.index_exists(t, "a_idx").await.unwrap()),
            "index_exists_false" => Some(c.index_exists(t, "nope").await.unwrap()),
            "add_field" => {
                let s = FieldSpec::of(ColumnType::Int)
                    .not_null(false)
                    .default_value(DefaultValue::Int(5));
                c.add_field(t, "f_new", &s, None).await.unwrap();
                None
            }
            "add_field_varchar" => {
                let s = FieldSpec::of(ColumnType::Varchar)
                    .length(20)
                    .not_null(true)
                    .default_value(DefaultValue::Str("x".into()));
                c.add_field(t, "g_new", &s, None).await.unwrap();
                None
            }
            "add_index" => {
                let mut sp = spec.clone();
                sp.fields
                    .push(("f_new".into(), FieldSpec::of(ColumnType::Int)));
                c.add_index(t, "f_new_idx", &[KeyColumn::new("f_new")], &sp)
                    .await
                    .unwrap();
                None
            }
            "add_index_prefix" => {
                c.add_index(t, "e_prefix", &[KeyColumn::prefix("e", 10)], &spec)
                    .await
                    .unwrap();
                None
            }
            "drop_index" | "drop_index_missing" => {
                Some(c.drop_index(t, "f_new_idx").await.unwrap())
            }
            "drop_field" | "drop_field_missing" => Some(c.drop_field(t, "g_new").await.unwrap()),
            "introspect_after" => {
                let cols = c.introspect_columns(t).await.unwrap();
                let php: J = serde_json::from_str(op["result"].as_str().unwrap()).unwrap();
                let ours = introspection(&cols);
                let php = php_rows(&php["columns"]);
                out.check(ours == php, || {
                    format!("{d} columns after ops\n  rust: {ours:?}\n  php:  {php:?}")
                });
                None
            }
            "drop_table" | "drop_table_missing" => Some(c.drop_table(t).await.unwrap()),
            other => panic!("unknown op {other}"),
        };
        if let Some(b) = ours {
            let php = op["result"].as_bool();
            out.check(php == Some(b), || format!("{d} {name}: {b} vs {php:?}"));
        }
    }
}

async fn run_transactions(c: &Connection, out: &mut Outcome) {
    let d = c.driver();
    let spec = TableSpec {
        fields: vec![(
            "id".into(),
            FieldSpec::of(ColumnType::Int)
                .not_null(true)
                .default_value(DefaultValue::Int(0)),
        )],
        primary_key: vec![KeyColumn::new("id")],
        ..TableSpec::default()
    };
    c.create_table("rupal_test_tx", &spec).await.unwrap();
    let ins = |id: i64| {
        let mut q = c.insert("rupal_test_tx");
        q.set([("id", id)]);
        q
    };
    let root = c.start_transaction(None).await.unwrap();
    c.execute_insert(&ins(1)).await.unwrap();
    let sp1 = c.start_transaction(None).await.unwrap();
    out.check(sp1.name() == "savepoint_1", || {
        format!("{d} savepoint name {}", sp1.name())
    });
    c.execute_insert(&ins(2)).await.unwrap();
    let sp2 = c.start_transaction(None).await.unwrap();
    c.execute_insert(&ins(3)).await.unwrap();
    out.check(c.transaction_depth().await == 3, || format!("{d} depth"));
    sp2.rollback(c).await.unwrap();
    sp1.commit(c).await.unwrap();
    // A dropped transaction object is released before the next statement.
    {
        let _sp3 = c.start_transaction(None).await.unwrap();
        c.execute_insert(&ins(4)).await.unwrap();
    }
    c.execute_insert(&ins(5)).await.unwrap();
    root.commit(c).await.unwrap();
    out.check(c.transaction_depth().await == 0, || {
        format!("{d} depth after commit")
    });
    let rows = c
        .fetch_all("SELECT [id] FROM {rupal_test_tx} ORDER BY [id]", &args![])
        .await
        .unwrap();
    let ids: Vec<i64> = rows.iter().map(|r| r.get_i64("id").unwrap()).collect();
    out.check(ids == vec![1, 2, 4, 5], || {
        format!("{d} transaction rows {ids:?}")
    });

    // A rolled back root transaction leaves nothing.
    let root = c.start_transaction(None).await.unwrap();
    c.execute_insert(&ins(6)).await.unwrap();
    root.rollback(c).await.unwrap();
    let n = c
        .fetch_field("SELECT COUNT(*) FROM {rupal_test_tx}", &args![])
        .await
        .unwrap();
    out.check(n.and_then(|v| v.as_i64()) == Some(4), || {
        format!("{d} rollback count")
    });
    c.drop_table("rupal_test_tx").await.unwrap();
}

/// A connection with a table prefix: create, insert, select, drop.
/// SQLite attaches a database file `<db>-pfx_` for the prefix.
async fn run_prefixed(url: &str, driver: Driver, out: &mut Outcome) {
    let prefix = if driver == Driver::Sqlite {
        "pfx_"
    } else {
        "rupal_test_pfx_"
    };
    let opts = ConnectionOptions {
        prefix: prefix.into(),
        ..ConnectionOptions::default()
    };
    let c = Connection::connect(url, opts).await.unwrap();
    let (name, spec) = test_tables().remove(1);
    c.drop_table(name).await.unwrap();
    c.create_table(name, &spec).await.unwrap();
    out.check(c.table_exists(name).await.unwrap(), || {
        format!("{driver} prefixed table_exists")
    });
    let mut i = c.insert(name);
    i.set([
        ("uid", rupal_database::Value::from(7)),
        ("name", "seven".into()),
    ]);
    c.execute_insert(&i).await.unwrap();
    let mut s = c.select(name, Some("u"));
    s.fields("u", &["name"]).condition("u.uid", 7, "=");
    let rows = c.execute_select(&s).await.unwrap();
    out.check(
        rows.first().and_then(|r| r.get_str("name")) == Some("seven"),
        || format!("{driver} prefixed select {rows:?}"),
    );
    out.check(c.drop_table(name).await.unwrap(), || {
        format!("{driver} prefixed drop")
    });
}

/// Read-only: the PHP site's own tables (`users_field_data.uid` is
/// `INT UNSIGNED` on MySQL).
async fn run_reference_read(c: &Connection, out: &mut Outcome) {
    let d = c.driver();
    let mut s = c.select("users_field_data", Some("u"));
    s.fields("u", &["uid", "name"])
        .condition("u.uid", 1, "=")
        .add_tag("rupal_reference_read");
    let rows = c.execute_select(&s).await.unwrap();
    let ok = rows
        .first()
        .is_some_and(|r| r.get_i64("uid") == Some(1) && r.get_str("name") == Some("admin"));
    out.check(ok, || format!("{d} users_field_data uid 1: {rows:?}"));
    let mut cfg = c.select("config", Some("c"));
    cfg.add_expression("COUNT(*)", Some("n"), args![]);
    cfg.condition(
        "c.name",
        format!("{}%", rupal_database::escape_like("system.")),
        "LIKE",
    );
    let rows = c.execute_select(&cfg).await.unwrap();
    let n = rows.first().and_then(|r| r.get_i64("n")).unwrap_or(0);
    out.check(n > 10, || format!("{d} config system.* count {n}"));
}

async fn run_driver(url: &str, dir: &str) {
    let c = Connection::connect(url, ConnectionOptions::default())
        .await
        .unwrap();
    let fx = load(dir);
    drop_all(&c).await;
    for (name, spec) in test_tables() {
        c.create_table(name, &spec).await.unwrap();
    }
    let mut out = Outcome {
        passed: 0,
        total: 0,
        failures: Vec::new(),
    };
    run_queries(&c, &fx, &mut out).await;
    for (name, _) in test_tables() {
        c.drop_table(name).await.unwrap();
    }
    run_schema(&c, &fx, &mut out).await;
    run_transactions(&c, &mut out).await;
    drop_all(&c).await;
    run_prefixed(url, c.driver(), &mut out).await;
    if c.driver() != Driver::Sqlite {
        run_reference_read(&c, &mut out).await;
    }
    println!("{dir} live: {}/{} checks pass", out.passed, out.total);
    assert!(
        out.failures.is_empty(),
        "{dir}: {} failures:\n{}",
        out.failures.len(),
        out.failures.join("\n")
    );
}

fn env_url(name: &str) -> Option<String> {
    rupal_test_support::env(name)
}

#[tokio::test]
async fn live_sqlite() {
    let dir = std::env::temp_dir().join(format!("rupal-db-live-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("test.sqlite");
    let url =
        env_url("RUPAL_TEST_SQLITE_URL").unwrap_or_else(|| format!("sqlite://{}", file.display()));
    run_driver(&url, "sqlite").await;
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn live_mysql() {
    let Some(url) = env_url("RUPAL_TEST_MYSQL_URL") else {
        return;
    };
    run_driver(&url, "mysql").await;
}

#[tokio::test]
async fn live_mariadb() {
    let Some(url) = env_url("RUPAL_TEST_MARIADB_URL") else {
        return;
    };
    run_driver(&url, "mariadb").await;
}

#[tokio::test]
async fn live_pgsql() {
    let Some(url) = env_url("RUPAL_TEST_PGSQL_URL") else {
        return;
    };
    run_driver(&url, "pgsql").await;
}

/// PHP Drupal's `numeric` columns (`cache_*.created` is `numeric(14,3)`)
/// read as the text PostgreSQL prints, as PDO gives them to PHP; `SELECT *`
/// of a cache table failed with "cannot decode PostgreSQL type NUMERIC"
/// (`rupal import:verify`).
#[tokio::test]
async fn pgsql_numeric_reads_as_text() {
    let Some(url) = env_url("RUPAL_TEST_PGSQL_URL") else {
        return;
    };
    let c = Connection::connect(&url, ConnectionOptions::default())
        .await
        .unwrap();
    let values = [
        "CAST(1764878400.123 AS numeric(14,3))",
        "CAST(1764878400 AS numeric(14,3))",
        "CAST(-0.0012 AS numeric)",
        "CAST(0 AS numeric(10,2))",
        "CAST('NaN' AS numeric)",
        "CAST(123456789012345678901234567890.5 AS numeric)",
    ];
    for v in values {
        let rows = c
            .fetch_all(
                &format!("SELECT {v} AS n, CAST({v} AS text) AS t"),
                &args![],
            )
            .await
            .unwrap();
        let n = rows[0].get("n").cloned();
        let t = rows[0].get("t").and_then(|t| t.to_php_string());
        assert_eq!(n.as_ref().and_then(|n| n.to_php_string()), t, "{v}: {n:?}");
        assert!(
            matches!(n, Some(rupal_database::Value::Str(_))),
            "{v}: {n:?}"
        );
    }
    c.query("DROP TABLE IF EXISTS rupal_test_numeric", &args![])
        .await
        .unwrap();
    c.query(
        "CREATE TABLE rupal_test_numeric (cid varchar(255), created numeric(14,3) NOT NULL DEFAULT 0)",
        &args![],
    )
    .await
    .unwrap();
    c.query(
        "INSERT INTO rupal_test_numeric VALUES ('a', 1764878400.5)",
        &args![],
    )
    .await
    .unwrap();
    let rows = c
        .fetch_all("SELECT * FROM rupal_test_numeric", &args![])
        .await
        .unwrap();
    c.query("DROP TABLE rupal_test_numeric", &args![])
        .await
        .unwrap();
    assert_eq!(
        rows[0].get("created").and_then(|v| v.to_php_string()),
        Some("1764878400.500".to_string())
    );
}

/// The driver enum is part of the public API.
#[test]
fn driver_names() {
    assert_eq!(Driver::from_name("pgsql"), Some(Driver::PgSql));
}
