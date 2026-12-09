//! The account cancellation of an account with more than ten nodes (node's
//! `NodeBulkUpdate` batch set) and of
//! accounts with comments (comment's `hook_user_cancel()` and
//! `hook_user_predelete()` with `CommentStatistics::update()`) on a Rupal site (`standard` on SQLite, Rupal's
//! themes), served in process through the no-JS batch.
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
    let dir = std::env::temp_dir().join(format!("rupal-cancel-bulk-{tag}-{}", std::process::id()));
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
/// Follows the no-JS batch from its start URL; returns each page's status
/// and the last response (the final redirect).
async fn run_batch(app: &axum::Router, cookie: &str, start: &str) -> (Vec<u16>, Response) {
    let refresh_re = regex::Regex::new(r#"URL=([^"]+)""#).unwrap();
    let mut next = start.to_owned();
    let mut statuses = Vec::new();
    for _ in 0..6 {
        let page = request(app, "GET", &next, cookie, None).await;
        statuses.push(page.status);
        let refresh = refresh_re
            .captures(&page.body)
            .map(|c| c[1].replace("&amp;", "&"));
        match refresh {
            Some(url) if page.status == 200 => next = url,
            _ => return (statuses, page),
        }
    }
    panic!("the batch did not finish: {statuses:?}");
}

/// The texts of the status messages of a page, in order.
fn messages(body: &str) -> Vec<String> {
    let blocks = regex::Regex::new(r"(?s)</?(?:li|div|p|ul|h2)\b[^>]*>").unwrap();
    let inline = regex::Regex::new(r"(?s)<[^>]+>").unwrap();
    let ws = regex::Regex::new(r"\s+").unwrap();
    let wanted = [
        "has been disabled.",
        "has been deleted.",
        "The update has been performed.",
    ];
    let text = blocks.replace_all(body, "\n");
    let text = inline.replace_all(&text, "");
    text.lines()
        .map(|l| ws.replace_all(l, " ").trim().to_owned())
        .filter(|l| wanted.iter().any(|w| l.contains(w)))
        .collect()
}

/// Posts the cancel form of `uid` with `method`, runs the batch and returns
/// the batch page statuses, the final redirect path and the messages of the
/// page it leads to.
async fn cancel(
    app: &axum::Router,
    admin: &str,
    uid: i64,
    method: &str,
) -> (Vec<u16>, String, Vec<String>) {
    let uri = format!("/user/{uid}/cancel");
    let form = request(app, "GET", &uri, admin, None).await;
    assert_eq!(form.status, 200, "{}", form.body);
    let r = request(
        app,
        "POST",
        &uri,
        admin,
        Some(&form_fields(
            &form.body,
            &[("user_cancel_method", method), ("op", "Confirm")],
        )),
    )
    .await;
    assert_eq!(r.status, 302, "{method}: {}", r.body);
    let (statuses, last) = run_batch(app, admin, &path(&r.location)).await;
    assert_eq!(last.status, 303, "{method}: {}", last.body);
    let target = path(&last.location);
    let page = request(app, "GET", &target, admin, None).await;
    (statuses, target, messages(&page.body))
}

async fn user(conn: &Connection, name: &str) -> i64 {
    create(
        conn,
        "user",
        &[
            ("name", Value::str(name)),
            ("mail", Value::str(&format!("{name}@example.com"))),
            ("status", Value::Int(1)),
        ],
        "name",
        0,
    )
    .await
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

#[tokio::test]
async fn cancel_of_an_account_with_more_than_ten_nodes_runs_the_node_batch() {
    let dir = install("node-batch");
    let (app, conn) = boot(&dir).await;
    let unpub = user(&conn, "cbulk").await;
    let reassign = user(&conn, "cbulkr").await;
    let few = user(&conn, "cfew").await;
    for i in 1..=12 {
        article(&conn, &format!("Bulk {i}"), unpub).await;
        article(&conn, &format!("Bulk reassign {i}"), reassign).await;
    }
    for i in 1..=3 {
        article(&conn, &format!("Few {i}"), few).await;
    }
    let admin = login(&app, "admin").await;

    // Block and unpublish, 12 nodes: NodeBulkUpdate::process() adds its
    // batch set before the account's; its finish callback reports after
    // the account's message (PHP's set order).
    let (statuses, target, msgs) = cancel(&app, &admin, unpub, "user_cancel_block_unpublish").await;
    assert_eq!(statuses, vec![200, 200, 303]);
    assert_eq!(target, "/admin/people");
    assert_eq!(
        msgs,
        vec![
            "Account cbulk has been disabled.".to_owned(),
            "The update has been performed.".to_owned()
        ]
    );
    let sql = format!("SELECT status FROM node_field_data WHERE uid = {unpub} ORDER BY nid");
    assert_eq!(ints(&conn, &sql).await, vec![0; 12]);
    let sql = format!("SELECT status FROM node_field_revision WHERE uid = {unpub} ORDER BY vid");
    assert_eq!(ints(&conn, &sql).await, vec![0; 12], "no new revision");
    let sql = format!("SELECT status FROM users_field_data WHERE uid = {unpub}");
    assert_eq!(ints(&conn, &sql).await, vec![0]);

    // Reassign, 12 revisions: the nodes go to uid 0, the account is deleted.
    let (statuses, _, msgs) = cancel(&app, &admin, reassign, "user_cancel_reassign").await;
    assert_eq!(statuses, vec![200, 200, 303]);
    assert_eq!(
        msgs,
        vec![
            "Account cbulkr has been deleted.".to_owned(),
            "The update has been performed.".to_owned()
        ]
    );
    let sql = "SELECT uid FROM node_field_data WHERE title LIKE 'Bulk reassign%' ORDER BY nid";
    assert_eq!(ints(&conn, sql).await, vec![0; 12]);
    let sql = "SELECT r.revision_uid FROM node_revision r INNER JOIN node_field_data d ON d.vid = r.vid WHERE d.title LIKE 'Bulk reassign%'";
    assert_eq!(ints(&conn, sql).await, vec![0; 12]);
    let sql = format!("SELECT uid FROM users WHERE uid = {reassign}");
    assert!(ints(&conn, &sql).await.is_empty());

    // Three nodes: no batch set, the message comes first (form submit).
    let (statuses, _, msgs) = cancel(&app, &admin, few, "user_cancel_block_unpublish").await;
    assert_eq!(statuses, vec![200, 200, 303]);
    assert_eq!(
        msgs,
        vec![
            "The update has been performed.".to_owned(),
            "Account cfew has been disabled.".to_owned()
        ]
    );
    let sql = format!("SELECT status FROM node_field_data WHERE uid = {few}");
    assert_eq!(ints(&conn, &sql).await, vec![0; 3]);
    let _ = std::fs::remove_dir_all(&dir);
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

#[tokio::test]
async fn cancel_of_accounts_with_comments() {
    let dir = install("comments");
    let (app, conn) = boot(&dir).await;
    let unpub = user(&conn, "ccunpub").await;
    let reassign = user(&conn, "ccreassign").await;
    let delete = user(&conn, "ccdelete").await;
    let nid = article(&conn, "Comment host", 1).await;
    let base = 1_767_225_000;
    comment(&conn, nid, unpub, 0, "01/", base + 1).await;
    comment(&conn, nid, unpub, 0, "02/", base + 2).await;
    comment(&conn, nid, reassign, 0, "03/", base + 3).await;
    comment(&conn, nid, reassign, 0, "04/", base + 4).await;
    let c5 = comment(&conn, nid, delete, 0, "05/", base + 5).await;
    comment(&conn, nid, delete, 0, "06/", base + 6).await;
    // An admin reply to c5: deleted with it (Comment::postDelete()).
    comment(&conn, nid, 1, c5, "05.00/", base + 7).await;
    let stats = "SELECT cid, comment_count, last_comment_timestamp, last_comment_name, last_comment_uid FROM comment_entity_statistics";
    assert_eq!(
        rows(&conn, stats).await,
        strs(&[&["7", "7", "1767225007", "", "1"]])
    );
    let admin = login(&app, "admin").await;

    // Block and unpublish: the comments are unpublished; the statistics
    // count the 5 others.
    let (_, _, msgs) = cancel(&app, &admin, unpub, "user_cancel_block_unpublish").await;
    // NodeBulkUpdate::process() of no node still reports (PHP).
    assert_eq!(
        msgs,
        strs(&[&[
            "The update has been performed.",
            "Account ccunpub has been disabled."
        ]])[0]
    );
    let sql = format!(
        "SELECT status, uid, name FROM comment_field_data WHERE uid = {unpub} ORDER BY cid"
    );
    assert_eq!(
        rows(&conn, &sql).await,
        vec![
            vec!["0".to_owned(), unpub.to_string(), "NULL".to_owned()],
            vec!["0".to_owned(), unpub.to_string(), "NULL".to_owned()]
        ]
    );
    let sql = format!("SELECT changed FROM comment_field_data WHERE uid = {unpub}");
    assert!(
        ints(&conn, &sql).await.iter().all(|c| *c > base + 100),
        "changed moved to the request time"
    );
    assert_eq!(rows(&conn, stats).await[0][1], "5");

    // Reassign: the comments belong to uid 0 with the anonymous name.
    let (_, _, msgs) = cancel(&app, &admin, reassign, "user_cancel_reassign").await;
    assert_eq!(
        msgs,
        strs(&[&[
            "The update has been performed.",
            "Account ccreassign has been deleted."
        ]])[0]
    );
    let sql =
        "SELECT cid, uid, name, status FROM comment_field_data WHERE cid IN (3, 4) ORDER BY cid";
    assert_eq!(
        rows(&conn, sql).await,
        strs(&[&["3", "0", "Anonymous", "1"], &["4", "0", "Anonymous", "1"]])
    );
    let sql = format!("SELECT uid FROM users WHERE uid = {reassign}");
    assert!(ints(&conn, &sql).await.is_empty());

    // Delete: the comments and the reply go; the last published comment is
    // the reassigned c4, written by "Anonymous".
    let (_, _, msgs) = cancel(&app, &admin, delete, "user_cancel_delete").await;
    assert_eq!(msgs, vec!["Account ccdelete has been deleted.".to_owned()]);
    assert_eq!(
        ints(&conn, "SELECT cid FROM comment_field_data ORDER BY cid").await,
        vec![1, 2, 3, 4]
    );
    let row = &rows(&conn, stats).await[0];
    assert_eq!(
        (
            row[0].as_str(),
            row[1].as_str(),
            row[3].as_str(),
            row[4].as_str()
        ),
        ("4", "2", "Anonymous", "0")
    );
    let sql = format!("SELECT uid FROM users WHERE uid = {delete}");
    assert!(ints(&conn, &sql).await.is_empty());
    let _ = std::fs::remove_dir_all(&dir);
}
