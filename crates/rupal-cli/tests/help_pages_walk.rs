//! The help pages of a new site: on
//! `standard`, `minimal` and `demo_umami` (SQLite, Rupal's themes) the admin
//! gets `/admin/help` and every module help page it links,
//! `/admin/help/<module>`, with 200, without `X-Rupal-Not-Implemented`, and
//! without a `/core/` URL in the body.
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
    rupal_module_serialization,
    rupal_module_standard,
    rupal_module_demo_umami,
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

/// Installs `profile` into a new SQLite site.
fn install(profile: &str) -> PathBuf {
    let dir =
        std::env::temp_dir().join(format!("rupal-help-walk-{profile}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    for d in ["files", "private", "tmp"] {
        std::fs::create_dir_all(dir.join(d)).unwrap();
    }
    std::fs::write(
        dir.join("settings.toml"),
        format!(
            "hash_salt = \"rupal-help-walk-test-salt-0123456789abcdef\"\n\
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
        .args(["site:install", profile, "--account-pass", "admin"])
        .current_dir(&dir)
        .env_remove("RUPAL_DATABASE_URL")
        .env_remove("RUPAL_HASH_SALT")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "site:install {profile}: {}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    // `minimal` installs no help module.
    if profile == "minimal" {
        let out = Command::new(env!("CARGO_BIN_EXE_rupal"))
            .args(["--settings", "settings.toml", "pm:install", "help", "-y"])
            .current_dir(&dir)
            .env_remove("RUPAL_DATABASE_URL")
            .env_remove("RUPAL_HASH_SALT")
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "pm:install help: {}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
    }
    dir
}

struct Response {
    status: u16,
    cookie: Option<String>,
    not_implemented: Option<String>,
    body: String,
}

async fn get(live: &Arc<rupal_http::LiveSite>, uri: &str, cookie: &str) -> Response {
    let mut req = Request::builder()
        .method("GET")
        .uri(uri)
        .header(header::HOST, "127.0.0.1");
    if !cookie.is_empty() {
        req = req.header(header::COOKIE, cookie);
    }
    let r = Arc::clone(live)
        .router()
        .oneshot(req.body(Body::empty()).unwrap())
        .await
        .unwrap();
    let status = r.status().as_u16();
    let header_text = |name: &str| {
        r.headers()
            .get(name)
            .map(|v| v.to_str().unwrap().to_owned())
    };
    let not_implemented = header_text("x-rupal-not-implemented").map(|route| {
        format!(
            "{route}: {}",
            header_text("x-rupal-not-implemented-reason").unwrap_or_default()
        )
    });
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

/// Walks the help pages of a new `profile` site; returns the number of
/// module help pages.
async fn walk(profile: &str) -> usize {
    let dir = install(profile);
    let settings = rupal_cli::load_settings(Some(&dir.join("settings.toml"))).unwrap();
    let conn = Arc::new(
        Connection::connect(
            &format!("sqlite://{}", dir.join("db.sqlite").display()),
            ConnectionOptions::default(),
        )
        .await
        .unwrap(),
    );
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
    let admin = get(&live, "/_rupal/debug/login?name=admin", "")
        .await
        .cookie
        .expect("admin session");
    let check = |uri: &str, r: &Response| {
        assert_eq!(r.status, 200, "{profile} {uri}: {:?}", r.not_implemented);
        assert!(r.not_implemented.is_none(), "{profile} {uri}");
        assert!(
            !r.body.contains("\"/core/") && !r.body.contains("'/core/"),
            "{profile} {uri}: a /core/ URL"
        );
    };
    let index = get(&live, "/admin/help", &admin).await;
    check("/admin/help", &index);
    let links = regex::Regex::new(r#"href="((?:/[a-z]{2})?/admin/help/[a-z0-9_]+)""#).unwrap();
    let mut pages: Vec<String> = links
        .captures_iter(&index.body)
        .map(|c| c[1].to_owned())
        .collect();
    pages.sort();
    pages.dedup();
    let module_of = |uri: &str| uri.rsplit('/').next().unwrap().to_owned();
    let mut failed = Vec::new();
    let mut unported = Vec::new();
    for uri in &pages {
        let module = module_of(uri);
        let r = get(&live, uri, &admin).await;
        if UNPORTED.contains(&module.as_str()) {
            // A ratchet: a ported text must leave the list.
            assert_eq!(
                r.status, 501,
                "{profile} {uri}: ported? Remove it from UNPORTED"
            );
            unported.push(module);
            continue;
        }
        if r.status != 200 || r.not_implemented.is_some() || r.body.contains("\"/core/") {
            failed.push(format!("{uri} {} {:?}", r.status, r.not_implemented));
        }
    }
    assert!(failed.is_empty(), "{profile}: {failed:#?}");
    // Every page once more with its checks (the first failure's details).
    for uri in &pages {
        if !unported.contains(&module_of(uri)) {
            check(uri, &get(&live, uri, &admin).await);
        }
    }
    eprintln!(
        "{profile}: {} module help pages, {} answer 200, 501: {unported:?}",
        pages.len(),
        pages.len() - unported.len()
    );
    let _ = std::fs::remove_dir_all(&dir);
    pages.len() - unported.len()
}

/// The module crates whose `hook_help()` still answers 501 on
/// `help.page.<module>` (docs/guides/modules/help.md "Gaps"): none; a ratchet for new module crates.
const UNPORTED: &[&str] = &[];

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn standard_help_pages_answer() {
    let n = walk("standard").await;
    assert!(n >= 25, "standard: {n} module help pages");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn minimal_help_pages_answer() {
    let n = walk("minimal").await;
    assert!(n >= 8, "minimal: {n} module help pages");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn demo_umami_help_pages_answer() {
    let n = walk("demo_umami").await;
    assert!(n >= 25, "demo_umami: {n} module help pages");
}
