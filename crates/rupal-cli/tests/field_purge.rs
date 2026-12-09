//! Deletes of fields that hold data and their purge on a SQLite `standard` site:
//!
//! 1. Field UI: a string field of `article` with data on twelve nodes (and
//!    an older revision row) is deleted through its delete form: the field
//!    and its storage go to the deleted fields repository (`state`
//!    `field.field.deleted`, `field.storage.deleted`), the rows are marked
//!    `deleted = 1` and the tables renamed to `field_deleted_data_<hash>` /
//!    `field_deleted_revision_<hash>`; the form's `purgeBatch(10)` purges
//!    ten nodes. With `field.settings:purge_batch_size` 2, the first
//!    `rupal core:cron` purges the last two nodes, the second the field,
//!    the storage and both tables (PHP's `FieldPurger::purgeBatch()`;
//!    `parity/journeys/field-purge` runs the same steps against PHP on
//!    scratch sites).
//! 2. Config import: a sync that uninstalls `datetime_range` and deletes
//!    its `daterange` field with data runs `ConfigImporterFieldPurger`
//!    first (the field purged at once), then the uninstall.
//!
//! Needs no Drupal file (the extension definitions are Rust).
// Integration test helpers may unwrap and panic.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use axum::body::Body;
use axum::http::{Request, header};
use rupal_database::{Connection, ConnectionOptions, Value as DbValue};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::Arc;
use tower::ServiceExt;

// The modules of the `rupal` binary (crates/rupal-cli/src/main.rs).
rupal_kernel::link_modules!(
    rupal_module_announcements_feed,
    rupal_module_automated_cron,
    rupal_module_basic_auth,
    rupal_module_big_pipe,
    rupal_module_content_moderation,
    rupal_module_contextual,
    rupal_module_block,
    rupal_module_block_content,
    rupal_module_comment,
    rupal_module_config_translation,
    rupal_module_content_translation,
    rupal_module_ckeditor5,
    rupal_module_editor,
    rupal_module_dblog,
    rupal_module_field_ui,
    rupal_module_link,
    rupal_module_locale,
    rupal_module_menu_link_content,
    rupal_module_menu_ui,
    rupal_module_migrate,
    rupal_module_navigation,
    rupal_module_file,
    rupal_module_filter,
    rupal_module_help,
    rupal_module_image,
    rupal_module_jsonapi,
    rupal_module_language,
    rupal_module_layout_builder,
    rupal_module_layout_discovery,
    rupal_module_media,
    rupal_module_media_library,
    rupal_module_node,
    rupal_module_responsive_image,
    rupal_module_rest,
    rupal_module_rupal_migrate_test,
    rupal_module_rupal_parity,
    rupal_module_standard,
    rupal_module_system,
    rupal_module_taxonomy,
    rupal_module_update,
    rupal_module_user,
    rupal_module_views,
    rupal_module_views_ui,
    rupal_module_workflows,
    rupal_module_workspaces,
    rupal_module_workspaces_ui
);

const STORAGE_UUID: &str = "7c2d1f10-5a3e-4c1b-8d2e-0f1a2b3c4d01";

const STORAGE: &str = "uuid: 7c2d1f10-5a3e-4c1b-8d2e-0f1a2b3c4d01
langcode: en
status: true
dependencies:
  module:
    - node
id: node.field_rpurge
field_name: field_rpurge
entity_type: node
type: string
settings:
  max_length: 255
  case_sensitive: false
  is_ascii: false
module: core
locked: false
cardinality: 1
translatable: true
indexes: {  }
persist_with_no_fields: false
custom_storage: false
";

const FIELD: &str = "uuid: 7c2d1f10-5a3e-4c1b-8d2e-0f1a2b3c4d02
langcode: en
status: true
dependencies:
  config:
    - field.storage.node.field_rpurge
    - node.type.article
id: node.article.field_rpurge
field_name: field_rpurge
entity_type: node
bundle: article
label: Rpurge
description: ''
required: false
translatable: true
default_value: {  }
default_value_callback: ''
settings: {  }
field_type: string
";

const RANGE_STORAGE: &str = "uuid: 7c2d1f10-5a3e-4c1b-8d2e-0f1a2b3c4d03
langcode: en
status: true
dependencies:
  module:
    - datetime_range
    - user
id: user.field_rrange
field_name: field_rrange
entity_type: user
type: daterange
settings:
  datetime_type: date
module: datetime_range
locked: false
cardinality: 1
translatable: true
indexes: {  }
persist_with_no_fields: false
custom_storage: false
";

const RANGE_FIELD: &str = "uuid: 7c2d1f10-5a3e-4c1b-8d2e-0f1a2b3c4d04
langcode: en
status: true
dependencies:
  config:
    - field.storage.user.field_rrange
  module:
    - datetime_range
    - user
id: user.user.field_rrange
field_name: field_rrange
entity_type: user
bundle: user
label: Rrange
description: ''
required: false
translatable: false
default_value: {  }
default_value_callback: ''
settings: {  }
field_type: daterange
";

fn site(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("rupal-field-purge-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    for d in ["files", "private", "tmp"] {
        std::fs::create_dir_all(dir.join(d)).unwrap();
    }
    std::fs::write(
        dir.join("settings.toml"),
        format!(
            "hash_salt = \"rupal-field-purge-test-salt-0123456789abcdef\"\n\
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

/// The export of the site with `files` added and `remove` left out, as
/// the sync directory `sync`, then `rupal config:import` of it.
fn import_with(dir: &Path, files: &[(&str, String)], remove: &[&str]) -> Output {
    let sync = dir.join("sync");
    let _ = std::fs::remove_dir_all(&sync);
    ok(
        dir,
        &["config:export", "--destination", sync.to_str().unwrap()],
    );
    for (name, body) in files {
        std::fs::write(sync.join(name), body).unwrap();
    }
    for name in remove {
        std::fs::remove_file(sync.join(name)).unwrap();
    }
    rupal(dir, &["config:import", "--source", sync.to_str().unwrap()])
}

async fn count(conn: &Connection, sql: &str) -> i64 {
    conn.fetch_field(sql, &rupal_database::Args::new())
        .await
        .unwrap()
        .and_then(|v| v.as_i64())
        .unwrap_or(0)
}

async fn table_exists(conn: &Connection, table: &str) -> bool {
    count(
        conn,
        &format!("SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = '{table}'"),
    )
    .await
        > 0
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

async fn send(
    live: &Arc<rupal_http::LiveSite>,
    method: &str,
    uri: &str,
    cookie: &str,
    form: Option<&[(String, String)]>,
) -> (u16, Option<String>, String) {
    let mut req = Request::builder()
        .method(method)
        .uri(uri)
        .header(header::HOST, "127.0.0.1");
    if !cookie.is_empty() {
        req = req.header(header::COOKIE, cookie);
    }
    let body = match form {
        Some(pairs) => {
            req = req.header(header::CONTENT_TYPE, "application/x-www-form-urlencoded");
            Body::from(
                pairs
                    .iter()
                    .map(|(k, v)| format!("{}={}", encode(k), encode(v)))
                    .collect::<Vec<_>>()
                    .join("&"),
            )
        }
        None => Body::empty(),
    };
    let r = Arc::clone(live)
        .router()
        .oneshot(req.body(body).unwrap())
        .await
        .unwrap();
    let status = r.status().as_u16();
    let header_text = |name: &str| {
        r.headers()
            .get(name)
            .map(|v| v.to_str().unwrap().to_owned())
    };
    let cookie = header_text("set-cookie").map(|c| c.split(';').next().unwrap().to_owned());
    let reason = header_text("x-rupal-not-implemented-reason");
    let body = axum::body::to_bytes(r.into_body(), usize::MAX)
        .await
        .unwrap();
    let body = String::from_utf8_lossy(&body).into_owned();
    (status, cookie.or(reason), body)
}

fn encode(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                (b as char).to_string()
            }
            _ => format!("%{b:02X}"),
        })
        .collect()
}

/// The inputs a browser submits of the form whose `id` starts with `id`.
fn inputs(html: &str, id: &str) -> Vec<(String, String)> {
    let start = html
        .find(&format!("id=\"{id}"))
        .unwrap_or_else(|| panic!("no form {id}"));
    let start = html[..start].rfind("<form").unwrap_or(start);
    let end = html[start..]
        .find("</form>")
        .map_or(html.len(), |e| start + e);
    let attr = |tag: &str, name: &str| {
        regex::Regex::new(&format!(r#"\s{name}="([^"]*)""#))
            .unwrap()
            .captures(tag)
            .map(|c| c[1].replace("&amp;", "&"))
    };
    let form = &html[start..end];
    let mut out: Vec<(String, String)> = regex::Regex::new(r"<input\b[^>]*>")
        .unwrap()
        .find_iter(form)
        .filter_map(|m| {
            let tag = m.as_str();
            let kind = attr(tag, "type").unwrap_or_default();
            if matches!(kind.as_str(), "submit" | "button" | "image" | "file")
                || (matches!(kind.as_str(), "checkbox" | "radio") && !tag.contains(" checked"))
            {
                return None;
            }
            Some((attr(tag, "name")?, attr(tag, "value").unwrap_or_default()))
        })
        .collect();
    // Selects: the selected option, else the first real one (a required
    // select such as the article's category).
    let options = regex::Regex::new(r"<option\b[^>]*>").unwrap();
    for c in regex::Regex::new(r#"(?s)<select\b[^>]*\sname="([^"]*)"[^>]*>(.*?)</select>"#)
        .unwrap()
        .captures_iter(form)
    {
        let all: Vec<&str> = options.find_iter(&c[2]).map(|m| m.as_str()).collect();
        let real = |o: &&&str| !matches!(attr(o, "value").as_deref(), None | Some("" | "_none"));
        if let Some(o) = all
            .iter()
            .find(|o| o.contains(" selected"))
            .or_else(|| all.iter().find(real))
        {
            out.push((c[1].to_owned(), attr(o, "value").unwrap_or_default()));
        }
    }
    out
}

async fn post_form(
    live: &Arc<rupal_http::LiveSite>,
    cookie: &str,
    path: &str,
    form_id: &str,
    values: &[(&str, &str)],
) -> (u16, Option<String>, String) {
    let (status, reason, page) = send(live, "GET", path, cookie, None).await;
    assert_eq!(status, 200, "GET {path}: {reason:?}");
    let mut fields = inputs(&page, form_id);
    for (k, v) in values {
        fields.retain(|(n, _)| n != k);
        fields.push(((*k).to_owned(), (*v).to_owned()));
    }
    send(live, "POST", path, cookie, Some(&fields)).await
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn field_ui_delete_with_data_then_cron_purges_in_batches() {
    let dir = site("ui");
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
    let out = import_with(
        &dir,
        &[
            ("field.storage.node.field_rpurge.yml", STORAGE.to_owned()),
            (
                "field.field.node.article.field_rpurge.yml",
                FIELD.to_owned(),
            ),
            ("field.settings.yml", "purge_batch_size: 2\n".to_owned()),
        ],
        &[],
    );
    assert!(out.status.success(), "create: {}", text(&out));
    let settings = rupal_cli::load_settings(Some(&dir.join("settings.toml"))).unwrap();
    let conn = Arc::new(
        Connection::connect(
            &format!("sqlite://{}", dir.join("db.sqlite").display()),
            ConnectionOptions::default(),
        )
        .await
        .unwrap(),
    );
    let live = rupal_http::LiveSite::boot(
        settings,
        Arc::clone(&conn),
        rupal_http::SiteOptions {
            debug_login: true,
            ..Default::default()
        },
    )
    .await
    .unwrap();
    let admin = send(&live, "GET", "/_rupal/debug/login?name=admin", "", None)
        .await
        .1
        .expect("admin session");
    for i in 1..=12 {
        let title = format!("Purge {i}");
        let title = title.as_str();
        let (status, reason, _) = post_form(
            &live,
            &admin,
            "/node/add/article",
            "node-article-form",
            &[("title[0][value]", title), ("op", "Save")],
        )
        .await;
        assert_eq!(status, 303, "node {title}: {reason:?}");
    }
    // The field's values (the node form has no widget for it), and a row
    // of an older revision of node 1.
    for sql in [
        "INSERT INTO node__field_rpurge (bundle, deleted, entity_id, revision_id, langcode, delta, field_rpurge_value) SELECT 'article', 0, nid, vid, 'en', 0, 'v' || nid FROM node_field_data",
        "INSERT INTO node_revision__field_rpurge (bundle, deleted, entity_id, revision_id, langcode, delta, field_rpurge_value) SELECT 'article', 0, nid, vid, 'en', 0, 'v' || nid FROM node_field_revision",
        "INSERT INTO node_revision__field_rpurge (bundle, deleted, entity_id, revision_id, langcode, delta, field_rpurge_value) VALUES ('article', 0, 1, 999, 'en', 0, 'old')",
    ] {
        conn.query(sql, &rupal_database::Args::new()).await.unwrap();
    }
    assert_eq!(
        count(&conn, "SELECT COUNT(*) FROM node__field_rpurge").await,
        12
    );

    let (status, reason, _) = post_form(
        &live,
        &admin,
        "/admin/structure/types/manage/article/fields/node.article.field_rpurge/delete",
        "field-config-delete-form",
        &[("op", "Delete")],
    )
    .await;
    assert_eq!(status, 303, "delete: {reason:?}");
    let hash = &rupal_component::crypt::sha256_hex(STORAGE_UUID.as_bytes())[..10];
    let data = format!("field_deleted_data_{hash}");
    let revision = format!("field_deleted_revision_{hash}");
    assert!(!table_exists(&conn, "node__field_rpurge").await);
    assert!(!table_exists(&conn, "node_revision__field_rpurge").await);
    // The form's purgeBatch(10): nodes 1 to 10; the rows of nodes 11 and 12
    // and node 1's older revision are left.
    assert_eq!(
        count(
            &conn,
            &format!("SELECT COUNT(*) FROM {data} WHERE deleted = 1")
        )
        .await,
        2
    );
    assert_eq!(
        count(
            &conn,
            &format!("SELECT COUNT(*) FROM {revision} WHERE deleted = 1")
        )
        .await,
        3
    );
    assert_eq!(
        count(
            &conn,
            "SELECT COUNT(*) FROM config WHERE name LIKE 'field.%field_rpurge'"
        )
        .await,
        0
    );
    let fields = state_text(&conn, "field.field.deleted").await;
    let storages = state_text(&conn, "field.storage.deleted").await;
    assert!(
        fields.contains("7c2d1f10-5a3e-4c1b-8d2e-0f1a2b3c4d02"),
        "{fields}"
    );
    assert!(fields.contains("\"deleted\":true"), "{fields}");
    assert!(storages.contains(STORAGE_UUID), "{storages}");

    // Cron 1 (purge_batch_size 2): nodes 11 and 12; two purged is the
    // batch size, so the field and the storage stay.
    ok(&dir, &["core:cron"]);
    assert_eq!(
        count(&conn, &format!("SELECT COUNT(*) FROM {data}")).await,
        0
    );
    // purgeFieldItems() deletes the revision rows of the current revisions
    // only: node 1's older revision stays until finalizePurge().
    assert_eq!(
        count(&conn, &format!("SELECT COUNT(*) FROM {revision}")).await,
        1
    );
    assert_eq!(state_text(&conn, "field.field.deleted").await, fields);
    assert_eq!(state_text(&conn, "field.storage.deleted").await, storages);

    // Cron 2: nothing left to purge: the field, the storage and its tables.
    ok(&dir, &["core:cron"]);
    assert!(!table_exists(&conn, &data).await);
    assert!(!table_exists(&conn, &revision).await);
    assert_eq!(state_text(&conn, "field.field.deleted").await, "[]");
    assert_eq!(state_text(&conn, "field.storage.deleted").await, "[]");
    // A third run has nothing to do.
    ok(&dir, &["core:cron"]);
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn config_import_purges_fields_of_an_uninstalled_provider() {
    let dir = site("range");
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
    ok(&dir, &["pm:install", "datetime_range", "-y"]);
    let out = import_with(
        &dir,
        &[
            (
                "field.storage.user.field_rrange.yml",
                RANGE_STORAGE.to_owned(),
            ),
            (
                "field.field.user.user.field_rrange.yml",
                RANGE_FIELD.to_owned(),
            ),
        ],
        &[],
    );
    assert!(out.status.success(), "create: {}", text(&out));
    let conn = Connection::connect(
        &format!("sqlite://{}", dir.join("db.sqlite").display()),
        ConnectionOptions::default(),
    )
    .await
    .unwrap();
    conn.query(
        "INSERT INTO user__field_rrange (bundle, deleted, entity_id, revision_id, langcode, delta, field_rrange_value, field_rrange_end_value) VALUES ('user', 0, 1, 1, 'en', 0, '2026-01-01', '2026-01-02')",
        &rupal_database::Args::new(),
    )
    .await
    .unwrap();
    // The sync: datetime_range uninstalled, its field deleted.
    let sync = dir.join("sync");
    let _ = std::fs::remove_dir_all(&sync);
    ok(
        &dir,
        &["config:export", "--destination", sync.to_str().unwrap()],
    );
    for f in [
        "field.field.user.user.field_rrange.yml",
        "field.storage.user.field_rrange.yml",
    ] {
        std::fs::remove_file(sync.join(f)).unwrap();
    }
    let ext = std::fs::read_to_string(sync.join("core.extension.yml"))
        .unwrap()
        .replace("  datetime_range: 0\n", "");
    std::fs::write(sync.join("core.extension.yml"), ext).unwrap();
    let out = rupal(&dir, &["config:import", "--source", sync.to_str().unwrap()]);
    assert!(out.status.success(), "import: {}", text(&out));
    let hash = &rupal_component::crypt::sha256_hex(b"7c2d1f10-5a3e-4c1b-8d2e-0f1a2b3c4d03")[..10];
    assert!(!table_exists(&conn, "user__field_rrange").await);
    assert!(!table_exists(&conn, &format!("field_deleted_data_{hash}")).await);
    assert_eq!(state_text(&conn, "field.field.deleted").await, "[]");
    assert_eq!(state_text(&conn, "field.storage.deleted").await, "[]");
    let got = ok(&dir, &["config:get", "core.extension"]);
    assert!(!got.contains("datetime_range"), "{got}");
    let out = rupal(&dir, &["config:import", "--source", sync.to_str().unwrap()]);
    assert!(
        text(&out).contains("There are no changes to import."),
        "{}",
        text(&out)
    );
    let _ = std::fs::remove_dir_all(&dir);
}
