//! The Views UI options forms through
//! the router of a `standard` site (no JavaScript): the `bundle` and
//! `language` filters, the `node_bulk_form` field and a `boolean` filter
//! that is not exposed answer 200 (501 before), their Apply and the Save
//! store the values. The forms and the stored items against PHP are the
//! goldens of `modules/views_ui/tests/plugin_forms_golden.rs`.
//!
//! Needs no Drupal file.

// Integration test helpers may unwrap and panic.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use axum::body::Body;
use axum::http::{Request, header};
use rupal_database::{Connection, ConnectionOptions};
use rupal_php_compat::{PhpArray, Value};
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

/// Installs `standard` into a new SQLite site.
/// Installs `standard` into a new SQLite site.
fn install(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("rupal-vui-plugins-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    for d in ["files", "private", "tmp"] {
        std::fs::create_dir_all(dir.join(d)).unwrap();
    }
    std::fs::write(
        dir.join("settings.toml"),
        format!(
            "hash_salt = \"rupal-vui-plugins-test-salt-0123456789abcdef\"\n\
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
    location: String,
    body: String,
}

async fn request(
    live: &Arc<rupal_http::LiveSite>,
    uri: &str,
    cookie: &str,
    form: Option<&[(String, String)]>,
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
        cookie,
        location,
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

fn attr(tag: &str, name: &str) -> Option<String> {
    regex::Regex::new(&format!(r#"\s{name}="([^"]*)""#))
        .unwrap()
        .captures(tag)
        .map(|c| c[1].to_owned())
}

/// The `value` of the `<input>` named `name`.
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
    attr(&tag, "value").unwrap_or_default()
}

/// The `name` of the submit button whose value is `value`.
fn button_name(html: &str, value: &str) -> String {
    regex::Regex::new(r"<input[^>]*>")
        .unwrap()
        .find_iter(html)
        .map(|m| m.as_str())
        .find(|tag| {
            attr(tag, "type").as_deref() == Some("submit")
                && attr(tag, "value").as_deref() == Some(value)
        })
        .and_then(|tag| attr(tag, "name"))
        .unwrap_or_else(|| panic!("no button {value}"))
}

/// The HTML of the `<form>` whose id starts with `id`.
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

/// Submits the form `id` of `uri` with the button `button` and `values`.
async fn submit(
    live: &Arc<rupal_http::LiveSite>,
    uri: &str,
    cookie: &str,
    id: &str,
    button: &str,
    values: &[(&str, &str)],
) -> Response {
    let page = request(live, uri, cookie, None).await;
    assert_eq!(page.status, 200, "{uri}: {}", page.body);
    let form = form_html(&page.body, id);
    let mut fields: Vec<(String, String)> = ["form_build_id", "form_token", "form_id"]
        .into_iter()
        .map(|n| (n.to_owned(), input_value(form, n)))
        .collect();
    fields.push((button_name(form, button), button.to_owned()));
    fields.extend(
        values
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned())),
    );
    request(live, uri, cookie, Some(&fields)).await
}

fn display_option<'a>(view: &'a Value, display: &str, option: &str) -> Option<&'a Value> {
    view.as_array()?
        .get("display")?
        .as_array()?
        .get(display)?
        .as_array()?
        .get("display_options")?
        .as_array()?
        .get(option)
}

/// The server's workers have 16 MiB stacks.
#[test]
fn plugin_options_forms() {
    std::thread::Builder::new()
        .stack_size(16 * 1024 * 1024)
        .spawn(|| {
            tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap()
                .block_on(journey());
        })
        .unwrap()
        .join()
        .unwrap();
}

/// Applies the handler form of `uri` (its "Apply" or "Apply (all
/// displays)" button) with `values`.
async fn apply(
    live: &Arc<rupal_http::LiveSite>,
    uri: &str,
    cookie: &str,
    values: &[(&str, &str)],
) -> Response {
    let page = request(live, uri, cookie, None).await;
    assert_eq!(page.status, 200, "{uri}: {}", page.body);
    let form = form_html(&page.body, "views-ui-config-item-form");
    let button = ["Apply (all displays)", "Apply"]
        .into_iter()
        .find(|b| form.contains(&format!("value=\"{b}\"")))
        .unwrap_or_else(|| panic!("{uri}: no Apply button"));
    // A browser sends the first option of the "For" select (its
    // `#default_value` `defaults` is no option, like PHP's).
    let mut values = values.to_vec();
    if form.contains("name=\"override[dropdown]\"") {
        values.push(("override[dropdown]", "default"));
    }
    submit(
        live,
        uri,
        cookie,
        "views-ui-config-item-form",
        button,
        &values,
    )
    .await
}

fn handler<'a>(view: &'a Value, display: &str, plural: &str, id: &str) -> &'a PhpArray {
    display_option(view, display, plural)
        .and_then(Value::as_array)
        .and_then(|h| h.get(id))
        .and_then(Value::as_array)
        .unwrap_or_else(|| panic!("no {plural} {id} on {display}"))
}

async fn journey() {
    let dir = install("plugins");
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
    let login = request(&live, "/_rupal/debug/login?name=admin", "", None).await;
    let cookie = login.cookie.expect("a session cookie");
    let nojs = "/admin/structure/views/nojs/handler";

    // The exposed `bundle` filter of `content`: the content types, then
    // "Basic page" only and another identifier.
    let uri = format!("{nojs}/content/page_1/filter/type");
    let page = request(&live, &uri, &cookie, None).await;
    assert_eq!(page.status, 200, "type filter: {}", page.body);
    assert!(page.body.contains("Content types"), "the value title");
    assert!(page.body.contains("Limit list to selected items"));
    let applied = apply(
        &live,
        &uri,
        &cookie,
        &[
            ("options[operator]", "in"),
            ("options[value][page]", "page"),
            ("options[expose][label]", "Kind"),
            ("options[expose][identifier]", "kind"),
        ],
    )
    .await;
    assert!(
        matches!(applied.status, 302 | 303),
        "type filter apply: {}",
        applied.body
    );

    // The exposed `language` filter: its options form.
    let page = request(
        &live,
        &format!("{nojs}/content/page_1/filter/langcode"),
        &cookie,
        None,
    )
    .await;
    assert_eq!(page.status, 200, "langcode filter: {}", page.body);
    assert!(page.body.contains("Content language selected for page"));

    // The grouped `boolean` filter (`status`): still 501.
    let page = request(
        &live,
        &format!("{nojs}/content/page_1/filter/status"),
        &cookie,
        None,
    )
    .await;
    assert_eq!(page.status, 501, "grouped boolean filter");

    // The `node_bulk_form` field: only the "Delete content" action.
    let uri = format!("{nojs}/content/page_1/field/node_bulk_form");
    let page = request(&live, &uri, &cookie, None).await;
    assert_eq!(page.status, 200, "bulk form field: {}", page.body);
    assert!(page.body.contains("Delete content"), "the node actions");
    let applied = apply(
        &live,
        &uri,
        &cookie,
        &[
            ("options[action_title]", "Do"),
            ("options[include_exclude]", "include"),
            (
                "options[selected_actions][node_delete_action]",
                "node_delete_action",
            ),
        ],
    )
    .await;
    assert!(
        matches!(applied.status, 302 | 303),
        "bulk form apply: {}",
        applied.body
    );

    let edit = "/admin/structure/views/view/content";
    let saved = submit(&live, edit, &cookie, "view-edit-form", "Save", &[]).await;
    assert_eq!(saved.status, 303, "Save: {}", saved.body);
    let view = rupal_config::DatabaseStorage::new(&conn)
        .read("", "views.view.content")
        .await
        .unwrap()
        .unwrap();
    let filter = handler(&view, "default", "filters", "type");
    let value = filter.get("value").and_then(Value::as_array).unwrap();
    assert_eq!(value.len(), 1, "{value:?}");
    assert_eq!(value.get("page").and_then(Value::as_str), Some("page"));
    let expose = filter.get("expose").and_then(Value::as_array).unwrap();
    assert_eq!(
        expose.get("identifier").and_then(Value::as_str),
        Some("kind")
    );
    let field = handler(&view, "default", "fields", "node_bulk_form");
    assert_eq!(
        field.get("action_title").and_then(Value::as_str),
        Some("Do")
    );
    assert_eq!(
        field.get("include_exclude").and_then(Value::as_str),
        Some("include")
    );
    let selected = field
        .get("selected_actions")
        .and_then(Value::as_array)
        .unwrap();
    assert_eq!(selected.len(), 1);
    assert_eq!(
        selected.get(0).and_then(Value::as_str),
        Some("node_delete_action")
    );

    // A `boolean` filter that is not exposed: `promoted_content`'s promote.
    let uri = format!("{nojs}/promoted_content/page_1/filter/promote");
    let page = request(&live, &uri, &cookie, None).await;
    assert_eq!(page.status, 200, "promote filter: {}", page.body);
    assert!(page.body.contains("Promoted status"), "the value title");
    let applied = apply(
        &live,
        &uri,
        &cookie,
        &[("options[operator]", "="), ("options[value]", "0")],
    )
    .await;
    assert!(
        matches!(applied.status, 302 | 303),
        "promote apply: {}",
        applied.body
    );
    assert!(
        applied.location.ends_with("/promoted_content/edit/page_1"),
        "{}",
        applied.location
    );
    let saved = submit(
        &live,
        "/admin/structure/views/view/promoted_content",
        &cookie,
        "view-edit-form",
        "Save",
        &[],
    )
    .await;
    assert_eq!(saved.status, 303, "Save promoted_content: {}", saved.body);
    let view = rupal_config::DatabaseStorage::new(&conn)
        .read("", "views.view.promoted_content")
        .await
        .unwrap()
        .unwrap();
    let filter = handler(&view, "default", "filters", "promote");
    assert!(
        matches!(filter.get("value"), Some(Value::String(s)) if s.as_slice() == b"0"),
        "{:?}",
        filter.get("value")
    );
    assert!(
        display_option(&view, "page_1", "filters").is_none(),
        "applied to all displays"
    );
    let _ = std::fs::remove_dir_all(&dir);
}
