//! The update module's report without update data (`noData()`) and the
//! manual check `update.manual_status` on Rupal's batch pages on a Rupal site (`standard` + `update` on SQLite,
//! Rupal's themes), served in process. The release history comes from a
//! loopback server of the recorded fixtures (no live network). No Drupal
//! file is read. A site on Rupal's themes checks Rupal's release feed, not
//! Drupal core.

// Integration test helpers may unwrap and panic.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use axum::body::Body;
use axum::http::{Request, header};
use rupal_database::{Connection, ConnectionOptions, Value as DbValue};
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

/// Installs `standard` and the update module; each test has its own folder.
fn install(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("rupal-upd-manual-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    for d in ["files", "private", "tmp"] {
        std::fs::create_dir_all(dir.join(d)).unwrap();
    }
    std::fs::write(
        dir.join("settings.toml"),
        format!(
            "hash_salt = \"rupal-upd-manual-salt-0123456789abcdef\"\n\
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
    for args in [
        &[
            "site:install",
            "standard",
            "--account-pass",
            "admin",
            "--site-name",
            "Rupal",
        ][..],
        &["pm:install", "update", "-y"][..],
    ] {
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

async fn connect(dir: &Path) -> Arc<Connection> {
    Arc::new(
        Connection::connect(
            &format!("sqlite://{}", dir.join("db.sqlite").display()),
            ConnectionOptions::default(),
        )
        .await
        .unwrap(),
    )
}

async fn admin_cookie(app: &axum::Router) -> String {
    let login = request(app, "/_rupal/debug/login?name=admin", "").await;
    login.cookies.first().unwrap().clone()
}

async fn boot(dir: &Path, conn: &Arc<Connection>) -> axum::Router {
    let settings = rupal_cli::load_settings(Some(&dir.join("settings.toml"))).unwrap();
    let site = rupal_http::HttpSite::boot(
        settings,
        Arc::clone(conn),
        rupal_http::SiteOptions {
            site_root: Some(dir.to_path_buf()),
            debug_login: true,
            ..Default::default()
        },
    )
    .await
    .unwrap();
    Arc::new(site).router()
}

struct Response {
    status: u16,
    cookies: Vec<String>,
    location: String,
    body: String,
}

async fn request(app: &axum::Router, uri: &str, cookie: &str) -> Response {
    let mut req = Request::builder()
        .method("GET")
        .uri(uri)
        .header(header::HOST, "127.0.0.1");
    if !cookie.is_empty() {
        req = req.header(header::COOKIE, cookie);
    }
    let r = app
        .clone()
        .oneshot(req.body(Body::empty()).unwrap())
        .await
        .unwrap();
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

fn path(location: &str) -> String {
    location
        .split_once("://")
        .and_then(|(_, rest)| rest.find('/').map(|i| rest[i..].to_owned()))
        .unwrap_or_else(|| location.to_owned())
}

/// Sets `update.settings:fetch.<key>`.
async fn set_fetch(conn: &Connection, key: &str, value: Value) {
    let storage = rupal_config::DatabaseStorage::cached(conn);
    let mut data = storage.read("", "update.settings").await.unwrap().unwrap();
    let Value::Array(a) = &mut data else {
        panic!("update.settings")
    };
    let mut fetch = a.get("fetch").and_then(Value::as_array).cloned().unwrap();
    fetch.insert(key, value);
    a.insert("fetch", Value::Array(fetch));
    storage.write("", "update.settings", &data).await.unwrap();
}

/// A release history server on loopback: `/<project>/current` answers the
/// recorded fixture `current/<project>.xml` of the update module, anything
/// else 404 (no live network).
async fn fixture_server() -> String {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../modules/update/tests/fixtures/release-history");
    tokio::spawn(async move {
        loop {
            let Ok((mut socket, _)) = listener.accept().await else {
                return;
            };
            let fixtures = fixtures.clone();
            tokio::spawn(async move {
                use tokio::io::{AsyncReadExt, AsyncWriteExt};
                let mut buf = Vec::new();
                let mut chunk = [0u8; 4096];
                while !buf.windows(4).any(|w| w == b"\r\n\r\n") {
                    let n = socket.read(&mut chunk).await.unwrap_or(0);
                    if n == 0 {
                        break;
                    }
                    buf.extend_from_slice(&chunk[..n]);
                }
                let head = String::from_utf8_lossy(&buf).into_owned();
                let target = head.split_whitespace().nth(1).unwrap_or("/").to_owned();
                let route = target.split('?').next().unwrap_or("/").to_owned();
                let parts: Vec<&str> = route.split('/').filter(|p| !p.is_empty()).collect();
                let file = (parts.len() == 2 && parts[1] == "current")
                    .then(|| {
                        ["current", "rupal"]
                            .iter()
                            .map(|d| fixtures.join(d).join(format!("{}.xml", parts[0])))
                            .find(|f| f.is_file())
                    })
                    .flatten();
                let response = match file {
                    Some(f) => {
                        let body = std::fs::read(f).unwrap();
                        let mut r = format!(
                            "HTTP/1.1 200 OK\r\nContent-Type: application/xml\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                            body.len()
                        )
                        .into_bytes();
                        r.extend_from_slice(&body);
                        r
                    }
                    None => {
                        b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                            .to_vec()
                    }
                };
                let _ = socket.write_all(&response).await;
                let _ = socket.shutdown().await;
            });
        }
    });
    format!("http://{addr}")
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn report_without_data_and_manual_check() {
    let dir = install("main");
    let conn = connect(&dir).await;
    // fetchData() stops at once (`fetch.timeout` 0): no update data.
    set_fetch(&conn, "timeout", Value::Int(0)).await;
    let server = fixture_server().await;
    set_fetch(&conn, "url", Value::str(&server)).await;
    // Rupal's release feed: the project `rupal`.
    let settings = dir.join("settings.toml");
    let toml = std::fs::read_to_string(&settings).unwrap();
    std::fs::write(
        &settings,
        format!("rupal_release_feed_url = \"{server}\"\n{toml}"),
    )
    .unwrap();
    let app = boot(&dir, &conn).await;
    // The status report: Rupal's row, no Drupal core row.
    let status = request(&app, "/admin/reports/status", &admin_cookie(&app).await).await;
    assert_eq!(status.status, 200, "{}", status.body);
    assert!(
        status.body.contains("Rupal update status"),
        "{}",
        status.body
    );
    assert!(
        !status.body.contains("Drupal core update status"),
        "{}",
        status.body
    );
    let login = request(&app, "/_rupal/debug/login?name=admin", "").await;
    assert_eq!(login.status, 200, "{}", login.body);
    let admin = login.cookies.first().unwrap().clone();

    // UpdateController::updateStatus() without data: noData() (was 501).
    let report = request(&app, "/admin/reports/updates", &admin).await;
    assert_eq!(report.status, 200, "{}", report.body);
    assert!(
        report.body.contains("No update information available. <a href=\"/admin/reports/status/run-cron?destination=/admin/reports/updates&amp;token="),
        "{}",
        report.body
    );
    let re = regex::Regex::new(
        r#"or <a href="(/admin/reports/updates/check\?destination=/admin/reports/updates&amp;token=[A-Za-z0-9_-]+)">check manually</a>\."#,
    )
    .unwrap();
    let check = re
        .captures(&report.body)
        .map(|c| c[1].replace("&amp;", "&"))
        .unwrap_or_else(|| panic!("{}", report.body));
    let releases = |conn: Arc<Connection>| async move {
        conn.fetch_all(
            "SELECT name, value FROM key_value_expire WHERE collection = 'update_available_releases' ORDER BY name",
            &rupal_database::Args::default(),
        )
        .await
        .unwrap()
        .iter()
        .map(|r| {
            (
                r.get("name").and_then(DbValue::to_php_string).unwrap(),
                r.get("value").and_then(DbValue::to_php_string).unwrap(),
            )
        })
        .collect::<Vec<_>>()
    };
    assert!(releases(Arc::clone(&conn)).await.is_empty());

    // "Check manually": a wrong token is denied; the token of the link
    // starts the batch (refreshUpdateData(), batch_process()).
    let denied = request(
        &app,
        "/admin/reports/updates/check?destination=/admin/reports/updates&token=wrong",
        &admin,
    )
    .await;
    assert_eq!(denied.status, 403, "{}", denied.body);
    let start = request(&app, &check, &admin).await;
    assert_eq!(start.status, 302, "{}", start.body);
    let mut next = path(&start.location);
    assert!(next.starts_with("/batch?id="), "{next}");
    let refresh_re = regex::Regex::new(r#"URL=([^"]+)""#).unwrap();
    let mut last = request(&app, &next, &admin).await;
    assert!(
        last.body.contains("Checking available update data"),
        "{}",
        last.body
    );
    for _ in 0..4 {
        let refresh = refresh_re
            .captures(&last.body)
            .map(|c| c[1].replace("&amp;", "&"));
        match refresh {
            Some(url) if last.status == 200 => next = url,
            _ => break,
        }
        last = request(&app, &next, &admin).await;
    }
    assert_eq!(last.status, 303, "{}", last.body);
    assert_eq!(path(&last.location), "/admin/reports/updates");
    // The fetch queue is empty, the release data of each project is stored.
    let queue = conn
        .fetch_field(
            "SELECT COUNT(*) FROM queue WHERE name = 'update_fetch_tasks'",
            &rupal_database::Args::default(),
        )
        .await
        .unwrap()
        .and_then(|v| v.as_i64());
    assert_eq!(queue, Some(0));
    let rows = releases(Arc::clone(&conn)).await;
    assert!(!rows.is_empty());
    assert!(rows.iter().all(|(n, _)| n != "drupal"), "{rows:?}");
    let rupal = rows.iter().find(|(n, _)| n == "rupal").unwrap();
    assert!(
        rupal.1.contains("s:5:\"title\";s:5:\"Rupal\""),
        "{}",
        rupal.1
    );

    // The report: the batch's message, then the project table.
    let report = request(&app, "/admin/reports/updates", &admin).await;
    assert_eq!(report.status, 200, "{}", report.body);
    let count = rows.len();
    let expected = if count == 1 {
        "Checked available update data for 1 project.".to_owned()
    } else {
        format!("Checked available update data for {count} projects.")
    };
    assert!(report.body.contains(&expected), "{}", report.body);
    assert!(!report.body.contains("No update information available."));
    assert!(!report.body.contains("Drupal core"), "{}", report.body);
    assert!(report.body.contains("Rupal"), "{}", report.body);
    assert!(report.body.contains(">Core</h2>"), "{}", report.body);
    let _ = std::fs::remove_dir_all(&dir);
}

/// `announcements_feed` is not part of Rupal: Rupal's `standard` does not install it, `pm:install`
/// refuses it on a site on Rupal's themes, the module list hides it.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn announcements_feed_is_not_part_of_rupal() {
    let dir = install("ann");
    let conn = connect(&dir).await;
    let modules = conn
        .fetch_field(
            "SELECT data FROM config WHERE collection = '' AND name = 'core.extension'",
            &rupal_database::Args::default(),
        )
        .await
        .unwrap()
        .and_then(|v| v.to_php_string())
        .unwrap();
    assert!(modules.contains("s:6:\"update\""), "{modules}");
    assert!(!modules.contains("announcements_feed"), "{modules}");
    let out = Command::new(env!("CARGO_BIN_EXE_rupal"))
        .args([
            "--settings",
            "settings.toml",
            "pm:install",
            "announcements_feed",
            "-y",
        ])
        .current_dir(&dir)
        .env_remove("RUPAL_DATABASE_URL")
        .env_remove("RUPAL_HASH_SALT")
        .output()
        .unwrap();
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(!out.status.success(), "{text}");
    assert!(text.contains("not part of Rupal"), "{text}");
    let app = boot(&dir, &conn).await;
    let cookie = admin_cookie(&app).await;
    let list = request(&app, "/admin/modules", &cookie).await;
    assert_eq!(list.status, 200, "{}", list.body);
    assert!(list.body.contains("edit-modules-update-enable") || list.body.contains("update"));
    assert!(!list.body.contains("announcements_feed"), "{}", list.body);
    assert!(!list.body.contains("Announcements"), "{}", list.body);
    let _ = std::fs::remove_dir_all(&dir);
}
