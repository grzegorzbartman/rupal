//! Block visibility and static menu links.
//!
//! - `language_and_other_bundles`: Rupal's demo site (`demo_umami`, English
//!   and Spanish). The block form shows the `language` condition first; a
//!   save stores it like PHP (`langcodes`, the interface language context,
//!   the `language` module dependency); the block shows on Spanish pages
//!   only, with `entity_bundle:node` on Spanish article pages only. An
//!   `entity_bundle:media` condition (no context provider in core) hides
//!   the block instead of a 501, and the block form keeps it on a save.
//! - `static_link_moves_with_children`: `standard`. A static link with a
//!   child and a grandchild moves under a content link and to another menu
//!   (`moveChildren()`: menu, depth, `p1`..`p9` of the subtree), the views
//!   link form (`ViewsMenuLinkForm`) saves the view's menu options and the
//!   tree row, a deleted content link's child goes to its parent (tree and
//!   entity), `help.page.menu_ui` answers. The expected rows are those of
//!   PHP's journey `parity/journeys/menu/move.py` (equal on the scratch
//!   site, docs/guides/modules/menu_ui.md).
//! - In the same test: the link delete
//!   grows each cache tag once (PHP's `invalidateTags()` once per request); a menu with a parent and a child link is deleted
//!   with its links (`deleteLinksInMenu()`); a node whose menu link has a
//!   child is deleted: the link goes, the child gets the link's parent in
//!   `menu_tree` and in its entity (`MenuLinkContent::preDelete()`).
//!
//! Needs no Drupal file (the extension definitions are Rust).

// Integration test helpers may unwrap and panic.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use axum::body::Body;
use axum::http::{Request, header};
use rupal_database::{Connection, ConnectionOptions, Value as DbValue};
use rupal_php_compat::{PhpArray, Value};
use std::path::PathBuf;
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

/// Installs `profile` into a new SQLite site.
fn install(profile: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("rupal-blkm-{profile}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    for d in ["files", "private", "tmp"] {
        std::fs::create_dir_all(dir.join(d)).unwrap();
    }
    std::fs::write(
        dir.join("settings.toml"),
        format!(
            "hash_salt = \"rupal-blkm-test-salt-0123456789abcdef\"\n\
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
    rupal(&dir, &["site:install", profile, "--account-pass", "admin"]);
    dir
}

fn rupal(dir: &std::path::Path, args: &[&str]) {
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

async fn connect(dir: &std::path::Path) -> Arc<Connection> {
    Arc::new(
        Connection::connect(
            &format!("sqlite://{}", dir.join("db.sqlite").display()),
            ConnectionOptions::default(),
        )
        .await
        .unwrap(),
    )
}

async fn boot(dir: &std::path::Path, conn: &Arc<Connection>) -> Arc<rupal_http::LiveSite> {
    let settings = rupal_cli::load_settings(Some(&dir.join("settings.toml"))).unwrap();
    rupal_http::LiveSite::boot(
        settings,
        Arc::clone(conn),
        rupal_http::SiteOptions {
            debug_login: true,
            ..Default::default()
        },
    )
    .await
    .unwrap()
}

struct Response {
    status: u16,
    location: Option<String>,
    cookie: Option<String>,
    not_implemented: Option<String>,
    body: String,
}

async fn send(
    live: &Arc<rupal_http::LiveSite>,
    method: &str,
    uri: &str,
    cookie: &str,
    form: Option<&[(String, String)]>,
) -> Response {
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
    let location = header_text("location");
    let not_implemented = header_text("x-rupal-not-implemented-reason");
    let cookie = header_text("set-cookie").map(|c| c.split(';').next().unwrap().to_owned());
    let body = axum::body::to_bytes(r.into_body(), usize::MAX)
        .await
        .unwrap();
    Response {
        status,
        location,
        cookie,
        not_implemented,
        body: String::from_utf8_lossy(&body).into_owned(),
    }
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

fn unescape(s: &str) -> String {
    s.replace("&quot;", "\"")
        .replace("&#039;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&")
}

/// The part of a page from the form with this `id` to its `</form>`.
fn form_html<'a>(html: &'a str, id: &str) -> &'a str {
    let start = html
        .find(&format!("id=\"{id}\""))
        .unwrap_or_else(|| panic!("no form {id}"));
    let end = html[start..]
        .find("</form>")
        .map_or(html.len(), |e| start + e);
    &html[start..end]
}

/// The successful controls of a form, like a browser submit.
fn all_fields(html: &str) -> Vec<(String, String)> {
    let attr = |tag: &str, name: &str| {
        regex::Regex::new(&format!(r#"\s{name}="([^"]*)""#))
            .unwrap()
            .captures(tag)
            .map(|c| unescape(&c[1]))
    };
    let mut out = Vec::new();
    for m in regex::Regex::new(r"<input\b[^>]*>")
        .unwrap()
        .find_iter(html)
    {
        let tag = m.as_str();
        let (Some(name), kind) = (attr(tag, "name"), attr(tag, "type").unwrap_or_default()) else {
            continue;
        };
        if matches!(kind.as_str(), "submit" | "button" | "image" | "file")
            || (matches!(kind.as_str(), "checkbox" | "radio") && !tag.contains(" checked"))
        {
            continue;
        }
        out.push((name, attr(tag, "value").unwrap_or_default()));
    }
    for c in regex::Regex::new(r#"(?s)<textarea\b[^>]*\sname="([^"]*)"[^>]*>(.*?)</textarea>"#)
        .unwrap()
        .captures_iter(html)
    {
        out.push((unescape(&c[1]), unescape(c[2].trim_start_matches('\n'))));
    }
    let options = regex::Regex::new(r"<option\b[^>]*>").unwrap();
    for c in regex::Regex::new(r#"(?s)<select\b[^>]*\sname="([^"]*)"[^>]*>(.*?)</select>"#)
        .unwrap()
        .captures_iter(html)
    {
        let all: Vec<&str> = options.find_iter(&c[2]).map(|m| m.as_str()).collect();
        let chosen = all
            .iter()
            .find(|o| o.contains(" selected"))
            .or_else(|| all.first());
        if let Some(o) = chosen {
            out.push((unescape(&c[1]), attr(o, "value").unwrap_or_default()));
        }
    }
    out
}

/// The value of the `<option>` whose label (without the depth dashes) is
/// `label`.
fn option(html: &str, label: &str) -> String {
    let re = regex::Regex::new(r#"<option\b[^>]*value="([^"]*)"[^>]*>([^<]*)</option>"#).unwrap();
    re.captures_iter(html)
        .find(|c| c[2].trim().trim_start_matches('-').trim() == label)
        .map(|c| unescape(&c[1]))
        .unwrap_or_else(|| panic!("no option {label}"))
}

/// GETs the form, sets (`Some`) or removes (`None`) fields, posts it with
/// `op`; the redirect.
async fn submit(
    live: &Arc<rupal_http::LiveSite>,
    cookie: &str,
    path: &str,
    form_id: &str,
    values: &[(&str, Option<&str>)],
    op: &str,
) -> String {
    let page = send(live, "GET", path, cookie, None).await;
    assert_eq!(page.status, 200, "GET {path}: {:?}", page.not_implemented);
    let mut fields = all_fields(form_html(&page.body, form_id));
    for (k, v) in values {
        fields.retain(|(n, _)| n != k);
        if let Some(v) = v {
            fields.push(((*k).to_owned(), (*v).to_owned()));
        }
    }
    fields.push(("op".into(), op.into()));
    let r = send(live, "POST", path, cookie, Some(&fields)).await;
    let errors: Vec<&str> = r
        .body
        .split("message--error")
        .skip(1)
        .map(|s| &s[..s.len().min(400)])
        .collect();
    assert_eq!(
        r.status, 303,
        "POST {path}: {:?} {errors:?}",
        r.not_implemented
    );
    r.location.unwrap_or_default()
}

/// The config data of `name`.
async fn config(conn: &Connection, name: &str) -> Option<Value> {
    let rows = conn
        .fetch_all(
            "SELECT [data] FROM {config} WHERE [collection] = '' AND [name] = :n",
            &rupal_database::args![":n" => name.to_owned()],
        )
        .await
        .unwrap();
    let bytes = rows.first()?.get("data")?.to_php_string()?;
    Some(rupal_php_compat::unserialize(bytes.as_bytes()).unwrap())
}

fn get<'a>(v: &'a Value, path: &str) -> Option<&'a Value> {
    let mut cur = v;
    for k in path.split('/') {
        cur = cur.as_array()?.get(k)?;
    }
    Some(cur)
}

fn keys(v: Option<&Value>) -> Vec<String> {
    v.and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .map(|(k, _)| String::from_utf8_lossy(&k.to_php_string()).into_owned())
                .collect()
        })
        .unwrap_or_default()
}

fn text(v: Option<&Value>) -> String {
    match v {
        Some(Value::Bool(b)) => if *b { "1" } else { "" }.into(),
        Some(Value::Int(i)) => i.to_string(),
        Some(v) => v.as_str().unwrap_or_default().to_owned(),
        None => "<none>".into(),
    }
}

async fn node_of_type(conn: &Connection, bundle: &str) -> i64 {
    conn.fetch_field(
        "SELECT MIN([nid]) FROM {node} WHERE [type] = :t",
        &rupal_database::args![":t" => bundle.to_owned()],
    )
    .await
    .unwrap()
    .and_then(|v| v.as_i64())
    .unwrap()
}

#[tokio::test]
async fn language_and_other_bundles() {
    let dir = install("demo_umami");
    let conn = connect(&dir).await;
    let theme = text(get(
        &config(&conn, "system.theme").await.unwrap(),
        "default",
    ));
    let live = boot(&dir, &conn).await;
    let admin = send(&live, "GET", "/_rupal/debug/login?name=admin", "", None)
        .await
        .cookie
        .expect("admin session");
    let label = "bvis Powered";

    // The form: the `language` condition first, with both languages.
    let add = format!("/admin/structure/block/add/system_powered_by_block/{theme}?region=content");
    let page = send(&live, "GET", &add, &admin, None).await;
    assert_eq!(page.status, 200, "{:?}", page.not_implemented);
    let names: Vec<String> = regex::Regex::new(r#"name="(visibility\[[^"\]]+)\]"#)
        .unwrap()
        .captures_iter(&page.body)
        .map(|c| c[1].to_owned())
        .collect();
    assert_eq!(
        names.first().map(String::as_str),
        Some("visibility[language")
    );
    for lc in ["en", "es"] {
        assert!(
            page.body
                .contains(&format!("name=\"visibility[language][langcodes][{lc}]\"")),
            "no {lc}"
        );
    }
    assert!(page.body.contains("Language selection"));
    submit(
        &live,
        &admin,
        &add,
        "block-form",
        &[
            ("id", Some("bvis")),
            ("settings[label]", Some(label)),
            ("settings[label_display]", Some("visible")),
            ("visibility[language][langcodes][es]", Some("es")),
        ],
        "Save block",
    )
    .await;
    let block = config(&conn, "block.block.bvis").await.expect("saved");
    let language = get(&block, "visibility/language").expect("language condition");
    assert_eq!(
        keys(Some(language)),
        ["id", "negate", "context_mapping", "langcodes"]
    );
    assert_eq!(
        text(get(language, "context_mapping/language")),
        "@language.current_language_context:language_interface"
    );
    assert_eq!(keys(get(language, "langcodes")), ["es"]);
    assert_eq!(text(get(language, "negate")), "");
    assert!(
        get(&block, "dependencies/module")
            .and_then(Value::as_array)
            .is_some_and(|m| m.iter().any(|(_, v)| v.as_str() == Some("language")))
    );

    let article = node_of_type(&conn, "article").await;
    let recipe = node_of_type(&conn, "recipe").await;
    let shows = |path: String| {
        let live = Arc::clone(&live);
        async move {
            let r = send(&live, "GET", &path, "", None).await;
            assert_eq!(r.status, 200, "{path}: {:?}", r.not_implemented);
            // rupal_demo's "Powered by" template prints no title.
            r.body.contains("id=\"block-bvis\"")
        }
    };
    assert!(!shows(format!("/node/{article}")).await);
    assert!(shows(format!("/es/node/{article}")).await);
    assert!(shows(format!("/es/node/{recipe}")).await);

    // Spanish article pages only. The stored condition first, the new ones
    // in the form's order (PHP on the scratch site:
    // ["language","request_path","entity_bundle:node"]).
    let edit = "/admin/structure/block/manage/bvis";
    let article_path = format!("/node/{article}");
    submit(
        &live,
        &admin,
        edit,
        "block-form",
        &[
            (
                "visibility[entity_bundle:node][bundles][article]",
                Some("article"),
            ),
            ("visibility[request_path][pages]", Some(&article_path)),
        ],
        "Save block",
    )
    .await;
    let block = config(&conn, "block.block.bvis").await.unwrap();
    assert_eq!(
        keys(get(&block, "visibility")),
        ["language", "request_path", "entity_bundle:node"]
    );
    assert!(shows(format!("/es/node/{article}")).await);
    assert!(!shows(format!("/es/node/{recipe}")).await);
    assert!(!shows(format!("/node/{article}")).await);

    // A condition the form does not show: kept on a save, and it hides the
    // block (no media context on these pages) instead of a 501.
    let mut data = block.as_array().unwrap().clone();
    let mut visibility = data.get("visibility").unwrap().as_array().unwrap().clone();
    let mut media = PhpArray::new();
    media.insert("id", Value::str("entity_bundle:media"));
    media.insert("negate", Value::Bool(false));
    let mut bundles = PhpArray::new();
    bundles.insert("image", Value::str("image"));
    media.insert("bundles", Value::Array(bundles));
    visibility.insert("entity_bundle:media", Value::Array(media));
    data.insert("visibility", Value::Array(visibility));
    let storage = rupal_config::DatabaseStorage::cached(&conn);
    let factory = rupal_config::ConfigFactory::new(&storage);
    let mut c = factory.get_editable("block.block.bvis").await.unwrap();
    c.set_data(data);
    c.save().await.unwrap();
    rupal_cache::invalidate_tags_now(&conn, &["config:block_list".to_owned()])
        .await
        .unwrap();
    assert!(!shows(format!("/es/node/{article}")).await);
    submit(
        &live,
        &admin,
        edit,
        "block-form",
        &[
            ("visibility[entity_bundle:node][bundles][article]", None),
            ("visibility[language][langcodes][es]", None),
            ("visibility[language][langcodes][en]", Some("en")),
        ],
        "Save block",
    )
    .await;
    let block = config(&conn, "block.block.bvis").await.unwrap();
    assert_eq!(
        keys(get(&block, "visibility")),
        ["language", "request_path", "entity_bundle:media"]
    );
    assert_eq!(keys(get(&block, "visibility/language/langcodes")), ["en"]);
    assert!(!shows(format!("/node/{article}")).await);
    let _ = std::fs::remove_dir_all(&dir);
}

/// (plugin ID, menu, parent, depth, `p1`..`p9`, has_children).
type TreeRow = (String, String, String, i64, Vec<String>, i64);

/// The `menu_tree` rows of the journey's links: plugin ID (UUIDs by
/// title) → (menu, parent, depth, `p1`..`p9` as plugin IDs, has_children).
async fn tree(conn: &Connection) -> Vec<TreeRow> {
    let rows = conn
        .fetch_all(
            "SELECT * FROM {menu_tree} ORDER BY [mlid]",
            &rupal_database::Args::new(),
        )
        .await
        .unwrap();
    let titles = conn
        .fetch_all(
            "SELECT m.[uuid], d.[title] FROM {menu_link_content} m INNER JOIN {menu_link_content_data} d ON d.[id] = m.[id]",
            &rupal_database::Args::new(),
        )
        .await
        .unwrap();
    let name = |id: &str| {
        let mut id = id.to_owned();
        for t in &titles {
            let uuid = t.get("uuid").and_then(DbValue::to_php_string).unwrap();
            let title = t.get("title").and_then(DbValue::to_php_string).unwrap();
            id = id.replace(&uuid, &title);
        }
        id
    };
    let s = |r: &rupal_database::Row, k: &str| {
        r.get(k)
            .and_then(DbValue::to_php_string)
            .unwrap_or_default()
    };
    let by_mlid: std::collections::HashMap<String, String> =
        rows.iter().map(|r| (s(r, "mlid"), s(r, "id"))).collect();
    rows.iter()
        .filter(|r| {
            let id = s(r, "id");
            id.contains("RMove")
                || name(&id).contains("RMove")
                || id == "standard.front_page"
                || id.starts_with("views_view:")
        })
        .map(|r| {
            let p = (1..=9)
                .map(|i| {
                    let m = s(r, &format!("p{i}"));
                    by_mlid.get(&m).map_or(m, |id| name(id))
                })
                .collect();
            (
                name(&s(r, "id")),
                s(r, "menu_name"),
                name(&s(r, "parent")),
                s(r, "depth").parse().unwrap(),
                p,
                s(r, "has_children").parse().unwrap(),
            )
        })
        .collect()
}

/// `cachetags`: tag → invalidations.
async fn cachetags(conn: &Connection) -> std::collections::HashMap<String, i64> {
    conn.fetch_all(
        "SELECT [tag], [invalidations] FROM {cachetags}",
        &rupal_database::Args::new(),
    )
    .await
    .unwrap()
    .iter()
    .map(|r| {
        (
            r.get("tag").and_then(DbValue::to_php_string).unwrap(),
            r.get("invalidations").and_then(DbValue::as_i64).unwrap(),
        )
    })
    .collect()
}

/// The tags whose counter grew, with the increase.
fn grown(
    before: &std::collections::HashMap<String, i64>,
    after: &std::collections::HashMap<String, i64>,
) -> std::collections::HashMap<String, i64> {
    after
        .iter()
        .filter_map(|(t, n)| {
            let d = n - before.get(t).copied().unwrap_or(0);
            (d > 0).then(|| (t.clone(), d))
        })
        .collect()
}

/// The first column of the first row as an integer (0 for none).
async fn count(conn: &Connection, sql: &str) -> i64 {
    conn.fetch_field(sql, &rupal_database::Args::new())
        .await
        .unwrap()
        .and_then(|v| v.as_i64())
        .unwrap_or(0)
}

fn row<'a>(rows: &'a [TreeRow], id: &str) -> &'a TreeRow {
    rows.iter()
        .find(|r| r.0 == id)
        .unwrap_or_else(|| panic!("no row {id}: {rows:?}"))
}

fn path(p: &[&str]) -> Vec<String> {
    let mut out: Vec<String> = p.iter().map(|s| (*s).to_owned()).collect();
    out.resize(9, "0".into());
    out
}

#[tokio::test]
async fn static_link_moves_with_children() {
    let dir = install("standard");
    let conn = connect(&dir).await;
    // parity/journeys/menu/move_setup.php: the promoted_content view with a
    // normal menu link (no `enabled` key), then `rupal cr` (menu links).
    let storage = rupal_config::DatabaseStorage::cached(&conn);
    let factory = rupal_config::ConfigFactory::new(&storage);
    let mut view = factory
        .get_editable("views.view.promoted_content")
        .await
        .unwrap();
    let mut data = view.data().clone();
    data.insert("status", Value::Bool(true));
    let mut menu = PhpArray::new();
    for (k, v) in [
        ("type", Value::str("normal")),
        ("title", Value::str("Promoted")),
        ("description", Value::str("")),
        ("weight", Value::Int(0)),
        ("expanded", Value::Bool(false)),
        ("menu_name", Value::str("main")),
        ("parent", Value::str("")),
        ("context", Value::str("0")),
    ] {
        menu.insert(k, v);
    }
    let mut displays = data.get("display").unwrap().as_array().unwrap().clone();
    let mut page = displays.get("page_1").unwrap().as_array().unwrap().clone();
    let mut options = page
        .get("display_options")
        .unwrap()
        .as_array()
        .unwrap()
        .clone();
    options.insert("menu", Value::Array(menu));
    page.insert("display_options", Value::Array(options));
    displays.insert("page_1", Value::Array(page));
    data.insert("display", Value::Array(displays));
    view.set_data(data);
    view.save().await.unwrap();
    rupal(&dir, &["cache:rebuild"]);
    let live = boot(&dir, &conn).await;
    let admin = send(&live, "GET", "/_rupal/debug/login?name=admin", "", None)
        .await
        .cookie
        .expect("admin session");

    // The links: "RMove parent" (top), "RMove child" under Home,
    // "RMove grandchild" under the child.
    let add = "/admin/structure/menu/manage/main/add";
    let form = "menu-link-content-menu-link-content-form";
    for (title, parent) in [
        ("RMove parent", None),
        ("RMove child", Some("Home")),
        ("RMove grandchild", Some("RMove child")),
    ] {
        let page = send(&live, "GET", add, &admin, None).await;
        let value = parent.map_or_else(|| "main:".to_owned(), |p| option(&page.body, p));
        submit(
            &live,
            &admin,
            add,
            form,
            &[
                ("title[0][value]", Some(title)),
                ("link[0][uri]", Some("/node")),
                ("menu_parent", Some(&value)),
            ],
            "Save",
        )
        .await;
    }
    let home = "standard.front_page";
    let (parent, child, grandchild) = (
        "menu_link_content:RMove parent",
        "menu_link_content:RMove child",
        "menu_link_content:RMove grandchild",
    );
    let rows = tree(&conn).await;
    assert_eq!(row(&rows, grandchild).4, path(&[home, child, grandchild]));

    // Home under "RMove parent": the subtree one level deeper.
    let edit = format!("/admin/structure/menu/link/{home}/edit");
    let page = send(&live, "GET", &edit, &admin, None).await;
    let value = option(&page.body, "RMove parent");
    submit(
        &live,
        &admin,
        &edit,
        "menu-link-edit",
        &[("menu_parent", Some(&value))],
        "Save",
    )
    .await;
    let rows = tree(&conn).await;
    assert_eq!(row(&rows, home).2, parent);
    assert_eq!(row(&rows, home).3, 2);
    assert_eq!(row(&rows, child).3, 3);
    assert_eq!(row(&rows, grandchild).3, 4);
    assert_eq!(
        row(&rows, grandchild).4,
        path(&[parent, home, child, grandchild])
    );
    assert_eq!(row(&rows, parent).5, 1);

    // To the top of `footer`: the subtree's menu.
    submit(
        &live,
        &admin,
        &edit,
        "menu-link-edit",
        &[("menu_parent", Some("footer:"))],
        "Save",
    )
    .await;
    let rows = tree(&conn).await;
    for (id, depth) in [(home, 1), (child, 2), (grandchild, 3)] {
        assert_eq!(row(&rows, id).1, "footer", "{id}");
        assert_eq!(row(&rows, id).3, depth, "{id}");
    }
    assert_eq!(row(&rows, grandchild).4, path(&[home, child, grandchild]));
    assert_eq!(row(&rows, parent).5, 0);
    let overrides = config(&conn, "core.menu.static_menu_link_overrides")
        .await
        .unwrap();
    assert_eq!(
        text(get(
            &overrides,
            "definitions/standard__front_page/menu_name"
        )),
        "footer"
    );
    submit(
        &live,
        &admin,
        &edit,
        "menu-link-edit",
        &[("menu_parent", Some("main:"))],
        "Save",
    )
    .await;

    // The views link: ViewsMenuLinkForm.
    let views_edit = "/admin/structure/menu/link/views_view:views.promoted_content.page_1/edit";
    let page = send(&live, "GET", views_edit, &admin, None).await;
    assert_eq!(page.status, 200, "{:?}", page.not_implemented);
    assert!(
        page.body
            .contains("This link is provided by the Views module.")
    );
    let value = option(&page.body, "RMove parent");
    submit(
        &live,
        &admin,
        views_edit,
        "menu-link-edit",
        &[
            ("title", Some("RMove Promoted")),
            ("description", Some("RMove description")),
            ("weight", Some("3")),
            ("menu_parent", Some(&value)),
        ],
        "Save",
    )
    .await;
    let view = config(&conn, "views.view.promoted_content").await.unwrap();
    let menu = get(&view, "display/page_1/display_options/menu");
    // The keys in the order of the mapping's schema (PHP's config save;
    // `enabled` was not stored before).
    assert_eq!(
        keys(menu),
        [
            "type",
            "title",
            "description",
            "weight",
            "enabled",
            "expanded",
            "menu_name",
            "parent",
            "context"
        ]
    );
    let menu = menu.unwrap();
    assert_eq!(text(get(menu, "title")), "RMove Promoted");
    assert_eq!(text(get(menu, "weight")), "3");
    assert_eq!(text(get(menu, "enabled")), "1");
    assert!(text(get(menu, "parent")).starts_with("menu_link_content:"));
    let rows = tree(&conn).await;
    let views = row(&rows, "views_view:views.promoted_content.page_1");
    assert_eq!((views.2.as_str(), views.3), (parent, 2));

    // Delete "RMove child": the grandchild goes to Home (tree and entity).
    let child_id = conn
        .fetch_field(
            "SELECT [id] FROM {menu_link_content_data} WHERE [title] = 'RMove child'",
            &rupal_database::Args::new(),
        )
        .await
        .unwrap()
        .and_then(|v| v.as_i64())
        .unwrap();
    let before = cachetags(&conn).await;
    submit(
        &live,
        &admin,
        &format!("/admin/structure/menu/item/{child_id}/delete"),
        "menu-link-content-menu-link-content-delete-form",
        &[],
        "Delete",
    )
    .await;
    // PHP's deltas (move.py `delete_child`): each tag once, though the tree
    // save of the grandchild, the row delete, the entity delete and the
    // grandchild's entity save invalidate some of them several times.
    let delta = grown(&before, &cachetags(&conn).await);
    for tag in [
        "config:system.menu.main",
        "menu_link_content_list",
        "menu_link_content_list:menu_link_content",
        &format!("menu_link_content:{child_id}"),
    ] {
        assert_eq!(delta.get(tag), Some(&1), "{tag}: {delta:?}");
    }
    let rows = tree(&conn).await;
    assert_eq!(row(&rows, grandchild).2, home);
    assert_eq!(row(&rows, grandchild).3, 2);
    assert_eq!(row(&rows, grandchild).4, path(&[home, grandchild]));
    assert_eq!(row(&rows, home).5, 1);
    let entity_parent = conn
        .fetch_field(
            "SELECT [parent] FROM {menu_link_content_data} WHERE [title] = 'RMove grandchild'",
            &rupal_database::Args::new(),
        )
        .await
        .unwrap()
        .and_then(|v| v.to_php_string())
        .unwrap();
    assert_eq!(entity_parent, home);

    // The menu form's reorder of a static link:
    // MenuLinkDefault::updateLink(): the override and the tree row.
    submit(
        &live,
        &admin,
        "/admin/structure/menu/manage/main",
        "menu-edit-form",
        &[
            (
                "links[menu_plugin_id:standard.front_page][weight]",
                Some("7"),
            ),
            (
                "links[menu_plugin_id:views_view:views.promoted_content.page_1][weight]",
                Some("4"),
            ),
        ],
        "Save",
    )
    .await;
    // ViewsMenuLink::updateLink(): the changed key into the view's menu.
    let view = config(&conn, "views.view.promoted_content").await.unwrap();
    assert_eq!(
        text(get(&view, "display/page_1/display_options/menu/weight")),
        "4"
    );
    assert_eq!(
        count(
            &conn,
            "SELECT [weight] FROM {menu_tree} WHERE [id] = 'views_view:views.promoted_content.page_1'"
        )
        .await,
        4
    );
    let overrides = config(&conn, "core.menu.static_menu_link_overrides")
        .await
        .unwrap();
    assert_eq!(
        text(get(&overrides, "definitions/standard__front_page/weight")),
        "7"
    );
    assert_eq!(
        keys(get(&overrides, "definitions/standard__front_page")),
        ["menu_name", "parent", "weight", "expanded", "enabled"]
    );
    assert_eq!(
        count(
            &conn,
            "SELECT [weight] FROM {menu_tree} WHERE [id] = 'standard.front_page'"
        )
        .await,
        7
    );

    // A menu with links: deleteLinksInMenu() deletes them with the menu.
    submit(
        &live,
        &admin,
        "/admin/structure/menu/add",
        "menu-add-form",
        &[
            ("label", Some("RMove menu")),
            ("id", Some("rmove-menu")),
            ("description", Some("")),
        ],
        "Save",
    )
    .await;
    let add = "/admin/structure/menu/manage/rmove-menu/add";
    for (title, parent) in [
        ("RMove M parent", None),
        ("RMove M child", Some("RMove M parent")),
    ] {
        let page = send(&live, "GET", add, &admin, None).await;
        let value = parent.map_or_else(|| "rmove-menu:".to_owned(), |p| option(&page.body, p));
        submit(
            &live,
            &admin,
            add,
            form,
            &[
                ("title[0][value]", Some(title)),
                ("link[0][uri]", Some("/node")),
                ("menu_parent", Some(&value)),
            ],
            "Save",
        )
        .await;
    }
    let page = send(
        &live,
        "GET",
        "/admin/structure/menu/manage/rmove-menu/delete",
        &admin,
        None,
    )
    .await;
    assert!(page.body.contains("There are currently 2 menu links in"));
    // A block of the menu (its config dependency) and a content type that
    // offers the menu: the delete removes both.
    let storage = rupal_config::DatabaseStorage::cached(&conn);
    let block = Value::Array({
        let mut b = PhpArray::new();
        b.insert("uuid", Value::str("0d6c6a52-6b1b-4e64-9d5c-000000000041"));
        b.insert("langcode", Value::str("en"));
        b.insert("status", Value::Bool(true));
        let mut deps = PhpArray::new();
        let mut config = PhpArray::new();
        config.push(Value::str("system.menu.rmove-menu"));
        deps.insert("config", Value::Array(config));
        b.insert("dependencies", Value::Array(deps));
        b.insert("id", Value::str("rmove_menu_block"));
        b.insert("theme", Value::str("rupal_front"));
        b.insert("region", Value::str("footer"));
        b.insert("weight", Value::Int(0));
        b.insert("provider", Value::Null);
        b.insert("plugin", Value::str("system_menu_block:rmove-menu"));
        let mut settings = PhpArray::new();
        settings.insert("id", Value::str("system_menu_block:rmove-menu"));
        settings.insert("label", Value::str("RMove menu"));
        settings.insert("label_display", Value::str("visible"));
        settings.insert("provider", Value::str("system"));
        settings.insert("level", Value::Int(1));
        settings.insert("depth", Value::Int(0));
        settings.insert("expand_all_items", Value::Bool(false));
        b.insert("settings", Value::Array(settings));
        b.insert("visibility", Value::Array(PhpArray::new()));
        b
    });
    storage
        .write("", "block.block.rmove_menu_block", &block)
        .await
        .unwrap();
    let mut page_type = config(&conn, "node.type.page").await.unwrap();
    let article_before = config(&conn, "node.type.article").await.unwrap();
    {
        let Value::Array(t) = &mut page_type else {
            panic!("node.type.page")
        };
        let mut menu_ui = PhpArray::new();
        let mut menus = PhpArray::new();
        menus.push(Value::str("rmove-menu"));
        menus.push(Value::str("main"));
        menu_ui.insert("available_menus", Value::Array(menus));
        menu_ui.insert("parent", Value::str("rmove-menu:"));
        let mut third = PhpArray::new();
        third.insert("menu_ui", Value::Array(menu_ui));
        t.insert("third_party_settings", Value::Array(third));
    }
    storage
        .write("", "node.type.page", &page_type)
        .await
        .unwrap();
    let before = cachetags(&conn).await;
    submit(
        &live,
        &admin,
        "/admin/structure/menu/manage/rmove-menu/delete",
        "menu-delete-form",
        &[],
        "Delete",
    )
    .await;
    let delta = grown(&before, &cachetags(&conn).await);
    for tag in [
        "config:system.menu.rmove-menu",
        "menu_link_content_list",
        "config:menu_list",
    ] {
        assert_eq!(delta.get(tag), Some(&1), "{tag}: {delta:?}");
    }
    assert_eq!(
        count(
            &conn,
            "SELECT COUNT(*) FROM {menu_tree} WHERE [menu_name] = 'rmove-menu'"
        )
        .await,
        0
    );
    assert_eq!(
        count(
            &conn,
            "SELECT COUNT(*) FROM {menu_link_content_data} WHERE [title] LIKE 'RMove M%'"
        )
        .await,
        0
    );
    assert!(config(&conn, "system.menu.rmove-menu").await.is_none());
    // ConfigEntityBase::preDelete(): the menu's block is deleted.
    assert!(
        config(&conn, "block.block.rmove_menu_block")
            .await
            .is_none()
    );
    assert_eq!(delta.get("config:block_list"), Some(&1), "{delta:?}");
    // MenuUiHooks::menuDelete(): `unset()` keeps the key of `main`, the
    // parent in the menu becomes ''; the article type is unchanged.
    let page_type = config(&conn, "node.type.page").await.unwrap();
    assert_eq!(
        keys(get(
            &page_type,
            "third_party_settings/menu_ui/available_menus"
        )),
        vec!["1".to_owned()]
    );
    assert_eq!(
        text(get(
            &page_type,
            "third_party_settings/menu_ui/available_menus/1"
        )),
        "main"
    );
    assert_eq!(
        text(get(&page_type, "third_party_settings/menu_ui/parent")),
        ""
    );
    assert_eq!(
        config(&conn, "node.type.article").await.unwrap(),
        article_before
    );

    // A node (a basic page: Rupal's article has a required category) whose
    // menu link has a child: entityPredelete() deletes the
    // link, its preDelete() gives the child the link's parent.
    let location = submit(
        &live,
        &admin,
        "/node/add/page",
        "node-page-form",
        &[
            ("title[0][value]", Some("RMove node")),
            ("status[value]", Some("1")),
        ],
        "Save",
    )
    .await;
    let nid = count(
        &conn,
        "SELECT [nid] FROM {node_field_data} WHERE [title] = 'RMove node'",
    )
    .await;
    assert!(nid > 0, "{location}");
    let add = "/admin/structure/menu/manage/main/add";
    for (title, parent, uri) in [
        ("RMove node link", None, format!("/node/{nid}")),
        (
            "RMove node child",
            Some("RMove node link"),
            "/node".to_owned(),
        ),
    ] {
        let page = send(&live, "GET", add, &admin, None).await;
        let value = parent.map_or_else(|| "main:".to_owned(), |p| option(&page.body, p));
        submit(
            &live,
            &admin,
            add,
            form,
            &[
                ("title[0][value]", Some(title)),
                ("link[0][uri]", Some(&uri)),
                ("menu_parent", Some(&value)),
            ],
            "Save",
        )
        .await;
    }
    let node_child = "menu_link_content:RMove node child";
    assert_eq!(row(&tree(&conn).await, node_child).3, 2);
    submit(
        &live,
        &admin,
        &format!("/node/{nid}/delete"),
        "node-page-delete-form",
        &[],
        "Delete",
    )
    .await;
    let rows = tree(&conn).await;
    assert!(
        !rows
            .iter()
            .any(|r| r.0 == "menu_link_content:RMove node link")
    );
    assert_eq!(row(&rows, node_child).2, "");
    assert_eq!(row(&rows, node_child).3, 1);
    assert_eq!(row(&rows, node_child).4, path(&[node_child]));
    let entity_parent = conn
        .fetch_field(
            "SELECT [parent] FROM {menu_link_content_data} WHERE [title] = 'RMove node child'",
            &rupal_database::Args::new(),
        )
        .await
        .unwrap()
        .and_then(|v| v.to_php_string())
        .unwrap_or_default();
    assert_eq!(entity_parent, "");

    // help.page.menu_ui.
    let help = send(&live, "GET", "/admin/help/menu_ui", &admin, None).await;
    assert_eq!(help.status, 200, "{:?}", help.not_implemented);
    assert!(help.body.contains("Managing menus"));
    assert!(help.body.contains("Displaying menus"));
    assert!(
        !help
            .body
            .contains("online documentation for the Menu UI module")
    );
    let _ = std::fs::remove_dir_all(&dir);
}
