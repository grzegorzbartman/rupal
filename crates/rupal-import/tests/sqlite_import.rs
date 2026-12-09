//! `inspect` and `apply` on a small PHP-site database in SQLite: the
//! classification, the problems, the steps and their idempotence.
#![allow(clippy::panic)]

use rupal_database::{Args, Connection, ConnectionOptions, Value as DbValue};
use rupal_import::rules::{Action, Class};
use rupal_import::{ApplyOptions, Inputs, Severity, apply, inspect};
use rupal_kernel::Settings;
use rupal_php_compat::{PhpArray, Value, serialize};

fn arr(pairs: &[(&str, Value)]) -> Value {
    let mut a = PhpArray::new();
    for (k, v) in pairs {
        a.insert(*k, v.clone());
    }
    Value::Array(a)
}

async fn exec(conn: &Connection, sql: &str, args: &[(&str, DbValue)]) {
    let mut a = Args::new();
    for (k, v) in args {
        a.add(*k, v.clone());
    }
    conn.query(sql, &a)
        .await
        .unwrap_or_else(|e| panic!("{sql}: {e}"));
}

async fn kv(conn: &Connection, table: &str, collection: &str, name: &str, value: &[u8]) {
    exec(
        conn,
        &format!("INSERT INTO {table} (collection, name, value) VALUES (:c, :n, :v)"),
        &[
            (":c", DbValue::from(collection)),
            (":n", DbValue::from(name)),
            (":v", DbValue::Bytes(value.to_vec())),
        ],
    )
    .await;
}

/// The `node.entity_type` row of the reference site (PHP objects).
fn node_entity_type() -> Vec<u8> {
    let line = include_str!("fixtures/entity_definitions.tsv")
        .lines()
        .find(|l| l.starts_with("entity.definitions.installed\tnode.entity_type\t"))
        .unwrap_or_else(|| panic!("fixture row"));
    let hex = line.rsplit('\t').next().unwrap_or_default();
    (0..hex.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap_or_else(|e| panic!("{e}")))
        .collect()
}

async fn site(conn: &Connection) {
    for sql in [
        "CREATE TABLE config (collection TEXT, name TEXT, data BLOB)",
        "CREATE TABLE key_value (collection TEXT, name TEXT, value BLOB)",
        "CREATE TABLE key_value_expire (collection TEXT, name TEXT, value BLOB, expire INTEGER)",
        "CREATE TABLE sessions (uid INTEGER, sid TEXT, hostname TEXT, timestamp INTEGER, session BLOB)",
        "CREATE TABLE cache_render (cid TEXT, data BLOB, expire INTEGER, created REAL, serialized INTEGER, tags TEXT, checksum TEXT)",
        "CREATE TABLE cachetags (tag TEXT, invalidations INTEGER)",
        "CREATE TABLE semaphore (name TEXT, value TEXT, expire REAL)",
        "CREATE TABLE node (nid INTEGER, type TEXT)",
        "CREATE TABLE node_field_data (nid INTEGER, title TEXT)",
        "CREATE TABLE router (name TEXT)",
        "CREATE TABLE queue (item_id INTEGER, name TEXT, data BLOB, expire INTEGER, created INTEGER)",
        "CREATE TABLE foo_custom (id INTEGER)",
        "CREATE TABLE file_managed (fid INTEGER, uri TEXT)",
    ] {
        exec(conn, sql, &[]).await;
    }
    let ext = arr(&[
        (
            "module",
            arr(&[
                ("node", Value::Int(0)),
                ("system", Value::Int(0)),
                ("foo", Value::Int(0)),
            ]),
        ),
        ("theme", arr(&[("stark", Value::Int(0))])),
        ("profile", Value::str("minimal")),
    ]);
    exec(
        conn,
        "INSERT INTO config (collection, name, data) VALUES ('', 'core.extension', :d)",
        &[(":d", DbValue::Bytes(serialize(&ext)))],
    )
    .await;
    kv(conn, "key_value", "system.schema", "system", b"i:12002;").await;
    kv(conn, "key_value", "system.schema", "node", b"i:8700;").await;
    let schema = arr(&[("node", arr(&[])), ("node_field_data", arr(&[]))]);
    kv(
        conn,
        "key_value",
        "entity.storage_schema.sql",
        "node.entity_schema_data",
        &serialize(&schema),
    )
    .await;
    kv(
        conn,
        "key_value",
        "entity.definitions.installed",
        "node.entity_type",
        &node_entity_type(),
    )
    .await;
    kv(
        conn,
        "key_value",
        "state",
        "imp_test.counter",
        b"i:1767225600;",
    )
    .await;
    kv(
        conn,
        "key_value",
        "state",
        "system.theme.files",
        b"a:1:{s:5:\"stark\";s:32:\"core/themes/stark/stark.info.yml\";}",
    )
    .await;
    kv(conn, "key_value", "state", "already", b"{\"a\":1}").await;
    // A boot key that Rupal writes in PHP format: kept by its own rule.
    kv(conn, "key_value", "state", "install_time", b"i:1700000000;").await;
    // PHP container hook data: emptied.
    kv(conn, "key_value", "hook_data", "hook_list", b"a:0:{}").await;
    kv(conn, "key_value", "state", "binary", b"s:3:\"a\xffb\";").await;
    kv(
        conn,
        "key_value",
        "foo.custom",
        "x",
        b"O:8:\"stdClass\":0:{}",
    )
    .await;
    for (name, value) in [
        ("php", b"a:1:{s:1:\"x\";i:1;}".to_vec()),
        ("rupal", b"{\"x\":1}".to_vec()),
    ] {
        exec(
            conn,
            "INSERT INTO key_value_expire (collection, name, value, expire) VALUES ('form', :n, :v, 9999999999)",
            &[(":n", DbValue::from(name)), (":v", DbValue::Bytes(value))],
        )
        .await;
    }
    // Temp store items: array data (converted), an object (deleted), a
    // Views UI item (kept in PHP format).
    for (collection, name, value) in [
        (
            "tempstore.shared.imp_test",
            "frontpage",
            b"O:8:\"stdClass\":3:{s:5:\"owner\";s:1:\"1\";s:4:\"data\";a:1:{s:1:\"a\";i:5;}s:7:\"updated\";i:1700000000;}".to_vec(),
        ),
        (
            "tempstore.shared.views",
            "frontpage",
            b"O:8:\"stdClass\":3:{s:5:\"owner\";s:1:\"1\";s:4:\"data\";a:0:{}s:7:\"updated\";i:1700000000;}".to_vec(),
        ),
        (
            "tempstore.private.field_ui",
            "1:node.article.body",
            b"O:8:\"stdClass\":3:{s:5:\"owner\";i:1;s:4:\"data\";O:6:\"ViewUI\":0:{}s:7:\"updated\";i:1;}".to_vec(),
        ),
    ] {
        exec(
            conn,
            "INSERT INTO key_value_expire (collection, name, value, expire) VALUES (:c, :n, :v, 1700604800)",
            &[
                (":c", DbValue::from(collection)),
                (":n", DbValue::from(name)),
                (":v", DbValue::Bytes(value)),
            ],
        )
        .await;
    }
    for (sid, session) in [
        ("a", b"_sf2_attributes|a:0:{}".to_vec()),
        ("b", b"{\"_sf2_meta\":{}}".to_vec()),
    ] {
        exec(
            conn,
            "INSERT INTO sessions (uid, sid, hostname, timestamp, session) VALUES (0, :s, '', 0, :v)",
            &[(":s", DbValue::from(sid)), (":v", DbValue::Bytes(session))],
        )
        .await;
    }
    exec(
        conn,
        "INSERT INTO cache_render VALUES ('a', 'a:0:{}', -1, 0, 1, '', '0'), ('rupal:b', '[]', -1, 0, 2, '', '0')",
        &[],
    )
    .await;
    exec(conn, "INSERT INTO cachetags VALUES ('node:1', 3)", &[]).await;
    exec(conn, "INSERT INTO router VALUES ('system.admin')", &[]).await;
    // Queue items: array data (converted), an object (kept in PHP format).
    for (id, data) in [
        (1, b"a:1:{s:3:\"nid\";i:1;}".to_vec()),
        (2, b"O:8:\"stdClass\":0:{}".to_vec()),
    ] {
        exec(
            conn,
            "INSERT INTO queue VALUES (:i, 'imp_test', :d, 0, 1700000000)",
            &[(":i", DbValue::Int(id)), (":d", DbValue::Bytes(data))],
        )
        .await;
    }
    exec(conn, "INSERT INTO node VALUES (1, 'page')", &[]).await;
    exec(conn, "INSERT INTO node_field_data VALUES (1, 'One')", &[]).await;
    exec(
        conn,
        "INSERT INTO file_managed VALUES (1, 'public://there.txt'), (2, 'public://gone.txt')",
        &[],
    )
    .await;
}

async fn count(conn: &Connection, sql: &str) -> i64 {
    count_with(conn, sql, &[]).await
}

async fn count_with(conn: &Connection, sql: &str, args: &[(&str, &str)]) -> i64 {
    let mut a = Args::new();
    for (k, v) in args {
        a.add(*k, *v);
    }
    conn.fetch_field(sql, &a)
        .await
        .unwrap_or_else(|e| panic!("{sql}: {e}"))
        .and_then(|v| v.as_i64())
        .unwrap_or(-1)
}

#[tokio::test]
async fn inspect_and_apply() {
    let dir = tempfile::tempdir().unwrap_or_else(|e| panic!("{e}"));
    let url = format!(
        "sqlite://{}?mode=rwc",
        dir.path().join("php.sqlite").display()
    );
    let conn = Connection::connect(&url, ConnectionOptions::default())
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    site(&conn).await;
    // A Drupal root with a public files directory.
    let root = dir.path().join("web");
    std::fs::create_dir_all(root.join("core/lib/Drupal")).unwrap_or_else(|e| panic!("{e}"));
    std::fs::write(
        root.join("core/lib/Drupal.php"),
        "<?php class Drupal { const VERSION = '12.0.0-rc1'; }",
    )
    .unwrap_or_else(|e| panic!("{e}"));
    std::fs::create_dir_all(root.join("sites/default/files")).unwrap_or_else(|e| panic!("{e}"));
    std::fs::write(root.join("sites/default/files/there.txt"), "x")
        .unwrap_or_else(|e| panic!("{e}"));

    let mut settings = Settings::default();
    settings
        .apply_env([
            ("RUPAL_DATABASE_URL", url.as_str()),
            ("RUPAL_HASH_SALT", "salt"),
        ])
        .unwrap_or_else(|e| panic!("{e}"));
    let ported = |m: &str| m != "foo";
    let inputs = Inputs {
        settings: &settings,
        settings_file: None,
        app_root: Some(root.clone()),
        ported: &ported,
        rupal_version: "test",
    };
    let report = inspect(&conn, &inputs)
        .await
        .unwrap_or_else(|e| panic!("{e}"));

    assert!(report.drupal.supported);
    assert_eq!(report.drupal.system_schema, Some(12002));
    // The PHP site's code version: `core/lib/Drupal.php`, read only by the
    // legacy tooling.
    #[cfg(feature = "drupal-themes")]
    assert_eq!(report.drupal.code_version.as_deref(), Some("12.0.0-rc1"));
    #[cfg(not(feature = "drupal-themes"))]
    assert_eq!(report.drupal.code_version, None);
    assert_eq!(report.modules.unported, ["foo"]);
    let table = |n: &str| {
        report
            .tables
            .iter()
            .find(|t| t.name == n)
            .unwrap_or_else(|| panic!("table {n}"))
    };
    assert_eq!(
        table("node_field_data").class,
        Class::Shared,
        "from entity.storage_schema.sql"
    );
    assert_eq!(table("foo_custom").class, Class::Unknown);
    assert_eq!(
        (table("router").class, table("router").action),
        (Class::Rebuilt, Action::EmptyOneWay)
    );
    assert_eq!(table("cache_render").action, Action::Empty);
    assert_eq!(
        table("cache_render").detail,
        "1 PHP, 1 Rupal JSON, 1 under the rupal: prefix"
    );
    assert_eq!(table("sessions").affected, 1);
    let coll = |t: &str, c: &str| {
        report
            .collections
            .iter()
            .find(|x| x.table == t && x.collection == c)
            .unwrap_or_else(|| panic!("collection {t}/{c}"))
    };
    let state = coll("key_value", "state");
    assert_eq!(
        (state.rows, state.json, state.php, state.kept_by_key),
        (5, 1, 4, 1)
    );
    assert_eq!(coll("key_value", "hook_data").action, Action::Empty);
    assert_eq!(
        coll("key_value_expire", "tempstore.shared.views").action,
        Action::Keep
    );
    let queue = coll("queue", "imp_test");
    assert_eq!(
        (queue.action, queue.rows, queue.php, queue.convertible),
        (Action::ConvertToJson, 2, 2, 1)
    );
    assert_eq!(
        coll("key_value", "entity.definitions.installed").rupal_reads,
        1,
        "the allowlist reader reads the PHP objects"
    );
    assert_eq!(
        coll("key_value", "entity.definitions.installed").convertible,
        1
    );
    assert_eq!(
        coll("key_value_expire", "tempstore.shared.imp_test").convertible,
        1
    );
    assert_eq!(
        coll("key_value_expire", "tempstore.private.field_ui").affected,
        1
    );
    assert_eq!(report.definitions.content_entity_types, 1);
    assert_eq!(report.definitions.comparison.entity_types, 1);
    assert!(
        report.definitions.comparison.mismatches.is_empty(),
        "{:?}",
        report.definitions.comparison.mismatches
    );
    assert_eq!(coll("key_value_expire", "form").affected, 1);
    let items: Vec<(Severity, &str)> = report
        .problems
        .iter()
        .map(|p| (p.severity, p.item.as_str()))
        .collect();
    for expected in [
        (Severity::Warning, "modules"),
        (Severity::Warning, "key_value/state/binary"),
        (Severity::Warning, "key_value/foo.custom/x"),
        (Severity::Warning, "file_managed/public://gone.txt"),
        (
            Severity::Warning,
            "key_value_expire/tempstore.private.field_ui/1:node.article.body",
        ),
        (Severity::Info, "foo_custom"),
    ] {
        assert!(items.contains(&expected), "{expected:?} in {items:?}");
    }
    assert_eq!(report.errors().count(), 0);
    assert_eq!(report.files.missing, 1);
    let md = report.to_markdown();
    assert!(md.contains("| `node_field_data` | shared | keep |"), "{md}");
    // the report lists what the import does not convert.
    let not_converted = report.not_converted();
    for expected in [
        "queue `imp_test`: 1 of 2 PHP rows kept in PHP format (not convertible: stdClass)",
        "key_value_expire `tempstore.private.field_ui`: 1 PHP edit sessions deleted",
        "key_value_expire `tempstore.shared.views`: 1 rows kept in PHP format by rule",
        "key_value `state`: 1 of 4 PHP rows kept in PHP format",
        "key_value `state`: 1 rows kept in PHP format by key",
        "key_value `foo.custom`: 1 rows kept as they are (not in the import rules",
        "key_value `hook_data`: 1 rows deleted",
        "key_value_expire `form`: 1 rows deleted",
        "table `file_managed`: 2 rows kept as they are",
        "table `sessions`: 1 rows deleted",
    ] {
        assert!(
            not_converted.iter().any(|l| l.starts_with(expected)),
            "{expected} in {not_converted:#?}"
        );
    }
    assert!(md.contains("## Not converted ("), "{md}");

    let steps = apply(&conn, &report, ApplyOptions::default())
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    // Empty the tables and hook_data, sessions, form cache, then the
    // conversions of state, the storage schema, the definitions, the two
    // temp store collections and the queue.
    let names: Vec<&str> = steps.iter().map(|s| s.step.as_str()).collect();
    for step in [
        "empty key_value/hook_data",
        "convert key_value/state to JSON",
        "convert key_value_expire/tempstore.private.field_ui to JSON",
        "convert key_value_expire/tempstore.shared.imp_test to JSON",
        "convert queue/imp_test to JSON",
    ] {
        assert!(names.contains(&step), "{step} in {names:?}");
    }
    assert!(
        !names.iter().any(|n| n.contains("tempstore.shared.views")),
        "{names:?}"
    );
    assert_eq!(count(&conn, "SELECT COUNT(*) FROM cache_render").await, 0);
    assert_eq!(count(&conn, "SELECT COUNT(*) FROM cachetags").await, 0);
    assert_eq!(count(&conn, "SELECT COUNT(*) FROM router").await, 0);
    assert_eq!(
        count(
            &conn,
            "SELECT COUNT(*) FROM key_value WHERE collection = 'hook_data'"
        )
        .await,
        0
    );
    assert_eq!(count(&conn, "SELECT COUNT(*) FROM sessions").await, 1);
    assert_eq!(
        count(&conn, "SELECT COUNT(*) FROM key_value_expire").await,
        3,
        "Rupal's form row, the converted temp store item and the Views UI item"
    );
    assert_eq!(
        count_with(
            &conn,
            "SELECT COUNT(*) FROM key_value_expire WHERE collection = 'tempstore.shared.views' AND CAST(value AS TEXT) LIKE :v",
            &[(":v", "O:8:\"stdClass\":3:%")]
        )
        .await,
        1,
        "the Views UI item stays in PHP format"
    );
    assert_eq!(
        count_with(
            &conn,
            "SELECT COUNT(*) FROM queue WHERE name = 'imp_test' AND CAST(data AS TEXT) = :v AND created = 1700000000",
            &[(":v", "{\"nid\":1}")]
        )
        .await,
        1
    );
    assert_eq!(
        count_with(
            &conn,
            "SELECT COUNT(*) FROM queue WHERE item_id = 2 AND CAST(data AS TEXT) = :v",
            &[(":v", "O:8:\"stdClass\":0:{}")]
        )
        .await,
        1
    );
    assert_eq!(
        count_with(
            &conn,
            "SELECT COUNT(*) FROM key_value_expire WHERE collection = 'tempstore.shared.imp_test' AND CAST(value AS TEXT) = :v AND expire = 1700604800",
            &[(":v", "{\"owner\":\"1\",\"data\":{\"a\":5},\"updated\":1700000000}")]
        )
        .await,
        1
    );
    assert_eq!(
        count_with(
            &conn,
            "SELECT COUNT(*) FROM key_value WHERE collection = 'entity.definitions.installed' AND CAST(value AS TEXT) LIKE :v",
            &[(":v", "{\"rupal_installed_definition\":1,\"entity_type\":{\"kind\":\"content\",\"id\":\"node\"%")]
        )
        .await,
        1
    );
    assert_eq!(
        count(&conn, "SELECT COUNT(*) FROM node_field_data").await,
        1
    );
    let value = |name: &'static str| {
        let conn = &conn;
        async move {
            let mut a = Args::new();
            a.add(":n", name);
            match conn
                .fetch_field(
                    "SELECT value FROM key_value WHERE collection = 'state' AND name = :n",
                    &a,
                )
                .await
            {
                Ok(Some(DbValue::Bytes(b))) => b,
                Ok(Some(DbValue::Str(s))) => s.into_bytes(),
                other => panic!("{other:?}"),
            }
        }
    };
    assert_eq!(value("imp_test.counter").await, b"1767225600");
    assert_eq!(
        value("install_time").await,
        b"i:1700000000;",
        "a boot key: kept in PHP format"
    );
    assert_eq!(
        value("system.theme.files").await,
        b"{\"stark\":\"core/themes/stark/stark.info.yml\"}"
    );
    assert_eq!(
        value("binary").await,
        b"s:3:\"a\xffb\";",
        "lossy: kept in PHP format"
    );
    // System schema is kept in PHP format.
    assert_eq!(
        count_with(
            &conn,
            "SELECT COUNT(*) FROM key_value WHERE collection = 'system.schema' AND CAST(value AS TEXT) = :v",
            &[(":v", "i:12002;")]
        )
        .await,
        1
    );

    // Idempotent: a second run converts nothing more.
    let report2 = inspect(&conn, &inputs)
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    let steps2 = apply(&conn, &report2, ApplyOptions::default())
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    let convert = steps2
        .iter()
        .find(|s| s.step == "convert key_value/state to JSON")
        .unwrap_or_else(|| panic!("{steps2:?}"));
    assert_eq!(convert.rows, 0, "{convert:?}");
    assert!(
        steps2
            .iter()
            .filter(|s| s.step.starts_with("convert"))
            .all(|s| s.rows == 0),
        "{steps2:?}"
    );
    assert!(
        convert.detail.contains("3 already JSON, 1 kept"),
        "{convert:?}"
    );
}

#[tokio::test]
async fn refuses_a_drupal_11_site_and_keeps_php_format_on_request() {
    let dir = tempfile::tempdir().unwrap_or_else(|e| panic!("{e}"));
    let url = format!(
        "sqlite://{}?mode=rwc",
        dir.path().join("d11.sqlite").display()
    );
    let conn = Connection::connect(&url, ConnectionOptions::default())
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    site(&conn).await;
    let mut settings = Settings::default();
    settings
        .apply_env([
            ("RUPAL_DATABASE_URL", url.as_str()),
            ("RUPAL_HASH_SALT", "salt"),
        ])
        .unwrap_or_else(|e| panic!("{e}"));
    let ported = |_: &str| true;
    let inputs = Inputs {
        settings: &settings,
        settings_file: None,
        app_root: None,
        ported: &ported,
        rupal_version: "test",
    };
    // --keep-php-format: state stays PHP.
    let report = inspect(&conn, &inputs)
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    apply(&conn, &report, ApplyOptions { convert: false })
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(
        count_with(
            &conn,
            "SELECT COUNT(*) FROM key_value WHERE collection = 'state' AND CAST(value AS TEXT) = :v",
            &[(":v", "i:1767225600;")]
        )
        .await,
        1
    );
    // A Drupal 11 schema is an error, and apply refuses.
    exec(
        &conn,
        "UPDATE key_value SET value = :v WHERE collection = 'system.schema' AND name = 'system'",
        &[(":v", DbValue::Bytes(b"i:11201;".to_vec()))],
    )
    .await;
    let report = inspect(&conn, &inputs)
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    assert!(!report.drupal.supported);
    assert_eq!(report.errors().count(), 1);
    let cache_before = count(&conn, "SELECT COUNT(*) FROM cachetags").await;
    exec(&conn, "INSERT INTO cachetags VALUES ('x', 1)", &[]).await;
    assert!(
        apply(&conn, &report, ApplyOptions::default())
            .await
            .is_err()
    );
    assert_eq!(
        count(&conn, "SELECT COUNT(*) FROM cachetags").await,
        cache_before + 1
    );
}

/// The zero data loss check (`rupal_import::verify`):
/// after `apply` every original row is equal, converted (lossless) or
/// emptied by a rule; a changed or deleted kept row is a loss.
#[tokio::test]
async fn verify_finds_no_loss_after_apply_and_finds_a_loss() {
    let dir = tempfile::tempdir().unwrap_or_else(|e| panic!("{e}"));
    let url = format!(
        "sqlite://{}?mode=rwc",
        dir.path().join("php.sqlite").display()
    );
    let conn = Connection::connect(&url, ConnectionOptions::default())
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    site(&conn).await;
    let orig_path = dir.path().join("orig.sqlite");
    exec(
        &conn,
        &format!("VACUUM INTO '{}'", orig_path.display()),
        &[],
    )
    .await;
    let orig = Connection::connect(
        &format!("sqlite://{}", orig_path.display()),
        ConnectionOptions::default(),
    )
    .await
    .unwrap_or_else(|e| panic!("{e}"));

    let mut settings = Settings::default();
    settings
        .apply_env([
            ("RUPAL_DATABASE_URL", url.as_str()),
            ("RUPAL_HASH_SALT", "salt"),
        ])
        .unwrap_or_else(|e| panic!("{e}"));
    let ported = |_: &str| true;
    let inputs = Inputs {
        settings: &settings,
        settings_file: None,
        app_root: None,
        ported: &ported,
        rupal_version: "test",
    };
    let report = inspect(&conn, &inputs)
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    apply(&conn, &report, ApplyOptions::default())
        .await
        .unwrap_or_else(|e| panic!("{e}"));

    let v = rupal_import::verify::verify(&orig, &conn)
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    assert!(v.zero_loss(), "{:#?}", v.losses);
    let t = &v.totals;
    assert_eq!(t.rows, t.equal + t.converted + t.emptied);
    assert!(t.converted > 0, "state and definitions converted: {t:?}");
    assert!(t.emptied > 0, "cache rows emptied: {t:?}");
    assert!(t.equal > 0, "{t:?}");

    // A kept config row changed and a kept key_value row deleted: losses.
    exec(
        &conn,
        "UPDATE config SET data = 'a:0:{}' WHERE name = 'core.extension'",
        &[],
    )
    .await;
    exec(
        &conn,
        "DELETE FROM key_value WHERE collection = 'system.schema' AND name = 'node'",
        &[],
    )
    .await;
    let v = rupal_import::verify::verify(&orig, &conn)
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    assert!(!v.zero_loss());
    let lost: Vec<(&str, &str)> = v
        .losses
        .iter()
        .map(|l| (l.table.as_str(), l.row.as_str()))
        .collect();
    assert_eq!(
        lost,
        [
            ("config", "/core.extension"),
            ("key_value", "system.schema/node")
        ]
    );
}
