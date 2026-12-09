//! Spike S1: translate and compile all core `*.html.twig` templates (not tests).
//!
//! Needs the Drupal source: `$RUPAL_DRUPAL_SRC` or `<workspace>/tmp/drupal`.
//! The test is skipped when the source is missing. Run with `--nocapture`
//! to see the count and the error categories.

// Test helpers outside #[test] functions are not covered by clippy.toml allow-*-in-tests.
#![allow(clippy::unwrap_used)]

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use rupal_twig::TwigEngine;

/// `RUPAL_DRUPAL_SRC`, else the oracle tier's Drupal source.
fn drupal_src() -> Option<PathBuf> {
    match std::env::var_os("RUPAL_DRUPAL_SRC") {
        Some(p) if rupal_test_support::mode() != rupal_test_support::Mode::Off => {
            Some(PathBuf::from(p))
        }
        _ => rupal_test_support::drupal_root(),
    }
}

fn collect(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for e in entries.flatten() {
        let p = e.path();
        if p.is_dir() {
            if p.file_name().is_some_and(|n| n == "tests") {
                continue;
            }
            collect(&p, out);
        } else if p.to_string_lossy().ends_with(".html.twig") {
            out.push(p);
        }
    }
}

/// Shortens an error message to a category (drops names and positions).
fn category(msg: &str) -> String {
    let msg = msg.split(" (line").next().unwrap_or(msg);
    let msg = msg.split(" (in ").next().unwrap_or(msg);
    if let Some(rest) = msg.strip_prefix("translate: unsupported: ") {
        return format!(
            "translate: unsupported {}",
            rest.split(" in filter").next().unwrap()
        );
    }
    msg.chars().take(90).collect()
}

#[test]
fn all_core_templates_compile() {
    let Some(core) = drupal_src().map(|r| r.join("core")) else {
        return;
    };
    let mut files = Vec::new();
    collect(&core, &mut files);
    files.sort();
    let mut ok = 0;
    let mut categories: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for f in &files {
        let src = std::fs::read_to_string(f).unwrap();
        let name = f.strip_prefix(&core).unwrap().to_string_lossy().to_string();
        match TwigEngine::compile_check(&name, &src) {
            Ok(()) => ok += 1,
            Err(e) => categories.entry(category(&e)).or_default().push(name),
        }
    }
    println!("compiled: {ok}/{} core *.html.twig templates", files.len());
    let mut sorted: Vec<_> = categories.into_iter().collect();
    sorted.sort_by_key(|(_, v)| std::cmp::Reverse(v.len()));
    for (cat, names) in &sorted {
        println!("{:4}  {cat}  e.g. {}", names.len(), names[0]);
    }
    // Regression guard for the spike result; raise it when the engine improves.
    assert_eq!(ok, files.len(), "not all core templates compile");
}
