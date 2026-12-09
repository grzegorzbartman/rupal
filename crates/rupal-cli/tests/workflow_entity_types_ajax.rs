//! The AJAX save of the workflow entity types form
//! (`ContentModerationConfigureEntityTypesForm::ajaxCallback()`) on both client paths: Drupal's AJAX
//! (`_wrapper_format=drupal_ajax`: `closeDialog` and the `html` insert of
//! the selected bundles into `#selected-node`) and htmx in Rupal's admin
//! theme (`HX-Request`: out-of-band swaps). Save stores the bundles in
//! `type_settings.entity_types`; Cancel stores nothing and prints the
//! current selection. PHP parity of the commands and the saved config: the
//! scratch site run
//!
//! Needs no Drupal file (the extension definitions are Rust).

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

/// Installs `standard` with Rupal's defaults, then `workflows
/// content_moderation`, into a new SQLite site.
fn install() -> PathBuf {
    let dir = std::env::temp_dir().join(format!("rupal-wf-ajax-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    for d in ["files", "private", "tmp"] {
        std::fs::create_dir_all(dir.join(d)).unwrap();
    }
    std::fs::write(
        dir.join("settings.toml"),
        format!(
            "hash_salt = \"rupal-wf-ajax-test-salt-0123456789abcdef\"\n\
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
    let steps: [&[&str]; 2] = [
        &[
            "site:install",
            "standard",
            "--account-pass",
            "admin",
            "--site-name",
            "Rupal",
        ],
        &["pm:install", "workflows", "content_moderation", "-y"],
    ];
    for args in steps {
        let out = Command::new(env!("CARGO_BIN_EXE_rupal"))
            .args(["--settings", "settings.toml"])
            .args(args)
            .current_dir(&dir)
            .env_remove("RUPAL_DATABASE_URL")
            .env_remove("RUPAL_HASH_SALT")
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{args:?}: {}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
    }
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

const FORM: &str = "/admin/config/workflow/workflows/manage/editorial/type/node";

/// The `entity_types` part of the stored editorial workflow (PHP
/// serialized config row).
async fn moderated(conn: &Connection) -> String {
    let rows = conn
        .fetch_all(
            "SELECT [data] FROM {config} WHERE [collection] = '' AND [name] = 'workflows.workflow.editorial'",
            &rupal_database::Args::new(),
        )
        .await
        .unwrap();
    let data = rows[0]
        .get("data")
        .and_then(DbValue::to_php_string)
        .unwrap();
    let start = data.find("s:12:\"entity_types\"").expect("entity_types");
    data[start..].chars().take(160).collect()
}

/// Posts a button of the form as an AJAX client; returns the body.
async fn click(
    app: &axum::Router,
    cookie: &str,
    button: &str,
    bundles: &[&str],
    htmx: bool,
) -> String {
    let page = request(app, "GET", FORM, cookie, None, &[]).await;
    assert_eq!(page.status, 200, "{}", page.body);
    let mut fields: Vec<(String, String)> = ["form_build_id", "form_token", "form_id"]
        .iter()
        .map(|n| {
            let v = input_value(&page.body, n).unwrap_or_else(|| panic!("no {n}"));
            ((*n).to_owned(), v)
        })
        .collect();
    for b in bundles {
        fields.push((format!("bundles[{b}]"), (*b).to_owned()));
    }
    fields.push(("_drupal_ajax".into(), "1".into()));
    fields.push(("_triggering_element_name".into(), "op".into()));
    fields.push(("_triggering_element_value".into(), button.into()));
    let headers: &[(&str, &str)] = if htmx { &[("HX-Request", "true")] } else { &[] };
    let r = request(
        app,
        "POST",
        &format!("{FORM}?ajax_form=1&_wrapper_format=drupal_ajax"),
        cookie,
        Some(&fields),
        headers,
    )
    .await;
    assert_eq!(
        r.status,
        200,
        "{button}: {}",
        &r.body[..r.body.len().min(600)]
    );
    r.body
}

#[tokio::test]
async fn entity_types_form_ajax_save_and_cancel() {
    let dir = install();
    let (app, conn) = boot(&dir).await;
    let login = request(&app, "GET", "/_rupal/debug/login?name=admin", "", None, &[]).await;
    assert_eq!(login.status, 200, "{}", login.body);
    let cookie = login.cookies.first().unwrap().clone();
    assert!(!moderated(&conn).await.contains("article"));

    // Drupal's AJAX: Save closes the dialog and prints the selection.
    let body = click(&app, &cookie, "Save", &["article"], false).await;
    let commands: serde_json::Value = serde_json::from_str(&body).unwrap();
    let commands = commands.as_array().unwrap();
    let names: Vec<&str> = commands
        .iter()
        .map(|c| c["command"].as_str().unwrap())
        .collect();
    assert!(
        names.ends_with(&["update_build_id", "closeDialog", "insert"]),
        "{names:?}"
    );
    let close = &commands[names.len() - 2];
    assert_eq!(close["selector"], "#drupal-modal");
    let insert = &commands[names.len() - 1];
    assert_eq!(insert["method"], "html");
    assert_eq!(insert["selector"], "#selected-node");
    assert!(
        insert["data"].as_str().unwrap().contains(">Article<"),
        "{insert}"
    );
    let stored = moderated(&conn).await;
    assert!(
        stored.contains("s:7:\"article\"") && !stored.contains("s:4:\"page\""),
        "{stored}"
    );

    // htmx in Rupal's admin theme: Cancel stores nothing and swaps the
    // current selection into `#selected-node`.
    let body = click(&app, &cookie, "Cancel", &["page"], true).await;
    assert!(body.contains("r-dialog-close"), "{body}");
    assert!(
        body.contains("selected-node") && body.contains("Article"),
        "{body}"
    );
    assert_eq!(moderated(&conn).await, stored);

    // htmx Save: article and page.
    let body = click(&app, &cookie, "Save", &["article", "page"], true).await;
    assert!(
        body.contains("selected-node") && body.contains("Basic page"),
        "{body}"
    );
    let stored = moderated(&conn).await;
    assert!(
        stored.contains("s:7:\"article\"") && stored.contains("s:4:\"page\""),
        "{stored}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}
