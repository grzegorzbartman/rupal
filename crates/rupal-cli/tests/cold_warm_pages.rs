//! The first render of a page on an empty render cache and the renders
//! after it.
//!
//! PHP Drupal 12.0.0-rc1 (checked on a scratch copy of the reference site,
//! 2026-12-04): the first request of `/admin/structure` or `/admin/content`
//! after emptying `cache_render` and `cache_dynamic_page_cache` streams the
//! help and local tasks blocks with BigPipe (3 `bigPipePlaceholderIds`);
//! every later request finds them in the render cache (`CachedStrategy`)
//! and prints them inline, without `bigPipePlaceholderIds` and without the
//! `big_pipe` library (so `/admin/structure` loses `ajaxPageState` too).
//! A cold page is therefore not the same response as a warm one, but once
//! the BigPipe replacements are applied it is the same page. Rupal on the
//! legacy themes gives PHP's responses in both states (same scratch check);
//! this test pins the same rule on Rupal's own themes: `standard` on SQLite,
//! served in process, as admin.
//!
//! No Drupal file is read.

// Integration test helpers may unwrap and panic.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use axum::body::Body;
use axum::http::{Request, header};
use rupal_database::{Args, Connection, ConnectionOptions};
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

/// Installs `standard`; each test has its own folder.
fn install(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("rupal-cold-warm-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    for d in ["files", "private", "tmp"] {
        std::fs::create_dir_all(dir.join(d)).unwrap();
    }
    std::fs::write(
        dir.join("settings.toml"),
        format!(
            "hash_salt = \"rupal-cold-warm-salt-0123456789abcdef\"\n\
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

/// GET `uri`: status, the first `Set-Cookie` pair and the whole body (the
/// streamed BigPipe part included).
async fn get(app: &axum::Router, uri: &str, cookie: &str) -> (u16, String, String) {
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
    let set_cookie = r
        .headers()
        .get(header::SET_COOKIE)
        .map(|v| v.to_str().unwrap().split(';').next().unwrap().to_owned())
        .unwrap_or_default();
    let body = axum::body::to_bytes(r.into_body(), usize::MAX)
        .await
        .unwrap();
    (
        status,
        set_cookie,
        String::from_utf8_lossy(&body).into_owned(),
    )
}

/// Empties the render caches like the cold-state checks (never `cachetags`). A bin's table is created on its first
/// write: before the first page it may not exist yet.
async fn empty_render_caches(conn: &Connection) {
    for bin in ["cache_render", "cache_dynamic_page_cache"] {
        if let Err(e) = conn
            .query(&format!("DELETE FROM {{{bin}}}"), &Args::new())
            .await
        {
            assert!(e.to_string().contains("no such table"), "{bin}: {e}");
        }
    }
}

/// The BigPipe placeholder IDs of a page body.
fn placeholder_ids(html: &str) -> Vec<String> {
    let re = regex::Regex::new(r#"<span data-big-pipe-placeholder-id="([^"]*)""#).unwrap();
    re.captures_iter(html).map(|c| c[1].to_owned()).collect()
}

/// What `rupal_base/files/js/bigpipe.js` does in the browser: each
/// `<template data-r-bigpipe="ID">` replaces the placeholder `<span>` with
/// that ID (its no-JS preview included) and is removed.
fn apply_big_pipe(html: &str) -> String {
    let templates =
        regex::Regex::new(r#"(?s)<template data-r-bigpipe="([^"]*)">(.*?)</template>"#).unwrap();
    let mut page = html.to_owned();
    let found: Vec<(String, String)> = templates
        .captures_iter(html)
        .map(|c| (c[1].to_owned(), c[2].to_owned()))
        .collect();
    for (id, content) in &found {
        let span = regex::Regex::new(&format!(
            r#"(?s)<span data-big-pipe-placeholder-id="{}"[^>]*>.*?</span>"#,
            regex::escape(id)
        ))
        .unwrap();
        assert!(span.is_match(&page), "no placeholder for template {id}");
        page = span.replace(&page, regex::NoExpand(content)).into_owned();
    }
    templates.replace_all(&page, "").into_owned()
}

/// Masks the values that change on each request and the whitespace between
/// tags.
fn normalize(html: &str) -> String {
    let mut s = html.to_owned();
    for (pattern, with) in [
        (r#"form-[A-Za-z0-9_-]{20,}"#, "form-X"),
        (
            r#"name="form_token" value="[^"]*""#,
            r#"name="form_token" value="X""#,
        ),
        (r"js-view-dom-id-[0-9a-f]{64}", "js-view-dom-id-X"),
        (r">\s+<", "><"),
    ] {
        s = regex::Regex::new(pattern)
            .unwrap()
            .replace_all(&s, with)
            .into_owned();
    }
    s.trim().to_owned()
}

/// The asset tags of a page (`<script>` and `<link>`), in page order.
fn asset_tags(html: &str) -> Vec<String> {
    let re = regex::Regex::new(r"<script[^>]*>|<link[^>]*>").unwrap();
    re.find_iter(html).map(|m| m.as_str().to_owned()).collect()
}

#[tokio::test]
async fn cold_render_streams_what_warm_renders_inline() {
    let dir = install("admin");
    let (app, conn) = boot(&dir).await;
    let (status, admin, body) = get(&app, "/_rupal/debug/login?name=admin", "").await;
    assert_eq!(status, 200, "{body}");
    assert!(!admin.is_empty());

    for path in ["/admin/structure", "/admin/content"] {
        // Twice: a page whose render cache was emptied again is cold again.
        for round in 0..2 {
            empty_render_caches(&conn).await;
            let (status, _, cold) = get(&app, path, &admin).await;
            assert_eq!(status, 200, "{path} cold: {cold}");
            let (status, _, warm) = get(&app, path, &admin).await;
            assert_eq!(status, 200, "{path} warm: {warm}");
            let (status, _, warm2) = get(&app, path, &admin).await;
            assert_eq!(status, 200, "{path} warm 2: {warm2}");

            // PHP's rule: a block that misses the render cache is
            // streamed; once it is cached, `CachedStrategy` prints it inline.
            let ids = placeholder_ids(&cold);
            assert!(
                ids.iter().any(|id| id.contains("rupal_admin_local_tasks"))
                    && ids.iter().any(|id| id.contains("rupal_admin_help")),
                "{path} round {round}: cold placeholders {ids:?}"
            );
            assert!(
                placeholder_ids(&warm).is_empty() && placeholder_ids(&warm2).is_empty(),
                "{path} round {round}: warm page has placeholders {:?}",
                placeholder_ids(&warm)
            );
            // The cached blocks keep their content and their attachments:
            // the cold page after the BigPipe swap is the warm page, with
            // the same asset tags.
            assert_eq!(
                normalize(&apply_big_pipe(&cold)),
                normalize(&warm),
                "{path} round {round}: cold page after BigPipe differs from the warm page"
            );
            assert_eq!(normalize(&warm), normalize(&warm2), "{path} round {round}");
            assert_eq!(asset_tags(&cold), asset_tags(&warm), "{path} round {round}");
        }
    }
    drop(app);
    let _ = std::fs::remove_dir_all(&dir);
}
