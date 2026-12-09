//! The pager of a view: the render array of `Full::render()` and its HTML
//! under default_admin equal PHP's (`fixtures/query_matrix.json`, the cases
//! with a pager: `pager_build`, `pager_html`).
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
use rupal_module_views::data::ViewsData;
use rupal_module_views::handlers::FilterEnv;
use rupal_module_views::{ViewConfig, ViewContext, ViewExecutable};
use rupal_page::PageContext;
use rupal_page::pager::PagerManager;
use rupal_render::php_json::value_from_json;
use rupal_render::{CallbackRegistry, Element, Renderer};
use rupal_routing::{RouteProvider, UrlContext, UrlGenerator};
use rupal_theme::{ActiveTheme, PreprocessRegistry, Registry, TwigThemeManager};
use serde_json::Value as J;

fn drupal_root() -> Option<std::path::PathBuf> {
    rupal_test_support::drupal_root_with("core/themes/default_admin")
}

fn theme_manager(root: &std::path::Path, ctx: PageContext) -> Arc<TwigThemeManager> {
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
    rupal_page::themes::register_preprocess(&mut preprocess, Arc::new(ctx));
    preprocess.register(
        "Drupal\\views\\Hook\\ViewsThemeHooks:preprocessViewsViewGridResponsive",
        |v, _| rupal_module_views::style::preprocess_views_view_grid_responsive(v),
    );
    // system.routing.yml `<none>`: links with only a query string.
    let none = rupal_routing::parse_routing_yml(
        b"'<none>':\n  path: ''\n  options:\n    _no_path: true\n  requirements:\n    _access: 'TRUE'\n",
    )
    .unwrap();
    let routes = Arc::new(RouteProvider::build(&none.routes, &[]).unwrap());
    Arc::new(
        TwigThemeManager::new(active, registry, extension_paths, module_list)
            .with_drupal_templates(root.to_path_buf())
            .with_preprocess(preprocess)
            .with_urls(move |url| {
                UrlGenerator::new(&routes, UrlContext::root("http", "localhost"))
                    .to_string(url)
                    .ok()
            }),
    )
}

fn view_for(case: &J, data: &ViewsData) -> ViewExecutable {
    let query: Vec<(String, String)> = case["query"]
        .as_object()
        .unwrap()
        .iter()
        .map(|(k, v)| (k.clone(), v.as_str().unwrap().to_owned()))
        .collect();
    let ctx = ViewContext {
        query,
        env: FilterEnv {
            bundles: vec![("article".into(), "Article".into())],
            substitutions: ViewContext::substitutions(1, &|_| true),
            ..FilterEnv::default()
        },
        items_per_page: case["items_per_page"].as_u64(),
        args: case["view_args"]
            .as_array()
            .map(|a| a.iter().map(|v| v.as_str().unwrap().to_owned()).collect())
            .unwrap_or_default(),
    };
    let config = ViewConfig::from_yaml(include_str!("fixtures/views.view.content.yml")).unwrap();
    ViewExecutable::new(config, "page_1", data, ctx).unwrap()
}

#[tokio::test]
async fn pager_matches_php() {
    let Some(root) = drupal_root() else {
        return;
    };
    let fixture: J = serde_json::from_str(include_str!("fixtures/query_matrix.json")).unwrap();
    let data = ViewsData::collect();
    let mut checked = 0;
    for case in fixture.as_array().unwrap() {
        if case["view"] != "content" || case["pager_build"].is_null() {
            continue;
        }
        let name = case["name"].as_str().unwrap();
        let mut view = view_for(case, &data);
        view.build(&data).unwrap();
        // The total comes from the PHP count (the database is not needed).
        let total = case["total_rows"]
            .as_u64()
            .or_else(|| case["total_rows"].as_str().and_then(|s| s.parse().ok()))
            .unwrap();
        view.pager.total_items = total;
        view.pager.update_page_info();

        let build = rupal_module_views::render::pager_element(&view).unwrap();
        let php_build = value_from_json(&case["pager_build"]);
        assert_eq!(
            rupal_render::php_json::value_to_json(&rupal_php_compat::Value::Array(build.clone())),
            rupal_render::php_json::value_to_json(&php_build),
            "{name}: pager render array"
        );

        let manager = Arc::new(PagerManager::new(view.ctx.query.clone()));
        manager.create_pager(total, view.pager.items_per_page, view.pager.element);
        let ctx = PageContext {
            pager: manager,
            theme: "default_admin".into(),
            ..PageContext::default()
        };
        let theme = theme_manager(&root, ctx);
        let mut callbacks = CallbackRegistry::with_core();
        theme.register_link_callbacks(&mut callbacks);
        let mut contexts = CacheContextsManager::new();
        for id in ["url.query_args", "route", "url", "languages"] {
            contexts.register(id, Arc::new(FixedCacheContext::new("x")));
        }
        let renderer = Renderer::builder()
            .callbacks(callbacks)
            .contexts(Arc::new(contexts))
            .theme(theme.clone())
            .build();
        theme.reset_seen_ids();
        let mut el = Element::from_php(&build).unwrap();
        let html = renderer.render_root(&mut el).await.unwrap();
        assert_eq!(
            html,
            case["pager_html"].as_str().unwrap(),
            "{name}: pager HTML"
        );
        checked += 1;
    }
    assert!(checked >= 9, "{checked} pager cases");
    eprintln!("{checked} pager cases equal");
}

/// umami's `recipes` view (`grid_responsive`): the
/// style set of two rows renders like PHP under default_admin, and the
/// `text` header area of `frontpage` is PHP's `processed_text` array
/// (`fixtures/grid_responsive.json`, drush php:script on a demo_umami site).
#[tokio::test]
async fn grid_responsive_and_text_area_match_php() {
    let Some(root) = drupal_root() else {
        return;
    };
    let fixture: J = serde_json::from_str(include_str!("fixtures/grid_responsive.json")).unwrap();
    let data = ViewsData::collect();
    let umami = root.join("core/profiles/demo_umami/config/install");
    let config = ViewConfig::from_yaml(
        &std::fs::read_to_string(umami.join("views.view.recipes.yml")).unwrap(),
    )
    .unwrap();
    let view = ViewExecutable::new(config, "page_1", &data, ViewContext::default()).unwrap();
    let rows = ["<p>One</p>", "<p>Two</p>"]
        .iter()
        .map(|m| {
            let mut a = rupal_php_compat::PhpArray::new();
            a.insert("#markup", rupal_php_compat::Value::str(m));
            a
        })
        .collect();
    let build = rupal_module_views::style::row_set(&view, rows);
    let ctx = PageContext {
        theme: "default_admin".into(),
        ..PageContext::default()
    };
    let theme = theme_manager(&root, ctx);
    let renderer = Renderer::builder()
        .callbacks(CallbackRegistry::with_core())
        .theme(theme.clone())
        .build();
    let mut el = Element::from_php(&build).unwrap();
    let html = renderer.render_root(&mut el).await.unwrap();
    assert_eq!(html, fixture["html"].as_str().unwrap());

    let front = ViewConfig::from_yaml(
        &std::fs::read_to_string(umami.join("views.view.frontpage.yml")).unwrap(),
    )
    .unwrap();
    let front = ViewExecutable::new(front, "page_1", &data, ViewContext::default()).unwrap();
    let area = &front.header.first().unwrap().item;
    let el = rupal_module_views::style::text_area(area, false)
        .unwrap()
        .unwrap();
    assert_eq!(
        rupal_render::php_json::value_to_json(&rupal_php_compat::Value::Array(el)),
        rupal_render::php_json::value_to_json(&value_from_json(&fixture["text_area"])),
    );
    assert!(
        rupal_module_views::style::text_area(area, true)
            .unwrap()
            .is_none()
    );
}
