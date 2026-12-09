//! A site swap frees the old site: `rupal serve` boots a
//! new `HttpSite` when `core.extension` changes and
//! must drop the previous one, its page assembly and its route table once no
//! request uses them. A rendered page left a reference cycle in the template
//! values that kept the route table of every old site: `rupal serve` grew by
//! about 21 MB per module install or uninstall.
//!
//! A save that changes routes (a view with a page display, a content type)
//! rebuilds the router of the running site without a restart: the next request has the new
//! route, the cached anonymous 404 is invalid (`4xx-response`), and the menu
//! links follow (the navigation link of a new content type).
//!
//! Needs no Drupal file (the extension definitions are Rust).

// Integration test helpers may unwrap and panic.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use axum::body::Body;
use axum::http::{Request, header};
use rupal_database::{Connection, ConnectionOptions};
use std::path::{Path, PathBuf};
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

/// Installs `standard` into a new SQLite site.
fn install(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("rupal-live-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    for d in ["files", "private", "tmp"] {
        std::fs::create_dir_all(dir.join(d)).unwrap();
    }
    std::fs::write(
        dir.join("settings.toml"),
        format!(
            "hash_salt = \"rupal-live-swap-test-salt-0123456789abcdef\"\n\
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
    rupal(
        &dir,
        &["site:install", "standard", "--account-pass", "admin"],
    );
    dir
}

/// Runs the `rupal` binary on the site (another process, like `drush`).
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

struct Response {
    status: u16,
    cookie: Option<String>,
    /// `X-Drupal-Cache` (the page cache).
    page_cache: Option<String>,
    body: String,
}

/// A request through the live site's router (a form POST with `form`).
async fn request(
    live: &Arc<rupal_http::LiveSite>,
    uri: &str,
    cookie: &str,
    form: Option<&[(&str, String)]>,
) -> Response {
    let mut req = Request::builder()
        .uri(uri)
        .header(header::HOST, "127.0.0.1");
    if !cookie.is_empty() {
        req = req.header(header::COOKIE, cookie);
    }
    let body = match form {
        Some(pairs) => {
            req = req
                .method("POST")
                .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded");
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
    let cookie = r
        .headers()
        .get(header::SET_COOKIE)
        .map(|v| v.to_str().unwrap().split(';').next().unwrap().to_owned());
    let page_cache = r
        .headers()
        .get("x-drupal-cache")
        .map(|v| v.to_str().unwrap().to_owned());
    let body = axum::body::to_bytes(r.into_body(), usize::MAX)
        .await
        .unwrap();
    Response {
        status,
        cookie,
        page_cache,
        body: String::from_utf8_lossy(&body).into_owned(),
    }
}

fn encode(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(char::from(b));
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// The `value` of the `<input>` named `name` in an HTML page.
fn input_value(html: &str, name: &str) -> String {
    let tag = regex::Regex::new(&format!(
        r#"<input[^>]*\sname="{}"[^>]*>"#,
        regex::escape(name)
    ))
    .unwrap()
    .find(html)
    .unwrap_or_else(|| panic!("no input {name}"))
    .as_str()
    .to_owned();
    regex::Regex::new(r#"\svalue="([^"]*)""#)
        .unwrap()
        .captures(&tag)
        .map(|c| c[1].to_owned())
        .unwrap_or_default()
}

/// The HTML of the `<form>` whose id starts with `id` (`-2` after a
/// rebuild).
fn form_html<'a>(html: &'a str, id: &str) -> &'a str {
    let start = html
        .find(&format!(" id=\"{id}"))
        .and_then(|i| html[..i].rfind("<form"))
        .unwrap_or_else(|| panic!("no form {id}"));
    let end = html[start..]
        .find("</form>")
        .map_or(html.len(), |e| start + e);
    &html[start..end]
}

/// Submits the form `id` of the page at `uri` with `values` (and the
/// form's `form_build_id`, `form_token` and `form_id`).
async fn submit(
    live: &Arc<rupal_http::LiveSite>,
    uri: &str,
    cookie: &str,
    id: &str,
    values: &[(&'static str, &str)],
) -> Response {
    let page = request(live, uri, cookie, None).await;
    assert_eq!(page.status, 200, "{uri}");
    let form = form_html(&page.body, id);
    let mut fields: Vec<(&str, String)> = ["form_build_id", "form_token", "form_id"]
        .into_iter()
        .map(|n| (n, input_value(form, n)))
        .collect();
    fields.extend(values.iter().map(|(k, v)| (*k, (*v).to_owned())));
    request(live, uri, cookie, Some(&fields)).await
}

/// Adds a link to the main menu with the menu link form (its `Url` has
/// array options: the main menu then prints a host object whose template
/// values are arrays).
async fn add_menu_link(live: &Arc<rupal_http::LiveSite>, cookie: &str) {
    let uri = "/admin/structure/menu/manage/main/add";
    let page = request(live, uri, cookie, None).await;
    assert_eq!(page.status, 200, "{uri}");
    let mut form: Vec<(&str, String)> = ["form_build_id", "form_token", "form_id"]
        .into_iter()
        .map(|n| (n, input_value(&page.body, n)))
        .collect();
    form.extend([
        ("title[0][value]", "Docs".to_owned()),
        ("link[0][uri]", "/node".to_owned()),
        ("enabled[value]", "1".to_owned()),
        ("menu_parent", "main:".to_owned()),
        ("weight[0][value]", "0".to_owned()),
        ("op", "Save".to_owned()),
    ]);
    let saved = request(live, uri, cookie, Some(&form)).await;
    assert_eq!(saved.status, 303, "menu link form: {}", saved.body);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_site_swap_frees_the_old_site() {
    let dir = install("swap");
    let settings = rupal_cli::load_settings(Some(&dir.join("settings.toml"))).unwrap();
    let conn = Arc::new(
        Connection::connect(
            &format!("sqlite://{}", dir.join("db.sqlite").display()),
            ConnectionOptions::default(),
        )
        .await
        .unwrap(),
    );
    let options = rupal_http::SiteOptions {
        debug_login: true,
        ..Default::default()
    };
    let live = rupal_http::LiveSite::boot(settings, conn, options)
        .await
        .unwrap();
    let login = request(&live, "/_rupal/debug/login?name=admin", "", None).await;
    let cookie = login.cookie.expect("a session cookie");
    add_menu_link(&live, &cookie).await;
    let mut old = Vec::new();
    for op in ["pm:install", "pm:uninstall", "pm:install"] {
        let site = live.site();
        // Pages rendered by the site: the front end with the main menu,
        // an admin page, a form and a 404 page.
        for (uri, status) in [
            ("/node", 200),
            ("/admin/structure", 200),
            ("/node/add/article", 200),
            ("/admin/missing", 404),
        ] {
            let page = request(&live, uri, &cookie, None).await;
            assert_eq!(page.status, status, "{uri}");
            if uri == "/node" {
                assert!(page.body.contains(">Docs<"), "no menu link on {uri}");
            }
        }
        let routes = site.page_routes().expect("the site renders pages");
        old.push((Arc::downgrade(&site), Arc::downgrade(&routes)));
        drop((site, routes));
        rupal(&dir, &[op, "basic_auth", "-y"]);
        assert!(live.reload_if_changed().await.unwrap(), "{op}: no new site");
    }
    let _ = std::fs::remove_dir_all(&dir);
    for (i, (site, routes)) in old.iter().enumerate() {
        assert_eq!(site.strong_count(), 0, "old site {i} is still alive");
        assert_eq!(
            routes.strong_count(),
            0,
            "the route table of old site {i} is still alive"
        );
    }
}

/// The number of invalidations of `tag` (`cachetags`).
async fn invalidations(conn: &Connection, tag: &str) -> i64 {
    // The table is made at the first invalidation.
    let rows = conn
        .fetch_all(
            "SELECT [invalidations] FROM {cachetags} WHERE [tag] = :tag",
            &rupal_database::args![":tag" => tag.to_owned()],
        )
        .await
        .unwrap_or_default();
    rows.first()
        .and_then(|r| r.get("invalidations"))
        .and_then(rupal_database::Value::as_i64)
        .unwrap_or_default()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_route_changing_save_rebuilds_the_router_without_a_restart() {
    let dir = install("router");
    let settings = rupal_cli::load_settings(Some(&dir.join("settings.toml"))).unwrap();
    let conn = Arc::new(
        Connection::connect(
            &format!("sqlite://{}", dir.join("db.sqlite").display()),
            ConnectionOptions::default(),
        )
        .await
        .unwrap(),
    );
    let options = rupal_http::SiteOptions {
        debug_login: true,
        ..Default::default()
    };
    let live = rupal_http::LiveSite::boot(settings, Arc::clone(&conn), options)
        .await
        .unwrap();

    // An anonymous 404 at the path of the view to come, kept by the page
    // cache.
    let path = "/vui-articles";
    assert_eq!(request(&live, path, "", None).await.status, 404);
    let cached = request(&live, path, "", None).await;
    assert_eq!(cached.status, 404);
    assert_eq!(
        cached.page_cache.as_deref(),
        Some("HIT"),
        "the 404 is cached"
    );
    let before = invalidations(&conn, "4xx-response").await;

    // The Views UI wizard makes a view with a page display.
    let login = request(&live, "/_rupal/debug/login?name=admin", "", None).await;
    let cookie = login.cookie.expect("a session cookie");
    let generation = live.generation();
    let saved = submit(
        &live,
        "/admin/structure/views/add",
        &cookie,
        "view-add-form",
        &[
            ("label", "Articles VUI"),
            ("id", "vui_articles"),
            ("description", ""),
            ("show[wizard_key]", "node"),
            ("show[type]", "article"),
            ("show[sort]", "node_field_data-created:DESC"),
            ("page[create]", "1"),
            ("page[title]", "Articles VUI"),
            ("page[path]", "vui-articles"),
            ("page[style][style_plugin]", "default"),
            ("page[style][row_plugin]", "fields"),
            ("page[items_per_page]", "10"),
            ("page[pager]", "1"),
            ("op", "Save and edit"),
        ],
    )
    .await;
    assert_eq!(saved.status, 303, "views wizard: {}", saved.body);
    assert_eq!(live.generation(), generation + 1, "the router was rebuilt");
    assert!(invalidations(&conn, "4xx-response").await > before);
    for tag in ["routes", "route_match", "http_response", "local_task"] {
        assert!(invalidations(&conn, tag).await > 0, "{tag} not invalidated");
    }
    let page = request(&live, path, &cookie, None).await;
    assert_eq!(page.status, 200, "{path} as admin");
    let page = request(&live, path, "", None).await;
    assert_eq!(page.status, 200, "{path} as anonymous after the cached 404");
    assert!(page.body.contains("Articles VUI"), "the view page");

    // An edit that changes no route (the view's label) rebuilds nothing.
    let generation = live.generation();
    let edited = submit(
        &live,
        "/admin/structure/views/nojs/edit-details/vui_articles/page_1",
        &cookie,
        "views-ui-edit-details-form",
        &[("label", "Articles VUI 2"), ("op", "Apply")],
    )
    .await;
    assert!(
        matches!(edited.status, 302 | 303),
        "edit details: {}",
        edited.body
    );
    let saved = submit(
        &live,
        "/admin/structure/views/view/vui_articles",
        &cookie,
        "view-edit-form",
        &[("op", "Save")],
    )
    .await;
    assert_eq!(saved.status, 303, "view save: {}", saved.body);
    let view = rupal_config::DatabaseStorage::new(&conn)
        .read("", "views.view.vui_articles")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        view.get("label").and_then(rupal_php_compat::Value::as_str),
        Some("Articles VUI 2"),
        "the view was saved"
    );
    assert_eq!(
        live.generation(),
        generation,
        "a label change kept the router"
    );

    // A new content type: its navigation link and its add form.
    let generation = live.generation();
    let saved = submit(
        &live,
        "/admin/structure/types/add",
        &cookie,
        "node-type-add-form",
        &[
            ("name", "R Journey"),
            ("type", "rjourney"),
            ("description", ""),
            ("title_label", "Title"),
            ("preview_mode", "1"),
            ("options[status]", "status"),
            ("op", "Save"),
        ],
    )
    .await;
    assert_eq!(saved.status, 303, "node type form: {}", saved.body);
    assert_eq!(live.generation(), generation + 1, "the router was rebuilt");
    let rows = conn
        .fetch_all(
            "SELECT [menu_name] FROM {menu_tree} WHERE [id] = :id",
            &rupal_database::args![":id" => "navigation.content.node_type.rjourney".to_owned()],
        )
        .await
        .unwrap();
    assert_eq!(rows.len(), 1, "the navigation link of the new content type");
    let page = request(&live, "/node/add/rjourney", &cookie, None).await;
    assert_eq!(page.status, 200, "/node/add/rjourney");
    let _ = std::fs::remove_dir_all(&dir);
}
