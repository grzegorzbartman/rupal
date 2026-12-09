//! The 403 and 404 pages under paths with parent routes render their
//! breadcrumb like PHP's `PathBasedBreadcrumbBuilder` (the
//! `system_breadcrumb_block` of the Rupal themes): a parent whose entity
//! does not exist is skipped (`ParamNotConvertedException` in
//! `getRequestForPath()`), the access of a parent's entity is checked, and
//! its title is the entity label. They answered 501 ("breadcrumb not
//! built") before: the `system.403`/`system.404` route has no parameters,
//! so the parents' entities were neither converted, access-checked nor
//! labelled.
//!
//! The expected links are PHP's (Drupal 12.0.0-rc1 `standard` scratch site,
//! the navigation top bar breadcrumb of the same paths: equal on 28/28 URLs
//! with Rupal on Drupal's themes).
//!
//! Needs no Drupal file (the extension definitions are Rust).

// Integration test helpers may unwrap and panic.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use axum::body::Body;
use axum::http::{Request, header};
use rupal_database::{Connection, ConnectionOptions, Value};
use std::path::PathBuf;
use std::process::Command;
use std::sync::Arc;
use tower::ServiceExt;

// The modules of the `rupal` binary (crates/rupal-cli/src/main.rs): the
// in-process site needs the crates of every module `standard` enables.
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

/// Installs `standard` (Rupal's defaults: the Rupal themes) into a new
/// SQLite site.
fn install() -> PathBuf {
    let dir = std::env::temp_dir().join(format!("rupal-exception-pages-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    for d in ["files", "private", "tmp"] {
        std::fs::create_dir_all(dir.join(d)).unwrap();
    }
    std::fs::write(
        dir.join("settings.toml"),
        format!(
            "hash_salt = \"rupal-exception-pages-test-salt-0123456789\"\n\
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
    let out = Command::new(env!("CARGO_BIN_EXE_rupal"))
        .args(["--settings", "settings.toml"])
        .args(["site:install", "standard", "--account-pass", "admin"])
        .current_dir(&dir)
        .env_remove("RUPAL_DATABASE_URL")
        .env_remove("RUPAL_HASH_SALT")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "site:install: {}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    dir
}

/// A user without administrative permissions (uid 2, `bob`).
async fn add_user(conn: &Connection) {
    let mut q = conn.insert("users");
    q.fields(&["uid", "uuid", "langcode"]);
    q.values(vec![
        Value::Int(2),
        Value::from("0b0b0b0b-0000-4000-8000-000000000002"),
        Value::from("en"),
    ]);
    conn.execute_insert(&q).await.unwrap();
    let fields = [
        ("uid", Value::Int(2)),
        ("langcode", Value::from("en")),
        ("preferred_langcode", Value::from("en")),
        ("name", Value::from("bob")),
        ("pass", Value::from("x")),
        ("mail", Value::from("bob@example.com")),
        ("timezone", Value::from("UTC")),
        ("status", Value::Int(1)),
        ("created", Value::Int(1)),
        ("changed", Value::Int(1)),
        ("access", Value::Int(0)),
        ("login", Value::Int(0)),
        ("init", Value::from("bob@example.com")),
        ("default_langcode", Value::Int(1)),
    ];
    let mut q = conn.insert("users_field_data");
    q.fields(&fields.iter().map(|(n, _)| *n).collect::<Vec<_>>());
    q.values(fields.iter().map(|(_, v)| v.clone()).collect());
    conn.execute_insert(&q).await.unwrap();
}

/// An article (nid 1, "Hello", by admin, published) written as rows.
async fn add_node(conn: &Connection) {
    let mut q = conn.insert("node");
    q.fields(&["nid", "vid", "type", "uuid", "langcode"]);
    q.values(vec![
        Value::Int(1),
        Value::Int(1),
        Value::from("article"),
        Value::from("0b0b0b0b-0000-4000-8000-0000000000a1"),
        Value::from("en"),
    ]);
    conn.execute_insert(&q).await.unwrap();
    let mut q = conn.insert("node_revision");
    q.fields(&[
        "nid",
        "vid",
        "langcode",
        "revision_uid",
        "revision_timestamp",
        "revision_default",
    ]);
    q.values(vec![
        Value::Int(1),
        Value::Int(1),
        Value::from("en"),
        Value::Int(1),
        Value::Int(1),
        Value::Int(1),
    ]);
    conn.execute_insert(&q).await.unwrap();
    let fields = [
        ("nid", Value::Int(1)),
        ("vid", Value::Int(1)),
        ("langcode", Value::from("en")),
        ("status", Value::Int(1)),
        ("uid", Value::Int(1)),
        ("title", Value::from("Hello")),
        ("created", Value::Int(1)),
        ("changed", Value::Int(1)),
        ("promote", Value::Int(1)),
        ("sticky", Value::Int(0)),
        ("default_langcode", Value::Int(1)),
        ("revision_translation_affected", Value::Int(1)),
    ];
    for (table, with_type) in [("node_field_data", true), ("node_field_revision", false)] {
        let mut names: Vec<&str> = fields.iter().map(|(n, _)| *n).collect();
        let mut values: Vec<Value> = fields.iter().map(|(_, v)| v.clone()).collect();
        if with_type {
            names.insert(2, "type");
            values.insert(2, Value::from("article"));
        }
        let mut q = conn.insert(table);
        q.fields(&names);
        q.values(values);
        conn.execute_insert(&q).await.unwrap();
    }
}

struct Response {
    location: Option<String>,
    status: u16,
    cookie: Option<String>,
    not_implemented: Option<String>,
    body: String,
}

async fn request(live: &Arc<rupal_http::LiveSite>, uri: &str, cookie: &str) -> Response {
    let mut req = Request::builder()
        .uri(uri)
        .header(header::HOST, "127.0.0.1");
    if !cookie.is_empty() {
        req = req.header(header::COOKIE, cookie);
    }
    let r = Arc::clone(live)
        .router()
        .oneshot(req.body(Body::empty()).unwrap())
        .await
        .unwrap();
    let status = r.status().as_u16();
    let location = r
        .headers()
        .get(header::LOCATION)
        .map(|v| v.to_str().unwrap().to_owned());
    let cookie = r
        .headers()
        .get(header::SET_COOKIE)
        .map(|v| v.to_str().unwrap().split(';').next().unwrap().to_owned());
    let not_implemented = r
        .headers()
        .get("x-rupal-not-implemented-reason")
        .map(|v| v.to_str().unwrap().to_owned());
    let body = axum::body::to_bytes(r.into_body(), usize::MAX)
        .await
        .unwrap();
    Response {
        location,
        status,
        cookie,
        not_implemented,
        body: String::from_utf8_lossy(&body).into_owned(),
    }
}

/// The links of the page's breadcrumb (`href`, text).
fn breadcrumb(html: &str) -> Vec<(String, String)> {
    let Some(nav) = regex::Regex::new(r#"(?s)<nav class="r-breadcrumb".*?</nav>"#)
        .unwrap()
        .find(html)
    else {
        return Vec::new();
    };
    regex::Regex::new(r#"<a href="([^"]*)"[^>]*>([^<]*)</a>"#)
        .unwrap()
        .captures_iter(nav.as_str())
        .map(|c| (c[1].to_owned(), c[2].trim().to_owned()))
        .collect()
}

async fn login(live: &Arc<rupal_http::LiveSite>, name: &str) -> String {
    let r = request(live, &format!("/_rupal/debug/login?name={name}"), "").await;
    r.cookie
        .unwrap_or_else(|| panic!("no session cookie for {name}"))
}

/// (URI, session cookie, status, breadcrumb links).
type Case<'a> = (&'a str, &'a str, u16, Vec<(&'a str, &'a str)>);

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn exception_pages_build_the_breadcrumb_of_their_path() {
    let dir = install();
    let settings = rupal_cli::load_settings(Some(&dir.join("settings.toml"))).unwrap();
    let conn = Arc::new(
        Connection::connect(
            &format!("sqlite://{}", dir.join("db.sqlite").display()),
            ConnectionOptions::default(),
        )
        .await
        .unwrap(),
    );
    add_user(&conn).await;
    add_node(&conn).await;
    let live = rupal_http::LiveSite::boot(
        settings,
        conn,
        rupal_http::SiteOptions {
            debug_login: true,
            ..Default::default()
        },
    )
    .await
    .unwrap();
    let admin = login(&live, "admin").await;
    let bob = login(&live, "bob").await;
    let home = ("/", "Home");
    let admin_trail = [
        home,
        ("/admin", "Administration"),
        ("/admin/structure", "Structure"),
    ];
    let cases: Vec<Case<'_>> = vec![
        // The page of the import agent: a missing vocabulary.
        (
            "/admin/structure/taxonomy/manage/missing/overview",
            admin.as_str(),
            404,
            [
                &admin_trail[..],
                &[("/admin/structure/taxonomy", "Taxonomy")],
            ]
            .concat(),
        ),
        (
            "/admin/structure/types/manage/missing/fields",
            admin.as_str(),
            404,
            [
                &admin_trail[..],
                &[("/admin/structure/types", "Content types")],
            ]
            .concat(),
        ),
        ("/node/999999/edit", admin.as_str(), 404, vec![home]),
        ("/user/999999/edit", admin.as_str(), 404, vec![home]),
        (
            "/admin/config/does/not/exist",
            admin.as_str(),
            404,
            vec![
                home,
                ("/admin", "Administration"),
                ("/admin/config", "Configuration"),
            ],
        ),
        // Anonymous: `/user/1` (user.view) is denied, `/admin` too.
        ("/user/1/edit", "", 403, vec![home]),
        ("/admin/structure", "", 403, vec![home]),
        (
            "/admin/structure/taxonomy/manage/missing/overview",
            "",
            404,
            vec![home],
        ),
        // A user under their own account: the parents' labels and access.
        (
            "/user/2/edit/missing",
            bob.as_str(),
            404,
            vec![home, ("/user/2", "bob"), ("/user/2/edit", "bob")],
        ),
        ("/user/1/edit", bob.as_str(), 403, vec![home]),
        // The Layout Builder confirm forms while Layout Builder is not
        // enabled on the display: PHP answers 403 (`_layout_builder_access`)
        // and its breadcrumb skips the denied layout page above (they
        // answered 501 before: the 403 page's breadcrumb did not compute the
        // section storage access of the parent).
        (
            "/node/1/layout/revert",
            admin.as_str(),
            403,
            vec![home, ("/node/1", "Hello")],
        ),
        (
            "/node/1/layout/discard-changes",
            "",
            403,
            vec![home, ("/node/1", "Hello")],
        ),
        (
            "/admin/structure/types/manage/article/display/default/layout/disable",
            admin.as_str(),
            403,
            [
                &admin_trail[..],
                &[
                    ("/admin/structure/types", "Content types"),
                    ("/admin/structure/types/manage/article", "Article"),
                    (
                        "/admin/structure/types/manage/article/display",
                        "Manage display",
                    ),
                    (
                        "/admin/structure/types/manage/article/display/default",
                        "Manage display",
                    ),
                ],
            ]
            .concat(),
        ),
        (
            "/admin/structure/types/manage/article/display/default/layout/discard-changes",
            "",
            403,
            vec![home],
        ),
    ];
    let mut failures = Vec::new();
    for (uri, cookie, status, links) in &cases {
        let r = request(&live, uri, cookie).await;
        let got = breadcrumb(&r.body);
        let want: Vec<(String, String)> = links
            .iter()
            .map(|(h, t)| ((*h).to_owned(), (*t).to_owned()))
            .collect();
        if r.status != *status || got != want {
            failures.push(format!(
                "{uri} ({}): status {} (want {status}), breadcrumb {got:?} (want {want:?}){}",
                if cookie.is_empty() {
                    "anonymous"
                } else {
                    "logged in"
                },
                r.status,
                r.not_implemented
                    .map(|n| format!(", not implemented: {n}"))
                    .unwrap_or_default()
            ));
        }
    }
    // CommentController::redirectNode(): the reply form of the first
    // comment field of nodes (PHP: 302 to
    // `http://<host>/comment/reply/node/1/comment`); a missing node 404.
    let r = request(&live, "/comment/1/reply", &admin).await;
    if r.status != 302
        || r.location.as_deref() != Some("http://127.0.0.1/comment/reply/node/1/comment")
    {
        failures.push(format!(
            "/comment/1/reply: status {}, location {:?}{}",
            r.status,
            r.location,
            r.not_implemented
                .map(|n| format!(", not implemented: {n}"))
                .unwrap_or_default()
        ));
    }
    let r = request(&live, "/comment/999999/reply", "").await;
    if r.status != 404 {
        failures.push(format!("/comment/999999/reply: status {}", r.status));
    }
    let _ = std::fs::remove_dir_all(&dir);
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
