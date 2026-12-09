//! The Views UI display operations
//! through the router of a `standard` site (no JavaScript): "Add Feed",
//! "Duplicate as Attachment", the attachment sections, the machine name
//! section and the save (the renamed display, the attachment's options).
//! These answered 501 before. The values against PHP are the goldens of
//! `modules/views_ui/tests/display_ops_golden.rs`.
//!
//! Needs no Drupal file.

// Integration test helpers may unwrap and panic.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use axum::body::Body;
use axum::http::{Request, header};
use rupal_database::{Connection, ConnectionOptions};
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

/// Installs `standard` into a new SQLite site.
fn install(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("rupal-vui-ops-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    for d in ["files", "private", "tmp"] {
        std::fs::create_dir_all(dir.join(d)).unwrap();
    }
    std::fs::write(
        dir.join("settings.toml"),
        format!(
            "hash_salt = \"rupal-vui-ops-test-salt-0123456789abcdef\"\n\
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
fn display_operations_and_sections() {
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

async fn journey() {
    let dir = install("ops");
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
    let edit = "/admin/structure/views/view/content";
    let nojs = "/admin/structure/views/nojs/display/content";

    // "Add Feed": the feed's edit page (the row plugin of the base table).
    let added = submit(&live, edit, &cookie, "view-edit-form", "Add Feed", &[]).await;
    assert_eq!(added.status, 303, "Add Feed: {}", added.body);
    assert!(
        added.location.ends_with("/content/edit/feed_1"),
        "{}",
        added.location
    );
    let page = request(&live, &format!("{edit}/edit/feed_1"), &cookie, None).await;
    assert_eq!(page.status, 200, "feed edit page: {}", page.body);

    // "Duplicate as Attachment" of the page display.
    let duplicated = submit(
        &live,
        &format!("{edit}/edit/page_1"),
        &cookie,
        "view-edit-form",
        "Duplicate as Attachment",
        &[],
    )
    .await;
    assert_eq!(duplicated.status, 303, "Duplicate as: {}", duplicated.body);
    assert!(
        duplicated.location.ends_with("/content/edit/attachment_1"),
        "{}",
        duplicated.location
    );
    let page = request(&live, &format!("{edit}/edit/attachment_1"), &cookie, None).await;
    assert_eq!(page.status, 200, "attachment edit page: {}", page.body);
    assert!(page.body.contains("Attachment settings"), "the category");

    // The attachment sections.
    for (section, values) in [
        ("displays", vec![("displays[page_1]", "page_1")]),
        (
            "attachment_position",
            vec![("attachment_position", "after")],
        ),
        ("inherit_pager", vec![("inherit_pager", "1")]),
        ("inherit_arguments", vec![]),
    ] {
        let uri = format!("{nojs}/attachment_1/{section}");
        let applied = submit(
            &live,
            &uri,
            &cookie,
            "views-ui-edit-display-form",
            "Apply",
            &values,
        )
        .await;
        assert!(
            matches!(applied.status, 302 | 303),
            "{section}: {}",
            applied.body
        );
    }

    // A feed needs a path to be saved (`PathPluginBase::validate()`).
    let pathed = submit(
        &live,
        &format!("{nojs}/feed_1/path"),
        &cookie,
        "views-ui-edit-display-form",
        "Apply",
        &[("path", "admin/content/rss.xml")],
    )
    .await;
    assert!(matches!(pathed.status, 302 | 303), "path: {}", pathed.body);

    // The machine name: an invalid one is refused, then the feed is renamed.
    let uri = format!("{nojs}/feed_1/display_id");
    let refused = submit(
        &live,
        &uri,
        &cookie,
        "views-ui-edit-display-form",
        "Apply",
        &[("display_id", "page_1")],
    )
    .await;
    assert_eq!(refused.status, 200, "taken ID");
    assert!(refused.body.contains("Display id should be unique."));
    let renamed = submit(
        &live,
        &uri,
        &cookie,
        "views-ui-edit-display-form",
        "Apply",
        &[("display_id", "feed_main")],
    )
    .await;
    assert!(
        matches!(renamed.status, 302 | 303),
        "display_id: {}",
        renamed.body
    );

    // Save: the renamed feed's page.
    let saved = submit(&live, edit, &cookie, "view-edit-form", "Save", &[]).await;
    if saved.status != 303 {
        let _ = std::fs::write(std::env::temp_dir().join("vui-ops-save.html"), &saved.body);
    }
    assert_eq!(
        saved.status, 303,
        "Save: see vui-ops-save.html in the temp dir"
    );
    assert!(
        saved.location.ends_with("/content/edit/feed_main"),
        "{}",
        saved.location
    );
    let view = rupal_config::DatabaseStorage::new(&conn)
        .read("", "views.view.content")
        .await
        .unwrap()
        .unwrap();

    let row = display_option(&view, "feed_main", "row").unwrap();
    assert_eq!(
        row.as_array()
            .and_then(|r| r.get("type"))
            .and_then(Value::as_str),
        Some("node_rss")
    );
    assert!(display_option(&view, "feed_1", "row").is_none(), "renamed");
    let displays = display_option(&view, "attachment_1", "displays").unwrap();
    assert_eq!(
        displays
            .as_array()
            .unwrap()
            .get("page_1")
            .and_then(Value::as_str),
        Some("page_1")
    );
    assert_eq!(
        display_option(&view, "attachment_1", "attachment_position").and_then(Value::as_str),
        Some("after")
    );
    assert!(matches!(
        display_option(&view, "attachment_1", "inherit_pager"),
        Some(Value::Bool(true) | Value::Int(1))
    ));
    // The page's options the attachment does not define were filtered.
    assert!(display_option(&view, "attachment_1", "path").is_none());
    let _ = std::fs::remove_dir_all(&dir);
}
