//! The `content_translation_*` columns of a runtime enablement on `standard`: `rupal pm:install
//! content_translation` adds none (no bundle has translation enabled yet,
//! like PHP), a recipe's `setThirdPartySetting` that enables translation of
//! articles adds node's (`languageContentSettingsUpdate()`). The columns of
//! `node_field_data`/`node_field_revision` after each step equal PHP's
//! (goldens of `crates/rupal-installer/tests/fixtures/ct_columns.sh`; the
//! full MySQL DDL is compared there).
//!
//! Needs no Drupal file (the extension definitions are Rust).

// Test helpers unwrap fixture data.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../rupal-installer/tests/fixtures/ct_columns")
}

fn url(dir: &Path) -> String {
    format!("sqlite://{}/rupal.sqlite?mode=rwc", dir.display())
}

fn rupal(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_rupal"))
        .args(args)
        .current_dir(dir)
        .env("RUPAL_HASH_SALT", "ct-columns-test-salt-0123456789abcdef")
        .env("RUPAL_DATABASE_URL", url(dir))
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

fn run(dir: &Path, args: &[&str]) {
    let out = rupal(dir, args);
    assert!(out.status.success(), "{args:?}: {}", text(&out));
}

/// The columns of `table` (`sql:query` of the SQLite table info).
fn columns(dir: &Path, table: &str) -> Vec<String> {
    let out = rupal(
        dir,
        &[
            "sql:query",
            &format!("SELECT name FROM pragma_table_info('{table}') ORDER BY cid"),
        ],
    );
    assert!(out.status.success(), "{}", text(&out));
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(str::to_owned)
        .collect()
}

/// The column names of each table of a `ct_ddl.py dump` golden.
fn golden_columns(step: &str) -> Vec<(String, Vec<String>)> {
    let json = std::fs::read_to_string(fixtures().join(format!("{step}.json"))).unwrap();
    let tables: serde_json::Map<String, serde_json::Value> = serde_json::from_str(&json).unwrap();
    tables
        .iter()
        .map(|(table, ddl)| {
            let cols = ddl
                .as_str()
                .unwrap()
                .lines()
                .filter_map(|l| l.trim().strip_prefix('`'))
                .filter_map(|l| l.split('`').next())
                .map(str::to_owned)
                .collect();
            (table.clone(), cols)
        })
        .collect()
}

fn assert_like_php(dir: &Path, step: &str) {
    let golden = golden_columns(step);
    assert_eq!(golden.len(), 2, "{step}");
    for (table, cols) in golden {
        assert_eq!(columns(dir, &table), cols, "{step}: {table}");
    }
}

#[test]
fn pm_install_and_recipe_like_php() {
    let dir = std::env::temp_dir().join(format!("rupal-ct-columns-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    run(
        &dir,
        &[
            "site:install",
            "standard",
            "--drupal-defaults",
            "--db-url",
            &url(&dir),
            "--account-pass",
            "admin",
        ],
    );
    let recipe = |name: &str| fixtures().join("recipes").join(name);
    run(&dir, &["recipe", recipe("ct_alterable").to_str().unwrap()]);
    assert_like_php(&dir, "pm-s0");
    run(&dir, &["pm:install", "content_translation", "-y"]);
    assert_like_php(&dir, "pm-s1");
    run(&dir, &["recipe", recipe("ct_enable").to_str().unwrap()]);
    assert_like_php(&dir, "pm-s2");
    let _ = std::fs::remove_dir_all(&dir);
}
