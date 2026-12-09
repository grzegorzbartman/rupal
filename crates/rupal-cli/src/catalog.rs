//! Rupal's string catalog:
//! `translations/rupal.pot`, the interface source strings of Rupal's code,
//! templates and declarations, for translators who make `.po` files for
//! Rupal. `rupal locale:import` imports such a file like any `.po` file.
//!
//! [`build`] scans a source checkout (the extractor of
//! `rupal_string_translation::catalog`) and adds the declared strings: route
//! titles, menu link titles and descriptions, local task, action and
//! contextual link titles, permission titles and descriptions, the names
//! and descriptions of the extensions (`rupal-extension`) and Rupal's help
//! topics. The test `catalog` keeps the committed file current
//! (`RUPAL_CATALOG_UPDATE=1` rewrites it); [`POT`] is that file, built into
//! the binary for `rupal locale:extract` without a checkout.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use rupal_extension::{Definition, Val};
use rupal_string_translation::catalog::{Catalog, extract_jinja, extract_rust};

/// The committed catalog (`translations/rupal.pot`).
pub const POT: &str = include_str!("../../../translations/rupal.pot");

/// The path of the committed catalog, relative to the checkout.
pub const POT_PATH: &str = "translations/rupal.pot";

/// The project name of the catalog header.
pub const PROJECT: &str = "Rupal";

/// Folders of a checkout whose code is not Rupal's product (spikes, test
/// tooling, the parity harness).
const SKIP: &[&str] = &[
    "crates/rupal-parity",
    "crates/rupal-test-support",
    "modules/spike_a",
    "modules/spike_b",
    "modules/spike_c",
];

/// The source files of a checkout: `src/**/*.rs` of the crates, modules and
/// themes, and the Jinja templates of the themes. Sorted.
fn sources(root: &Path) -> Result<Vec<PathBuf>> {
    let mut out = Vec::new();
    for top in ["crates", "modules", "themes"] {
        let dir = root.join(top);
        let mut entries: Vec<PathBuf> = std::fs::read_dir(&dir)
            .with_context(|| format!("read {}", dir.display()))?
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| p.is_dir())
            .collect();
        entries.sort();
        for krate in entries {
            let rel = krate
                .strip_prefix(root)
                .unwrap_or(&krate)
                .to_string_lossy()
                .replace('\\', "/");
            if SKIP.contains(&rel.as_str()) {
                continue;
            }
            for sub in ["src", "files/templates"] {
                let mut stack = vec![krate.join(sub)];
                while let Some(p) = stack.pop() {
                    if p.is_dir() {
                        for e in std::fs::read_dir(&p)?.flatten() {
                            stack.push(e.path());
                        }
                    } else if p.extension().is_some_and(|x| x == "rs" || x == "jinja") {
                        out.push(p);
                    }
                }
            }
        }
    }
    out.sort();
    Ok(out)
}

/// A string value of a declaration.
fn val_str<'a>(pairs: &'a [(&'a str, Val)], key: &str) -> Option<&'a str> {
    pairs
        .iter()
        .find(|(k, _)| *k == key)
        .and_then(|(_, v)| v.as_str())
}

/// The title (and description) of link definitions.
fn add_links(catalog: &mut Catalog, defs: &[Definition], reference: &str, description: bool) {
    for d in defs {
        let context = val_str(d.def, "title_context").unwrap_or("");
        if let Some(t) = val_str(d.def, "title") {
            catalog.add(t, context, reference);
        }
        if description && let Some(t) = val_str(d.def, "description") {
            catalog.add(t, "", reference);
        }
    }
}

/// Adds the declared strings: extensions, routes, links, permissions and
/// Rupal's help topics.
pub fn add_declared(catalog: &mut Catalog) {
    for ext in rupal_extension::all() {
        let r = |kind: &str| format!("rupal-extension: {} {kind}", ext.name);
        for key in ["name", "description"] {
            if let Some(s) = ext.info_str(key) {
                catalog.add(s, "", &r("info"));
            }
        }
        for route in ext.routes {
            if let Some(t) = val_str(route.defaults, "_title") {
                let context = val_str(route.defaults, "_title_context").unwrap_or("");
                catalog.add(t, context, &r("routes"));
            }
        }
        add_links(catalog, ext.menu_links, &r("menu links"), true);
        add_links(catalog, ext.local_tasks, &r("local tasks"), false);
        add_links(catalog, ext.local_actions, &r("local actions"), false);
        add_links(catalog, ext.contextual_links, &r("contextual links"), false);
        for p in ext.permissions {
            catalog.add(p.title, "", &r("permissions"));
            if let Some(d) = p.description {
                catalog.add(d, "", &r("permissions"));
            }
        }
    }
    // The admin labels of the block plugins (translated in the block UI).
    for block in rupal_module_block::admin::plugin_definitions() {
        catalog.add(&block.admin_label, "", "block plugin admin_label");
    }
    for topic in rupal_module_help::topics::defs::TOPICS {
        for s in topic.strings() {
            catalog.add(s, "", &format!("help topic {}", topic.id));
        }
    }
}

/// The catalog of the checkout at `root`.
///
/// # Errors
///
/// A source folder or file that cannot be read.
pub fn build(root: &Path) -> Result<Catalog> {
    let mut catalog = Catalog::new();
    for path in sources(root)? {
        let rel = path
            .strip_prefix(root)
            .unwrap_or(&path)
            .to_string_lossy()
            .replace('\\', "/");
        let text =
            std::fs::read_to_string(&path).with_context(|| format!("read {}", path.display()))?;
        if rel.ends_with(".jinja") {
            extract_jinja(&rel, &text, &mut catalog);
        } else {
            extract_rust(&rel, &text, &mut catalog);
        }
    }
    add_declared(&mut catalog);
    Ok(catalog)
}

/// `rupal locale:extract`: the catalog of the checkout `source`, or the
/// committed catalog built into the binary.
///
/// # Errors
///
/// From [`build`].
pub fn extract(source: Option<&Path>) -> Result<String> {
    match source {
        Some(root) => Ok(build(root)?.to_pot(PROJECT)),
        None => Ok(POT.to_owned()),
    }
}
