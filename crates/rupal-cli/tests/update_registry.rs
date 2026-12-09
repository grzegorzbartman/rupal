//! The update registrations (rupal-update and the module crates)
//! equal the update functions in the Drupal 12.0.0-rc1 source for every core
//! module and theme in scope: `hook_update_N()` numbers and descriptions,
//! post update names and descriptions (as PHP computes them from the doc
//! comments), `hook_removed_post_updates()`, `hook_update_last_removed()`,
//! `hook_update_dependencies()`. The installer takes the installed schema
//! versions and the existing post updates from these registrations.
//! Needs `tmp/drupal` (or `RUPAL_DRUPAL_ROOT`); skipped without it.

// Test helpers unwrap fixture data.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::{Path, PathBuf};

use regex::Regex;

// Link the module crates that register updates.
rupal_kernel::link_modules!(
    rupal_module_announcements_feed,
    rupal_module_big_pipe,
    rupal_module_block,
    rupal_module_block_content,
    rupal_module_ckeditor5,
    rupal_module_comment,
    rupal_module_content_moderation,
    rupal_module_content_translation,
    rupal_module_contextual,
    rupal_module_dblog,
    rupal_module_editor,
    rupal_module_file,
    rupal_module_filter,
    rupal_module_help,
    rupal_module_image,
    rupal_module_jsonapi,
    rupal_module_language,
    rupal_module_layout_builder,
    rupal_module_layout_discovery,
    rupal_module_locale,
    rupal_module_media,
    rupal_module_media_library,
    rupal_module_menu_link_content,
    rupal_module_migrate,
    rupal_module_navigation,
    rupal_module_node,
    rupal_module_responsive_image,
    rupal_module_rest,
    rupal_module_serialization,
    rupal_module_system,
    rupal_module_taxonomy,
    rupal_module_update,
    rupal_module_user,
    rupal_module_views,
    rupal_module_workspaces,
);

/// Core extensions out of scope: not registered.
const OUT_OF_SCOPE: &[&str] = &[
    "mailer",
    "migrate_drupal",
    "migrate_drupal_ui",
    "mysqli",
    "package_manager",
];

fn root() -> Option<PathBuf> {
    rupal_test_support::drupal_root()
}

/// `update_get_update_list()` description patterns.
fn update_description(doc: &str) -> String {
    let d = Regex::new(r"^\s*[/*]*").unwrap().replace(doc, "");
    let d = Regex::new(r"(\n\s*\**)(.*)").unwrap().replace_all(&d, "$2");
    let d = Regex::new(r"/$").unwrap().replace(&d, "");
    Regex::new(r"^\s*").unwrap().replace(&d, "").into_owned()
}

/// `getPendingUpdateInformation()` description.
fn post_description(doc: &str) -> String {
    doc.replace(['\n', '*', '/'], "")
        .trim_matches(' ')
        .to_owned()
}

#[derive(Debug, Default, PartialEq)]
struct Facts {
    updates: Vec<(i64, String)>,
    last_removed: Option<i64>,
    post_updates: Vec<(String, String)>,
    removed: Vec<(String, String)>,
    has_dependencies: bool,
}

fn source_facts(dir: &Path, m: &str) -> Facts {
    let mut f = Facts::default();
    if let Ok(src) = std::fs::read_to_string(dir.join(format!("{m}.install"))) {
        let re = Regex::new(&format!(
            r"(?s)(/\*\*(?:[^*]|\*[^/])*\*/)\s*function {m}_update_(\d+)\s*\("
        ))
        .unwrap();
        for c in re.captures_iter(&src) {
            f.updates
                .push((c[2].parse().unwrap(), update_description(&c[1])));
        }
        let re = Regex::new(&format!(
            r"function {m}_update_last_removed\(\)[^{{]*\{{\s*return\s+(\d+)"
        ))
        .unwrap();
        f.last_removed = re.captures(&src).map(|c| c[1].parse().unwrap());
        f.has_dependencies = src.contains(&format!("function {m}_update_dependencies"));
    }
    if let Ok(src) = std::fs::read_to_string(dir.join(format!("{m}.post_update.php"))) {
        let re = Regex::new(&format!(
            r"(?s)(/\*\*(?:[^*]|\*[^/])*\*/)\s*function {m}_post_update_(\w+)\s*\("
        ))
        .unwrap();
        for c in re.captures_iter(&src) {
            f.post_updates
                .push((c[2].to_owned(), post_description(&c[1])));
        }
        f.post_updates.sort();
        let re = Regex::new(&format!(
            r"(?s)function {m}_removed_post_updates\(\)[^{{]*\{{\s*return\s*\[(.*?)\];"
        ))
        .unwrap();
        if let Some(c) = re.captures(&src) {
            let item = Regex::new(r"'(\w+)'\s*=>\s*'([^']+)'").unwrap();
            for i in item.captures_iter(&c[1]) {
                f.removed.push((i[1].to_owned(), i[2].to_owned()));
            }
        }
    }
    f
}

fn registry_facts(r: &rupal_update::Registry, m: &str) -> Facts {
    Facts {
        updates: r
            .available_updates(m)
            .into_iter()
            .map(|n| (n, r.update(m, n).unwrap().description.to_owned()))
            .collect(),
        last_removed: r.last_removed(m),
        post_updates: r
            .post_update_functions(m)
            .iter()
            .map(|f| {
                let p = r.post_update(f).unwrap();
                (p.name.to_owned(), p.description.to_owned())
            })
            .collect(),
        removed: r
            .removed_post_updates(m)
            .iter()
            .map(|(a, b)| ((*a).to_owned(), (*b).to_owned()))
            .collect(),
        has_dependencies: !r.retrieve_dependencies(&[m.to_owned()]).is_empty(),
    }
}

#[test]
fn registrations_match_drupal_source() {
    let Some(root) = root() else {
        return;
    };
    let registry = rupal_update::Registry::collect().unwrap();
    let mut checked = 0;
    let mut different = Vec::new();
    for sub in ["modules", "themes", "profiles"] {
        for entry in std::fs::read_dir(root.join("core").join(sub))
            .unwrap()
            .flatten()
        {
            let m = entry.file_name().to_string_lossy().into_owned();
            if OUT_OF_SCOPE.contains(&m.as_str()) || m == "demo_umami" {
                continue;
            }
            let ours = registry_facts(&registry, &m);
            let php = source_facts(&entry.path(), &m);
            checked += 1;
            if ours != php {
                different.push(format!("{m}:\n  rust {ours:?}\n  php  {php:?}"));
            }
        }
    }
    eprintln!(
        "update facts: {}/{checked} extensions equal",
        checked - different.len()
    );
    assert!(different.is_empty(), "{}", different.join("\n"));
}
