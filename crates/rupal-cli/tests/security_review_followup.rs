//! Regression tests of the security review follow-up
//! (docs/security/review-2026-12-follow-up.md).
//!
//! - S-11: the theme settings form copied the file named by a posted
//!   `logo_upload`/`favicon_upload` value (`private://...`, a server path)
//!   into the public files: anyone with `administer themes` could read any
//!   file the server can read (settings with the hash salt and database
//!   credentials, private files) through `/files/...`. Only a file that the
//!   upload handler saved in the same request may be copied.
//!
//! The test installs `standard` into a new SQLite site and serves it in
//! process (no Drupal file is read).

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

fn install(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("rupal-sec-followup-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    for d in ["files", "private", "tmp"] {
        std::fs::create_dir_all(dir.join(d)).unwrap();
    }
    std::fs::write(
        dir.join("settings.toml"),
        format!(
            "hash_salt = \"rupal-sec-followup-salt-0123456789abcdef\"\n\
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
    location: String,
    body: String,
}

/// A form part: (name, value) or (name, (file name, bytes)).
enum Part<'a> {
    Field(&'a str, String),
    File(&'a str, &'a str, &'a [u8]),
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
            let boundary = "rupal-sec-boundary-7c1b";
            req = req.header(
                header::CONTENT_TYPE,
                format!("multipart/form-data; boundary={boundary}"),
            );
            let mut b: Vec<u8> = Vec::new();
            for p in parts {
                b.extend_from_slice(format!("--{boundary}\r\n").as_bytes());
                match p {
                    Part::Field(name, value) => {
                        b.extend_from_slice(
                            format!(
                                "Content-Disposition: form-data; name=\"{name}\"\r\n\r\n{value}\r\n"
                            )
                            .as_bytes(),
                        );
                    }
                    Part::File(name, file, bytes) => {
                        b.extend_from_slice(
                            format!(
                                "Content-Disposition: form-data; name=\"{name}\"; filename=\"{file}\"\r\nContent-Type: image/png\r\n\r\n"
                            )
                            .as_bytes(),
                        );
                        b.extend_from_slice(bytes);
                        b.extend_from_slice(b"\r\n");
                    }
                }
            }
            b.extend_from_slice(format!("--{boundary}--\r\n").as_bytes());
            Body::from(b)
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
        cookies,
        location,
        body: String::from_utf8_lossy(&body).into_owned(),
    }
}

fn input_value(html: &str, name: &str) -> Option<String> {
    let re = regex::Regex::new(r"<input[^>]*>").unwrap();
    let attr = |tag: &str, a: &str| {
        regex::Regex::new(&format!(r#"\s{a}="([^"]*)""#))
            .unwrap()
            .captures(tag)
            .map(|c| c[1].to_owned())
    };
    re.find_iter(html)
        .map(|m| m.as_str())
        .find(|tag| attr(tag, "name").as_deref() == Some(name))
        .map(|tag| attr(tag, "value").unwrap_or_default())
}

async fn config(conn: &Connection, name: &str) -> rupal_php_compat::Value {
    let rows = conn
        .fetch_all(
            "SELECT [data] FROM {config} WHERE [collection] = '' AND [name] = :name",
            &rupal_database::args![":name" => name],
        )
        .await
        .unwrap();
    let data = rows[0]
        .get("data")
        .and_then(rupal_database::Value::to_php_string)
        .unwrap();
    rupal_php_compat::unserialize(data.as_bytes()).unwrap()
}

async fn logo_path(conn: &Connection) -> String {
    let v = config(conn, "system.theme.global").await;
    let logo = v.as_array().unwrap().get("logo").unwrap().clone();
    match logo.as_array().unwrap().get("path") {
        Some(rupal_php_compat::Value::String(s)) => String::from_utf8_lossy(s).into_owned(),
        other => format!("{other:?}"),
    }
}

/// The smallest valid PNG (1x1, transparent).
const PNG: &[u8] = &[
    0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1f, 0x15, 0xc4,
    0x89, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9c, 0x63, 0x00, 0x01, 0x00, 0x00,
    0x05, 0x00, 0x01, 0x0d, 0x0a, 0x2d, 0xb4, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4e, 0x44, 0xae,
    0x42, 0x60, 0x82,
];

#[tokio::test]
async fn theme_settings_copy_only_files_uploaded_in_the_request() {
    let dir = install("logo");
    let (app, conn) = boot(&dir).await;
    std::fs::write(dir.join("private/secret.txt"), "TOP SECRET").unwrap();
    let login = request(&app, "GET", "/_rupal/debug/login?name=admin", "", None).await;
    assert_eq!(login.status, 200, "{}", login.body);
    let cookie = login.cookies.first().unwrap().clone();
    let path = "/admin/appearance/settings";
    let settings = dir.join("settings.toml").display().to_string();
    for forged in ["private://secret.txt", settings.as_str()] {
        let page = request(&app, "GET", path, &cookie, None).await;
        assert_eq!(page.status, 200);
        let mut parts: Vec<Part<'_>> = ["form_build_id", "form_token", "form_id"]
            .iter()
            .map(|n| Part::Field(n, input_value(&page.body, n).unwrap()))
            .collect();
        parts.extend([
            Part::Field("toggle_logo", "1".into()),
            Part::Field("default_logo", "1".into()),
            Part::Field("logo_upload", forged.into()),
            Part::Field("files[logo_upload]", forged.into()),
            Part::Field("favicon_upload", forged.into()),
            Part::Field("op", "Save configuration".into()),
        ]);
        let r = request(&app, "POST", path, &cookie, Some(&parts)).await;
        // Saved: the form redirects to itself.
        assert_eq!(r.status, 303, "{forged}: {}", r.body);
        let public: Vec<String> = std::fs::read_dir(dir.join("files"))
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .filter(|n| !n.starts_with('.'))
            .collect();
        assert!(
            !public
                .iter()
                .any(|n| n.contains("secret") || n.contains("settings")),
            "{forged} was copied into the public files: {public:?}"
        );
        let logo = logo_path(&conn).await;
        assert!(
            !logo.contains("secret") && !logo.contains("settings"),
            "logo path {logo}"
        );
    }
    // A real upload still works: copied to public:// and used as the logo.
    let page = request(&app, "GET", path, &cookie, None).await;
    let mut parts: Vec<Part<'_>> = ["form_build_id", "form_token", "form_id"]
        .iter()
        .map(|n| Part::Field(n, input_value(&page.body, n).unwrap()))
        .collect();
    parts.extend([
        Part::Field("toggle_logo", "1".into()),
        Part::File("files[logo_upload]", "logo.png", PNG),
        Part::Field("op", "Save configuration".into()),
    ]);
    let r = request(&app, "POST", path, &cookie, Some(&parts)).await;
    assert_eq!(r.status, 303, "{}", r.body);
    assert_eq!(logo_path(&conn).await, "public://logo.png");
    assert!(dir.join("files/logo.png").is_file());
    std::fs::remove_dir_all(&dir).unwrap();
}

async fn debug_login(app: &axum::Router) -> String {
    let login = request(app, "GET", "/_rupal/debug/login?name=admin", "", None).await;
    assert_eq!(login.status, 200, "{}", login.body);
    login.cookies.first().unwrap().clone()
}

/// The form fields every POST of a built form carries.
fn form_parts(html: &str) -> Vec<Part<'static>> {
    ["form_build_id", "form_token", "form_id"]
        .iter()
        .map(|n| Part::Field(n, input_value(html, n).unwrap()))
        .collect()
}

async fn site_name(conn: &Connection) -> String {
    let site = config(conn, "system.site").await;
    match site.as_array().unwrap().get("name") {
        Some(rupal_php_compat::Value::String(s)) => String::from_utf8_lossy(s).into_owned(),
        other => format!("{other:?}"),
    }
}

/// S-15: a batch belongs to the session that started it (PHP:
/// `BatchStorage::load()` needs the CSRF token of the batch ID, which is
/// seeded by the session). Another session of the same account gets "No
/// active batch." and the redirect to the front page, like PHP; the session
/// that started the batch runs it to the end.
#[tokio::test]
async fn batch_is_bound_to_the_session_that_started_it() {
    let dir = install("batch");
    let (app, conn) = boot(&dir).await;
    let owner = debug_login(&app).await;
    let other = debug_login(&app).await;
    assert_ne!(owner, other);

    // Single import of system.site with another name: Import, then Confirm.
    let rupal_php_compat::Value::Array(mut site) = config(&conn, "system.site").await else {
        panic!("system.site is not an array");
    };
    site.insert("name", rupal_php_compat::Value::str("Batch owner"));
    let yaml = rupal_yaml::encode(&rupal_php_compat::Value::Array(site)).unwrap();
    let path = "/admin/config/development/configuration/single/import";
    let page = request(&app, "GET", path, &owner, None).await;
    assert_eq!(page.status, 200, "{}", page.body);
    let mut parts = form_parts(&page.body);
    parts.extend([
        Part::Field("config_type", "system.simple".into()),
        Part::Field("config_name", "system.site".into()),
        Part::Field("import", yaml),
        Part::Field("op", "Import".into()),
    ]);
    let confirm = request(&app, "POST", path, &owner, Some(&parts)).await;
    assert_eq!(confirm.status, 200, "{}", confirm.body);
    let mut parts = form_parts(&confirm.body);
    parts.extend([
        Part::Field("confirm", "1".into()),
        Part::Field("op", "Confirm".into()),
    ]);
    let started = request(&app, "POST", path, &owner, Some(&parts)).await;
    assert_eq!(started.status, 303, "{}", started.body);
    let id = regex::Regex::new(r"/batch\?id=(\d+)")
        .unwrap()
        .captures(&started.location)
        .map(|c| c[1].to_owned())
        .unwrap_or_else(|| panic!("no batch URL: {}", started.location));

    // The row carries the token (the `token` column of PHP's batch table).
    let rows = conn
        .fetch_all(
            "SELECT [value] FROM {key_value_expire} WHERE [collection] = 'rupal.batch' AND [name] = :name",
            &rupal_database::args![":name" => id.as_str()],
        )
        .await
        .unwrap();
    let row = rows[0]
        .get("value")
        .and_then(rupal_database::Value::to_php_string)
        .unwrap();
    assert!(row.contains("\"token\":\""), "{row}");

    // Another session of the same user, and an anonymous request, see no
    // batch: "No active batch." and the front page.
    for cookie in [other.as_str(), ""] {
        for op in ["start", "do_nojs", "finished"] {
            let uri = format!("/batch?id={id}&op={op}");
            let r = request(&app, "GET", &uri, cookie, None).await;
            assert_eq!(r.status, 303, "{op}, cookie {cookie:?}: {}", r.body);
            assert!(
                r.location.ends_with("127.0.0.1/"),
                "{op}, cookie {cookie:?}: {}",
                r.location
            );
        }
    }
    let front = request(&app, "GET", "/", &other, None).await;
    assert!(front.body.contains("No active batch."), "{}", front.body);
    assert_ne!(site_name(&conn).await, "Batch owner");

    // The session that started it runs it to the end.
    let r = request(
        &app,
        "GET",
        &format!("/batch?id={id}&op=start"),
        &owner,
        None,
    )
    .await;
    assert_eq!(r.status, 200, "{}", r.body);
    let mut op = "do_nojs".to_owned();
    let mut done = false;
    for _ in 0..20 {
        let uri = format!("/batch?id={id}&op={op}");
        let r = request(&app, "GET", &uri, &owner, None).await;
        if op == "finished" {
            assert_eq!(r.status, 303, "{}", r.body);
            assert!(r.location.ends_with(path), "{}", r.location);
            done = true;
            break;
        }
        assert_eq!(r.status, 200, "{}", r.body);
        if r.body.contains("op=finished") {
            op = "finished".into();
        }
    }
    assert!(done, "the batch did not finish");
    assert_eq!(site_name(&conn).await, "Batch owner");
    std::fs::remove_dir_all(&dir).unwrap();
}

async fn php_log_count(conn: &Connection) -> usize {
    conn.fetch_all(
        "SELECT [wid] FROM {watchdog} WHERE [type] = 'php'",
        &rupal_database::args![],
    )
    .await
    .unwrap()
    .len()
}

async fn set_error_level(conn: &Connection, level: &str) {
    let storage = rupal_config::DatabaseStorage::cached(conn);
    let rupal_php_compat::Value::Array(mut logging) = config(conn, "system.logging").await else {
        panic!("system.logging is not an array");
    };
    logging.insert("error_level", rupal_php_compat::Value::str(level));
    storage
        .write(
            "",
            "system.logging",
            &rupal_php_compat::Value::Array(logging),
        )
        .await
        .unwrap();
}

/// S-06: a 500 response shows PHP's generic text; the internal error text
/// is logged (dblog `php`) and shown only when `system.logging:error_level`
/// displays errors (`FinalExceptionSubscriber`, `error_displayable()`).
#[tokio::test]
async fn internal_errors_hide_their_detail_unless_the_error_level_shows_it() {
    let dir = install("error");
    let (app, conn) = boot(&dir).await;
    // A timestamp that is not a number fails inside the page setup.
    let uri = "/user/reset/1/abc/x/login";
    let generic = "The website encountered an unexpected error. Try again later.";
    let before = php_log_count(&conn).await;
    // standard stores `hide`.
    let r = request(&app, "GET", uri, "", None).await;
    assert_eq!(r.status, 500, "{}", r.body);
    assert_eq!(r.body, generic);
    assert_eq!(php_log_count(&conn).await, before + 1, "no php log entry");
    for (level, shown) in [
        ("some", true),
        ("all", true),
        ("verbose", true),
        ("hide", false),
    ] {
        set_error_level(&conn, level).await;
        let r = request(&app, "GET", uri, "", None).await;
        assert_eq!(r.status, 500, "{level}: {}", r.body);
        assert!(r.body.starts_with(generic), "{level}: {}", r.body);
        assert_eq!(r.body.len() > generic.len(), shown, "{level}: {}", r.body);
    }
    std::fs::remove_dir_all(&dir).unwrap();
}
