//! `#theme` render arrays rendered with `renderInIsolation()` under the
//! themes default_admin and stark: output bytes and bubbled `#cache` and
//! `#attached` equal PHP (`tests/fixtures/render.json`).
//!
//! The registry is the one Rust builds from `registry.json`; templates are
//! copies of the PHP files (`tests/fixtures/drupal/`); `Url` objects are
//! generated on the PHP router table of rupal-routing's fixtures.
// The legacy Drupal-theme path: Twig templates of the Drupal source.
#![cfg(feature = "drupal-themes")]
// Test helpers outside #[test] functions are not covered by clippy.toml allow-*-in-tests.
#![allow(clippy::unwrap_used, clippy::panic)]

mod common;

use std::collections::HashMap;
use std::sync::Arc;

use rupal_cache::{CacheContextsManager, FixedCacheContext};
use rupal_php_compat::{ArrayKey, PhpArray, Value};
use rupal_render::php_json::{array_to_json, value_from_json};
use rupal_render::{CallbackRegistry, Element, ElementInfoManager, Renderer};
use rupal_routing::{
    Route, RouteCollection, RouteDefinition, RouteName, RouteProvider, Url, UrlContext,
    UrlGenerator,
};
use rupal_theme::values::url_value;
use rupal_theme::{ActiveTheme, TwigThemeManager};
use serde_json::Value as Json;

fn json_value(j: &Json) -> Value {
    match j {
        Json::Object(o) if o.contains_key("__url") => {
            let u = &o["__url"];
            let options = common::array(&u["options"]);
            let url = match u.get("uri").and_then(Json::as_str) {
                Some(uri) => Url {
                    target: rupal_routing::UrlTarget::Unrouted {
                        uri: uri.to_owned(),
                        external: !uri.starts_with("base:"),
                    },
                    options: {
                        let mut o = options;
                        if !uri.starts_with("base:") {
                            o.insert("external", Value::Bool(true));
                        }
                        o
                    },
                },
                None => Url::from_route(
                    u["route"].as_str().unwrap(),
                    common::array(&u["params"]),
                    options,
                ),
            };
            url_value(&url)
        }
        Json::Object(o) if o.contains_key("__account") => {
            // AnonymousUserSession: preprocess reads only that it is anonymous.
            Value::Null
        }
        Json::Object(o) if !o.contains_key("__markup") => {
            let mut a = PhpArray::new();
            for (k, v) in o {
                a.insert(ArrayKey::php(k.as_bytes()), json_value(v));
            }
            Value::Array(a)
        }
        Json::Array(items) => {
            let mut a = PhpArray::new();
            for v in items {
                a.push(json_value(v));
            }
            Value::Array(a)
        }
        other => value_from_json(other),
    }
}

fn route_provider() -> RouteProvider {
    let path = common::fixtures().join("../../../rupal-routing/tests/fixtures/routes.json");
    let data: Json = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let mut routes = RouteCollection::new();
    for r in data["routes"].as_array().unwrap() {
        let requirements = r["requirements"]
            .as_object()
            .unwrap()
            .iter()
            .map(|(k, v)| (k.clone(), v.as_str().unwrap().to_owned()))
            .collect();
        let strings = |j: &Json| -> Vec<String> {
            j.as_array()
                .unwrap()
                .iter()
                .map(|s| s.as_str().unwrap().to_owned())
                .collect()
        };
        let route = Route::new(RouteDefinition {
            path: r["path"].as_str().unwrap().to_owned(),
            defaults: common::array(&r["defaults"]),
            requirements,
            options: common::array(&r["options"]),
            host: r["host"].as_str().unwrap().to_owned(),
            schemes: strings(&r["schemes"]),
            methods: strings(&r["methods"]),
            condition: r["condition"].as_str().unwrap().to_owned(),
        })
        .unwrap();
        routes.add(RouteName::new(r["name"].as_str().unwrap()), route);
    }
    RouteProvider::build(&routes, &[]).unwrap()
}

/// The request context of `drush php:script` on the reference site.
fn url_context() -> UrlContext {
    UrlContext::root("http", "rupal-ref.ddev.site")
}

fn contexts() -> CacheContextsManager {
    let mut m = CacheContextsManager::new();
    for id in [
        "user",
        "user.roles",
        "user.permissions",
        "url",
        "url.path",
        "url.query_args",
        "theme",
        "route",
        "url.site",
    ] {
        m.register(id, Arc::new(FixedCacheContext::new("x")));
    }
    m.register("languages", Arc::new(FixedCacheContext::new("en")));
    m
}

fn manager(theme: &str, render: &Json, provider: Arc<RouteProvider>) -> Arc<TwigThemeManager> {
    let data = common::load("registry.json");
    let registry = common::build_registry(theme);
    let mut extension_paths = HashMap::new();
    for m in data["modules"].as_array().unwrap() {
        extension_paths.insert(
            m["module"].as_str().unwrap().to_owned(),
            m["path"].as_str().unwrap().to_owned(),
        );
    }
    for (name, t) in data["themes"].as_object().unwrap() {
        extension_paths.insert(name.clone(), t["path"].as_str().unwrap().to_owned());
    }
    let t = &render["themes"][theme];
    let active = ActiveTheme {
        name: theme.to_owned(),
        path: t["path"].as_str().unwrap().to_owned(),
        regions: t["regions"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| r.as_str().unwrap().to_owned())
            .collect(),
    };
    let module_list: Vec<String> = data["module_list"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| m.as_str().unwrap().to_owned())
        .collect();
    let m = TwigThemeManager::new(active, registry, extension_paths, module_list)
        .with_drupal_templates(common::fixtures().join("drupal"))
        .with_urls({
            let provider = provider.clone();
            move |url| {
                let generator = UrlGenerator::new(&provider, url_context());
                generator.to_string(url).ok()
            }
        })
        // The fixture renders with the route of /admin as the current route.
        .with_current_route(Some("system.admin".to_owned()))
        .with_internal_paths(move |url| {
            let generator = UrlGenerator::new(&provider, url_context());
            match &url.target {
                rupal_routing::UrlTarget::Route { name, parameters } => {
                    generator.path_from_route(name, parameters).ok()
                }
                rupal_routing::UrlTarget::Unrouted { .. } => None,
            }
        });
    Arc::new(m)
}

/// PHP encodes empty arrays as `{}` in the fixture.
fn normalize(j: &Json) -> Json {
    match j {
        Json::Object(o) if o.is_empty() => Json::Array(Vec::new()),
        Json::Object(o) => Json::Object(o.iter().map(|(k, v)| (k.clone(), normalize(v))).collect()),
        Json::Array(a) => Json::Array(a.iter().map(normalize).collect()),
        other => other.clone(),
    }
}

async fn run(theme: &str) -> (usize, usize, Vec<String>, Vec<String>, u64) {
    let render = common::load("render.json");
    let provider = Arc::new(route_provider());
    let theme_manager = manager(theme, &render, provider);
    let mut callbacks = CallbackRegistry::with_core();
    theme_manager.register_link_callbacks(&mut callbacks);
    // system_element_info_alter() (SystemHooks::elementInfoAlter()).
    let mut info = ElementInfoManager::with_core();
    info.alter(|types| {
        if let Some(page) = types.get_mut("page") {
            let mut wrapper = PhpArray::new();
            wrapper.insert("#weight", Value::Int(-1000));
            let mut wrappers = match page.get("#theme_wrappers") {
                Some(Value::Array(w)) => w.clone(),
                _ => PhpArray::new(),
            };
            wrappers.insert("off_canvas_page_wrapper", Value::Array(wrapper));
            page.insert("#theme_wrappers", Value::Array(wrappers));
        }
    });
    let renderer = Renderer::builder()
        .element_info(info)
        .callbacks(callbacks)
        .contexts(Arc::new(contexts()))
        .theme(theme_manager.clone())
        .build();
    let mut passed = 0;
    let mut failures = Vec::new();
    let cases = render["cases"].as_array().unwrap();
    let results = render["results"][theme].as_array().unwrap();
    for (case, php) in cases.iter().zip(results) {
        let name = case["name"].as_str().unwrap();
        theme_manager.reset_seen_ids();
        let Value::Array(input) = json_value(&case["input"]) else {
            panic!("{name}: not an array");
        };
        let mut el = match Element::from_php(&input) {
            Ok(e) => e,
            Err(e) => {
                failures.push(format!("{name}: input {e}"));
                continue;
            }
        };
        let result = renderer.render_in_isolation(&mut el).await;
        // PHP threw: Rust must fail with the same message.
        if let Some(exception) = php.get("exception").and_then(Json::as_str) {
            match result {
                Err(e) if e.to_string().contains(exception) => passed += 1,
                Err(e) => failures.push(format!("{name}: php {exception:?}, rust error {e}")),
                Ok(o) => failures.push(format!("{name}: php {exception:?}, rust {o:?}")),
            }
            continue;
        }
        let out = match result {
            Ok(o) => o,
            Err(e) => {
                failures.push(format!("{name}: error {e}"));
                continue;
            }
        };
        let cache = el
            .cache
            .as_ref()
            .map(|c| array_to_json(&c.to_php()))
            .unwrap_or(Json::Null);
        let attached = el
            .attached
            .as_ref()
            .map(array_to_json)
            .unwrap_or(Json::Null);
        let mut diffs = Vec::new();
        if out != php["output"].as_str().unwrap() {
            diffs.push(format!(
                "output\n    php:  {:?}\n    rust: {out:?}",
                php["output"].as_str().unwrap()
            ));
        }
        if normalize(&cache) != normalize(&php["cache"]) {
            diffs.push(format!("cache php {} rust {cache}", php["cache"]));
        }
        if normalize(&attached) != normalize(&php["attached"]) {
            diffs.push(format!("attached php {} rust {attached}", php["attached"]));
        }
        if diffs.is_empty() {
            passed += 1;
        } else {
            failures.push(format!("{name}: {}", diffs.join("\n  ")));
        }
    }
    (
        passed,
        results.len(),
        failures,
        theme_manager.missing_preprocess(),
        theme_manager.bridge_counts().in_place_arrays,
    )
}

#[tokio::test]
async fn theme_render_matches_php() {
    let mut report = Vec::new();
    let mut total_failures = 0;
    for theme in ["default_admin", "stark"] {
        let (passed, total, failures, missing, in_place) = run(theme).await;
        println!("{theme}: {passed}/{total} identical (output, #cache, #attached)");
        // The printed arrays rendered in place are part of the comparison.
        println!("  printed arrays rendered in place: {in_place}");
        assert!(in_place > 0, "{theme}: no in-place render");
        println!("  preprocess without a port: {missing:?}");
        assert!(
            missing.is_empty(),
            "{theme}: preprocess callbacks without a port or stub: {missing:?}"
        );
        for f in &failures {
            println!("  {f}");
        }
        total_failures += failures.len();
        report.push((theme, passed, total));
    }
    // The ratchet: the counts may only go up (docs/guides/theme.md).
    let min = [("default_admin", 85), ("stark", 85)];
    for ((theme, passed, _), (_, m)) in report.iter().zip(min) {
        assert!(*passed >= m, "{theme}: {passed} < {m}");
    }
    let _ = total_failures;
}

/// Many renders at once on a runtime with two workers: each template waits on
/// its template thread for the arrays it prints while its nested templates
/// run re-entrantly on the same thread; the bridge must not run out of
/// threads or deadlock (R5; `bridge_threads.rs`).
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn concurrent_renders_do_not_deadlock() {
    let tasks: Vec<_> = (0..24)
        .map(|_| tokio::spawn(async { run("default_admin").await.0 }))
        .collect();
    let all = async {
        let mut passed = Vec::new();
        for t in tasks {
            passed.push(t.await.unwrap());
        }
        passed
    };
    let passed = tokio::time::timeout(std::time::Duration::from_secs(300), all)
        .await
        .unwrap();
    assert!(passed.iter().all(|p| *p == 85), "{passed:?}");
}
