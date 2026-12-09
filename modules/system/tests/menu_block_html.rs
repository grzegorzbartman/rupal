//! `SystemMenuBlock`'s render array (`MenuLinkTree::build()`) rendered under
//! default_admin equals PHP's `renderInIsolation()` of the block build
//! (golden `crates/rupal-menu/tests/fixtures/menu_block.json`, made by
//! `menu_block.php` on the reference site as anonymous; the items, flags and
//! cacheability are checked by rupal-menu's `system_menu_block_matches_php`).
//!
//! The theme registry is rupal-theme's fixture registry of default_admin; the
//! templates come from the Drupal source (`RUPAL_DRUPAL_ROOT`, default
//! `<checkout>/tmp/drupal`; skipped when it is missing).
// The legacy Drupal-theme path: Twig templates of the Drupal source.
#![cfg(feature = "drupal-themes")]
// Test helpers unwrap fixture data.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

#[path = "../../../crates/rupal-theme/tests/common/mod.rs"]
#[allow(dead_code, clippy::all)]
mod theme_common;

use std::collections::HashMap;
use std::sync::Arc;

use rupal_cache::{CacheContextsManager, FixedCacheContext};
use rupal_menu::block::MenuItem;
use rupal_module_system::blocks::menu_build;
use rupal_page::PageContext;
use rupal_php_compat::{PhpArray, Value};
use rupal_render::{CallbackRegistry, Renderer};
use rupal_routing::{RouteProvider, Url, UrlContext, UrlGenerator};
use rupal_theme::{ActiveTheme, PreprocessRegistry, Registry, TwigThemeManager};
use serde_json::Value as J;

fn drupal_root() -> Option<std::path::PathBuf> {
    rupal_test_support::drupal_root_with("core/themes/default_admin")
}

/// The routes of the golden menus' links.
const ROUTES: &[u8] = b"'<front>':\n  path: '/'\n  requirements:\n    _access: 'TRUE'\nuser.login:\n  path: '/user/login'\n  requirements:\n    _access: 'TRUE'\n";

fn theme_manager(root: &std::path::Path, routes: Arc<RouteProvider>) -> Arc<TwigThemeManager> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../crates/rupal-theme/tests/fixtures/registry.json");
    let data: J = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let registry = Registry::build(&theme_common::registry_input(&data, "default_admin"));
    let mut extension_paths = HashMap::new();
    for m in data["modules"].as_array().unwrap() {
        extension_paths.insert(
            m["module"].as_str().unwrap().to_owned(),
            m["path"].as_str().unwrap().to_owned(),
        );
    }
    extension_paths.insert("default_admin".into(), "core/themes/default_admin".into());
    let module_list = data["module_list"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| m.as_str().unwrap().to_owned())
        .collect();
    let active = ActiveTheme {
        name: "default_admin".into(),
        path: "core/themes/default_admin".into(),
        regions: Vec::new(),
    };
    let mut preprocess = PreprocessRegistry::with_core();
    let ctx = PageContext {
        theme: "default_admin".into(),
        ..PageContext::default()
    };
    rupal_page::themes::register_preprocess(&mut preprocess, Arc::new(ctx));
    Arc::new(
        TwigThemeManager::new(active, registry, extension_paths, module_list)
            .with_drupal_templates(root.to_path_buf())
            .with_preprocess(preprocess)
            .with_internal_paths({
                let routes = Arc::clone(&routes);
                move |url| match &url.target {
                    rupal_routing::UrlTarget::Route { name, parameters } => {
                        UrlGenerator::new(&routes, UrlContext::root("http", "localhost"))
                            .path_from_route(name, parameters)
                            .ok()
                            .map(|p| p.trim_start_matches('/').to_owned())
                    }
                    rupal_routing::UrlTarget::Unrouted { .. } => None,
                }
            })
            .with_urls(move |url| {
                UrlGenerator::new(&routes, UrlContext::root("http", "localhost"))
                    .to_string(url)
                    .ok()
            }),
    )
}

fn items(j: &J) -> Vec<MenuItem> {
    j.as_array()
        .unwrap()
        .iter()
        .map(|i| {
            let route = match i["url"].as_str().unwrap() {
                "/" => "<front>",
                "/user/login" => "user.login",
                other => panic!("no route for {other}"),
            };
            let mut options = PhpArray::new();
            options.insert("set_active_class", Value::Bool(true));
            MenuItem {
                id: i["id"].as_str().unwrap().to_owned(),
                title: i["title"].as_str().unwrap().to_owned(),
                url: Url::from_route(route, PhpArray::new(), options),
                is_expanded: i["is_expanded"].as_bool().unwrap(),
                is_collapsed: i["is_collapsed"].as_bool().unwrap(),
                in_active_trail: i["in_active_trail"].as_bool().unwrap(),
                below: items(&i["below"]),
            }
        })
        .collect()
}

#[tokio::test]
async fn menu_block_html_matches_php() {
    let Some(root) = drupal_root() else {
        return;
    };
    let golden: J = serde_json::from_str(include_str!(
        "../../../crates/rupal-menu/tests/fixtures/menu_block.json"
    ))
    .unwrap();
    let parsed = rupal_routing::parse_routing_yml(ROUTES).unwrap();
    let routes = Arc::new(RouteProvider::build(&parsed.routes, &[]).unwrap());
    let theme = theme_manager(&root, routes);
    let mut callbacks = CallbackRegistry::with_core();
    theme.register_link_callbacks(&mut callbacks);
    let mut contexts = CacheContextsManager::new();
    for id in ["route", "url", "languages", "user.roles"] {
        contexts.register(id, Arc::new(FixedCacheContext::new("x")));
    }
    let renderer = Renderer::builder()
        .callbacks(callbacks)
        .contexts(Arc::new(contexts))
        .theme(theme.clone())
        .build();
    let mut checked = 0;
    for case in golden["cases"].as_array().unwrap() {
        if case["build_cache"].is_null() {
            continue;
        }
        let menu = case["menu"].as_str().unwrap();
        let name = format!("{} {menu} {}", case["path"], case["config"]);
        let list = if case["items"].is_null() {
            Vec::new()
        } else {
            items(&case["items"])
        };
        let contexts: Vec<String> = case["build_cache"]["contexts"]
            .as_array()
            .unwrap()
            .iter()
            .map(|c| c.as_str().unwrap().to_owned())
            .collect();
        let mut el = menu_build(menu, &list, &contexts).unwrap();
        theme.reset_seen_ids();
        let html = renderer.render_root(&mut el).await.unwrap();
        assert_eq!(html, case["html"].as_str().unwrap(), "{name}");
        checked += 1;
    }
    assert!(checked >= 20, "{checked} cases");
    eprintln!("{checked} menu block renders equal");
}
