//! `rupal site:install demo_umami`: Rupal's demo site on SQLite without any Drupal file. The
//! demo theme `rupal_demo` (default) and `rupal_admin`, the profile's config
//! (Drupal's config names), Rupal's own demo content and pictures in English
//! and Spanish, the Spanish interface and config strings; the config is
//! valid against the schema except PHP's own `language.negotiation`
//! default. `--drupal-defaults` is refused (Umami's theme is not part of
//! Rupal).

// Test helpers unwrap fixture data.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn rupal(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_rupal"))
        .arg("--settings")
        .arg(dir.join("settings.toml"))
        .args(args)
        .current_dir(dir)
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

fn site(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("rupal-demo-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    for d in ["files", "private", "tmp"] {
        std::fs::create_dir_all(dir.join(d)).unwrap();
    }
    std::fs::write(
        dir.join("settings.toml"),
        format!(
            "hash_salt = \"rupal-demo-test-salt-0123456789abcdef\"\n\
             file_public_path = \"{d}/files\"\n\
             file_private_path = \"{d}/private\"\n\
             file_temp_path = \"{d}/tmp\"\n\n\
             [databases.default.default]\ndriver = \"sqlite\"\ndatabase = \"{d}/db.sqlite\"\n",
            d = dir.display()
        ),
    )
    .unwrap();
    dir
}

fn query(dir: &Path, sql: &str) -> String {
    let out = rupal(dir, &["sql:query", sql]);
    assert!(out.status.success(), "{sql}: {}", text(&out));
    String::from_utf8_lossy(&out.stdout).trim().to_owned()
}

#[test]
fn demo_installs_with_rupal_content_theme_and_spanish() {
    let dir = site("install");
    let out = rupal(
        &dir,
        &[
            "site:install",
            "demo_umami",
            "--account-pass",
            "admin",
            "--site-name",
            "Rupal Kitchen",
        ],
    );
    let log = text(&out);
    assert!(out.status.success(), "site:install demo_umami: {log}");
    assert!(
        log.contains("themes rupal_base, rupal_demo, rupal_admin,"),
        "{log}"
    );
    assert!(log.contains("imported 60 demo content entities"), "{log}");

    // Content: 8 recipes, 6 articles, 1 page, each with a Spanish
    // translation and an alias per language; the pictures were copied.
    assert_eq!(
        query(
            &dir,
            "SELECT type, COUNT(*) FROM node_field_data WHERE langcode = 'en' GROUP BY type ORDER BY type"
        ),
        "article\t6\npage\t1\nrecipe\t8"
    );
    assert_eq!(
        query(
            &dir,
            "SELECT COUNT(*) FROM node_field_data WHERE langcode = 'es'"
        ),
        "15"
    );
    let path = query(
        &dir,
        "SELECT path FROM path_alias WHERE alias = '/recetas/sopa-de-calabaza-asada' AND langcode = 'es'",
    );
    let nid = path.trim_start_matches("/node/");
    assert_eq!(
        query(
            &dir,
            &format!("SELECT title FROM node_field_data WHERE nid = {nid} AND langcode = 'es'")
        ),
        "Sopa de calabaza asada con semillas tostadas"
    );
    assert_eq!(query(&dir, "SELECT COUNT(*) FROM file_managed"), "15");
    assert!(dir.join("files/demo/squash-soup.jpg").is_file());
    // Media::preSave() → updateThumbnail() of the image media: the source
    // image with its alt, in each translation (axe `image-alt` on the media
    // admin view, docs/guides/independence.md section 11).
    assert_eq!(
        query(
            &dir,
            "SELECT COUNT(*) FROM media_field_data m JOIN media__field_media_image i ON i.entity_id = m.mid AND i.langcode = m.langcode WHERE m.thumbnail__target_id = i.field_media_image_target_id AND m.thumbnail__alt = i.field_media_image_alt AND m.thumbnail__alt <> ''"
        ),
        query(&dir, "SELECT COUNT(*) FROM media_field_data")
    );
    assert_ne!(query(&dir, "SELECT COUNT(*) FROM media_field_data"), "0");
    assert_eq!(
        query(
            &dir,
            "SELECT moderation_state FROM content_moderation_state_field_data GROUP BY moderation_state"
        ),
        "published"
    );
    // The theme and its blocks, the demo blocks of the profile.
    let theme = text(&rupal(&dir, &["config:get", "system.theme"]));
    assert!(theme.contains("\"default\": \"rupal_demo\""), "{theme}");
    assert!(theme.contains("\"admin\": \"rupal_admin\""), "{theme}");
    for block in [
        "rupal_demo_language_switcher",
        "rupal_demo_main_menu",
        "rupal_demo_banner_home",
        "rupal_demo_disclaimer",
        "rupal_demo_related_recipes",
        "rupal_demo_articles_aside",
    ] {
        assert_eq!(
            query(
                &dir,
                &format!(
                    "SELECT COUNT(*) FROM config WHERE collection = '' AND name = 'block.block.{block}'"
                )
            ),
            "1",
            "{block}"
        );
    }
    // Spanish: interface strings and the translated config of the views.
    assert_eq!(
        query(
            &dir,
            "SELECT t.translation FROM locales_source s JOIN locales_target t ON t.lid = s.lid WHERE s.source = 'Ingredients' AND t.language = 'es'"
        ),
        "Ingredientes"
    );
    assert_eq!(
        query(
            &dir,
            "SELECT COUNT(*) FROM config WHERE collection = 'language.es' AND name = 'views.view.recipes'"
        ),
        "1"
    );
    // Schema validation: no violations. `selected_langcode: site_default` of
    // language.negotiation is valid: `getAllValidLangcodes()` always lists
    // `LANGCODE_SITE_DEFAULT`.
    let out = rupal(&dir, &["config:inspect"]);
    let log = text(&out);
    assert!(log.contains(" 0 violations"), "{log}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn demo_refuses_drupal_defaults() {
    let dir = site("drupal-defaults");
    let out = rupal(
        &dir,
        &[
            "site:install",
            "demo_umami",
            "--account-pass",
            "admin",
            "--drupal-defaults",
        ],
    );
    assert!(!out.status.success());
    assert!(
        text(&out).contains("installs only with Rupal's defaults"),
        "{}",
        text(&out)
    );
    let _ = std::fs::remove_dir_all(&dir);
}
