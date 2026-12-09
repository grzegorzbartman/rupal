//! `rupal site:install` with Rupal's defaults: the Rupal themes `rupal_base` (default) and `rupal_admin`
//! (admin) with their block placements instead of the profile's Drupal
//! themes, and for `standard` the content types `article` and `page`. The
//! config of both profiles is valid against the config schema
//! (`rupal config:inspect`: 0 violations).
//!
//! Needs no Drupal file (the extension definitions are Rust).

// Test helpers unwrap fixture data.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

/// Runs the `rupal` binary on the SQLite site in `dir`.
fn rupal(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_rupal"))
        .args(args)
        .current_dir(dir)
        .env(
            "RUPAL_HASH_SALT",
            "rupal-defaults-test-salt-0123456789abcdef",
        )
        .env(
            "RUPAL_DATABASE_URL",
            format!("sqlite://{}/rupal.sqlite?mode=rwc", dir.display()),
        )
        .output()
        .unwrap()
}

fn text(out: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}

/// Installs `profile` with Rupal's defaults into a new SQLite site.
fn install(profile: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("rupal-defaults-{profile}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let url = format!("sqlite://{}/rupal.sqlite?mode=rwc", dir.display());
    let out = rupal(
        &dir,
        &[
            "site:install",
            profile,
            "--db-url",
            &url,
            "--account-pass",
            "admin",
        ],
    );
    assert!(
        out.status.success(),
        "site:install {profile}: {}",
        text(&out)
    );
    assert!(
        text(&out).contains("themes rupal_base, rupal_front, rupal_admin,"),
        "{}",
        text(&out)
    );
    let out = rupal(&dir, &["config:inspect"]);
    assert!(
        out.status.success() && text(&out).contains(" 0 violations"),
        "config:inspect after site:install {profile}: {}",
        text(&out)
    );
    dir
}

fn names(dir: &Path, like: &str) -> Vec<String> {
    let out = rupal(
        dir,
        &[
            "sql:query",
            &format!("SELECT name FROM config WHERE name LIKE '{like}' ORDER BY name"),
        ],
    );
    assert!(out.status.success(), "{}", text(&out));
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .map(str::to_owned)
        .collect()
}

fn system_theme(dir: &Path) -> String {
    let out = rupal(dir, &["config:get", "system.theme"]);
    assert!(out.status.success(), "{}", text(&out));
    String::from_utf8_lossy(&out.stdout).into_owned()
}

#[test]
fn standard_gets_rupal_themes_blocks_and_content_types() {
    let dir = install("standard");
    let theme = system_theme(&dir);
    assert!(theme.contains("\"default\": \"rupal_front\""), "{theme}");
    assert!(theme.contains("\"admin\": \"rupal_admin\""), "{theme}");
    let blocks = names(&dir, "block.block.%");
    assert!(
        blocks.iter().all(|b| b.starts_with("block.block.rupal_")),
        "{blocks:?}"
    );
    for b in [
        "block.block.rupal_admin_content",
        "block.block.rupal_admin_content_menu",
        "block.block.rupal_admin_help",
        "block.block.rupal_base_content",
        "block.block.rupal_front_content",
        "block.block.rupal_front_login",
        "block.block.rupal_front_main_menu",
    ] {
        assert!(blocks.iter().any(|n| n == b), "{b} missing: {blocks:?}");
    }
    assert_eq!(
        names(&dir, "node.type.%"),
        ["node.type.article", "node.type.page"]
    );
    assert_eq!(
        names(&dir, "field.field.node.%"),
        [
            "field.field.node.article.body",
            "field.field.node.article.comment",
            "field.field.node.article.field_category",
            "field.field.node.article.field_image",
            "field.field.node.article.field_notes",
            "field.field.node.article.field_tags",
            "field.field.node.article.field_topics",
            "field.field.node.page.body",
        ]
    );
    assert_eq!(
        names(&dir, "taxonomy.vocabulary.%"),
        ["taxonomy.vocabulary.tags"]
    );
    // FieldStorageConfig::postSave(): the dedicated tables.
    let out = rupal(
        &dir,
        &[
            "sql:query",
            "SELECT name FROM sqlite_master WHERE type = 'table' AND name LIKE 'node%' ORDER BY name",
        ],
    );
    let tables = String::from_utf8_lossy(&out.stdout).into_owned();
    for t in [
        "node__body",
        "node__field_category",
        "node__field_image",
        "node__field_tags",
        "node__field_topics",
        "node_revision__field_topics",
    ] {
        assert!(tables.lines().any(|l| l == t), "{t} missing: {tables}");
    }
    let out = rupal(&dir, &["config:get", "user.role.content_editor"]);
    let role = text(&out);
    assert!(role.contains("create article content"), "{role}");
    assert!(role.contains("node.type.page"), "{role}");
    // comments, pictures, the promoted content front page.
    for name in [
        "comment.type.comment",
        "core.base_field_override.node.article.promote",
        "core.entity_view_display.node.article.teaser",
        "responsive_image.styles.wide",
    ] {
        let out = rupal(&dir, &["config:get", name]);
        assert!(out.status.success(), "{name}: {}", text(&out));
    }
    let site = text(&rupal(&dir, &["config:get", "system.site"]));
    assert!(site.contains("\"front\": \"/node\""), "{site}");
    // Without `--site-name` the site is "Rupal", not drush's or Drupal's
    // name.
    assert!(site.contains("\"name\": \"Rupal\""), "{site}");
    let view = text(&rupal(&dir, &["config:get", "views.view.promoted_content"]));
    assert!(view.contains("\"status\": true"), "{view}");
    let authenticated = text(&rupal(&dir, &["config:get", "user.role.authenticated"]));
    for p in ["access comments", "post comments", "skip comment approval"] {
        assert!(authenticated.contains(p), "{p}: {authenticated}");
    }
    let anonymous = text(&rupal(&dir, &["config:get", "user.role.anonymous"]));
    assert!(anonymous.contains("access comments"), "{anonymous}");
    assert!(!anonymous.contains("post comments"), "{anonymous}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn minimal_gets_rupal_themes_without_content_types() {
    let dir = install("minimal");
    let theme = system_theme(&dir);
    assert!(theme.contains("\"default\": \"rupal_front\""), "{theme}");
    assert!(theme.contains("\"admin\": \"rupal_admin\""), "{theme}");
    let blocks = names(&dir, "block.block.%");
    // No stark blocks; no block of navigation's `content` menu (navigation
    // is not installed) and no help block (help is not installed).
    assert!(
        blocks.iter().all(|b| b.starts_with("block.block.rupal_")),
        "{blocks:?}"
    );
    assert!(
        blocks
            .iter()
            .any(|b| b == "block.block.rupal_admin_content")
    );
    assert!(
        !blocks
            .iter()
            .any(|b| b == "block.block.rupal_admin_content_menu")
    );
    assert!(!blocks.iter().any(|b| b.ends_with("_help")));
    assert!(names(&dir, "node.type.%").is_empty());
    let _ = std::fs::remove_dir_all(&dir);
}
