//! The Navigation sidebar on the front theme: on a `standard` site on SQLite with Rupal's themes, served in
//! process, a user with "access navigation" (the administrator) sees the
//! admin theme's sidebar on `rupal_front` pages; anonymous users do not.
//! The front header's account menu keeps its own look, and an admin page
//! has one sidebar. No Drupal file is read.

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

/// Installs `standard` with Rupal's defaults (rupal_front, rupal_admin).
fn install() -> PathBuf {
    let dir = std::env::temp_dir().join(format!("rupal-front-sidebar-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    for d in ["files", "private", "tmp"] {
        std::fs::create_dir_all(dir.join(d)).unwrap();
    }
    std::fs::write(
        dir.join("settings.toml"),
        format!(
            "hash_salt = \"rupal-front-sidebar-salt-0123456789abcdef\"\n\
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
        .args(["--settings", "settings.toml"])
        .args([
            "site:install",
            "standard",
            "--account-pass",
            "admin",
            "--site-name",
            "Rupal",
        ])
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

async fn boot(dir: &Path) -> axum::Router {
    let conn = Arc::new(
        Connection::connect(
            &format!("sqlite://{}", dir.join("db.sqlite").display()),
            ConnectionOptions::default(),
        )
        .await
        .unwrap(),
    );
    let settings = rupal_cli::load_settings(Some(&dir.join("settings.toml"))).unwrap();
    let site = rupal_http::HttpSite::boot(
        settings,
        conn,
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

async fn get(app: &axum::Router, uri: &str, cookie: &str) -> (u16, Vec<String>, String) {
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
    let body = axum::body::to_bytes(r.into_body(), usize::MAX)
        .await
        .unwrap();
    (status, cookies, String::from_utf8_lossy(&body).into_owned())
}

/// The markup between `start` and the next `end` after it.
fn between<'a>(body: &'a str, start: &str, end: &str) -> &'a str {
    let i = body.find(start).unwrap_or_else(|| panic!("no {start}"));
    let rest = &body[i..];
    &rest[..rest.find(end).unwrap_or(rest.len())]
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn front_theme_shows_the_navigation_sidebar_to_administrators_only() {
    let dir = install();
    let app = boot(&dir).await;

    let anonymous = |body: &str| {
        assert!(body.contains("class=\"r-site\""), "front layout");
        for absent in [
            "r-admin-sidebar",
            "r-sidebar-frame",
            "r-sidebar-page",
            "r-region--navigation",
            "r-nav__list",
        ] {
            assert!(!body.contains(absent), "anonymous page has {absent}");
        }
    };
    let (status, _, body) = get(&app, "/node", "").await;
    assert_eq!(status, 200);
    anonymous(&body);

    let (_, cookies, _) = get(&app, "/_rupal/debug/login?name=admin", "").await;
    // No-JS BigPipe: the blocks are in place, not replacements at the end.
    let cookie = format!("{}; big_pipe_nojs=1", cookies.first().unwrap());

    for uri in ["/node", "/user/1"] {
        let (status, _, body) = get(&app, uri, &cookie).await;
        assert_eq!(status, 200, "{uri}");
        assert_eq!(
            body.matches("id=\"r-admin-sidebar\"").count(),
            1,
            "{uri}: one sidebar"
        );
        assert!(body.contains("class=\"r-site r-sidebar-page\""), "{uri}");
        let sidebar = between(&body, "id=\"r-admin-sidebar\"", "</aside>");
        // The content, administration and account menus with the sidebar
        // templates (`menu--<menu>--navigation`).
        for part in [
            "r-nav__list--content",
            "r-nav__list--admin",
            "r-nav__list--account",
            "href=\"/admin/content\"",
            "href=\"/admin/structure\"",
            "href=\"/user/logout",
            "data-r-sidebar-collapse",
        ] {
            assert!(sidebar.contains(part), "{uri}: sidebar without {part}");
        }
        // The header's account menu keeps the front theme's look.
        let header = between(&body, "class=\"r-site-nav__secondary\"", "</nav>");
        assert!(header.contains("r-menu__link"), "{uri}: {header}");
        assert!(!header.contains("r-nav__"), "{uri}: {header}");
        assert_eq!(body.matches("r-nav__list--account").count(), 1, "{uri}");
    }

    // An admin page: one sidebar, its menus with the sidebar templates.
    let (status, _, body) = get(&app, "/admin/content", &cookie).await;
    assert_eq!(status, 200);
    assert_eq!(body.matches("id=\"r-admin-sidebar\"").count(), 1);
    assert!(body.contains("class=\"r-admin r-sidebar-frame\""));
    assert!(body.contains("class=\"r-admin__page r-sidebar-page\""));
    let sidebar = between(&body, "id=\"r-admin-sidebar\"", "</aside>");
    for part in [
        "r-nav__list--content",
        "r-nav__list--admin",
        "r-nav__list--account",
    ] {
        assert!(sidebar.contains(part), "admin sidebar without {part}");
    }

    // Anonymous again: nothing of the administrator's page is reused.
    let (status, _, body) = get(&app, "/node", "").await;
    assert_eq!(status, 200);
    anonymous(&body);

    // A site installed before the sidebar: without the three blocks,
    // `theme:enable rupal_front` on the installed theme adds them back and
    // nothing else.
    let rupal = |args: &[&str]| {
        let out = Command::new(env!("CARGO_BIN_EXE_rupal"))
            .args(["--settings", "settings.toml"])
            .args(args)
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
        assert!(out.status.success(), "{args:?}: {text}");
        text
    };
    let count = |pattern: &str| {
        rupal(&[
            "sql:query",
            &format!("SELECT COUNT(*) FROM config WHERE name LIKE '{pattern}'"),
        ])
        .trim()
        .to_owned()
    };
    let before = count("block.block.rupal_front_%");
    rupal(&[
        "sql:query",
        "DELETE FROM config WHERE name LIKE 'block.block.rupal_front_navigation_%'",
    ]);
    assert_eq!(count("block.block.rupal_front_navigation_%"), "0");
    rupal(&["cache:rebuild"]);
    rupal(&["theme:enable", "rupal_front"]);
    assert_eq!(count("block.block.rupal_front_navigation_%"), "3");
    assert_eq!(count("block.block.rupal_front_%"), before);

    let _ = std::fs::remove_dir_all(&dir);
}
