//! Regression test of a data loss found by the screenshot journey of items added with "Add another item" were
//! dropped on Save. PHP restores the widget state (`items_count`) from the
//! cached form state; Rupal does not cache entity forms, so the node form
//! must build an element for each delta the browser posts back.
//!
//! The test installs `standard` (Rupal's article type: unlimited
//! `field_notes` with `string_textfield` and `field_tags` with
//! `entity_reference_autocomplete` and auto_create) into a new SQLite site,
//! serves it in process and saves articles after "Add another item" on the
//! three client paths: no JS (a normal submit), Drupal's AJAX
//! (`_wrapper_format=drupal_ajax`, JSON commands) and htmx (`HX-Request`,
//! HTML). Each Save must store deltas 0 and 1 of both fields. It also checks
//! the label match of `entity_autocomplete` (`matchEntityByTitle()`): a bare
//! "Rust" references the existing term, an unknown label is autocreated.
//!
//! Needs no Drupal file (the extension definitions are Rust).

// Integration test helpers may unwrap and panic.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use axum::body::Body;
use axum::http::{Request, header};
use rupal_database::{Connection, ConnectionOptions, Value as DbValue};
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

/// Installs `standard` with Rupal's defaults into a new SQLite site.
fn install() -> PathBuf {
    let dir = std::env::temp_dir().join(format!("rupal-add-more-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    for d in ["files", "private", "tmp"] {
        std::fs::create_dir_all(dir.join(d)).unwrap();
    }
    std::fs::write(
        dir.join("settings.toml"),
        format!(
            "hash_salt = \"rupal-add-more-test-salt-0123456789abcdef\"\n\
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
    headers: &[(&str, &str)],
) -> Response {
    let mut req = Request::builder()
        .method(method)
        .uri(uri)
        .header(header::HOST, "127.0.0.1");
    if !cookie.is_empty() {
        req = req.header(header::COOKIE, cookie);
    }
    for (k, v) in headers {
        req = req.header(*k, *v);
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

/// The `value` of the `<input>` named `name` in an HTML page (or in the
/// JSON-escaped HTML of an AJAX response).
fn input_value(html: &str, name: &str) -> Option<String> {
    let html = html
        .replace("\\u0022", "\"")
        .replace("\\u003C", "<")
        .replace("\\u003E", ">")
        .replace("\\u0027", "'")
        .replace("\\/", "/")
        .replace("\\\"", "\"");
    let re = regex::Regex::new(r"<input[^>]*>").unwrap();
    let attr = |tag: &str, a: &str| {
        regex::Regex::new(&format!(r#"\s{a}="([^"]*)""#))
            .unwrap()
            .captures(tag)
            .map(|c| c[1].to_owned())
    };
    re.find_iter(&html)
        .map(|m| m.as_str())
        .find(|tag| attr(tag, "name").as_deref() == Some(name))
        .map(|tag| attr(tag, "value").unwrap_or_default())
}

/// The fields every submission of the article add form posts.
fn base_fields(page: &str, title: &str) -> Vec<(String, String)> {
    let mut f = Vec::new();
    for name in ["form_build_id", "form_token", "form_id"] {
        let v = input_value(page, name).unwrap_or_else(|| panic!("no {name} in the form"));
        f.push((name.to_owned(), v));
    }
    f.push(("title[0][value]".into(), title.into()));
    f.push(("status[value]".into(), "1".into()));
    // The required "Category" of Rupal's article type.
    f.push(("field_category".into(), "guide".into()));
    f
}

fn with(mut fields: Vec<(String, String)>, more: &[(&str, &str)]) -> Vec<(String, String)> {
    for (k, v) in more {
        fields.push(((*k).to_owned(), (*v).to_owned()));
    }
    fields
}

/// Rows `(delta, value)` of a field table of a node.
async fn deltas(conn: &Connection, table: &str, column: &str, nid: i64) -> Vec<(i64, String)> {
    conn.fetch_all(
        &format!(
            "SELECT [delta], [{column}] FROM {{{table}}} WHERE [entity_id] = :nid ORDER BY [delta]"
        ),
        &rupal_database::args![":nid" => nid],
    )
    .await
    .unwrap()
    .iter()
    .map(|r| {
        (
            r.get("delta").and_then(DbValue::as_i64).unwrap(),
            r.get(column)
                .and_then(DbValue::to_php_string)
                .unwrap_or_default(),
        )
    })
    .collect()
}

async fn term_id(conn: &Connection, name: &str) -> Vec<String> {
    conn.fetch_all(
        "SELECT [tid] FROM {taxonomy_term_field_data} WHERE [name] = :n ORDER BY [tid]",
        &rupal_database::args![":n" => name.to_owned()],
    )
    .await
    .unwrap()
    .iter()
    .map(|r| r.get("tid").and_then(DbValue::to_php_string).unwrap())
    .collect()
}

/// Saves the article form and returns the new node ID.
async fn save(app: &axum::Router, cookie: &str, fields: Vec<(String, String)>) -> i64 {
    let fields = with(fields, &[("op", "Save")]);
    let r = request(app, "POST", "/node/add/article", cookie, Some(&fields), &[]).await;
    let errors: Vec<&str> = r
        .body
        .split("message--error")
        .skip(1)
        .map(|s| &s[..s.len().min(400)])
        .collect();
    assert_eq!(r.status, 303, "Save did not redirect: {errors:?}");
    let location = r.location.unwrap();
    location
        .rsplit('/')
        .next()
        .unwrap()
        .parse()
        .unwrap_or_else(|_| panic!("redirect to {location}"))
}

/// The three client paths of "Add another item".
#[derive(Debug, Clone, Copy)]
enum Client {
    NoJs,
    DrupalAjax,
    Htmx,
}

/// Clicks "Add another item" of `button` with `fields` posted; returns the
/// markup that shows the new item.
async fn add_more(
    app: &axum::Router,
    cookie: &str,
    client: Client,
    fields: &[(String, String)],
    button: &str,
) -> String {
    let mut fields = fields.to_vec();
    let (uri, headers): (&str, &[(&str, &str)]) = match client {
        Client::NoJs => {
            fields.push((button.to_owned(), "Add another item".to_owned()));
            ("/node/add/article", &[])
        }
        Client::DrupalAjax => (
            "/node/add/article?ajax_form=1&_wrapper_format=drupal_ajax",
            &[],
        ),
        Client::Htmx => (
            "/node/add/article?ajax_form=1&_wrapper_format=drupal_ajax",
            &[("HX-Request", "true")],
        ),
    };
    if !matches!(client, Client::NoJs) {
        fields.push(("_drupal_ajax".into(), "1".into()));
        fields.push(("_triggering_element_name".into(), button.to_owned()));
        fields.push((
            "_triggering_element_value".into(),
            "Add another item".into(),
        ));
    }
    let r = request(app, "POST", uri, cookie, Some(&fields), headers).await;
    assert_eq!(
        r.status,
        200,
        "{client:?} {button}: {}",
        &r.body[..r.body.len().min(600)]
    );
    r.body
}

#[tokio::test]
async fn items_added_with_add_another_item_are_saved() {
    let dir = install();
    let (app, conn) = boot(&dir).await;
    let login = request(&app, "GET", "/_rupal/debug/login?name=admin", "", None, &[]).await;
    assert_eq!(login.status, 200, "{}", login.body);
    let cookie = login.cookies.first().unwrap().clone();

    for (i, client) in [Client::NoJs, Client::DrupalAjax, Client::Htmx]
        .into_iter()
        .enumerate()
    {
        let page = request(&app, "GET", "/node/add/article", &cookie, None, &[]).await;
        assert_eq!(page.status, 200);
        assert!(input_value(&page.body, "field_notes[1][value]").is_none());
        let title = format!("Add more {client:?}");
        let tag2 = format!("Release {i}");
        let fields = with(
            base_fields(&page.body, &title),
            &[
                ("field_notes[0][value]", "First note"),
                ("field_tags[0][target_id]", "Rust"),
            ],
        );
        let shown = add_more(&app, &cookie, client, &fields, "field_notes_add_more").await;
        assert!(
            input_value(&shown, "field_notes[1][value]").is_some(),
            "{client:?}: no second note element"
        );
        let fields = with(fields, &[("field_notes[1][value]", "Second note")]);
        let shown = add_more(&app, &cookie, client, &fields, "field_tags_add_more").await;
        assert!(
            input_value(&shown, "field_tags[1][target_id]").is_some(),
            "{client:?}: no second tag element"
        );
        // The no-JS rebuild posts the rebuilt form (a new build ID).
        let fields = match client {
            Client::NoJs => with(
                base_fields(&shown, &title),
                &[
                    ("field_notes[0][value]", "First note"),
                    ("field_tags[0][target_id]", "Rust"),
                    ("field_notes[1][value]", "Second note"),
                ],
            ),
            _ => fields,
        };
        let fields = with(fields, &[("field_tags[1][target_id]", &tag2)]);
        let nid = save(&app, &cookie, fields).await;

        assert_eq!(
            deltas(&conn, "node__field_notes", "field_notes_value", nid).await,
            [(0, "First note".to_owned()), (1, "Second note".to_owned())],
            "{client:?}: notes of node {nid}"
        );
        // "Rust" is autocreated by the first save and matched by its label
        // (no "(id)") afterwards; "Release <i>" is new each time.
        let rust = term_id(&conn, "Rust").await;
        assert_eq!(rust.len(), 1, "{client:?}: terms named Rust: {rust:?}");
        let release = term_id(&conn, &tag2).await;
        assert_eq!(release.len(), 1, "{client:?}: terms named {tag2}");
        assert_eq!(
            deltas(&conn, "node__field_tags", "field_tags_target_id", nid).await,
            [(0, rust[0].clone()), (1, release[0].clone())],
            "{client:?}: tags of node {nid}"
        );
    }

    // Without "Add another item" a saved article keeps one note (the
    // form had one element): nothing changed for plain saves.
    let page = request(&app, "GET", "/node/add/article", &cookie, None, &[]).await;
    let fields = with(
        base_fields(&page.body, "One note"),
        &[
            ("field_notes[0][value]", "Only note"),
            ("field_tags[0][target_id]", "rust"),
        ],
    );
    let nid = save(&app, &cookie, fields).await;
    assert_eq!(
        deltas(&conn, "node__field_notes", "field_notes_value", nid).await,
        [(0, "Only note".to_owned())]
    );
    let rust = term_id(&conn, "Rust").await;
    assert_eq!(
        deltas(&conn, "node__field_tags", "field_tags_target_id", nid).await,
        [(0, rust[0].clone())],
        "a lower-case label matches the term"
    );

    request(&app, "GET", "/_rupal/debug/logout", &cookie, None, &[]).await;
    drop(app);
    drop(conn);
    let _ = std::fs::remove_dir_all(&dir);
}
