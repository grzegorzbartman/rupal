//! The content translation metadata fields that entity saves write on
//! Rupal's demo site: a site installed by
//! Rupal has no `entity.definitions.installed` rows, so the
//! installed metadata fields are the `content_translation_*` columns of the
//! data table. The steps of `parity/content_translation/metadata_journey.py`
//! (node add, edit, Spanish translation, "Flag other translations as
//! outdated", term add and edit, media edit) through the forms; the rows
//! after each step equal PHP's (`fixtures/ct_metadata/demo_umami_php.json`,
//! the journey on a PHP `demo_umami` scratch site, same masks).
//!
//! Needs no Drupal file (the extension definitions are Rust).

// Integration test helpers may unwrap and panic.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use axum::body::Body;
use axum::http::{Request, header};
use rupal_database::{Connection, ConnectionOptions};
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
    rupal_module_demo_umami,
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

/// Installs `demo_umami` (Rupal's demo content) into a new SQLite site.
fn install() -> PathBuf {
    let dir = std::env::temp_dir().join(format!("rupal-ct-metadata-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    for d in ["files", "private", "tmp"] {
        std::fs::create_dir_all(dir.join(d)).unwrap();
    }
    std::fs::write(
        dir.join("settings.toml"),
        format!(
            "hash_salt = \"rupal-ct-metadata-test-salt-0123456789\"\n\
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
        .args(["site:install", "demo_umami", "--account-pass", "admin"])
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

struct Response {
    status: u16,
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
    let not_implemented = header_text("x-rupal-not-implemented-reason");
    let cookie = header_text("set-cookie").map(|c| c.split(';').next().unwrap().to_owned());
    let body = axum::body::to_bytes(r.into_body(), usize::MAX)
        .await
        .unwrap();
    Response {
        status,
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

/// The hidden fields of a form (`form_build_id`, `form_token`, `form_id`).
fn hidden(html: &str) -> Vec<(String, String)> {
    let re =
        regex::Regex::new(r#"name="(form_build_id|form_token|form_id|confirm)" value="([^"]*)""#)
            .unwrap();
    re.captures_iter(html)
        .map(|c| (c[1].to_owned(), c[2].to_owned()))
        .collect()
}

fn unescape(s: &str) -> String {
    s.replace("&quot;", "\"")
        .replace("&#039;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&")
}

/// The successful controls of the page's forms, like a browser submit:
/// text and hidden inputs, checked boxes, textareas, the selected option.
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

/// The HTML of the form with the `id` attribute `id`.
fn form_html<'a>(html: &'a str, id: &str) -> &'a str {
    let start = html
        .find(&format!("id=\"{id}\""))
        .unwrap_or_else(|| panic!("no form {id}"));
    let end = html[start..]
        .find("</form>")
        .map_or(html.len(), |e| start + e);
    &html[start..end]
}

/// `metadata_journey.py`'s `dump()`: the rows of the journey's entities in
/// the data and revision data tables, with its masks.
async fn dump(conn: &Connection, ids: &[(&str, i64)]) -> serde_json::Value {
    let mut out = serde_json::Map::new();
    for (entity_type, id) in ids {
        let (data, revision, id_col, rev_col) = match *entity_type {
            "node" => ("node_field_data", "node_field_revision", "nid", "vid"),
            "taxonomy_term" => (
                "taxonomy_term_field_data",
                "taxonomy_term_field_revision",
                "tid",
                "revision_id",
            ),
            _ => ("media_field_data", "media_field_revision", "mid", "vid"),
        };
        for table in [data, revision] {
            let meta: Vec<String> = conn
                .fetch_all(
                    &format!("PRAGMA table_info({table})"),
                    &rupal_database::Args::new(),
                )
                .await
                .unwrap()
                .iter()
                .filter_map(|r| r.get("name").and_then(|v| v.as_str()).map(str::to_owned))
                .filter(|c| c.starts_with("content_translation_"))
                .collect();
            let mut cols: Vec<String> = [id_col, rev_col, "langcode", "default_langcode"]
                .iter()
                .map(|c| (*c).to_owned())
                .collect();
            cols.extend(meta);
            let rows = conn
                .fetch_all(
                    &format!(
                        "SELECT {} FROM {table} WHERE {id_col} = {id} ORDER BY {rev_col}, langcode",
                        cols.join(", ")
                    ),
                    &rupal_database::Args::new(),
                )
                .await
                .unwrap();
            let text = |r: &rupal_database::Row, c: &str| r.get(c).and_then(|v| v.to_php_string());
            let mut revs: Vec<i64> = rows
                .iter()
                .filter_map(|r| text(r, rev_col).and_then(|v| v.parse().ok()))
                .collect();
            revs.sort_unstable();
            revs.dedup();
            let list: Vec<serde_json::Value> = rows
                .iter()
                .map(|r| {
                    let mut o = serde_json::Map::new();
                    for c in &cols {
                        let v = match (c.as_str(), text(r, c)) {
                            (c, _) if c == id_col => format!("<{entity_type}>").into(),
                            (c, Some(v)) if c == rev_col => {
                                let n: i64 = v.parse().unwrap();
                                format!("<rev {}>", revs.iter().position(|x| *x == n).unwrap())
                                    .into()
                            }
                            ("content_translation_created", Some(_)) => "<time>".into(),
                            (_, Some(v)) => v.into(),
                            (_, None) => serde_json::Value::Null,
                        };
                        o.insert(c.clone(), v);
                    }
                    serde_json::Value::Object(o)
                })
                .collect();
            out.insert(table.to_owned(), serde_json::Value::Array(list));
        }
    }
    serde_json::Value::Object(out)
}

async fn number(conn: &Connection, sql: &str) -> i64 {
    conn.fetch_field(sql, &rupal_database::Args::new())
        .await
        .unwrap()
        .and_then(|v| v.to_php_string())
        .and_then(|v| v.parse().ok())
        .unwrap()
}

/// The control `name` is a disabled input (a browser does not submit it).
fn disabled(form: &str, name: &str) -> bool {
    regex::Regex::new(r"<input\b[^>]*>")
        .unwrap()
        .find_iter(form)
        .map(|m| m.as_str())
        .any(|tag| tag.contains(&format!("name=\"{name}\"")) && tag.contains(" disabled"))
}

/// Gets `path`, posts its form `form_id` with the successful controls and
/// `changes` (`metadata_journey.py`'s `submit()`); asserts the redirect.
async fn submit(
    live: &Arc<rupal_http::LiveSite>,
    cookie: &str,
    path: &str,
    form_id: &str,
    changes: &[(&str, &str)],
    op: &str,
) {
    let page = send(live, "GET", path, cookie, None).await;
    assert_eq!(page.status, 200, "GET {path}: {:?}", page.not_implemented);
    let form = form_html(&page.body, form_id);
    let mut fields: Vec<(String, String)> = all_fields(form)
        .into_iter()
        .filter(|(n, _)| !disabled(form, n))
        .collect();
    for (k, v) in hidden(form) {
        if !fields.iter().any(|(n, _)| *n == k) {
            fields.push((k, v));
        }
    }
    for (k, v) in changes {
        fields.retain(|(n, _)| n != k);
        fields.push(((*k).to_owned(), (*v).to_owned()));
    }
    fields.push(("op".to_owned(), op.to_owned()));
    let r = send(live, "POST", path, cookie, Some(&fields)).await;
    assert!(
        matches!(r.status, 302 | 303),
        "POST {path}: {} {:?}",
        r.status,
        r.not_implemented
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn metadata_columns_like_php() {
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
    // A Rupal-installed site: no installed definitions.
    let installed = number(
        &conn,
        "SELECT COUNT(*) FROM key_value WHERE collection = 'entity.definitions.installed'",
    )
    .await;
    assert_eq!(installed, 0);
    // The demo content: every translation in every metadata table has
    // PHP's defaults (PHP's demo_umami: source `und`, not outdated).
    for table in [
        "node_field_data",
        "node_field_revision",
        "media_field_data",
        "media_field_revision",
        "taxonomy_term_field_data",
        "taxonomy_term_field_revision",
        "block_content_field_data",
        "block_content_field_revision",
    ] {
        let all = number(&conn, &format!("SELECT COUNT(*) FROM {table}")).await;
        let filled = number(
            &conn,
            &format!(
                "SELECT COUNT(*) FROM {table} WHERE content_translation_source = 'und' \
                 AND content_translation_outdated = 0"
            ),
        )
        .await;
        assert!(all > 0, "{table}");
        assert_eq!(filled, all, "{table}");
    }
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
        .cookie
        .expect("admin session");

    let golden: serde_json::Value =
        serde_json::from_str(include_str!("fixtures/ct_metadata/demo_umami_php.json")).unwrap();
    let golden = golden["steps"].as_array().unwrap();
    let mut steps: Vec<(&str, serde_json::Value)> = Vec::new();
    let mut ids: Vec<(&str, i64)> = Vec::new();

    submit(
        &live,
        &admin,
        "/node/add/article",
        "node-article-form",
        &[
            ("title[0][value]", "Content translation metadata"),
            ("body[0][value]", "<p>English text.</p>"),
        ],
        "Save",
    )
    .await;
    let nid = number(&conn, "SELECT MAX(nid) FROM node_field_data").await;
    ids.push(("node", nid));
    steps.push(("node add", dump(&conn, &ids).await));
    submit(
        &live,
        &admin,
        &format!("/node/{nid}/edit"),
        "node-article-edit-form",
        &[("title[0][value]", "Content translation metadata edited")],
        "Save",
    )
    .await;
    steps.push(("node edit", dump(&conn, &ids).await));
    submit(
        &live,
        &admin,
        &format!("/es/node/{nid}/translations/add/en/es"),
        "node-article-form",
        &[
            ("title[0][value]", "Metadatos de traducción"),
            ("body[0][value]", "<p>Texto español.</p>"),
        ],
        "Save (this translation)",
    )
    .await;
    steps.push(("translation add", dump(&conn, &ids).await));
    // Articles are moderated on the demo: PHP offers no "Flag other
    // translations as outdated" and ignores the posted value.
    submit(
        &live,
        &admin,
        &format!("/node/{nid}/edit"),
        "node-article-edit-form",
        &[
            ("body[0][value]", "<p>Changed English text.</p>"),
            ("content_translation[retranslate]", "1"),
        ],
        "Save (this translation)",
    )
    .await;
    steps.push(("retranslate", dump(&conn, &ids).await));
    submit(
        &live,
        &admin,
        "/admin/structure/taxonomy/manage/tags/add",
        "taxonomy-term-tags-form",
        &[("name[0][value]", "Content translation metadata")],
        "Save",
    )
    .await;
    let tid = number(&conn, "SELECT MAX(tid) FROM taxonomy_term_field_data").await;
    ids.push(("taxonomy_term", tid));
    steps.push(("term add", dump(&conn, &ids).await));
    submit(
        &live,
        &admin,
        &format!("/taxonomy/term/{tid}/edit"),
        "taxonomy-term-tags-form",
        &[("name[0][value]", "Content translation metadata edited")],
        "Save",
    )
    .await;
    steps.push(("term edit", dump(&conn, &ids).await));
    let mid = number(
        &conn,
        "SELECT MIN(mid) FROM media_field_data WHERE bundle = 'image'",
    )
    .await;
    ids.push(("media", mid));
    submit(
        &live,
        &admin,
        &format!("/media/{mid}/edit"),
        "media-image-edit-form",
        &[],
        "Save",
    )
    .await;
    steps.push(("media edit", dump(&conn, &ids).await));

    assert_eq!(steps.len(), golden.len());
    for ((name, rows), php) in steps.iter().zip(golden) {
        assert_eq!(php[0].as_str(), Some(*name));
        assert_eq!(rows, &php[1], "step {name}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}
