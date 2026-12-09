//! The route table, the menu links, local tasks and actions and the
//! extension list come from Rust declarations: built here with no docroot and no Drupal checkout (no API below
//! takes a path; the test does not read `RUPAL_DRUPAL_ROOT`).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use rupal_http::routes::{RouteSource, RouteTable};
use rupal_menu::Extension;
use rupal_menu::tasks::{ThemeInfo, local_action_definitions, local_task_definitions};

/// The modules of the standard profile and their dependencies (from the
/// declared info: `install` and `dependencies`), plus the profile.
fn standard_modules() -> Vec<String> {
    let profile = rupal_extension::find("standard").unwrap();
    let mut todo: Vec<String> = profile
        .info_get("install")
        .unwrap()
        .strings()
        .into_iter()
        .map(rupal_extension::dependency_name)
        .chain(profile.dependency_names())
        .collect();
    let mut out: Vec<String> = Vec::new();
    while let Some(m) = todo.pop() {
        if out.contains(&m) {
            continue;
        }
        let ext = rupal_extension::find(&m).unwrap_or_else(|| panic!("{m} is not declared"));
        todo.extend(ext.dependency_names());
        out.push(m);
    }
    out.sort();
    out.push("standard".to_owned());
    out
}

#[test]
fn extension_list_without_docroot() {
    assert_eq!(rupal_extension::core().len(), 75);
    let modules = standard_modules();
    assert!(modules.len() > 30, "{}", modules.len());
    for m in ["system", "user", "node", "views", "field_ui", "path_alias"] {
        assert!(modules.iter().any(|x| x == m), "{m}");
    }
    assert_eq!(
        rupal_extension::path("olivero"),
        None,
        "Drupal 12 has no olivero"
    );
    assert_eq!(
        rupal_extension::path("default_admin").as_deref(),
        Some("core/themes/default_admin")
    );
}

#[test]
fn route_table_without_docroot() {
    let modules = standard_modules();
    let table = RouteTable::build(&modules, &[]).unwrap();
    assert!(table.len() > 300, "{} routes", table.len());
    for (route, module, source) in [
        ("system.cron_settings", "system", RouteSource::StaticYaml),
        ("system.admin", "system", RouteSource::Attribute),
        ("entity.node.canonical", "node", RouteSource::Dynamic),
        ("node.add", "node", RouteSource::Dynamic),
        ("user.register", "user", RouteSource::StaticYaml),
        ("user.login", "user", RouteSource::Attribute),
        (
            "entity.taxonomy_vocabulary.collection",
            "taxonomy",
            RouteSource::Dynamic,
        ),
    ] {
        assert_eq!(table.owner(route), Some((module, source)), "{route}");
    }
    let m = table
        .router()
        .match_request(&rupal_routing::MatchRequest::get("/node/1/edit"))
        .unwrap();
    assert_eq!(m.route_name.as_str(), "entity.node.edit_form");
}

#[test]
fn menu_definitions_without_docroot() {
    let modules = standard_modules();
    let extensions: Vec<Extension> = modules.iter().map(|m| Extension::declared(m)).collect();
    let themes = [ThemeInfo {
        name: "default_admin".into(),
        label: "Default Admin".into(),
        has_ui: true,
    }];
    let tasks = local_task_definitions(&extensions, &themes, "default_admin").unwrap();
    assert!(tasks.iter().any(|t| t.id == "entity.node.edit_form"));
    let actions = local_action_definitions(&extensions).unwrap();
    assert!(actions.iter().any(|a| a.id == "node.add_page"));

    let table = RouteTable::build(&modules, &[]).unwrap();
    let route_exists = |name: &str| table.router().provider().route_by_name(name).is_some();
    let overrides = rupal_php_compat::PhpArray::new();
    let links = rupal_menu::links::discover(&rupal_menu::links::DiscoveryInput {
        extensions: &extensions,
        node_types: &[],
        route_exists: &route_exists,
        static_overrides: &overrides,
        menu_link_content: Vec::new(),
        views: Vec::new(),
        create_links_weight: 0,
    })
    .unwrap();
    let admin = links
        .iter()
        .find(|l| l.id == "system.admin_config")
        .unwrap();
    assert_eq!(admin.parent, "system.admin");
    let rows = rupal_menu::links::rebuild_rows(&links);
    assert!(rows.len() > 50, "{} menu_tree rows", rows.len());
}
