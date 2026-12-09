//! The comment form's Preview button (`CommentForm::preview()`) and the
//! bulk actions of the comment admin view (`CommentBulkForm`: publish,
//! unpublish, delete with `ConfirmDeleteMultiple`), on a Rupal site (`standard` on SQLite, Rupal's themes),
//! served in process.
//!
//! No Drupal file is read. The PHP parity of the same flows is
//! `parity/journeys/comment/journey.py` (scratch site).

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
    let dir =
        std::env::temp_dir().join(format!("rupal-cmt-prev-bulk-{tag}-{}", std::process::id()));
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
async fn article(conn: &Connection, title: &str, uid: i64) -> i64 {
    create(
        conn,
        "node",
        &[
            ("type", Value::str("article")),
            ("title", Value::str(title)),
            ("uid", Value::Int(uid)),
        ],
        "title",
        0,
    )
    .await
}

/// A comment on `nid` by `uid` (`pid` 0 or the parent), with its thread
/// and creation time.
async fn comment(
    conn: &Connection,
    nid: i64,
    uid: i64,
    pid: i64,
    thread: &str,
    created: i64,
) -> i64 {
    let t = rupal_entity::entity_type::entity_type("comment").unwrap();
    let storage = SqlContentEntityStorage::new(conn, t).await.unwrap();
    let time = rupal_kernel::ManualTime::new(created);
    let ctx = SaveContext {
        time: &time,
        current_user: uid,
        default_langcode: "en",
    };
    let mut values = vec![
        ("comment_type".to_owned(), Value::str("comment")),
        ("entity_type".to_owned(), Value::str("node")),
        ("entity_id".to_owned(), Value::Int(nid)),
        ("field_name".to_owned(), Value::str("comment")),
        ("uid".to_owned(), Value::Int(uid)),
        ("subject".to_owned(), Value::str(&format!("c{created}"))),
        ("status".to_owned(), Value::Int(1)),
        ("thread".to_owned(), Value::str(thread)),
        ("created".to_owned(), Value::Int(created)),
        ("changed".to_owned(), Value::Int(created)),
    ];
    if pid > 0 {
        values.push(("pid".to_owned(), Value::Int(pid)));
    }
    let mut entity = storage.create(&values, &ctx).await.unwrap();
    let cid = storage.save(&mut entity, &ctx).await.unwrap();
    rupal_module_comment::statistics::update(
        conn,
        &rupal_module_comment::statistics::Host {
            entity_type: "node".into(),
            entity_id: nid,
            field_name: "comment".into(),
        },
        1,
        1_767_225_600,
    )
    .await
    .unwrap();
    cid
}

async fn rows(conn: &Connection, sql: &str) -> Vec<Vec<String>> {
    conn.fetch_all(sql, &rupal_database::Args::default())
        .await
        .unwrap()
        .iter()
        .map(|r| {
            r.columns()
                .iter()
                .map(|(_, v)| v.to_php_string().unwrap_or_else(|| "NULL".into()))
                .collect()
        })
        .collect()
}

fn strs(rows: &[&[&str]]) -> Vec<Vec<String>> {
    rows.iter()
        .map(|r| r.iter().map(|c| (*c).to_owned()).collect())
        .collect()
}

/// The texts of a page that contain one of `wanted`.
fn messages(body: &str, wanted: &[&str]) -> Vec<String> {
    let blocks = regex::Regex::new(r"(?s)</?(?:li|div|p|ul|h2)\b[^>]*>").unwrap();
    let inline = regex::Regex::new(r"(?s)<[^>]+>").unwrap();
    let ws = regex::Regex::new(r"\s+").unwrap();
    let text = blocks.replace_all(body, "\n");
    let text = inline.replace_all(&text, "");
    text.lines()
        .map(|l| ws.replace_all(l, " ").trim().to_owned())
        .filter(|l| wanted.iter().any(|w| l.contains(w)))
        .collect()
}

/// The bulk form checkboxes of a views page: `(name, comment ID)` from the
/// base64 JSON `[langcode, id]` value.
fn bulk_boxes(page: &str) -> Vec<(String, i64)> {
    let re = regex::Regex::new(r"<input[^>]*>").unwrap();
    let attr = |tag: &str, a: &str| {
        regex::Regex::new(&format!(r#"\s{a}="([^"]*)""#))
            .unwrap()
            .captures(tag)
            .map(|c| c[1].to_owned())
    };
    re.find_iter(page)
        .map(|m| m.as_str())
        .filter_map(|tag| {
            let name = attr(tag, "name")?;
            if !name.starts_with("comment_bulk_form[") {
                return None;
            }
            let value = attr(tag, "value")?;
            let json = base64::Engine::decode(
                &base64::engine::general_purpose::STANDARD,
                value.as_bytes(),
            )
            .ok()?;
            let parts: Vec<String> = serde_json::from_slice(&json).ok()?;
            Some((name, parts[1].parse().ok()?))
        })
        .collect()
}

/// Posts the views form of `uri` with the boxes of `cids` checked and
/// `action`; returns the response.
async fn bulk(app: &axum::Router, cookie: &str, uri: &str, cids: &[i64], action: &str) -> Response {
    let page = request(app, "GET", uri, cookie, None).await;
    assert_eq!(page.status, 200, "{}", page.body);
    let boxes = bulk_boxes(&page.body);
    let mut fields: Vec<(&str, String)> = ["form_build_id", "form_token", "form_id"]
        .iter()
        .map(|n| (*n, input_value(&page.body, n).unwrap()))
        .collect();
    for (name, cid) in &boxes {
        if cids.contains(cid) {
            let value = input_value(&page.body, name).unwrap();
            fields.push((Box::leak(name.clone().into_boxed_str()), value));
        }
    }
    fields.push(("action", action.to_owned()));
    fields.push(("op", "Apply to selected items".to_owned()));
    request(app, "POST", uri, cookie, Some(&fields)).await
}

async fn comment_rows(conn: &Connection) -> Vec<Vec<String>> {
    rows(
        conn,
        "SELECT cid, pid, subject, status, thread FROM comment_field_data ORDER BY cid",
    )
    .await
}

#[tokio::test]
async fn comment_preview_renders_above_the_form_and_saves_after() {
    let dir = install("preview");
    let (app, conn) = boot(&dir).await;
    let nid = article(&conn, "Preview host", 1).await;
    let parent = comment(&conn, nid, 1, 0, "01/", 1_767_225_700).await;
    let admin = login(&app, "admin").await;
    let before = comment_rows(&conn).await;

    // A new comment: Preview shows it (status `preview`, no links) above
    // the form and the host below it; nothing is saved.
    let uri = format!("/comment/reply/node/{nid}/comment");
    let form = request(&app, "GET", &uri, &admin, None).await;
    assert_eq!(form.status, 200, "{}", form.body);
    let values = [
        ("subject[0][value]", "Previewed subject"),
        ("comment_body[0][value]", "<p>Previewed body text</p>"),
        ("op", "Preview"),
    ];
    let preview = request(
        &app,
        "POST",
        &uri,
        &admin,
        Some(&form_fields(&form.body, &values)),
    )
    .await;
    assert_eq!(preview.status, 200, "{}", preview.body);
    assert!(
        preview.body.contains("Previewed body text"),
        "{}",
        preview.body
    );
    // `$variables['status'] = 'preview'`: the class of Rupal's template; no
    // comment links (`renderLinks()` in preview), no permalink to a comment.
    assert_eq!(preview.body.matches("r-comment--preview").count(), 1);
    assert!(!preview.body.contains("/comment/reply/node/1/comment/"));
    assert!(preview.body.matches("Preview host").count() >= 2);
    assert_eq!(comment_rows(&conn).await, before);
    // The rebuilt form keeps the values and still offers Save.
    assert_eq!(
        input_value(&preview.body, "subject[0][value]").as_deref(),
        Some("Previewed subject")
    );
    let save = request(
        &app,
        "POST",
        &uri,
        &admin,
        Some(&form_fields(
            &preview.body,
            &[
                ("subject[0][value]", "Previewed subject"),
                ("comment_body[0][value]", "<p>Previewed body text</p>"),
                ("op", "Save"),
            ],
        )),
    )
    .await;
    assert_eq!(save.status, 303, "{}", save.body);
    let after = comment_rows(&conn).await;
    assert_eq!(after.len(), before.len() + 1);
    assert_eq!(
        after.last().unwrap()[2..],
        [
            "Previewed subject".to_owned(),
            "1".to_owned(),
            "02/".to_owned()
        ]
    );

    // A reply: the parent comment below the preview.
    let uri = format!("/comment/reply/node/{nid}/comment/{parent}");
    let form = request(&app, "GET", &uri, &admin, None).await;
    assert_eq!(form.status, 200, "{}", form.body);
    let preview = request(
        &app,
        "POST",
        &uri,
        &admin,
        Some(&form_fields(
            &form.body,
            &[
                ("subject[0][value]", "Reply preview"),
                ("comment_body[0][value]", "<p>Reply preview body</p>"),
                ("op", "Preview"),
            ],
        )),
    )
    .await;
    assert_eq!(preview.status, 200, "{}", preview.body);
    assert!(preview.body.contains("Reply preview body"));
    // The parent above the form and again below the preview.
    assert!(
        preview.body.matches("c1767225700").count() > form.body.matches("c1767225700").count(),
        "the parent below"
    );
    assert_eq!(comment_rows(&conn).await, after);

    // The edit form of an administrator: the title "Preview comment".
    let uri = format!("/comment/{parent}/edit");
    let form = request(&app, "GET", &uri, &admin, None).await;
    assert_eq!(form.status, 200, "{}", form.body);
    let preview = request(
        &app,
        "POST",
        &uri,
        &admin,
        Some(&form_fields(
            &form.body,
            &[
                ("subject[0][value]", "Edited in preview"),
                ("comment_body[0][value]", "<p>Edited body</p>"),
                ("op", "Preview"),
            ],
        )),
    )
    .await;
    assert_eq!(preview.status, 200, "{}", preview.body);
    assert!(preview.body.contains("Preview comment"), "{}", preview.body);
    assert!(preview.body.contains("Edited body"));
    assert_eq!(comment_rows(&conn).await, after);
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn comment_bulk_actions_unpublish_publish_and_delete() {
    let dir = install("bulk");
    let (app, conn) = boot(&dir).await;
    let nid = article(&conn, "Bulk host", 1).await;
    let c1 = comment(&conn, nid, 1, 0, "01/", 1_767_225_700).await;
    let c2 = comment(&conn, nid, 1, 0, "02/", 1_767_225_701).await;
    let c3 = comment(&conn, nid, 1, c2, "02.00/", 1_767_225_702).await;
    let admin = login(&app, "admin").await;
    let stats = "SELECT comment_count, last_comment_timestamp FROM comment_entity_statistics";
    assert_eq!(rows(&conn, stats).await, strs(&[&["3", "1767225702"]]));

    // Unpublish c1 and c3 on the published comments page.
    let r = bulk(
        &app,
        &admin,
        "/admin/content/comment",
        &[c1, c3],
        "comment_unpublish_action",
    )
    .await;
    assert_eq!(r.status, 303, "{}", r.body);
    let page = request(&app, "GET", &path(&r.location), &admin, None).await;
    assert_eq!(
        messages(&page.body, &["was applied to"]),
        vec!["Unpublish comment was applied to 2 items.".to_owned()]
    );
    assert_eq!(
        ints(&conn, "SELECT status FROM comment_field_data ORDER BY cid").await,
        vec![0, 1, 0]
    );
    assert_eq!(rows(&conn, stats).await[0][0], "1");

    // Publish c1 on the unapproved comments page.
    let r = bulk(
        &app,
        &admin,
        "/admin/content/comment/approval",
        &[c1],
        "comment_publish_action",
    )
    .await;
    assert_eq!(r.status, 303, "{}", r.body);
    let page = request(&app, "GET", &path(&r.location), &admin, None).await;
    assert_eq!(
        messages(&page.body, &["was applied to"]),
        vec!["Publish comment was applied to 1 item.".to_owned()]
    );
    assert_eq!(
        ints(&conn, "SELECT status FROM comment_field_data ORDER BY cid").await,
        vec![1, 1, 0]
    );

    // Delete c2 (and its reply c3) through the confirm form.
    let r = bulk(
        &app,
        &admin,
        "/admin/content/comment",
        &[c2],
        "comment_delete_action",
    )
    .await;
    assert_eq!(r.status, 303, "{}", r.body);
    let confirm_uri = path(&r.location);
    assert!(
        confirm_uri.starts_with("/admin/content/comment/delete?destination="),
        "{confirm_uri}"
    );
    let confirm = request(&app, "GET", &confirm_uri, &admin, None).await;
    assert_eq!(confirm.status, 200, "{}", confirm.body);
    assert!(
        confirm
            .body
            .contains("Are you sure you want to delete this comment and all its children?"),
        "{}",
        confirm.body
    );
    let r = request(
        &app,
        "POST",
        &confirm_uri,
        &admin,
        Some(&form_fields(&confirm.body, &[("op", "Delete")])),
    )
    .await;
    assert_eq!(r.status, 303, "{}", r.body);
    assert_eq!(path(&r.location), "/admin/content/comment");
    let page = request(&app, "GET", "/admin/content/comment", &admin, None).await;
    assert_eq!(
        messages(&page.body, &["Deleted "]),
        vec!["Deleted 1 comment.".to_owned()]
    );
    assert_eq!(
        ints(&conn, "SELECT cid FROM comment_field_data ORDER BY cid").await,
        vec![c1]
    );
    assert_eq!(rows(&conn, stats).await[0][0], "1");
    let _ = std::fs::remove_dir_all(&dir);
}

/// Writes a config object's key (cached storage; the site boots after it).
async fn set_config(conn: &Connection, name: &str, path: &[&str], value: Value) {
    let storage = rupal_config::DatabaseStorage::cached(conn);
    let mut data = storage.read("", name).await.unwrap().unwrap();
    let mut cur = &mut data;
    for k in path {
        let Value::Array(a) = cur else {
            panic!("{name}")
        };
        cur = a.entry(*k);
    }
    *cur = value;
    storage.write("", name, &data).await.unwrap();
}

/// Empties the cache bins (not `cachetags`): a config written here
/// does not invalidate its tags.
async fn clear_caches(conn: &Connection) {
    for t in rows(
        conn,
        "SELECT name FROM sqlite_master WHERE type = 'table' AND name LIKE 'cache%' AND name <> 'cachetags'",
    )
    .await
    {
        conn.query(&format!("DELETE FROM {}", t[0]), &rupal_database::Args::default())
            .await
            .unwrap();
    }
}

fn perms(list: &[&str]) -> Value {
    let mut a = rupal_php_compat::PhpArray::new();
    for p in list {
        a.push(Value::str(p));
    }
    Value::Array(a)
}

#[tokio::test]
async fn comment_field_access_and_anonymous_names() {
    let dir = install("anon");
    let out = Command::new(env!("CARGO_BIN_EXE_rupal"))
        .args([
            "--settings",
            "settings.toml",
            "pm:install",
            "jsonapi",
            "serialization",
            "-y",
        ])
        .current_dir(&dir)
        .env_remove("RUPAL_DATABASE_URL")
        .env_remove("RUPAL_HASH_SALT")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let (_, conn) = boot(&dir).await;
    let nid = article(&conn, "Commented", 1).await;
    comment(&conn, nid, 1, 0, "01/", 1_767_225_700).await;
    let uuid = rows(&conn, &format!("SELECT uuid FROM node WHERE nid = {nid}")).await[0][0].clone();
    let api = format!("/jsonapi/node/article/{uuid}");

    // CommentFieldItemList::access('view'): `access comments` or `post
    // comments`; without both the field is not in the document.
    let mut has_field = Vec::new();
    for list in [
        &["access content"][..],
        &["access content", "post comments"][..],
        &["access content", "access comments"][..],
    ] {
        set_config(&conn, "user.role.anonymous", &["permissions"], perms(list)).await;
        clear_caches(&conn).await;
        let (app, _) = boot(&dir).await;
        let r = request(&app, "GET", &api, "", None).await;
        assert_eq!(r.status, 200, "{}", r.body);
        let doc: serde_json::Value = serde_json::from_str(&r.body).unwrap();
        has_field.push(
            doc["data"]["relationships"].get("comment").is_some()
                || doc["data"]["attributes"].get("comment").is_some(),
        );
    }
    assert_eq!(has_field, vec![false, true, true]);

    // CommentNameConstraint: an anonymous author may not use a registered
    // user's name (any case); another name is saved.
    set_config(
        &conn,
        "user.role.anonymous",
        &["permissions"],
        perms(&["access content", "access comments", "post comments"]),
    )
    .await;
    clear_caches(&conn).await;
    let (app, _) = boot(&dir).await;
    let uri = format!("/comment/reply/node/{nid}/comment");
    let post = |page: &str, name: &str| {
        let mut fields: Vec<(&str, String)> = ["form_build_id", "form_id"]
            .iter()
            .map(|n| (*n, input_value(page, n).unwrap()))
            .collect();
        fields.push(("name", name.to_owned()));
        fields.push(("subject[0][value]", "Anonymous subject".to_owned()));
        fields.push(("comment_body[0][value]", "Anonymous body".to_owned()));
        fields.push(("op", "Save".to_owned()));
        fields
    };
    let form = request(&app, "GET", &uri, "", None).await;
    assert_eq!(form.status, 200, "{}", form.body);
    let before = comment_rows(&conn).await;
    let taken = request(&app, "POST", &uri, "", Some(&post(&form.body, "ADMIN"))).await;
    assert_eq!(taken.status, 200, "{}", taken.body);
    assert!(
        taken.body.contains(
            "The name you used (<em class=\"placeholder\">ADMIN</em>) belongs to a registered user."
        ),
        "{}",
        taken.body
    );
    assert_eq!(comment_rows(&conn).await, before);
    let saved = request(&app, "POST", &uri, "", Some(&post(&taken.body, "Visitor"))).await;
    assert_eq!(saved.status, 303, "{}", saved.body);
    let visitor = rows(
        &conn,
        "SELECT cid, uid, name FROM comment_field_data WHERE name = 'Visitor'",
    )
    .await;
    assert_eq!(visitor.len(), 1, "{visitor:?}");
    assert_eq!(visitor[0][1], "0");

    // The field requires the contact details (`anonymous` 2): an
    // administrator who empties the name gets the constraint's message.
    set_config(
        &conn,
        "field.field.node.article.comment",
        &["settings", "anonymous"],
        Value::Int(2),
    )
    .await;
    clear_caches(&conn).await;
    let (app, _) = boot(&dir).await;
    let admin = login(&app, "admin").await;
    let edit = format!("/comment/{}/edit", visitor[0][0]);
    let form = request(&app, "GET", &edit, &admin, None).await;
    assert_eq!(form.status, 200, "{}", form.body);
    let r = request(
        &app,
        "POST",
        &edit,
        &admin,
        Some(&form_fields(
            &form.body,
            &[
                ("uid", ""),
                ("name", ""),
                ("subject[0][value]", "Anonymous subject"),
                ("comment_body[0][value]", "Anonymous body"),
                ("op", "Save"),
            ],
        )),
    )
    .await;
    assert_eq!(r.status, 200, "{}", r.body);
    assert!(
        r.body.contains("You have to specify a valid author."),
        "{}",
        r.body
    );
    let _ = std::fs::remove_dir_all(&dir);
}
