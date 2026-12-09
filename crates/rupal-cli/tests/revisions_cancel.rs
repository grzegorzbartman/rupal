//! The revision pages and the account cancellation on a Rupal site (`standard` on SQLite, Rupal's themes),
//! served in process: the node and term revision lists, revert and delete
//! with their rows, the access results; the user edit redirect, the entity
//! permissions form, the cancel form through the no-JS batch.
//!
//! No Drupal file is read. The PHP parity of the same flows is
//! `parity/journeys/revisions-user` (scratch site).

// Integration test helpers may unwrap and panic.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use axum::body::Body;
use axum::http::{Request, header};
use rupal_database::{Connection, ConnectionOptions, Value as DbValue};
use rupal_entity::save::SaveContext;
use rupal_entity::sql::SqlContentEntityStorage;
use rupal_php_compat::Value;
use std::path::{Path, PathBuf};
use std::process::Command;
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

/// Installs `standard`; each test has its own folder.
fn install(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("rupal-rev-cancel-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    for d in ["files", "private", "tmp"] {
        std::fs::create_dir_all(dir.join(d)).unwrap();
    }
    std::fs::write(
        dir.join("settings.toml"),
        format!(
            "hash_salt = \"rupal-rev-cancel-salt-0123456789abcdef\"\n\
             file_public_path = \"{d}/files\"\n\
             file_public_base_url = \"/files\"\n\
             file_private_path = \"{d}/private\"\n\
             file_temp_path = \"{d}/tmp\"\n\n\
             [databases.default.default]\n\
             driver = \"sqlite\"\n\
             database = \"{d}/db.sqlite\"\n",
            d = dir.display()
        ),
    )
    .unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_rupal"))
        .args(["--settings", "settings.toml", "site:install", "standard"])
        .args(["--account-pass", "admin", "--site-name", "Rupal"])
        .current_dir(&dir)
        .env_remove("RUPAL_DATABASE_URL")
        .env_remove("RUPAL_HASH_SALT")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "site:install standard: {}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    dir
}

async fn boot(dir: &Path) -> (axum::Router, Arc<Connection>) {
    let settings = rupal_cli::load_settings(Some(&dir.join("settings.toml"))).unwrap();
    let conn = Arc::new(
        Connection::connect(
            &format!("sqlite://{}", dir.join("db.sqlite").display()),
            ConnectionOptions::default(),
        )
        .await
        .unwrap(),
    );
    let site = rupal_http::HttpSite::boot(
        settings,
        Arc::clone(&conn),
        rupal_http::SiteOptions {
            site_root: Some(dir.to_path_buf()),
            debug_login: true,
            ..Default::default()
        },
    )
    .await
    .unwrap();
    (Arc::new(site).router(), conn)
}

struct Response {
    status: u16,
    cookies: Vec<String>,
    location: String,
    body: String,
}

async fn request(
    app: &axum::Router,
    method: &str,
    uri: &str,
    cookie: &str,
    form: Option<&[(&str, String)]>,
) -> Response {
    let mut req = Request::builder()
        .method(method)
        .uri(uri)
        .header(header::HOST, "127.0.0.1");
    if !cookie.is_empty() {
        req = req.header(header::COOKIE, cookie);
    }
    let body = match form {
        Some(fields) => {
            req = req.header(header::CONTENT_TYPE, "application/x-www-form-urlencoded");
            let encoded: Vec<String> = fields
                .iter()
                .map(|(k, v)| format!("{}={}", urlencode(k), urlencode(v)))
                .collect();
            Body::from(encoded.join("&"))
        }
        None => Body::empty(),
    };
    let r = app.clone().oneshot(req.body(body).unwrap()).await.unwrap();
    let status = r.status().as_u16();
    let cookies = r
        .headers()
        .get_all(header::SET_COOKIE)
        .iter()
        .map(|v| v.to_str().unwrap().split(';').next().unwrap().to_owned())
        .collect();
    let location = r
        .headers()
        .get(header::LOCATION)
        .map(|v| v.to_str().unwrap().to_owned())
        .unwrap_or_default();
    let body = axum::body::to_bytes(r.into_body(), usize::MAX)
        .await
        .unwrap();
    Response {
        status,
        cookies,
        location,
        body: String::from_utf8_lossy(&body).into_owned(),
    }
}

fn urlencode(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

fn input_value(html: &str, name: &str) -> Option<String> {
    let re = regex::Regex::new(r"<input[^>]*>").unwrap();
    let attr = |tag: &str, a: &str| {
        regex::Regex::new(&format!(r#"\s{a}="([^"]*)""#))
            .unwrap()
            .captures(tag)
            .map(|c| c[1].to_owned())
    };
    re.find_iter(html)
        .map(|m| m.as_str())
        .find(|tag| attr(tag, "name").as_deref() == Some(name))
        .map(|tag| attr(tag, "value").unwrap_or_default().replace("&amp;", "&"))
}

/// The hidden form fields of a page and the given values.
fn form_fields(page: &str, values: &[(&str, &str)]) -> Vec<(&'static str, String)> {
    let mut out: Vec<(&'static str, String)> = ["form_build_id", "form_token", "form_id"]
        .iter()
        .map(|n| (*n, input_value(page, n).unwrap()))
        .collect();
    for (k, v) in values {
        out.push((Box::leak(k.to_string().into_boxed_str()), (*v).to_owned()));
    }
    out
}

fn path(location: &str) -> String {
    location
        .split_once("://")
        .and_then(|(_, rest)| rest.find('/').map(|i| rest[i..].to_owned()))
        .unwrap_or_else(|| location.to_owned())
}

async fn login(app: &axum::Router, name: &str) -> String {
    let login = request(
        app,
        "GET",
        &format!("/_rupal/debug/login?name={name}"),
        "",
        None,
    )
    .await;
    assert_eq!(login.status, 200, "{}", login.body);
    login.cookies.first().unwrap().clone()
}

async fn ints(conn: &Connection, sql: &str) -> Vec<i64> {
    conn.fetch_all(sql, &rupal_database::Args::default())
        .await
        .unwrap()
        .iter()
        .map(|r| r.columns()[0].1.as_i64().unwrap_or(-1))
        .collect()
}

async fn text(conn: &Connection, sql: &str) -> String {
    conn.fetch_field(sql, &rupal_database::Args::default())
        .await
        .unwrap()
        .and_then(|v| v.to_php_string())
        .unwrap_or_default()
}

/// Creates an entity of `entity_type` with `values` and `revisions` later
/// revisions (field `label` set to `<label> vN`).
async fn create(
    conn: &Connection,
    entity_type: &str,
    values: &[(&str, Value)],
    label: &str,
    revisions: usize,
) -> i64 {
    let t = rupal_entity::entity_type::entity_type(entity_type).unwrap();
    let storage = SqlContentEntityStorage::new(conn, t).await.unwrap();
    let time = rupal_kernel::ManualTime::new(1_767_225_600);
    let ctx = SaveContext {
        time: &time,
        current_user: 1,
        default_langcode: "en",
    };
    let values: Vec<(String, Value)> = values
        .iter()
        .map(|(k, v)| ((*k).to_owned(), v.clone()))
        .collect();
    let mut entity = storage.create(&values, &ctx).await.unwrap();
    let id = storage.save(&mut entity, &ctx).await.unwrap();
    for i in 0..revisions {
        let mut e = storage.load_entity(id).await.unwrap().unwrap();
        e.set(
            label,
            vec![vec![("value".into(), DbValue::Str(format!("v{}", i + 2)))]],
        );
        e.set_new_revision(true);
        storage.save(&mut e, &ctx).await.unwrap();
    }
    id
}

#[tokio::test]
async fn node_and_term_revisions() {
    let dir = install("revisions");
    let (app, conn) = boot(&dir).await;
    let nid = create(
        &conn,
        "node",
        &[
            ("type", Value::str("article")),
            ("title", Value::str("v1")),
            ("uid", Value::Int(1)),
        ],
        "title",
        2,
    )
    .await;
    assert_eq!(nid, 1);
    let admin = login(&app, "admin").await;

    // The overview: revert and delete links of the two older revisions.
    let page = request(&app, "GET", "/node/1/revisions", &admin, None).await;
    assert_eq!(page.status, 200, "{}", page.body);
    assert!(page.body.contains("Revisions for"), "{}", page.body);
    for href in [
        "/node/1/revisions/1/revert",
        "/node/1/revisions/1/delete",
        "/node/1/revisions/2/revert",
        "/node/1/revisions/1/view",
    ] {
        assert!(page.body.contains(&format!("href=\"{href}\"")), "{href}");
    }
    assert!(!page.body.contains("/node/1/revisions/3/revert"));
    // Access: the default revision cannot be reverted or deleted; an unknown
    // revision is a 404; anonymous users may not see revisions.
    for (uri, status) in [
        ("/node/1/revisions/3/revert", 403),
        ("/node/1/revisions/3/delete", 403),
        ("/node/1/revisions/99/view", 404),
        ("/node/1/revisions/1/view", 200),
        ("/node/1/revisions/1/revert/en", 200),
    ] {
        assert_eq!(
            request(&app, "GET", uri, &admin, None).await.status,
            status,
            "{uri}"
        );
    }
    for uri in [
        "/node/1/revisions",
        "/node/1/revisions/1/view",
        "/node/1/revisions/1/revert",
    ] {
        assert_eq!(
            request(&app, "GET", uri, "", None).await.status,
            403,
            "{uri}"
        );
    }

    // Revert revision 1: a new default revision with its values.
    let form = request(&app, "GET", "/node/1/revisions/1/revert", &admin, None).await;
    let r = request(
        &app,
        "POST",
        "/node/1/revisions/1/revert",
        &admin,
        Some(&form_fields(&form.body, &[("op", "Revert")])),
    )
    .await;
    assert_eq!(r.status, 303, "{}", r.body);
    assert_eq!(path(&r.location), "/node/1/revisions");
    assert_eq!(
        ints(&conn, "SELECT vid FROM node ORDER BY nid").await,
        vec![4]
    );
    assert_eq!(text(&conn, "SELECT title FROM node_field_data").await, "v1");
    assert!(
        text(
            &conn,
            "SELECT revision_log FROM node_revision WHERE vid = 4"
        )
        .await
        .starts_with("Copy of the revision from <em class=\"placeholder\">"),
    );
    assert_eq!(
        ints(
            &conn,
            "SELECT revision_default FROM node_revision ORDER BY vid"
        )
        .await,
        vec![1, 1, 1, 1]
    );
    let next = request(&app, "GET", "/node/1/revisions", &admin, None).await;
    assert!(next.body.contains("has been reverted to the revision from"));

    // Delete revision 2: its rows go, the list remains (3 revisions left).
    let form = request(&app, "GET", "/node/1/revisions/2/delete", &admin, None).await;
    assert_eq!(form.status, 200);
    let r = request(
        &app,
        "POST",
        "/node/1/revisions/2/delete",
        &admin,
        Some(&form_fields(&form.body, &[("op", "Delete")])),
    )
    .await;
    assert_eq!(r.status, 303, "{}", r.body);
    assert_eq!(path(&r.location), "/node/1/revisions");
    assert_eq!(
        ints(&conn, "SELECT vid FROM node_field_revision ORDER BY vid").await,
        vec![1, 3, 4]
    );
    assert_eq!(
        ints(&conn, "SELECT vid FROM node_revision ORDER BY vid").await,
        vec![1, 3, 4]
    );

    // A term with three revisions: the generic version history and forms.
    let tid = create(
        &conn,
        "taxonomy_term",
        &[("vid", Value::str("tags")), ("name", Value::str("v1"))],
        "name",
        2,
    )
    .await;
    let page = request(
        &app,
        "GET",
        &format!("/taxonomy/term/{tid}/revisions"),
        &admin,
        None,
    )
    .await;
    assert_eq!(page.status, 200, "{}", page.body);
    assert!(
        page.body
            .contains(&format!("/taxonomy/term/{tid}/revision/1/revert"))
    );
    let view = request(
        &app,
        "GET",
        &format!("/taxonomy/term/{tid}/revision/1/view"),
        &admin,
        None,
    )
    .await;
    assert_eq!(view.status, 200);
    assert!(view.body.contains("Revision of"), "{}", view.body);
    assert_eq!(
        request(
            &app,
            "GET",
            &format!("/taxonomy/term/{tid}/revision/3/revert"),
            &admin,
            None
        )
        .await
        .status,
        403
    );
    let uri = format!("/taxonomy/term/{tid}/revision/1/revert");
    let form = request(&app, "GET", &uri, &admin, None).await;
    let r = request(
        &app,
        "POST",
        &uri,
        &admin,
        Some(&form_fields(&form.body, &[("op", "Revert")])),
    )
    .await;
    assert_eq!(r.status, 303, "{}", r.body);
    assert_eq!(path(&r.location), format!("/taxonomy/term/{tid}/revisions"));
    assert_eq!(
        text(&conn, "SELECT name FROM taxonomy_term_field_data").await,
        "v1"
    );
    assert_eq!(
        ints(&conn, "SELECT weight FROM taxonomy_term_field_data").await,
        vec![0],
        "the weight (not revisionable) comes from the data table"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// The content block revisions UI: the
/// generic version history (plain dates, no `revision` link template),
/// revert and delete with their rows, messages and redirects.
#[tokio::test]
async fn block_content_revisions() {
    let dir = install("bc-revisions");
    let (app, conn) = boot(&dir).await;
    let id = create(
        &conn,
        "block_content",
        &[
            ("type", Value::str("basic")),
            ("info", Value::str("v1")),
            ("reusable", Value::Int(1)),
        ],
        "info",
        2,
    )
    .await;
    assert_eq!(id, 1);
    let admin = login(&app, "admin").await;

    let page = request(
        &app,
        "GET",
        "/admin/content/block/1/revisions",
        &admin,
        None,
    )
    .await;
    assert_eq!(page.status, 200, "{}", page.body);
    for href in [
        "/admin/content/block/1/revision/1/revert",
        "/admin/content/block/1/revision/1/delete",
        "/admin/content/block/1/revision/2/revert",
        "/admin/content/block/1/revision/2/delete",
    ] {
        assert!(page.body.contains(&format!("href=\"{href}\"")), "{href}");
    }
    assert!(page.body.contains("Current revision"));
    assert!(
        !page
            .body
            .contains("/admin/content/block/1/revision/3/revert")
    );
    assert!(!page.body.contains("/revision/1/view"));
    for (uri, status) in [
        ("/admin/content/block/1/revision/3/revert", 403),
        ("/admin/content/block/1/revision/3/delete", 403),
        ("/admin/content/block/1/revision/99/revert", 404),
        ("/admin/content/block/1/revision/1/revert", 200),
    ] {
        assert_eq!(
            request(&app, "GET", uri, &admin, None).await.status,
            status,
            "{uri}"
        );
    }
    for uri in [
        "/admin/content/block/1/revisions",
        "/admin/content/block/1/revision/1/revert",
        "/admin/content/block/1/revision/1/delete",
    ] {
        assert_eq!(
            request(&app, "GET", uri, "", None).await.status,
            403,
            "{uri}"
        );
    }

    // Revert revision 1: a new default revision 4 with its values.
    let uri = "/admin/content/block/1/revision/1/revert";
    let form = request(&app, "GET", uri, &admin, None).await;
    assert!(
        form.body
            .contains("Are you sure you want to revert to the revision from"),
        "{}",
        form.body
    );
    let r = request(
        &app,
        "POST",
        uri,
        &admin,
        Some(&form_fields(&form.body, &[("op", "Revert")])),
    )
    .await;
    assert_eq!(r.status, 303, "{}", r.body);
    assert_eq!(path(&r.location), "/admin/content/block/1/revisions");
    assert_eq!(
        ints(&conn, "SELECT revision_id FROM block_content").await,
        vec![4]
    );
    assert_eq!(
        text(&conn, "SELECT info FROM block_content_field_data").await,
        "v1"
    );
    assert!(
        text(
            &conn,
            "SELECT revision_log FROM block_content_revision WHERE revision_id = 4"
        )
        .await
        .starts_with("Copy of the revision from <em class=\"placeholder\">"),
    );
    let next = request(
        &app,
        "GET",
        "/admin/content/block/1/revisions",
        &admin,
        None,
    )
    .await;
    assert!(
        next.body
            .contains("Basic block <em class=\"placeholder\">v1</em> has been reverted"),
        "{}",
        next.body
    );

    // Delete revision 2.
    let uri = "/admin/content/block/1/revision/2/delete";
    let form = request(&app, "GET", uri, &admin, None).await;
    assert_eq!(form.status, 200);
    let r = request(
        &app,
        "POST",
        uri,
        &admin,
        Some(&form_fields(&form.body, &[("op", "Delete")])),
    )
    .await;
    assert_eq!(r.status, 303, "{}", r.body);
    assert_eq!(path(&r.location), "/admin/content/block/1/revisions");
    assert_eq!(
        ints(
            &conn,
            "SELECT revision_id FROM block_content_field_revision ORDER BY revision_id"
        )
        .await,
        vec![1, 3, 4]
    );
    assert_eq!(
        ints(
            &conn,
            "SELECT revision_id FROM block_content_revision ORDER BY revision_id"
        )
        .await,
        vec![1, 3, 4]
    );
    let next = request(
        &app,
        "GET",
        "/admin/content/block/1/revisions",
        &admin,
        None,
    )
    .await;
    assert!(
        next.body
            .contains("of Basic block <em class=\"placeholder\">v2</em> has been deleted"),
        "{}",
        next.body
    );
    assert_eq!(
        text(
            &conn,
            "SELECT COUNT(*) FROM watchdog WHERE type = 'block_content' AND message LIKE '@type: %'"
        )
        .await,
        "2"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn user_edit_permissions_and_cancel() {
    let dir = install("cancel");
    let (app, conn) = boot(&dir).await;
    let uid = create(
        &conn,
        "user",
        &[
            ("name", Value::str("bob")),
            ("mail", Value::str("bob@example.com")),
            ("status", Value::Int(1)),
        ],
        "name",
        0,
    )
    .await;
    assert_eq!(uid, 2);
    let admin = login(&app, "admin").await;

    // userEditPage(): 302 to the own edit form; anonymous users: 403.
    let r = request(&app, "GET", "/user/edit", &admin, None).await;
    assert_eq!(
        (r.status, path(&r.location).as_str()),
        (302, "/user/1/edit")
    );
    let r = request(&app, "GET", "/.well-known/change-password", &admin, None).await;
    assert_eq!(
        (r.status, path(&r.location).as_str()),
        (302, "/user/1/edit")
    );
    assert_eq!(
        request(&app, "GET", "/user/edit", "", None).await.status,
        403
    );

    // EntityPermissionsForm: the article permissions only.
    let page = request(
        &app,
        "GET",
        "/admin/structure/types/manage/article/permissions",
        &admin,
        None,
    )
    .await;
    assert_eq!(page.status, 200, "{}", page.body);
    assert!(page.body.contains("Create new content"));
    assert!(!page.body.contains("Administer content types"));

    // The empty bulk selection redirects to the people list.
    let r = request(&app, "GET", "/admin/people/cancel", &admin, None).await;
    assert_eq!(
        (r.status, path(&r.location).as_str()),
        (302, "/admin/people")
    );
    // No cancellation data: the confirm link is denied.
    assert_eq!(
        request(&app, "GET", "/user/2/cancel/confirm/0", &admin, None)
            .await
            .status,
        403
    );

    // The cancel form: block, through the no-JS batch.
    let form = request(&app, "GET", "/user/2/cancel", &admin, None).await;
    assert_eq!(form.status, 200, "{}", form.body);
    assert!(
        form.body
            .contains("Are you sure you want to cancel the account")
    );
    let r = request(
        &app,
        "POST",
        "/user/2/cancel",
        &admin,
        Some(&form_fields(
            &form.body,
            &[
                ("user_cancel_method", "user_cancel_block"),
                ("op", "Confirm"),
            ],
        )),
    )
    .await;
    assert_eq!(r.status, 302, "{}", r.body);
    let start = path(&r.location);
    assert!(start.starts_with("/batch?id="), "{start}");
    let mut next = start;
    let mut last = Response {
        status: 0,
        cookies: Vec::new(),
        location: String::new(),
        body: String::new(),
    };
    let refresh_re = regex::Regex::new(r#"URL=([^"]+)""#).unwrap();
    for _ in 0..3 {
        last = request(&app, "GET", &next, &admin, None).await;
        let refresh = refresh_re
            .captures(&last.body)
            .map(|c| c[1].replace("&amp;", "&"));
        match refresh {
            Some(url) if last.status == 200 => next = url,
            _ => break,
        }
    }
    assert_eq!(last.status, 303, "{}", last.body);
    assert_eq!(path(&last.location), "/admin/people");
    assert_eq!(
        ints(&conn, "SELECT status FROM users_field_data WHERE uid = 2").await,
        vec![0]
    );
    assert!(
        text(
            &conn,
            "SELECT message FROM watchdog WHERE type = 'user' ORDER BY wid DESC"
        )
        .await
        .starts_with("Blocked user")
    );
    let people = request(&app, "GET", "/admin/people", &admin, None).await;
    assert!(
        people.body.contains("has been disabled."),
        "{}",
        people.body
    );
    let _ = std::fs::remove_dir_all(&dir);
}
