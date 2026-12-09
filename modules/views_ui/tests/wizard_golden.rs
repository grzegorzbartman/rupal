//! The view config of the node wizard (`ViewAddForm` + `Node` wizard) equal
//! to PHP's, byte for byte after the schema cast (modulo the UUID).
//!
//! Goldens: `tests/fixtures/wizard.<id>.yml` = `drush config:get
//! views.view.<id>` after PHP's wizard on a standard scratch site with an
//! `article` type (`docs/guides/modules/views_ui.md`).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::PathBuf;

use rupal_config::schema::{SchemaRegistry, cast_config};
use rupal_module_views_ui::wizard::{BlockInput, PageInput, WizardInput, build_view};
use rupal_php_compat::{PhpArray, Value};

fn page(title: &str, path: &str, style: &str, row: &str, items: &str, pager: bool) -> PageInput {
    PageInput {
        title: title.into(),
        path: path.into(),
        style: style.into(),
        row: row.into(),
        items_per_page: items.into(),
        pager,
        link: None,
        feed: None,
    }
}

fn check(input: &WizardInput, registry: &SchemaRegistry) {
    let golden_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join(format!("tests/fixtures/wizard.{}.yml", input.id));
    let golden = std::fs::read_to_string(&golden_path).expect("golden");
    let Ok(Value::Array(golden_values)) = rupal_yaml::decode(golden.as_bytes()) else {
        panic!("golden yaml");
    };
    let built = build_view(input);
    // ConfigEntity::create() + toArray(): uuid, langcode, status first.
    let mut values = PhpArray::new();
    values.insert("uuid", golden_values.get("uuid").cloned().expect("uuid"));
    values.insert("langcode", Value::str("en"));
    values.insert("status", Value::Bool(true));
    for (k, v) in built.iter() {
        values.insert(k.clone(), v.clone());
    }
    let cast = cast_config(
        registry,
        &format!("views.view.{}", input.id),
        &Value::Array(values),
    )
    .expect("cast");
    let yaml = rupal_yaml::encode(&cast).expect("encode");
    assert_eq!(yaml, golden, "views.view.{}", input.id);
}

#[test]
fn wizard_views_equal_php() {
    // The schema declarations of the crates of the view's plugins.
    use rupal_module_node as _;
    use rupal_module_user as _;
    use rupal_module_views as _;
    let registry = SchemaRegistry::declared_all(&[]);
    // Fields row, mini pager, article filter, newest first (the journey).
    check(
        &WizardInput {
            wizard: "node".into(),
            label: "Articles VUI".into(),
            id: "vui_articles".into(),
            description: String::new(),
            bundle: "article".into(),
            sort: "node_field_data-created:DESC".into(),
            page: Some(page(
                "Articles VUI",
                "vui-articles",
                "default",
                "fields",
                "10",
                true,
            )),
            block: None,
            rest_export: None,
        },
        &registry,
    );
    // Teasers, no pager (some), all types.
    check(
        &WizardInput {
            wizard: "node".into(),
            label: "Teasers VUI".into(),
            id: "vui_teasers".into(),
            description: String::new(),
            bundle: "all".into(),
            sort: "node_field_data-created:DESC".into(),
            page: Some(page(
                "Teasers",
                "vui-teasers",
                "default",
                "teasers",
                "5",
                false,
            )),
            block: None,
            rest_export: None,
        },
        &registry,
    );
    // Linked titles in an HTML list, sorted by title, with a feed and a
    // block display.
    let mut titles = page(
        "Titles",
        "vui-titles",
        "html_list",
        "titles_linked",
        "10",
        true,
    );
    titles.feed = Some(("vui-titles.xml".into(), "node_rss".into()));
    check(
        &WizardInput {
            wizard: "node".into(),
            label: "Titles VUI".into(),
            id: "vui_titles".into(),
            description: "Some titles".into(),
            bundle: "article".into(),
            sort: "node_field_data-title:ASC".into(),
            page: Some(titles),
            block: Some(BlockInput {
                title: "Titles block".into(),
                style: "default".into(),
                row: "titles_linked".into(),
                items_per_page: "5".into(),
                pager: false,
            }),
            rest_export: None,
        },
        &registry,
    );
}

/// the `users` wizard (the default wizard of a site without node).
/// Goldens `wizard.uw_*.yml` from `tests/fixtures/users_wizard.php` on a
/// scratch site (`drush config:get`).
#[test]
fn users_wizard_views_equal_php() {
    use rupal_module_user as _;
    use rupal_module_views as _;
    let registry = SchemaRegistry::declared_all(&[]);
    // Fields row, mini pager, newest first.
    check(
        &WizardInput {
            wizard: "users".into(),
            label: "Uw page".into(),
            id: "uw_page".into(),
            description: String::new(),
            bundle: String::new(),
            sort: "created:DESC".into(),
            page: Some(page("Users UW", "uw-page", "default", "fields", "10", true)),
            block: None,
            rest_export: None,
        },
        &registry,
    );
    // User entity rows in an HTML list (no pager), a table block, unsorted.
    check(
        &WizardInput {
            wizard: "users".into(),
            label: "Uw mixed".into(),
            id: "uw_mixed".into(),
            description: String::new(),
            bundle: String::new(),
            sort: "none".into(),
            page: Some(page(
                "Members UW",
                "uw-mixed",
                "html_list",
                "entity:user",
                "5",
                false,
            )),
            block: Some(BlockInput {
                title: "Members block UW".into(),
                style: "table".into(),
                row: String::new(),
                items_per_page: "5".into(),
                pager: false,
            }),
            rest_export: None,
        },
        &registry,
    );
}

/// "Provide a REST export" of the node and users wizards
/// (`restExportDisplayOptions()`: the display's options become the
/// defaults when there is no page or block, else they override them).
/// Goldens `wizard.vr_*.yml` from `parity/views-plugins/rest_export/
/// setup.php` on the REST export scratch site (`scratch.sh config`).
#[test]
fn rest_export_wizard_views_equal_php() {
    use rupal_module_node as _;
    use rupal_module_rest as _;
    use rupal_module_user as _;
    use rupal_module_views as _;
    let registry = SchemaRegistry::declared_all(&[]);
    let mut both = page(
        "Articles VR",
        "vr-both",
        "default",
        "titles_linked",
        "10",
        true,
    );
    both.link = None;
    // A page and a REST export (the export overrides).
    check(
        &WizardInput {
            wizard: "node".into(),
            label: "Vr both".into(),
            id: "vr_both".into(),
            description: String::new(),
            bundle: "article".into(),
            sort: "node_field_data-created:DESC".into(),
            page: Some(both),
            block: None,
            rest_export: Some("vr-both/rest".into()),
        },
        &registry,
    );
    // Only a REST export: its options become the defaults.
    check(
        &WizardInput {
            wizard: "node".into(),
            label: "Vr rest".into(),
            id: "vr_rest".into(),
            description: String::new(),
            bundle: "all".into(),
            sort: "node_field_data-title:ASC".into(),
            page: None,
            block: None,
            rest_export: Some("vr-rest".into()),
        },
        &registry,
    );
    // A block and a REST export.
    check(
        &WizardInput {
            wizard: "node".into(),
            label: "Vr block".into(),
            id: "vr_block".into(),
            description: String::new(),
            bundle: "all".into(),
            sort: "node_field_data-created:DESC".into(),
            page: None,
            block: Some(BlockInput {
                title: "Block VR".into(),
                style: "html_list".into(),
                row: "titles".into(),
                items_per_page: "5".into(),
                pager: false,
            }),
            rest_export: Some("vr-block".into()),
        },
        &registry,
    );
    // The users wizard: a page and a REST export.
    check(
        &WizardInput {
            wizard: "users".into(),
            label: "Vr users".into(),
            id: "vr_users".into(),
            description: String::new(),
            bundle: String::new(),
            sort: "created:DESC".into(),
            page: Some(page(
                "Users VR", "vr-users", "default", "fields", "10", true,
            )),
            block: None,
            rest_export: Some("vr-users/rest".into()),
        },
        &registry,
    );
}
