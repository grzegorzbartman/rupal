//! workspaces' views alteration (`ViewsOperations::viewsQueryAlter()`) on a Rupal site (`standard` on
//! SQLite with `workspaces` and `workspaces_ui`), served in process: three
//! articles in Live, a `stage` workspace with an edit of one of them (a new
//! title, promoted and sticky: a tracked pending revision) and a new article.
//! Before the port the views of `node` answered 501 while the workspace
//! tracked nodes. Now:
//! - `/admin/content` (the `content` view) in the workspace lists the
//!   workspace's titles in Live's order, and its title and status filters
//!   read the tracked revisions; in Live it lists Live's values;
//! - `/node` (the `promoted_content` view) in the workspace lists the
//!   promoted and published nodes of the workspace (sticky first), in Live
//!   Live's;
//! - the SQL of `promoted_content` in the workspace, run directly, is PHP's
//!   (`stage-frontpage` of the golden), and its rows are the workspace's.
//!
//! The same content on a PHP scratch site gives the same rows and titles
//! (`parity/journeys/workspaces/views_parity.sh`, golden
//! `modules/views/tests/fixtures/workspaces_matrix.json`). No Drupal file is
//! read.

// Integration test helpers may unwrap and panic.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use axum::body::Body;
use axum::http::{Request, header};
use rupal_database::{Connection, ConnectionOptions};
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

fn rupal(dir: &Path, args: &[&str]) {
    let out = Command::new(env!("CARGO_BIN_EXE_rupal"))
        .args(["--settings", "settings.toml"])
        .args(args)
        .current_dir(dir)
        .env_remove("RUPAL_DATABASE_URL")
        .env_remove("RUPAL_HASH_SALT")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "rupal {args:?}: {}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
}

const SALT: &str = "rupal-ws-views-salt-0123456789abcdef";

/// Installs `standard`, then `workspaces workspaces_ui`.
fn install() -> PathBuf {
    let dir = std::env::temp_dir().join(format!("rupal-ws-views-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    for d in ["files", "private", "tmp"] {
        std::fs::create_dir_all(dir.join(d)).unwrap();
    }
    std::fs::write(
        dir.join("settings.toml"),
        format!(
            "hash_salt = \"{SALT}\"\n\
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
    rupal(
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
    rupal(&dir, &["pm:install", "workspaces", "workspaces_ui", "-y"]);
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
    body: String,
    reason: String,
    /// `X-Drupal-Dynamic-Cache`.
    dynamic: String,
}

enum Part<'a> {
    Field(&'a str, String),
}

async fn request(
    app: &axum::Router,
    method: &str,
    uri: &str,
    cookie: &str,
    parts: Option<&[Part<'_>]>,
) -> Response {
    let mut req = Request::builder()
        .method(method)
        .uri(uri)
        .header(header::HOST, "127.0.0.1");
    if !cookie.is_empty() {
        req = req.header(header::COOKIE, cookie);
    }
    let body = match parts {
        Some(parts) => {
            let boundary = "rupal-wsv-boundary-41a7";
            req = req.header(
                header::CONTENT_TYPE,
                format!("multipart/form-data; boundary={boundary}"),
            );
            let mut b: Vec<u8> = Vec::new();
            for p in parts {
                b.extend_from_slice(format!("--{boundary}\r\n").as_bytes());
                let Part::Field(name, value) = p;
                b.extend_from_slice(
                    format!("Content-Disposition: form-data; name=\"{name}\"\r\n\r\n{value}\r\n")
                        .as_bytes(),
                );
            }
            b.extend_from_slice(format!("--{boundary}--\r\n").as_bytes());
            Body::from(b)
        }
        None => Body::empty(),
    };
    // Boxed: the request future is large.
    let r = Box::pin(app.clone().oneshot(req.body(body).unwrap()))
        .await
        .unwrap();
    let status = r.status().as_u16();
    let header_text = |name: &str| {
        r.headers()
            .get(name)
            .map(|v| v.to_str().unwrap().to_owned())
            .unwrap_or_default()
    };
    let reason = header_text("x-rupal-not-implemented-reason");
    let dynamic = header_text("x-drupal-dynamic-cache");
    let cookies = r
        .headers()
        .get_all(header::SET_COOKIE)
        .iter()
        .map(|v| v.to_str().unwrap().split(';').next().unwrap().to_owned())
        .collect();
    let body = axum::body::to_bytes(r.into_body(), usize::MAX)
        .await
        .unwrap();
    Response {
        status,
        cookies,
        body: String::from_utf8_lossy(&body).into_owned(),
        reason,
        dynamic,
    }
}

/// The successful controls of the entity form of a page (the form with a
/// `form_id` input): text, hidden and checked inputs, textareas, selected
/// options; no buttons or files.
fn form_fields(page: &str) -> Vec<(String, String)> {
    let forms = regex::Regex::new(r"(?s)<form[^>]*>.*?</form>").unwrap();
    let form = forms
        .find_iter(page)
        .map(|m| m.as_str())
        .find(|f| f.contains("name=\"form_build_id\"") && f.contains("-form\""))
        .unwrap_or(page);
    let attr = |tag: &str, a: &str| {
        regex::Regex::new(&format!(r#"\s{a}="([^"]*)""#))
            .unwrap()
            .captures(tag)
            .map(|c| c[1].replace("&amp;", "&").replace("&quot;", "\""))
    };
    let mut out = Vec::new();
    for m in regex::Regex::new(r"<input[^>]*>").unwrap().find_iter(form) {
        let tag = m.as_str();
        let Some(name) = attr(tag, "name") else {
            continue;
        };
        let kind = attr(tag, "type").unwrap_or_else(|| "text".into());
        match kind.as_str() {
            "submit" | "button" | "file" | "image" | "reset" => continue,
            "checkbox" | "radio" if !tag.contains(" checked") => continue,
            _ => {}
        }
        if tag.contains(" disabled") {
            continue;
        }
        out.push((name, attr(tag, "value").unwrap_or_default()));
    }
    for c in regex::Regex::new(r#"(?s)<textarea[^>]*name="([^"]*)"[^>]*>(.*?)</textarea>"#)
        .unwrap()
        .captures_iter(form)
    {
        out.push((c[1].to_owned(), c[2].replace("&amp;", "&")));
    }
    let option = regex::Regex::new(r"<option[^>]*>").unwrap();
    for c in regex::Regex::new(r#"(?s)<select[^>]*name="([^"]*)"[^>]*>(.*?)</select>"#)
        .unwrap()
        .captures_iter(form)
    {
        let options: Vec<&str> = option.find_iter(&c[2]).map(|m| m.as_str()).collect();
        let chosen = options
            .iter()
            .find(|o| o.contains(" selected"))
            .or(options.first());
        if let Some(o) = chosen {
            out.push((c[1].to_owned(), attr(o, "value").unwrap_or_default()));
        }
    }
    out
}

/// GETs `uri`, then POSTs its form `form_id` with the hidden fields of the
/// page and `values`, without the fields `remove` (an unchecked checkbox).
/// Returns the POST response.
async fn submit(
    app: &axum::Router,
    cookie: &str,
    uri: &str,
    page: Option<&str>,
    values: &[(&str, &str)],
    remove: &[&str],
) -> Response {
    let fetched;
    let page = match page {
        Some(p) => p,
        None => {
            let r = request(app, "GET", uri, cookie, None).await;
            assert_eq!(r.status, 200, "GET {uri}: {} {}", r.reason, r.body);
            fetched = r.body;
            &fetched
        }
    };
    let mut fields = form_fields(page);
    fields.retain(|(n, _)| !remove.contains(&n.as_str()));
    for (k, v) in values {
        match fields.iter_mut().find(|(n, _)| n == k) {
            Some(f) => f.1 = (*v).to_owned(),
            None => fields.push(((*k).to_owned(), (*v).to_owned())),
        }
    }
    let parts: Vec<Part<'_>> = fields
        .iter()
        .map(|(k, v)| Part::Field(k.as_str(), v.clone()))
        .collect();
    request(app, "POST", uri, cookie, Some(&parts)).await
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

/// The error messages of a page.
fn errors(body: &str) -> Vec<&str> {
    body.split("message--error")
        .skip(1)
        .map(|s| &s[..s.len().min(400)])
        .collect()
}

/// The node IDs of the articles by title.
async fn nid(conn: &Connection, title: &str) -> String {
    rows(
        conn,
        &format!("SELECT nid FROM node_field_data WHERE title = '{title}'"),
    )
    .await[0][0]
        .clone()
}

/// The titles of `titles` in the order they appear in `page` (each title
/// once, as the text of an element: `>Title<`).
fn order(page: &str, titles: &[&str]) -> Vec<String> {
    let mut found: Vec<(usize, String)> = titles
        .iter()
        .filter_map(|t| page.find(&format!(">{t}<")).map(|i| (i, (*t).to_owned())))
        .collect();
    found.sort();
    found.into_iter().map(|(_, t)| t).collect()
}

const TITLES: &[&str] = &[
    "WSV Alpha",
    "WSV Beta",
    "WSV Beta in stage",
    "WSV Gamma",
    "WSV Delta in stage",
];

#[test]
fn views_in_a_workspace_read_the_tracked_revisions() {
    std::thread::Builder::new()
        .stack_size(16 * 1024 * 1024)
        .spawn(|| {
            tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap()
                .block_on(views_in_a_workspace());
        })
        .unwrap()
        .join()
        .unwrap();
}

async fn views_in_a_workspace() {
    let dir = install();
    let (app, conn) = boot(&dir).await;
    let login = request(&app, "GET", "/_rupal/debug/login?name=admin", "", None).await;
    assert_eq!(login.status, 200, "{}", login.body);
    let cookie = login.cookies.first().unwrap().clone();

    // Live: three articles; Beta is not promoted.
    for (title, promote) in [
        ("WSV Alpha", true),
        ("WSV Beta", false),
        ("WSV Gamma", true),
    ] {
        let r = submit(
            &app,
            &cookie,
            "/node/add/article",
            None,
            &[
                ("title[0][value]", title),
                // The required "Category" of Rupal's article type.
                ("field_category", "guide"),
                ("op", "Save"),
            ],
            if promote { &[] } else { &["promote[value]"] },
        )
        .await;
        assert_eq!(
            r.status,
            303,
            "add {title}: {} {:?}",
            r.reason,
            errors(&r.body)
        );
    }
    // The `stage` workspace, activated by the query parameter negotiator.
    let r = submit(
        &app,
        &cookie,
        "/admin/config/workflow/workspaces/add",
        None,
        &[("label", "Stage"), ("id", "stage"), ("op", "Save")],
        &[],
    )
    .await;
    assert_eq!(
        r.status,
        303,
        "workspace add: {} {:?}",
        r.reason,
        errors(&r.body)
    );
    let token = rupal_entity::workspace_storage::query_token("stage", SALT);
    let r = request(
        &app,
        "GET",
        &format!("/admin/content?workspace=stage&token={token}"),
        &cookie,
        None,
    )
    .await;
    assert_eq!(r.status, 200, "{} {}", r.reason, r.body);
    // In stage: Beta gets a new title, promoted and sticky (a pending
    // revision); Delta is new.
    let beta = nid(&conn, "WSV Beta").await;
    let r = submit(
        &app,
        &cookie,
        &format!("/node/{beta}/edit"),
        None,
        &[
            ("title[0][value]", "WSV Beta in stage"),
            ("promote[value]", "1"),
            ("sticky[value]", "1"),
            ("op", "Save"),
        ],
        &[],
    )
    .await;
    assert_eq!(
        r.status,
        303,
        "edit in stage: {} {:?}",
        r.reason,
        errors(&r.body)
    );
    let r = submit(
        &app,
        &cookie,
        "/node/add/article",
        None,
        &[
            ("title[0][value]", "WSV Delta in stage"),
            ("field_category", "guide"),
            ("op", "Save"),
        ],
        &[],
    )
    .await;
    assert_eq!(
        r.status,
        303,
        "add in stage: {} {:?}",
        r.reason,
        errors(&r.body)
    );
    let tracked = rows(
        &conn,
        "SELECT target_entity_type_id, workspace FROM workspace_association ORDER BY target_entity_id",
    )
    .await;
    assert_eq!(
        tracked,
        vec![vec!["node", "stage"], vec!["node", "stage"]],
        "two tracked nodes"
    );
    // Fixed times (the requests ran in the same second): `changed` and
    // `created` grow with the node ID, like the PHP scratch site.
    for table in ["node_field_data", "node_field_revision"] {
        conn.query(
            &format!(
                "UPDATE {{{table}}} SET created = 1767000000 + nid * 100000, changed = 1767000000 + nid * 100000"
            ),
            &rupal_database::Args::default(),
        )
        .await
        .unwrap();
    }

    // Live: a second session without a workspace.
    let live = request(&app, "GET", "/_rupal/debug/login?name=admin", "", None).await;
    let live = live.cookies.first().unwrap().clone();
    assert_ne!(live, cookie);

    // `content` (changed DESC; the order of the Live values in both).
    let page = request(&app, "GET", "/admin/content", &live, None).await;
    assert_eq!(
        page.status, 200,
        "Live content: {} {}",
        page.reason, page.body
    );
    assert_eq!(
        order(&page.body, TITLES),
        ["WSV Delta in stage", "WSV Gamma", "WSV Beta", "WSV Alpha"]
    );
    let page = request(&app, "GET", "/admin/content", &cookie, None).await;
    assert_eq!(
        page.status, 200,
        "stage content: {} {}",
        page.reason, page.body
    );
    assert_eq!(
        order(&page.body, TITLES),
        [
            "WSV Delta in stage",
            "WSV Gamma",
            "WSV Beta in stage",
            "WSV Alpha"
        ],
        "stage content (dynamic page cache {})",
        page.dynamic
    );
    // The title filter reads the tracked revision's title in stage.
    let page = request(&app, "GET", "/admin/content?title=in+stage", &live, None).await;
    assert_eq!(page.status, 200);
    assert_eq!(order(&page.body, TITLES), ["WSV Delta in stage"]);
    let page = request(&app, "GET", "/admin/content?title=in+stage", &cookie, None).await;
    assert_eq!(page.status, 200, "{} {}", page.reason, page.body);
    assert_eq!(
        order(&page.body, TITLES),
        ["WSV Delta in stage", "WSV Beta in stage"]
    );
    // The status filter: Delta is unpublished in Live, published in stage.
    let page = request(&app, "GET", "/admin/content?status=1", &live, None).await;
    assert_eq!(
        order(&page.body, TITLES),
        ["WSV Gamma", "WSV Beta", "WSV Alpha"]
    );
    let page = request(&app, "GET", "/admin/content?status=1", &cookie, None).await;
    assert_eq!(
        order(&page.body, TITLES),
        [
            "WSV Delta in stage",
            "WSV Gamma",
            "WSV Beta in stage",
            "WSV Alpha"
        ]
    );

    // `promoted_content` (/node: sticky DESC, created DESC of the tracked
    // revisions in stage).
    let page = request(&app, "GET", "/node", &live, None).await;
    assert_eq!(
        page.status, 200,
        "Live /node: {} {}",
        page.reason, page.body
    );
    assert_eq!(order(&page.body, TITLES), ["WSV Gamma", "WSV Alpha"]);
    let page = request(&app, "GET", "/node", &cookie, None).await;
    assert_eq!(
        page.status, 200,
        "stage /node: {} {}",
        page.reason, page.body
    );
    assert_eq!(
        order(&page.body, TITLES),
        [
            "WSV Beta in stage",
            "WSV Delta in stage",
            "WSV Gamma",
            "WSV Alpha"
        ]
    );

    // The SQL and rows of the view in the workspace, run directly.
    let data = rupal_module_views::data::ViewsData::collect();
    let config = rupal_module_views::ViewConfig::from_yaml(include_str!(
        "../../../modules/views/tests/fixtures/views.view.promoted_content.yml"
    ))
    .unwrap();
    let ws = rupal_entity::workspaces::ActiveWorkspace {
        id: "stage".into(),
        label: "Stage".into(),
        owner: 1,
        parent: None,
    };
    let (sql, ids) = rupal_entity::workspaces::scope(Some(ws), async {
        let mut v = rupal_module_views::ViewExecutable::new(
            config,
            "page_1",
            &data,
            rupal_module_views::ViewContext::default(),
        )
        .unwrap();
        let result = v.execute(&conn, &data, None).await.unwrap();
        (
            v.last_query.unwrap().0,
            result.rows.iter().map(|r| r.id).collect::<Vec<_>>(),
        )
    })
    .await;
    // PHP's SQL of the same case on the scratch site (MySQL): the query
    // text before the driver's quoting of table names is the same.
    let golden: serde_json::Value = serde_json::from_str(include_str!(
        "../../../modules/views/tests/fixtures/workspaces_matrix.json"
    ))
    .unwrap();
    let php = golden
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["name"] == "stage-frontpage")
        .unwrap();
    assert_eq!(sql, php["sql"].as_str().unwrap());
    let delta = nid(&conn, "WSV Delta in stage").await;
    let alpha = nid(&conn, "WSV Alpha").await;
    let gamma = nid(&conn, "WSV Gamma").await;
    let expected: Vec<i64> = [&beta, &delta, &gamma, &alpha]
        .iter()
        .map(|n| n.parse().unwrap())
        .collect();
    assert_eq!(ids, expected);
    let _ = std::fs::remove_dir_all(&dir);
}
