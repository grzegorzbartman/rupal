//! The node form's "Menu settings" (menu_ui `formNodeFormSubmit()`,
//! `MenuUiUtility::menuUiNodeSave()`, menu_link_content's
//! `entityPredelete()`).
//!
//! The test installs `standard` into a new SQLite site, serves it in process
//! and runs the steps of `parity/journeys/menu-ui-node/journey.py` on a basic
//! page: add with "Provide a menu link" checked, edit the link (title,
//! weight, parent "Home"), uncheck (the link is deleted), check again with an
//! empty title (the node title), delete the node (the link is deleted).
//! After each step the rows of the node's links (`menu_link_content`,
//! `menu_link_content_data`, `menu_link_content_revision`,
//! `menu_link_content_field_revision`) and their `menu_tree` rows must equal
//! PHP's rows of the same journey (`tests/fixtures/node_menu_link/php.json`,
//! Drupal 12.0.0-rc1 on a scratch site) with IDs, UUIDs, mlids, the node ID
//! and timestamps masked. `RUPAL_MENU_UI_DUMP=<file>` writes Rupal's raw
//! rows in the journey's format.
//!
//! Needs no Drupal file (the extension definitions are Rust).

// Integration test helpers may unwrap and panic.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use axum::body::Body;
use axum::http::{Request, header};
use rupal_database::{Connection, ConnectionOptions, Value as DbValue};
use serde_json::{Map, Value as Json, json};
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

const TABLES: [&str; 4] = [
    "menu_link_content",
    "menu_link_content_data",
    "menu_link_content_revision",
    "menu_link_content_field_revision",
];

/// Installs `standard` with Rupal's defaults into a new SQLite site.
fn install() -> PathBuf {
    let dir = std::env::temp_dir().join(format!("rupal-menu-ui-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    for d in ["files", "private", "tmp"] {
        std::fs::create_dir_all(dir.join(d)).unwrap();
    }
    std::fs::write(
        dir.join("settings.toml"),
        format!(
            "hash_salt = \"rupal-menu-ui-test-salt-0123456789abcdef\"\n\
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
    location: Option<String>,
    cookies: Vec<String>,
    body: String,
}

async fn request(
    app: &axum::Router,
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
    let r = app.clone().oneshot(req.body(body).unwrap()).await.unwrap();
    let status = r.status().as_u16();
    let location = r
        .headers()
        .get(header::LOCATION)
        .map(|v| v.to_str().unwrap().to_owned());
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
        location,
        cookies,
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
fn input_value(html: &str, name: &str) -> Option<String> {
    let re = regex::Regex::new(r"<input[^>]*>").unwrap();
    let attr = |tag: &str, a: &str| {
        regex::Regex::new(&format!(r#"\s{a}="([^"]*)""#))
            .unwrap()
            .captures(tag)
            .map(|c| c[1].replace("&amp;", "&"))
    };
    re.find_iter(html)
        .map(|m| m.as_str())
        .find(|tag| attr(tag, "name").as_deref() == Some(name))
        .map(|tag| attr(tag, "value").unwrap_or_default())
}

/// Whether the `<input>` named `name` is checked.
fn checked(html: &str, name: &str) -> bool {
    regex::Regex::new(r"<input[^>]*>")
        .unwrap()
        .find_iter(html)
        .map(|m| m.as_str())
        .find(|tag| tag.contains(&format!("name=\"{name}\"")))
        .is_some_and(|tag| tag.contains("checked"))
}

/// The value of the selected `<option>` of the `<select>` named `name`.
fn selected(html: &str, name: &str) -> Option<String> {
    let start = html.find(&format!("name=\"{name}\""))?;
    let rest = &html[start..];
    let end = rest.find("</select>")?;
    regex::Regex::new(r#"<option[^>]*value="([^"]*)"[^>]*selected"#)
        .unwrap()
        .captures(&rest[..end])
        .map(|c| c[1].to_owned())
}

/// Posts the node form on `path` (GET first for its tokens) and returns the
/// redirect.
async fn submit(
    app: &axum::Router,
    cookie: &str,
    path: &str,
    fields: &[(&str, &str)],
    op: &str,
) -> (String, String) {
    let page = request(app, "GET", path, cookie, None).await;
    assert_eq!(page.status, 200, "GET {path}");
    let mut post: Vec<(String, String)> = Vec::new();
    for name in ["form_build_id", "form_token", "form_id", "changed"] {
        if let Some(v) = input_value(&page.body, name) {
            post.push((name.to_owned(), v));
        }
    }
    for (k, v) in fields {
        post.push(((*k).to_owned(), (*v).to_owned()));
    }
    post.push(("op".into(), op.into()));
    let r = request(app, "POST", path, cookie, Some(&post)).await;
    let errors: Vec<&str> = r
        .body
        .split("message--error")
        .skip(1)
        .map(|s| &s[..s.len().min(400)])
        .collect();
    assert_eq!(r.status, 303, "POST {path} did not redirect: {errors:?}");
    (r.location.unwrap_or_default(), page.body)
}

/// One row of a table as the journey writes it (`None` for NULL, strings).
async fn table(conn: &Connection, table: &str, column: &str, value: &str) -> Vec<Json> {
    conn.fetch_all(
        &format!("SELECT * FROM {{{table}}} WHERE [{column}] = :v ORDER BY 1"),
        &rupal_database::args![":v" => value.to_owned()],
    )
    .await
    .unwrap()
    .iter()
    .map(|r| {
        let mut o = Map::new();
        for (k, v) in r.columns() {
            let v = match v {
                DbValue::Null => Json::Null,
                v => Json::String(v.to_php_string().unwrap_or_default()),
            };
            o.insert(k.to_owned(), v);
        }
        Json::Object(o)
    })
    .collect()
}

/// The rows of the node's links after a step (the journey's `rows()`).
async fn rows(conn: &Connection, nid: i64) -> Json {
    let ids: Vec<String> = conn
        .fetch_all(
            "SELECT [id] FROM {menu_link_content_data} WHERE [link__uri] = :a OR [link__uri] = :b ORDER BY [id]",
            &rupal_database::args![
                ":a" => format!("entity:node/{nid}"),
                ":b" => format!("internal:/node/{nid}/latest"),
            ],
        )
        .await
        .unwrap()
        .iter()
        .map(|r| r.get("id").and_then(DbValue::to_php_string).unwrap())
        .collect();
    let mut links = Map::new();
    for id in ids {
        let mut t = Map::new();
        for name in TABLES {
            t.insert(
                name.to_owned(),
                Json::Array(table(conn, name, "id", &id).await),
            );
        }
        links.insert(id, Json::Object(t));
    }
    let tree = table(conn, "menu_tree", "route_param_key", &format!("node={nid}")).await;
    let mut mlids = Map::new();
    for r in &tree {
        for i in 1..=9 {
            let p = r[format!("p{i}")].as_str().unwrap_or("0").to_owned();
            if let Some(row) = table(conn, "menu_tree", "mlid", &p).await.first() {
                mlids.insert(p, row["id"].clone());
            }
        }
    }
    json!({"links": links, "menu_tree": tree, "mlids": mlids})
}

/// Masks what differs between two sites: IDs, UUIDs, mlids, the node ID,
/// timestamps; the tree's parents `p1`..`p9` become plugin IDs.
fn normalize(step: &Json, nid: &str) -> Json {
    let uuid = regex::Regex::new(r"menu_link_content:[0-9a-f-]{36}").unwrap();
    let entity_id = regex::Regex::new(r#""entity_id";s:\d+:"\d+""#).unwrap();
    let node = |s: &str| {
        s.replace(&format!("node/{nid}"), "node/NID")
            .replace(&format!("node={nid}"), "node=NID")
            .replace(&format!("s:{}:\"{nid}\"", nid.len()), "s:N:\"NID\"")
    };
    let mut links = Vec::new();
    for (_, tables) in step["links"].as_object().unwrap() {
        let mut t = Map::new();
        for (name, rows) in tables.as_object().unwrap() {
            let rows: Vec<Json> = rows
                .as_array()
                .unwrap()
                .iter()
                .map(|r| {
                    let mut o = Map::new();
                    for (k, v) in r.as_object().unwrap() {
                        let v = match k.as_str() {
                            "id" | "revision_id" | "uuid" | "changed" | "revision_created" => {
                                json!("*")
                            }
                            _ => v.as_str().map_or(Json::Null, |s| json!(node(s))),
                        };
                        o.insert(k.clone(), v);
                    }
                    Json::Object(o)
                })
                .collect();
            t.insert(name.clone(), Json::Array(rows));
        }
        links.push(Json::Object(t));
    }
    let mlids = &step["mlids"];
    let tree: Vec<Json> = step["menu_tree"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| {
            let mut o = Map::new();
            for (k, v) in r.as_object().unwrap() {
                let s = v.as_str();
                let v = match k.as_str() {
                    "mlid" => json!("*"),
                    p if p.starts_with('p') && p.len() == 2 => {
                        let m = s.unwrap_or("0");
                        mlids[m].as_str().map_or(json!(m), |id| {
                            json!(uuid.replace_all(id, "menu_link_content:UUID"))
                        })
                    }
                    "metadata" => json!(entity_id.replace_all(s.unwrap_or(""), "\"entity_id\";ID")),
                    _ => s.map_or(Json::Null, |s| {
                        json!(node(&uuid.replace_all(s, "menu_link_content:UUID")))
                    }),
                };
                o.insert(k.clone(), v);
            }
            Json::Object(o)
        })
        .collect();
    sorted(&json!({"links": links, "menu_tree": tree}))
}

/// The value with the keys of every object in order (serde_json keeps the
/// insertion order in this workspace).
fn sorted(v: &Json) -> Json {
    match v {
        Json::Object(o) => {
            let mut keys: Vec<&String> = o.keys().collect();
            keys.sort();
            Json::Object(
                keys.into_iter()
                    .map(|k| (k.clone(), sorted(&o[k])))
                    .collect(),
            )
        }
        Json::Array(a) => Json::Array(a.iter().map(sorted).collect()),
        v => v.clone(),
    }
}

#[tokio::test]
async fn node_form_menu_settings_save_like_php() {
    let dir = install();
    let (app, conn) = boot(&dir).await;
    let login = request(&app, "GET", "/_rupal/debug/login?name=admin", "", None).await;
    assert_eq!(login.status, 200, "{}", login.body);
    let cookie = login.cookies.first().unwrap().clone();
    let mut steps: Vec<(String, Json)> = Vec::new();

    // 1. Add a page with a menu link.
    let (loc, page) = submit(
        &app,
        &cookie,
        "/node/add/page",
        &[
            ("title[0][value]", "MUI node"),
            ("status[value]", "1"),
            ("menu[enabled]", "1"),
            ("menu[title]", "MUI link"),
            ("menu[description]", "MUI description"),
            ("menu[menu_parent]", "main:"),
            ("menu[weight]", "3"),
        ],
        "Save",
    )
    .await;
    assert!(!checked(&page, "menu[enabled]"), "a new node has no link");
    assert_eq!(
        selected(&page, "menu[menu_parent]").as_deref(),
        Some("main:")
    );
    let nid: i64 = loc.rsplit('/').next().unwrap().parse().unwrap();
    steps.push(("add".into(), rows(&conn, nid).await));
    let edit = format!("/node/{nid}/edit");

    // 2. The edit form shows the link; change title, weight and parent.
    let (_, page) = submit(
        &app,
        &cookie,
        &edit,
        &[
            ("title[0][value]", "MUI node"),
            ("status[value]", "1"),
            ("menu[enabled]", "1"),
            ("menu[title]", "MUI link edited"),
            ("menu[description]", "MUI description"),
            ("menu[menu_parent]", "main:standard.front_page"),
            ("menu[weight]", "-2"),
        ],
        "Save",
    )
    .await;
    assert!(
        checked(&page, "menu[enabled]"),
        "the edit form shows the link"
    );
    assert_eq!(
        input_value(&page, "menu[title]").as_deref(),
        Some("MUI link")
    );
    assert_eq!(
        input_value(&page, "menu[description]").as_deref(),
        Some("MUI description")
    );
    assert_eq!(input_value(&page, "menu[weight]").as_deref(), Some("3"));
    assert_eq!(
        selected(&page, "menu[menu_parent]").as_deref(),
        Some("main:")
    );
    steps.push(("edit".into(), rows(&conn, nid).await));

    // 3. Unchecked: the link is deleted.
    let (_, page) = submit(
        &app,
        &cookie,
        &edit,
        &[
            ("title[0][value]", "MUI node"),
            ("status[value]", "1"),
            ("menu[title]", "MUI link edited"),
            ("menu[description]", "MUI description"),
            ("menu[menu_parent]", "main:standard.front_page"),
            ("menu[weight]", "-2"),
        ],
        "Save",
    )
    .await;
    assert_eq!(
        selected(&page, "menu[menu_parent]").as_deref(),
        Some("main:standard.front_page")
    );
    assert!(
        !page.contains("MUI link edited</option>"),
        "the node's own link is no parent option"
    );
    steps.push(("off".into(), rows(&conn, nid).await));

    // 4. Checked again with an empty title: the node title.
    submit(
        &app,
        &cookie,
        &edit,
        &[
            ("title[0][value]", "MUI node"),
            ("status[value]", "1"),
            ("menu[enabled]", "1"),
            ("menu[title]", ""),
            ("menu[description]", ""),
            ("menu[menu_parent]", "main:"),
            ("menu[weight]", "0"),
        ],
        "Save",
    )
    .await;
    steps.push(("on".into(), rows(&conn, nid).await));

    // 5. The node is deleted with its link.
    submit(&app, &cookie, &format!("/node/{nid}/delete"), &[], "Delete").await;
    steps.push(("node_delete".into(), rows(&conn, nid).await));

    request(&app, "GET", "/_rupal/debug/logout", &cookie, None).await;
    if let Ok(out) = std::env::var("RUPAL_MENU_UI_DUMP") {
        let steps: Vec<Json> = steps.iter().map(|(n, s)| json!([n, s])).collect();
        std::fs::write(
            out,
            serde_json::to_string_pretty(&json!({"nid": nid, "steps": steps})).unwrap(),
        )
        .unwrap();
    }

    let php: Json = serde_json::from_str(
        &std::fs::read_to_string(
            Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/node_menu_link/php.json"),
        )
        .unwrap(),
    )
    .unwrap();
    let php_nid = php["nid"].to_string();
    let php_steps = php["steps"].as_array().unwrap();
    assert_eq!(php_steps.len(), steps.len());
    let mut equal = 0;
    for ((name, rupal), php) in steps.iter().zip(php_steps) {
        assert_eq!(php[0].as_str(), Some(name.as_str()));
        let expected = normalize(&php[1], &php_nid);
        let actual = normalize(rupal, &nid.to_string());
        assert_eq!(
            serde_json::to_string_pretty(&actual).unwrap(),
            serde_json::to_string_pretty(&expected).unwrap(),
            "step {name}: Rupal's rows differ from PHP's"
        );
        equal += 1;
    }
    assert_eq!(equal, 5);
    drop(app);
    drop(conn);
    let _ = std::fs::remove_dir_all(&dir);
}
