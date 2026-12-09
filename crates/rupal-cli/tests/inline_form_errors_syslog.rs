//! inline_form_errors and syslog on a site (their crates, `pm:install`):
//!
//! 1. The article form without inline_form_errors: the "Title field is
//!    required." error is a plain message and no element prints it.
//! 2. `rupal pm:install inline_form_errors syslog`, then the same invalid
//!    submit: the summary message with PHP's markup (taken from the PHP
//!    scratch site of docs/guides/modules/inline_form_errors.md: `<span>1
//!    error has been found:</span>` and the comma list with the link to
//!    `#edit-title-0-value`) and the error next to the title field
//!    (Rupal's `form-element` template).
//! 3. The logging settings form with the syslog fields: the submit stores
//!    `syslog.settings` byte-equal to PHP's row after the same submit.
//! 4. A 404 logs through syslog's logger (`!type|!severity|!message`).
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
    rupal_module_inline_form_errors,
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
    rupal_module_syslog,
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
    let dir = std::env::temp_dir().join(format!("rupal-ife-syslog-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    for d in ["files", "private", "tmp"] {
        std::fs::create_dir_all(dir.join(d)).unwrap();
    }
    std::fs::write(
        dir.join("settings.toml"),
        format!(
            "hash_salt = \"rupal-ife-syslog-test-salt-0123456789abcdef\"\n\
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

fn pm_install(dir: &Path, modules: &[&str]) {
    let out = Command::new(env!("CARGO_BIN_EXE_rupal"))
        .args(["--settings", "settings.toml", "pm:install"])
        .args(modules)
        .arg("-y")
        .current_dir(dir)
        .env_remove("RUPAL_DATABASE_URL")
        .env_remove("RUPAL_HASH_SALT")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "pm:install {modules:?}: {}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
}

fn form_fields(page: &str) -> Vec<(String, String)> {
    ["form_build_id", "form_token", "form_id"]
        .iter()
        .map(|n| {
            let v = input_value(page, n).unwrap_or_else(|| panic!("no {n} in the form"));
            ((*n).to_owned(), v)
        })
        .collect()
}

/// Posts the article form without a title.
async fn invalid_article(app: &axum::Router, cookie: &str) -> Response {
    let page = request(app, "GET", "/node/add/article", cookie, None, &[]).await;
    assert_eq!(page.status, 200);
    let mut fields = form_fields(&page.body);
    for (k, v) in [
        ("title[0][value]", ""),
        ("status[value]", "1"),
        ("field_category", "guide"),
        ("op", "Save"),
    ] {
        fields.push((k.to_owned(), v.to_owned()));
    }
    let r = request(app, "POST", "/node/add/article", cookie, Some(&fields), &[]).await;
    assert_eq!(r.status, 200, "an invalid form renders again");
    r
}

const SUMMARY: &str = "<span>1 error has been found:</span><div class=\"item-list--comma-list item-list\"><ul class=\"item-list__comma-list\"><li><a href=\"#edit-title-0-value\">Title</a></li></ul></div>";
const INLINE: &str =
    "<div class=\"r-form-item__error\" role=\"alert\">Title field is required.</div>";

/// PHP's `syslog.settings` row after the same logging form submit on the
/// scratch site (`pm-sys-php`).
const PHP_SYSLOG_SETTINGS: &str = "a:4:{s:5:\"_core\";a:1:{s:19:\"default_config_hash\";s:43:\"vdXLRPZRg35PBykBRRXr6RTql5EJR_fUi2kxyZ8c5m0\";}s:8:\"identity\";s:10:\"rupal-site\";s:8:\"facility\";i:152;s:6:\"format\";s:24:\"!type|!severity|!message\";}";

#[derive(Default)]
struct Memory(std::sync::Mutex<Vec<(String, i64, i64, String)>>);

impl rupal_module_syslog::logger::SyslogSink for Memory {
    fn write(&self, identity: &str, facility: i64, level: i64, entry: &str) {
        self.0
            .lock()
            .unwrap()
            .push((identity.into(), facility, level, entry.into()));
    }
}

#[tokio::test]
async fn inline_form_errors_and_syslog() {
    let dir = install();
    let mut proofs = 0;

    // 1. Core error handler.
    {
        let (app, _) = boot(&dir).await;
        let login = request(&app, "GET", "/_rupal/debug/login?name=admin", "", None, &[]).await;
        let cookie = login.cookies.first().unwrap().clone();
        let r = invalid_article(&app, &cookie).await;
        assert!(r.body.contains("Title field is required."));
        assert!(!r.body.contains("error has been found"));
        assert!(!r.body.contains(INLINE));
        proofs += 1;
    }

    // 2. inline_form_errors.
    pm_install(&dir, &["inline_form_errors", "syslog"]);
    let (app, conn) = boot(&dir).await;
    let login = request(&app, "GET", "/_rupal/debug/login?name=admin", "", None, &[]).await;
    let cookie = login.cookies.first().unwrap().clone();
    let r = invalid_article(&app, &cookie).await;
    assert!(r.body.contains(SUMMARY), "no summary: {}", r.body);
    assert_eq!(r.body.matches("Title field is required.").count(), 1);
    assert!(r.body.contains(INLINE), "no inline error");
    proofs += 2;

    // 3. The logging settings form.
    let page = request(
        &app,
        "GET",
        "/admin/config/development/logging",
        &cookie,
        None,
        &[],
    )
    .await;
    assert_eq!(page.status, 200);
    for name in ["syslog_identity", "syslog_facility", "syslog_format"] {
        assert!(page.body.contains(&format!("name=\"{name}\"")), "no {name}");
    }
    let mut fields = form_fields(&page.body);
    for (k, v) in [
        ("error_level", "hide"),
        ("dblog_row_limit", "1000"),
        ("syslog_identity", "rupal-site"),
        ("syslog_facility", "152"),
        ("syslog_format", "!type|!severity|!message"),
        ("op", "Save configuration"),
    ] {
        fields.push((k.to_owned(), v.to_owned()));
    }
    let r = request(
        &app,
        "POST",
        "/admin/config/development/logging",
        &cookie,
        Some(&fields),
        &[],
    )
    .await;
    assert_eq!(r.status, 303, "{}", r.body);
    let rows = conn
        .fetch_all(
            "SELECT [data] FROM {config} WHERE [collection] = '' AND [name] = 'syslog.settings'",
            &rupal_database::args![],
        )
        .await
        .unwrap();
    let data = rows[0]
        .get("data")
        .and_then(rupal_database::Value::to_php_string)
        .unwrap();
    assert_eq!(data, PHP_SYSLOG_SETTINGS);
    proofs += 1;

    // 4. A log entry through syslog's logger.
    let sink = Arc::new(Memory::default());
    rupal_module_syslog::logger::set_sink(Some(sink.clone()));
    let r = request(&app, "GET", "/no-such-page-ife", &cookie, None, &[]).await;
    assert_eq!(r.status, 404);
    let written = sink.0.lock().unwrap().clone();
    rupal_module_syslog::logger::set_sink(None);
    assert!(
        written.contains(&(
            "rupal-site".to_owned(),
            152,
            4,
            "page not found|4|/no-such-page-ife".to_owned()
        )),
        "{written:?}"
    );
    proofs += 1;
    eprintln!("inline_form_errors and syslog: {proofs}/5 checks passed");
    let _ = std::fs::remove_dir_all(&dir);
}
