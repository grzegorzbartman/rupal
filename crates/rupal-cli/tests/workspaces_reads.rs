//! workspaces' read alterations of path aliases, the menu tree and entity
//! queries (`WorkspacesAliasRepository`,
//! `WorkspacesMenuTreeStorage`, the workspaces `EntityQuery`) on a Rupal
//! site (`standard` on SQLite with `workspaces` and `workspaces_ui`), served
//! in process and driven through the forms. Before the port every page
//! answered 501 while the active workspace tracked a path alias or a menu
//! link, and entity queries of a tracked type answered 501. Now:
//! - Live: a page "WSQ Alpha" with the alias `/wsq-alpha` and the main menu
//!   link "WSQ Alpha link";
//! - in the `stage` workspace: Alpha's alias becomes `/wsq-alpha-stage` and
//!   its link "WSQ Alpha link in stage"; a new page "WSQ Delta" with the
//!   alias `/wsq-delta` and the link "WSQ Delta link" (all tracked);
//! - in stage the node pages answer at the workspace's aliases and the
//!   menu shows the workspace's title; in Live at Live's aliases with Live's
//!   title. The link created in the workspace is in the main menu block of
//!   the workspace only (its Live row is disabled; the block loads all links
//!   and skips the disabled ones after the workspace's revisions replaced the
//!   definitions, like PHP's `SystemMenuBlock` and `MenuLinkTree::build()`;
//!   golden `crates/rupal-entity/tests/fixtures/workspaces_query/golden.json`,
//!   `menu.all`);
//! - entity queries of `node`, `path_alias` and `menu_link_content` in the
//!   workspace return the workspace's matches.
//!
//! No Drupal file is read.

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

const SALT: &str = "rupal-ws-reads-salt-0123456789abcdef";

/// Installs `standard`, then `workspaces workspaces_ui`.
fn install() -> PathBuf {
    let dir = std::env::temp_dir().join(format!("rupal-ws-reads-{}", std::process::id()));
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
            let boundary = "rupal-wsq-boundary-52b8";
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

/// An entity query count of `type_id` with one condition, in `workspace`.
async fn count(
    conn: &Connection,
    workspace: Option<&str>,
    type_id: &str,
    field: &str,
    value: rupal_database::Value,
) -> i64 {
    let ws = workspace.map(|id| rupal_entity::workspaces::ActiveWorkspace {
        id: id.to_owned(),
        label: "Stage".into(),
        owner: 1,
        parent: None,
    });
    rupal_entity::workspaces::scope(ws, async {
        let t = rupal_entity::entity_type::entity_type(type_id).unwrap();
        let storage = rupal_entity::sql::SqlContentEntityStorage::new(conn, t)
            .await
            .unwrap();
        let mut q = rupal_entity::query::EntityQuery::new();
        q.access_check(false);
        q.condition(field, rupal_entity::query::QueryValue::One(value), "=");
        q.count();
        match q.execute(&storage).await.unwrap() {
            rupal_entity::query::QueryResult::Count(n) => n,
            other => panic!("{other:?}"),
        }
    })
    .await
}

#[test]
fn aliases_menu_and_queries_in_a_workspace() {
    std::thread::Builder::new()
        .stack_size(16 * 1024 * 1024)
        .spawn(|| {
            tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap()
                .block_on(reads_in_a_workspace());
        })
        .unwrap()
        .join()
        .unwrap();
}

#[allow(clippy::too_many_lines)]
async fn reads_in_a_workspace() {
    let dir = install();
    let (app, conn) = boot(&dir).await;
    let login = request(&app, "GET", "/_rupal/debug/login?name=admin", "", None).await;
    assert_eq!(login.status, 200, "{}", login.body);
    let cookie = login.cookies.first().unwrap().clone();

    // Live: Alpha with an alias and a main menu link.
    let r = submit(
        &app,
        &cookie,
        "/node/add/page",
        None,
        &[
            ("title[0][value]", "WSQ Alpha"),
            ("path[0][alias]", "/wsq-alpha"),
            ("menu[enabled]", "1"),
            ("menu[title]", "WSQ Alpha link"),
            ("menu[menu_parent]", "main:"),
            ("op", "Save"),
        ],
        &[],
    )
    .await;
    assert_eq!(
        r.status,
        303,
        "add Alpha: {} {:?}",
        r.reason,
        errors(&r.body)
    );
    let alpha = rows(
        &conn,
        "SELECT nid FROM node_field_data WHERE title = 'WSQ Alpha'",
    )
    .await[0][0]
        .clone();

    // The `stage` workspace, activated by the query parameter negotiator
    // (kept in the session).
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

    // In stage: Alpha's alias and link title change; Delta is new.
    let r = submit(
        &app,
        &cookie,
        &format!("/node/{alpha}/edit"),
        None,
        &[
            ("path[0][alias]", "/wsq-alpha-stage"),
            ("menu[enabled]", "1"),
            ("menu[title]", "WSQ Alpha link in stage"),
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
        "/node/add/page",
        None,
        &[
            ("title[0][value]", "WSQ Delta"),
            ("path[0][alias]", "/wsq-delta"),
            ("menu[enabled]", "1"),
            ("menu[title]", "WSQ Delta link"),
            ("menu[menu_parent]", "main:"),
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
        "SELECT target_entity_type_id, COUNT(*) FROM workspace_association WHERE workspace = 'stage' GROUP BY target_entity_type_id ORDER BY target_entity_type_id",
    )
    .await;
    assert_eq!(
        tracked,
        vec![
            vec!["menu_link_content", "2"],
            vec!["node", "2"],
            vec!["path_alias", "2"]
        ],
        "tracked entities"
    );
    // MenuLinkContent::postSave(): the pending revisions left the tree
    // rows as Live's (the new link disabled).
    let tree = rows(
        &conn,
        "SELECT title, enabled FROM menu_tree WHERE menu_name = 'main' AND provider = 'menu_link_content' ORDER BY mlid",
    )
    .await;
    assert_eq!(
        tree,
        vec![
            vec!["s:14:\"WSQ Alpha link\";", "1"],
            vec!["s:14:\"WSQ Delta link\";", "0"]
        ]
    );

    // Live: a second session without a workspace.
    let live = request(&app, "GET", "/_rupal/debug/login?name=admin", "", None).await;
    let live = live.cookies.first().unwrap().clone();
    assert_ne!(live, cookie);

    let mut checks = 0;
    // Inbound aliases.
    for (session, path, status) in [
        (&cookie, "/wsq-alpha-stage", 200),
        (&cookie, "/wsq-delta", 200),
        (&cookie, "/wsq-alpha", 404),
        (&live, "/wsq-alpha", 200),
        (&live, "/wsq-alpha-stage", 404),
        (&live, "/wsq-delta", 404),
    ] {
        let r = request(&app, "GET", path, session, None).await;
        let ws = if session == &cookie { "stage" } else { "Live" };
        assert_eq!(
            r.status, status,
            "{ws} {path}: {} (dynamic page cache {})",
            r.reason, r.dynamic
        );
        if status == 200 {
            let title = if path == "/wsq-delta" {
                "WSQ Delta"
            } else {
                "WSQ Alpha"
            };
            assert!(r.body.contains(title), "{ws} {path}: {title}");
        }
        checks += 1;
    }
    // The main menu and the outbound alias of its link.
    let page = request(&app, "GET", &format!("/node/{alpha}"), &cookie, None).await;
    assert_eq!(page.status, 200, "{} {}", page.reason, page.body);
    assert!(
        page.body.contains(">WSQ Alpha link in stage<"),
        "stage menu title"
    );
    assert!(
        !page.body.contains(">WSQ Alpha link<"),
        "no Live title in stage"
    );
    // The menu block loads all links (no `onlyEnabledLinks()`) and skips
    // disabled ones after the workspace's revisions replaced the
    // definitions: the new link is enabled in stage.
    assert!(
        page.body.contains(">WSQ Delta link<"),
        "the new link in the stage menu"
    );
    // MenuUiUtility::saveMenuLink(): a link created with a pending node
    // revision points to the latest version.
    let delta = rows(
        &conn,
        "SELECT nid FROM node_field_data WHERE title = 'WSQ Delta'",
    )
    .await[0][0]
        .clone();
    assert!(
        page.body.contains(&format!(
            "<a href=\"/node/{delta}/latest\" class=\"r-menu__link\">WSQ Delta link</a>"
        )),
        "the new link's URL in stage"
    );
    assert!(
        page.body.contains("href=\"/wsq-alpha-stage\""),
        "stage outbound alias"
    );
    assert!(
        !page.body.contains("href=\"/wsq-alpha\""),
        "no Live alias in stage"
    );
    let page = request(&app, "GET", &format!("/node/{alpha}"), &live, None).await;
    assert_eq!(page.status, 200, "{} {}", page.reason, page.body);
    assert!(page.body.contains(">WSQ Alpha link<"), "Live menu title");
    assert!(
        !page.body.contains("WSQ Alpha link in stage"),
        "no stage title in Live"
    );
    assert!(
        !page.body.contains(">WSQ Delta link<"),
        "new link disabled in Live"
    );
    assert!(
        page.body.contains("href=\"/wsq-alpha\""),
        "Live outbound alias"
    );
    assert!(
        !page.body.contains("/wsq-alpha-stage"),
        "no stage alias in Live"
    );
    checks += 2;

    // Entity queries (PHP: workspaces' Query, QueryTrait, Tables).
    let int = rupal_database::Value::Int;
    for (ws, type_id, field, expected) in [
        (None, "node", "status", 1),
        (Some("stage"), "node", "status", 2),
        (None, "path_alias", "status", 1),
        (Some("stage"), "path_alias", "status", 2),
        (None, "menu_link_content", "enabled", 1),
        (Some("stage"), "menu_link_content", "enabled", 2),
    ] {
        assert_eq!(
            count(&conn, ws, type_id, field, int(1)).await,
            expected,
            "{ws:?} {type_id}.{field}"
        );
        checks += 1;
    }
    assert_eq!(checks, 14);
    eprintln!("{checks}/14 workspace read checks passed");
    let _ = std::fs::remove_dir_all(&dir);
}
