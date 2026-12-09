//! `rupal config:import` of field storage changes, field deletes and menu
//! deletes, on a SQLite `standard` site:
//! a sync directory that creates a string field on users and a menu (with
//! two links added afterwards), then one that changes the empty storage
//! (`max_length` 60 → 120, cardinality 1 → 3: the tables are created again),
//! one that changes the storage with data (PHP's
//! `FieldStorageDefinitionUpdateForbiddenException` message, nothing
//! written), one that deletes the field and its storage with data (the definitions go to the deleted fields
//! repository, the table is renamed to `field_deleted_data_<hash>`, and
//! `rupal core:cron` purges it), and one that deletes the menu: the
//! config, the `bundle_field_map` entry, the links' entity rows and their
//! `menu_tree` rows are gone, as on PHP
//! (`parity/journeys/config-import/cim_fields_menus.sh` compares the rows
//! with drush on scratch sites).
//!
//! Needs no Drupal file (the extension definitions are Rust).

// Integration test helpers may unwrap and panic.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use rupal_database::{Connection, ConnectionOptions, Value as DbValue};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const STORAGE: &str = "uuid: 5b1c0e64-4e0e-4a3b-9b38-6d1c2a9d0a01
langcode: en
status: true
dependencies:
  module:
    - user
id: user.field_rimp
field_name: field_rimp
entity_type: user
type: string
settings:
  max_length: MAXLEN
  case_sensitive: false
  is_ascii: false
module: core
locked: false
cardinality: CARD
translatable: true
indexes: {  }
persist_with_no_fields: false
custom_storage: false
";

const FIELD: &str = "uuid: 5b1c0e64-4e0e-4a3b-9b38-6d1c2a9d0a02
langcode: en
status: true
dependencies:
  config:
    - field.storage.user.field_rimp
  module:
    - user
id: user.user.field_rimp
field_name: field_rimp
entity_type: user
bundle: user
label: Rimp
description: ''
required: false
translatable: false
default_value: {  }
default_value_callback: ''
settings: {  }
field_type: string
";

const MENU: &str = "uuid: 5b1c0e64-4e0e-4a3b-9b38-6d1c2a9d0a03
langcode: en
status: true
dependencies: {  }
id: rimp
label: Rimp
description: 'Config import test menu'
locked: false
";

fn site() -> PathBuf {
    let dir = std::env::temp_dir().join(format!("rupal-cim-fields-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    for d in ["files", "private", "tmp"] {
        std::fs::create_dir_all(dir.join(d)).unwrap();
    }
    std::fs::write(
        dir.join("settings.toml"),
        format!(
            "hash_salt = \"rupal-cim-fields-test-salt-0123456789abcdef\"\n\
             file_public_path = \"{d}/files\"\n\
             file_private_path = \"{d}/private\"\n\
             file_temp_path = \"{d}/tmp\"\n\n\
             [databases.default.default]\n\
             driver = \"sqlite\"\n\
             database = \"{d}/db.sqlite\"\n",
            d = dir.display()
        ),
    )
    .unwrap();
    dir
}

fn rupal(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_rupal"))
        .args(["--settings", "settings.toml"])
        .args(args)
        .current_dir(dir)
        .env_remove("RUPAL_DATABASE_URL")
        .env_remove("RUPAL_HASH_SALT")
        .output()
        .unwrap()
}

fn text(out: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}

fn ok(dir: &Path, args: &[&str]) -> String {
    let out = rupal(dir, args);
    assert!(out.status.success(), "rupal {args:?}: {}", text(&out));
    text(&out)
}

/// A copy of the export `from` as the sync directory `to`.
fn sync_dir(from: &Path, to: &Path) {
    let _ = std::fs::remove_dir_all(to);
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap() {
        let e = e.unwrap();
        if e.file_type().unwrap().is_file() {
            std::fs::copy(e.path(), to.join(e.file_name())).unwrap();
        }
    }
}

fn export(dir: &Path, name: &str) -> PathBuf {
    let out = dir.join(name);
    let _ = std::fs::remove_dir_all(&out);
    ok(
        dir,
        &["config:export", "--destination", out.to_str().unwrap()],
    );
    out
}

fn storage(max_length: u32, cardinality: i32) -> String {
    STORAGE
        .replace("MAXLEN", &max_length.to_string())
        .replace("CARD", &cardinality.to_string())
}

async fn count(conn: &Connection, sql: &str) -> i64 {
    conn.fetch_field(sql, &rupal_database::Args::new())
        .await
        .unwrap()
        .and_then(|v| v.as_i64())
        .unwrap_or(0)
}

async fn table_sql(conn: &Connection, table: &str) -> Option<String> {
    conn.fetch_field(
        "SELECT sql FROM sqlite_master WHERE type = 'table' AND name = :t",
        &rupal_database::args![":t" => table],
    )
    .await
    .unwrap()
    .and_then(|v| v.to_php_string())
}

async fn bundle_field_map_has(conn: &Connection) -> bool {
    conn.fetch_field(
        "SELECT value FROM key_value WHERE collection = 'entity.definitions.bundle_field_map' AND name = 'user'",
        &rupal_database::Args::new(),
    )
    .await
    .unwrap()
    .and_then(|v| match v {
        DbValue::Bytes(b) => Some(String::from_utf8_lossy(&b).into_owned()),
        other => other.to_php_string(),
    })
    .is_some_and(|v| v.contains("field_rimp"))
}

/// The `state` row `key` as stored (Rupal's JSON).
async fn state_text(conn: &Connection, key: &str) -> String {
    conn.fetch_field(
        "SELECT value FROM key_value WHERE collection = 'state' AND name = :n",
        &rupal_database::args![":n" => key],
    )
    .await
    .unwrap()
    .and_then(|v| match v {
        DbValue::Bytes(b) => Some(String::from_utf8_lossy(&b).into_owned()),
        other => other.to_php_string(),
    })
    .unwrap_or_default()
}

/// Two `menu_link_content` links of the menu `rimp` (a parent and its
/// child): the entity rows and their `menu_tree` rows.
async fn add_links(conn: &Connection) {
    for (id, uuid, parent, depth) in [
        (901, "5b1c0e64-4e0e-4a3b-9b38-6d1c2a9d0b01", "", 1),
        (
            902,
            "5b1c0e64-4e0e-4a3b-9b38-6d1c2a9d0b02",
            "menu_link_content:5b1c0e64-4e0e-4a3b-9b38-6d1c2a9d0b01",
            2,
        ),
    ] {
        let a = rupal_database::args![":id" => id, ":uuid" => uuid, ":parent" => parent, ":depth" => depth, ":empty" => "a:0:{}"];
        for sql in [
            "INSERT INTO menu_link_content (id, revision_id, bundle, uuid, langcode) VALUES (:id, :id, 'menu_link_content', :uuid, 'en')",
            "INSERT INTO menu_link_content_revision (id, revision_id, langcode, revision_default) VALUES (:id, :id, 'en', 1)",
        ] {
            conn.query(sql, &a).await.unwrap();
        }
        conn.query(
            "INSERT INTO menu_link_content_data (id, revision_id, bundle, langcode, enabled, title, menu_name, link__uri, link__options, external, rediscover, weight, expanded, parent, default_langcode, revision_translation_affected) \
             VALUES (:id, :id, 'menu_link_content', 'en', 1, 'Link', 'rimp', 'internal:/', :empty, 0, 0, 0, 0, :parent, 1, 1)",
            &a,
        )
        .await
        .unwrap();
        conn.query(
            "INSERT INTO menu_link_content_field_revision (id, revision_id, langcode, enabled, title, link__uri, link__options, external, default_langcode, revision_translation_affected) \
             VALUES (:id, :id, 'en', 1, 'Link', 'internal:/', :empty, 0, 1, 1)",
            &a,
        )
        .await
        .unwrap();
        conn.query(
            "INSERT INTO menu_tree (menu_name, id, parent, route_name, route_param_key, url, title, description, class, options, provider, enabled, discovered, expanded, weight, metadata, has_children, depth, p1, p2, form_class) \
             SELECT 'rimp', 'menu_link_content:' || :uuid, :parent, '<front>', '', '', :title, :desc, 'x', :empty, 'menu_link_content', 1, 0, 0, 0, :empty, 0, :depth, 0, 0, 'x'",
            &rupal_database::args![
                ":uuid" => uuid,
                ":parent" => parent,
                ":depth" => depth,
                ":title" => "s:4:\"Link\";",
                ":desc" => "s:0:\"\";",
                ":empty" => "a:0:{}"
            ],
        )
        .await
        .unwrap();
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn field_storage_changes_and_field_and_menu_deletes() {
    let dir = site();
    ok(
        &dir,
        &[
            "site:install",
            "standard",
            "--account-pass",
            "admin",
            "--site-name",
            "Rupal",
        ],
    );
    let conn = Connection::connect(
        &format!("sqlite://{}", dir.join("db.sqlite").display()),
        ConnectionOptions::default(),
    )
    .await
    .unwrap();
    let sync = dir.join("sync");
    let import = |d: &Path| {
        vec![
            "config:import".to_owned(),
            "--source".to_owned(),
            d.display().to_string(),
        ]
    };
    let run = |args: Vec<String>| {
        let refs: Vec<&str> = args.iter().map(String::as_str).collect();
        rupal(&dir, &refs)
    };

    // 1. Create the field and the menu (creates were ported.
    let s0 = export(&dir, "s0");
    sync_dir(&s0, &sync);
    std::fs::write(
        sync.join("field.storage.user.field_rimp.yml"),
        storage(60, 1),
    )
    .unwrap();
    std::fs::write(sync.join("field.field.user.user.field_rimp.yml"), FIELD).unwrap();
    std::fs::write(sync.join("system.menu.rimp.yml"), MENU).unwrap();
    let out = run(import(&sync));
    assert!(out.status.success(), "create: {}", text(&out));
    assert!(text(&out).contains("The configuration was imported successfully."));
    let ddl = table_sql(&conn, "user__field_rimp")
        .await
        .expect("user__field_rimp");
    assert!(ddl.contains("60"), "{ddl}");
    assert!(bundle_field_map_has(&conn).await);
    add_links(&conn).await;

    // 2. The empty storage changes: the tables are created again.
    let s1 = export(&dir, "s1");
    sync_dir(&s1, &sync);
    let changed = std::fs::read_to_string(sync.join("field.storage.user.field_rimp.yml"))
        .unwrap()
        .replace("max_length: 60", "max_length: 120")
        .replace("cardinality: 1", "cardinality: 3");
    std::fs::write(sync.join("field.storage.user.field_rimp.yml"), changed).unwrap();
    let out = run(import(&sync));
    assert!(out.status.success(), "update: {}", text(&out));
    let ddl = table_sql(&conn, "user__field_rimp").await.unwrap();
    assert!(ddl.contains("120") && !ddl.contains("(60)"), "{ddl}");
    assert!(table_sql(&conn, "user__field_rimp").await.is_some());
    let got = ok(&dir, &["config:get", "field.storage.user.field_rimp"]);
    assert!(
        got.contains("\"max_length\": 120") && got.contains("\"cardinality\": 3"),
        "{got}"
    );

    // 3. With data: a schema change is refused with PHP's message and
    // nothing is written; a delete keeps the data for the purge.
    conn.query(
        "INSERT INTO user__field_rimp (bundle, deleted, entity_id, revision_id, langcode, delta, field_rimp_value) VALUES ('user', 0, 1, 1, 'en', 0, 'x')",
        &rupal_database::Args::new(),
    )
    .await
    .unwrap();
    let s2 = export(&dir, "s2");
    sync_dir(&s2, &sync);
    let changed = std::fs::read_to_string(sync.join("field.storage.user.field_rimp.yml"))
        .unwrap()
        .replace("max_length: 120", "max_length: 200");
    std::fs::write(sync.join("field.storage.user.field_rimp.yml"), changed).unwrap();
    let out = run(import(&sync));
    assert!(!out.status.success());
    assert!(
        text(&out).contains("Unexpected error during import with operation update for field.storage.user.field_rimp: The SQL storage cannot change the schema for an existing field (field_rimp in user entity) with data."),
        "{}",
        text(&out)
    );
    let got = ok(&dir, &["config:get", "field.storage.user.field_rimp"]);
    assert!(got.contains("\"max_length\": 120"), "{got}");
    sync_dir(&s2, &sync);
    for f in [
        "field.field.user.user.field_rimp.yml",
        "field.storage.user.field_rimp.yml",
    ] {
        std::fs::remove_file(sync.join(f)).unwrap();
    }
    let out = run(import(&sync));
    assert!(out.status.success(), "delete with data: {}", text(&out));
    assert!(table_sql(&conn, "user__field_rimp").await.is_none());
    // getDedicatedDataTableName($storage, TRUE): the storage UUID's SHA-256.
    let deleted = "field_deleted_data_6374669bb4";
    assert_eq!(
        deleted,
        format!(
            "field_deleted_data_{}",
            &rupal_component::crypt::sha256_hex(b"5b1c0e64-4e0e-4a3b-9b38-6d1c2a9d0a01")[..10]
        )
    );
    assert!(table_sql(&conn, deleted).await.is_some());
    assert_eq!(
        count(
            &conn,
            &format!("SELECT COUNT(*) FROM {deleted} WHERE deleted = 1")
        )
        .await,
        1
    );
    for key in ["field.field.deleted", "field.storage.deleted"] {
        let state = state_text(&conn, key).await;
        assert!(
            state.contains("5b1c0e64-4e0e-4a3b-9b38-6d1c2a9d0a0"),
            "{key}: {state}"
        );
        assert!(state.contains("\"deleted\":true"), "{key}: {state}");
    }
    assert!(!bundle_field_map_has(&conn).await);
    // field_cron(): FieldPurger::purgeBatch(50) purges the row, the field,
    // then the storage and its table.
    ok(&dir, &["core:cron"]);
    assert!(table_sql(&conn, deleted).await.is_none());
    for key in ["field.field.deleted", "field.storage.deleted"] {
        assert_eq!(state_text(&conn, key).await, "[]", "{key}");
    }

    // 4. Delete the menu with its links.
    let s3 = export(&dir, "s3");
    sync_dir(&s3, &sync);
    std::fs::remove_file(sync.join("system.menu.rimp.yml")).unwrap();
    let out = run(import(&sync));
    assert!(out.status.success(), "delete: {}", text(&out));
    assert!(table_sql(&conn, "user__field_rimp").await.is_none());
    assert!(
        table_sql(&conn, "user_revision__field_rimp")
            .await
            .is_none()
    );
    assert_eq!(
        count(
            &conn,
            "SELECT COUNT(*) FROM config WHERE name LIKE 'field.%field_rimp' OR name = 'system.menu.rimp'"
        )
        .await,
        0
    );
    assert!(!bundle_field_map_has(&conn).await);
    assert_eq!(
        count(
            &conn,
            "SELECT COUNT(*) FROM menu_tree WHERE menu_name = 'rimp'"
        )
        .await,
        0
    );
    for table in [
        "menu_link_content",
        "menu_link_content_data",
        "menu_link_content_revision",
        "menu_link_content_field_revision",
    ] {
        assert_eq!(
            count(
                &conn,
                &format!("SELECT COUNT(*) FROM {table} WHERE id IN (901, 902)")
            )
            .await,
            0,
            "{table}"
        );
    }
    // The sync directory equals the active configuration now.
    let out = run(import(&sync));
    assert!(
        text(&out).contains("There are no changes to import."),
        "{}",
        text(&out)
    );
    let _ = std::fs::remove_dir_all(&dir);
}
