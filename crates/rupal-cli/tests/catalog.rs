//! Rupal's string catalog `translations/rupal.pot` is current: it equals the catalog built from this checkout.
//! After a change of interface strings run
//!   RUPAL_CATALOG_UPDATE=1 cargo test -p rupal-cli --test catalog
//! and commit the file.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::{Path, PathBuf};

use rupal_component::gettext::{PoStreamReader, PoValue};

fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .expect("workspace root")
}

#[test]
fn committed_catalog_is_current() {
    let root = workspace_root();
    let catalog = rupal_cli::catalog::build(&root).expect("build the catalog");
    let pot = catalog.to_pot(rupal_cli::catalog::PROJECT);
    let path = root.join(rupal_cli::catalog::POT_PATH);
    if std::env::var_os("RUPAL_CATALOG_UPDATE").is_some() {
        std::fs::write(&path, &pot).expect("write the catalog");
        eprintln!(
            "catalog: {} strings written to {}",
            catalog.len(),
            path.display()
        );
        return;
    }
    let committed = std::fs::read_to_string(&path).unwrap_or_default();
    assert!(
        committed == pot,
        "translations/rupal.pot is not current ({} strings built). Run \
         RUPAL_CATALOG_UPDATE=1 cargo test -p rupal-cli --test catalog and commit the file.",
        catalog.len()
    );
    // The binary carries the same file (`rupal locale:extract`).
    assert_eq!(rupal_cli::catalog::POT, committed);
}

/// The catalog holds Rupal's own strings (help topics, product wording) and
/// not the Drupal product wording they replace; the locale module's `.po`
/// reader (`rupal locale:import`) reads every item.
#[test]
fn catalog_is_a_po_file_of_rupal_strings() {
    let pot = rupal_cli::catalog::POT;
    if pot.is_empty() {
        // First run before RUPAL_CATALOG_UPDATE=1: the test above fails.
        return;
    }
    for s in [
        "msgid \"Getting started with Rupal\"",
        "msgid \"Powered by Rupal\"",
        "msgid \"Skip to main content\"",
        "msgid \"Save configuration\"",
        "msgid_plural \"Only @count items can be selected.\"",
    ] {
        assert!(pot.contains(s), "{s}");
    }
    for s in [
        "msgid \"Powered by Drupal\"",
        "msgid \"Welcome to Drupal Core\"",
    ] {
        assert!(!pot.contains(s), "{s}");
    }
    let mut reader =
        PoStreamReader::open(pot.as_bytes().to_vec(), Some("de".into())).expect("open the catalog");
    assert!(reader.header().is_some());
    let mut items = 0;
    while let Some(item) = reader.read_item().expect("read an item") {
        match item.source {
            Some(PoValue::Text(s)) => assert!(!s.is_empty()),
            Some(PoValue::List(l)) => assert_eq!(l.len(), 2),
            None => panic!("item without source"),
        }
        items += 1;
    }
    assert!(reader.errors().is_empty(), "{:?}", reader.errors());
    let msgids = pot.matches("\nmsgid ").count();
    // The header's empty msgid is not an item.
    assert_eq!(items + 1, msgids);
    assert!(items > 2000, "{items} strings");
}

/// The `hook_help()` texts of the module crates go through `t()` with PHP's
/// source strings (a site's Drupal `.po` translates them), and the catalog
/// lists Rupal's wording of the ones that send users to drupal.org.
#[test]
fn module_help_texts_are_in_the_catalog() {
    let pot = rupal_cli::catalog::POT;
    if pot.is_empty() {
        return;
    }
    let mut reader = PoStreamReader::open(pot.as_bytes().to_vec(), None).expect("open");
    let mut sources = std::collections::BTreeSet::new();
    while let Some(item) = reader.read_item().expect("read an item") {
        if let Some(PoValue::Text(s)) = item.source {
            sources.insert(s);
        }
    }
    for s in [
        // node, user, block, system, taxonomy, language, menu_ui, filter,
        // image, config, dblog, block_content, update.
        "Individual content types can have different fields, behaviors, and permissions assigned to them.",
        "This web page allows administrators to register new users. Users' email addresses and usernames must be unique.",
        "Demonstrate block regions (@theme)",
        "This page shows you all available administration tasks for each module.",
        "Taxonomy is for categorizing content. Terms are grouped into vocabularies. For example, a vocabulary called \"Fruit\" would contain the terms \"Apple\" and \"Banana\".",
        "The site default language can also be set. It is not recommended to change the default language on a working site. <a href=\":language-detection\">Configure the Selected language</a> setting on the detection and selection page to change the fallback language for language selection.",
        "Each menu has a corresponding block that is managed on the <a href=\":blocks\">Block layout page</a>.",
        "Text formats are presented on content editing pages in the order defined on this page. The first format available to a user will be selected by default.",
        "Image styles commonly provide thumbnail sizes by scaling and cropping images, but can also add various effects before an image is displayed. When an image is displayed with a style, a new file is created and the original image is left unchanged.",
        "Choose a configuration item to display its YAML structure.",
        "The Database Logging module logs system events in the site database.",
        "The Block module allows you to place blocks in regions of your installed themes, and configure block settings.",
        "Here you can find information about available updates for your installed modules and themes. Note that each module or theme is part of a \"project\", which may or may not have the same name, and might include multiple modules or themes within it.",
    ] {
        assert!(sources.contains(s), "not in the catalog: {s}");
    }
    // Drupal's wording that the wording table replaces is not listed.
    for s in [
        "The Database Logging module logs system events in the Drupal database. For more information, see the <a href=\":dblog\">online documentation for the Database Logging module</a>.",
        "Add <a href=\":modules\">contributed modules</a> to extend your site's functionality.",
    ] {
        assert!(!sources.contains(s), "Drupal wording in the catalog: {s}");
    }
}
