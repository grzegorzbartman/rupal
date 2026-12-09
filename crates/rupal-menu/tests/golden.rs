//! Golden data from PHP Drupal 12.0.0-rc1 (reference site, standard profile;
//! `tests/fixtures/generate.sh`, read-only on the site).
//!
//! - menu link definitions and the `menu_tree` rows of `rebuild()`
//! - local task and local action definitions, tasks/actions per path (uid 1)
//! - path-based breadcrumbs
//! - admin blocks (`SystemManager::getAdminBlock()`: load, access, sort)
//!
//! Routes come from the router table fixture of rupal-routing.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use rupal_menu::breadcrumb::{BreadcrumbEnv, MatchedPath};
use rupal_menu::links::{DiscoveryInput, Extension, discover, rebuild_rows};
use rupal_menu::tasks::{
    LocalTaskManager, ThemeInfo, actions_for_route, local_action_definitions,
    local_task_definitions,
};
use rupal_menu::tree::{LinkContext, check_access, generate_index_and_sort, link_title, link_url};
use rupal_menu::{MenuError, MenuTreeParameters, MenuTreeStorage, RouteAccessChecker, Title};
use rupal_php_compat::{ArrayKey, PhpArray, Value};
use rupal_routing::{
    MatchRequest, Route, RouteAlias, RouteCollection, RouteDefinition, RouteName, RouteProvider,
    Router, UrlContext, UrlGenerator,
};
use serde_json::Value as Json;

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
}

fn load() -> Json {
    serde_json::from_str(&std::fs::read_to_string(fixtures().join("menu.json")).unwrap()).unwrap()
}

fn to_value(j: &Json) -> Value {
    match j {
        Json::Null => Value::Null,
        Json::Bool(b) => Value::Bool(*b),
        Json::Number(n) => match n.as_i64() {
            Some(i) => Value::Int(i),
            None => Value::Float(n.as_f64().unwrap()),
        },
        Json::String(s) => Value::str(s),
        Json::Array(a) => {
            let mut arr = PhpArray::new();
            for v in a {
                arr.push(to_value(v));
            }
            Value::Array(arr)
        }
        Json::Object(o) => {
            let mut arr = PhpArray::new();
            for (k, v) in o {
                arr.insert(ArrayKey::php(k.as_bytes()), to_value(v));
            }
            Value::Array(arr)
        }
    }
}

fn to_array(j: &Json) -> PhpArray {
    match to_value(j) {
        Value::Array(a) => a,
        _ => PhpArray::new(),
    }
}

fn strings(j: &Json) -> Vec<String> {
    j.as_array()
        .unwrap()
        .iter()
        .map(|s| s.as_str().unwrap().to_owned())
        .collect()
}

/// The router of the PHP router table (rupal-routing fixture).
fn router() -> Router {
    let path =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../rupal-routing/tests/fixtures/routes.json");
    let data: Json = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let mut routes = RouteCollection::new();
    for r in data["routes"].as_array().unwrap() {
        let requirements = r["requirements"]
            .as_object()
            .unwrap()
            .iter()
            .map(|(k, v)| (k.clone(), v.as_str().unwrap().to_owned()))
            .collect();
        let route = Route::new(RouteDefinition {
            path: r["path"].as_str().unwrap().to_owned(),
            defaults: to_array(&r["defaults"]),
            requirements,
            options: to_array(&r["options"]),
            host: r["host"].as_str().unwrap().to_owned(),
            schemes: strings(&r["schemes"]),
            methods: strings(&r["methods"]),
            condition: r["condition"].as_str().unwrap().to_owned(),
        })
        .unwrap();
        routes.add(RouteName::new(r["name"].as_str().unwrap()), route);
    }
    let aliases: Vec<RouteAlias> = data["aliases"]
        .as_object()
        .unwrap()
        .iter()
        .map(|(k, v)| RouteAlias {
            name: RouteName::new(k.clone()),
            target: RouteName::new(v.as_str().unwrap()),
            deprecated: None,
        })
        .collect();
    let mut provider = RouteProvider::build(&routes, &aliases).unwrap();
    provider.set_masks(
        data["masks"]
            .as_array()
            .unwrap()
            .iter()
            .map(|m| m.as_i64().unwrap())
            .collect(),
    );
    Router::new(provider)
}

fn extensions(data: &Json) -> Vec<Extension> {
    data["modules"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| Extension::declared(m["name"].as_str().unwrap()))
        .collect()
}

fn php_title(j: &Json) -> String {
    match j {
        Json::Object(o) => o["__translatable"].as_str().unwrap().to_owned(),
        Json::String(s) => s.clone(),
        _ => String::new(),
    }
}

fn definitions(data: &Json, router: &Router) -> Vec<rupal_menu::MenuLinkDefinition> {
    let exts = extensions(data);
    let node_types: Vec<(String, String, i64)> = data["node_types"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| {
            (
                t["id"].as_str().unwrap().to_owned(),
                t["label"].as_str().unwrap().to_owned(),
                t["weight"].as_i64().unwrap(),
            )
        })
        .collect();
    let overrides = to_array(&data["static_overrides"]);
    let exists = |r: &str| router.provider().route_by_name(r).is_some();
    discover(&DiscoveryInput {
        extensions: &exts,
        node_types: &node_types,
        route_exists: &exists,
        static_overrides: &overrides,
        menu_link_content: Vec::new(),
        views: Vec::new(),
        create_links_weight: 0,
    })
    .unwrap()
}

#[test]
fn menu_link_definitions_match_php() {
    let data = load();
    let router = router();
    let defs = definitions(&data, &router);
    let php = data["menu_link_definitions"].as_object().unwrap();
    let mut diffs = Vec::new();
    assert_eq!(defs.len(), php.len(), "definition count");
    for d in &defs {
        let Some(p) = php.get(&d.id) else {
            diffs.push(format!("{}: not in PHP", d.id));
            continue;
        };
        let checks = [
            (
                "menu_name",
                d.menu_name.clone(),
                p["menu_name"].as_str().unwrap_or_default().to_owned(),
            ),
            (
                "parent",
                d.parent.clone(),
                p["parent"].as_str().unwrap_or_default().to_owned(),
            ),
            (
                "route_name",
                d.route_name.clone(),
                p["route_name"].as_str().unwrap_or_default().to_owned(),
            ),
            ("title", d.title.text().to_owned(), php_title(&p["title"])),
            (
                "description",
                d.description.text().to_owned(),
                php_title(&p["description"]),
            ),
            ("weight", d.weight.to_string(), p["weight"].to_string()),
            (
                "provider",
                d.provider.clone(),
                p["provider"].as_str().unwrap_or_default().to_owned(),
            ),
            (
                "class",
                d.class.clone(),
                p["class"]
                    .as_str()
                    .unwrap_or_default()
                    .trim_start_matches('\\')
                    .to_owned(),
            ),
        ];
        for (k, a, b) in checks {
            if a != b {
                diffs.push(format!("{}.{k}: rust {a:?} php {b:?}", d.id));
            }
        }
    }
    assert!(
        diffs.is_empty(),
        "{} differences:\n{}",
        diffs.len(),
        diffs.join("\n")
    );
}

fn unhex(s: &str) -> Vec<u8> {
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
        .collect()
}

#[test]
fn rebuild_rows_match_php_menu_tree() {
    let data = load();
    let router = router();
    let rows = rebuild_rows(&definitions(&data, &router));
    let php = data["menu_tree"].as_array().unwrap();
    assert_eq!(rows.len(), php.len(), "row count");
    let by_mlid: HashMap<i64, String> = rows.iter().map(|r| (r.mlid, r.link.id.clone())).collect();
    let mut diffs = Vec::new();
    for p in php {
        let id = p["id"].as_str().unwrap();
        let Some(r) = rows.iter().find(|r| r.link.id == id) else {
            diffs.push(format!("{id}: missing"));
            continue;
        };
        let int = |k: &str| {
            p[k].as_str()
                .map_or_else(|| p[k].to_string(), str::to_owned)
        };
        let checks = [
            ("menu_name", r.link.menu_name.clone(), int("menu_name")),
            ("parent", r.link.parent.clone(), int("parent")),
            ("route_name", r.link.route_name.clone(), int("route_name")),
            (
                "route_param_key",
                r.route_param_key.clone(),
                int("route_param_key"),
            ),
            ("url", r.link.url.clone(), int("url")),
            ("class", r.link.class.clone(), int("class")),
            ("form_class", r.link.form_class.clone(), int("form_class")),
            ("provider", r.link.provider.clone(), int("provider")),
            (
                "enabled",
                i32::from(r.link.enabled).to_string(),
                int("enabled"),
            ),
            (
                "discovered",
                i32::from(r.discovered).to_string(),
                int("discovered"),
            ),
            (
                "expanded",
                i32::from(r.link.expanded).to_string(),
                int("expanded"),
            ),
            ("weight", r.link.weight.to_string(), int("weight")),
            (
                "has_children",
                i32::from(r.has_children).to_string(),
                int("has_children"),
            ),
            ("depth", r.depth.to_string(), int("depth")),
            (
                "path",
                r.path_ids(&by_mlid).join(">"),
                strings(&p["path"]).join(">"),
            ),
        ];
        for (k, a, b) in checks {
            if a != b {
                diffs.push(format!("{id}.{k}: rust {a:?} php {b:?}"));
            }
        }
        for (k, bytes) in r.serialized() {
            let want = unhex(p[k].as_str().unwrap_or_default());
            if bytes != want {
                diffs.push(format!(
                    "{id}.{k}: rust {} php {}",
                    String::from_utf8_lossy(&bytes),
                    String::from_utf8_lossy(&want)
                ));
            }
        }
    }
    assert!(
        diffs.is_empty(),
        "{} differences:\n{}",
        diffs.len(),
        diffs.join("\n")
    );
}

fn themes(data: &Json) -> Vec<ThemeInfo> {
    data["themes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| ThemeInfo {
            name: t["name"].as_str().unwrap().to_owned(),
            label: t["label"].as_str().unwrap().to_owned(),
            has_ui: t["has_ui"].as_bool().unwrap(),
        })
        .collect()
}

#[test]
fn local_task_and_action_definitions_match_php() {
    let data = load();
    let exts = extensions(&data);
    let tasks = local_task_definitions(
        &exts,
        &themes(&data),
        data["default_theme"].as_str().unwrap(),
    )
    .unwrap();
    let php = data["local_task_definitions"].as_object().unwrap();
    let mut diffs = Vec::new();
    let rust_ids: Vec<&str> = tasks.iter().map(|t| t.id.as_str()).collect();
    let php_ids: Vec<&str> = php.keys().map(String::as_str).collect();
    if rust_ids != php_ids {
        diffs.push(format!("ids/order: rust {rust_ids:?}\nphp {php_ids:?}"));
    }
    for t in &tasks {
        let Some(p) = php.get(&t.id) else { continue };
        let checks = [
            (
                "route_name",
                t.route_name.clone(),
                p["route_name"].as_str().unwrap_or_default().to_owned(),
            ),
            (
                "base_route",
                t.base_route.clone(),
                p["base_route"].as_str().unwrap_or_default().to_owned(),
            ),
            (
                "parent_id",
                t.parent_id.clone().unwrap_or_default(),
                p["parent_id"].as_str().unwrap_or_default().to_owned(),
            ),
            ("title", t.title.text().to_owned(), php_title(&p["title"])),
            (
                "weight",
                t.weight.map(|w| w.to_string()).unwrap_or_default(),
                p["weight"]
                    .as_f64()
                    .map(|w| w.to_string())
                    .unwrap_or_default(),
            ),
        ];
        for (k, a, b) in checks {
            if a != b {
                diffs.push(format!("task {}.{k}: rust {a:?} php {b:?}", t.id));
            }
        }
    }
    let actions = local_action_definitions(&exts).unwrap();
    let php = data["local_action_definitions"].as_object().unwrap();
    let rust_ids: Vec<&str> = actions.iter().map(|t| t.id.as_str()).collect();
    let php_ids: Vec<&str> = php.keys().map(String::as_str).collect();
    if rust_ids != php_ids {
        diffs.push(format!("action ids: rust {rust_ids:?}\nphp {php_ids:?}"));
    }
    for a in &actions {
        let Some(p) = php.get(&a.id) else { continue };
        if a.appears_on != strings(&p["appears_on"]) || a.title.text() != php_title(&p["title"]) {
            diffs.push(format!("action {}", a.id));
        }
    }
    assert!(
        diffs.is_empty(),
        "{} differences:\n{}",
        diffs.len(),
        diffs.join("\n")
    );
}

#[test]
fn local_tasks_and_actions_per_path_match_php() {
    let data = load();
    let router = router();
    let exts = extensions(&data);
    let manager = LocalTaskManager::new(
        local_task_definitions(
            &exts,
            &themes(&data),
            data["default_theme"].as_str().unwrap(),
        )
        .unwrap(),
    );
    let actions = local_action_definitions(&exts).unwrap();
    let variables = |r: &str| -> Vec<String> {
        router
            .provider()
            .route_by_name(r)
            .map(|e| e.compiled.variables.clone())
            .unwrap_or_default()
    };
    let (mut paths, mut equal_tasks, mut equal_actions) = (0, 0, 0);
    let mut diffs = Vec::new();
    for p in data["paths"].as_array().unwrap() {
        let Some(route) = p["route"].as_str() else {
            continue;
        };
        paths += 1;
        let raw = to_array(&p["raw"]);
        let levels = manager.tasks(route, &raw, &variables);
        let mut ok = true;
        for level in 0..2 {
            let rust: Vec<(String, bool)> = levels
                .get(level)
                .map(|l| {
                    let mut l = l.clone();
                    l.sort_by_key(|t| t.definition.weight());
                    l.iter()
                        .map(|t| (t.definition.id.clone(), t.active))
                        .collect()
                })
                .unwrap_or_default();
            let php: Vec<(String, bool)> = p["tasks"][level]
                .as_array()
                .unwrap()
                .iter()
                .map(|t| {
                    (
                        t["id"].as_str().unwrap().to_owned(),
                        t["active"].as_bool().unwrap(),
                    )
                })
                .collect();
            let mut php_sorted = php.clone();
            php_sorted.sort();
            let mut rust_sorted = rust.clone();
            rust_sorted.sort();
            if rust_sorted != php_sorted {
                ok = false;
                diffs.push(format!(
                    "{} level {level}: rust {rust:?} php {php:?}",
                    p["path"]
                ));
            }
        }
        if ok {
            equal_tasks += 1;
        }
        let rust: Vec<&str> = actions_for_route(&actions, route)
            .iter()
            .map(|a| a.id.as_str())
            .collect();
        let php: Vec<&str> = p["actions"]
            .as_array()
            .unwrap()
            .iter()
            .map(|a| a["id"].as_str().unwrap())
            .collect();
        let (mut r, mut q) = (rust.clone(), php.clone());
        r.sort_unstable();
        q.sort_unstable();
        if r == q {
            equal_actions += 1;
        } else {
            diffs.push(format!("{} actions: rust {rust:?} php {php:?}", p["path"]));
        }
    }
    eprintln!(
        "local tasks: {equal_tasks}/{paths} paths equal; local actions: {equal_actions}/{paths}"
    );
    assert!(
        diffs.is_empty(),
        "{} differences:\n{}",
        diffs.len(),
        diffs.join("\n")
    );
}

/// Breadcrumb environment over the PHP router table: uid 1 (all access
/// checks pass), titles from `_title`.
struct Env<'a> {
    router: &'a Router,
    generator: UrlGenerator<'a>,
    attribute_titles: HashMap<String, String>,
}

/// `_title` of the declared attribute routes (`rupal_extension`).
fn attribute_titles() -> HashMap<String, String> {
    let mut out = HashMap::new();
    for ext in rupal_extension::core() {
        for r in ext.routes {
            if r.source != rupal_extension::RouteSource::Attribute {
                continue;
            }
            if let Some(t) =
                rupal_extension::val::get(r.defaults, "_title").and_then(|v| v.as_str())
            {
                out.insert(r.name.to_owned(), t.to_owned());
            }
        }
    }
    out
}

impl BreadcrumbEnv for Env<'_> {
    fn match_path(&self, path: &str) -> Option<MatchedPath> {
        let processed = self.router.process_path(path.as_bytes());
        let m = self
            .router
            .match_processed(&processed, &MatchRequest::get(path))
            .ok()?;
        let url = self
            .generator
            .to_string(&rupal_routing::Url::from_route(
                m.route_name.as_str(),
                m.raw_parameters.clone(),
                PhpArray::new(),
            ))
            .ok()?
            .url;
        Some(MatchedPath {
            route_name: m.route_name.as_str().to_owned(),
            url,
        })
    }

    fn access(&self, matched: &MatchedPath) -> Result<bool, MenuError> {
        let e = self
            .router
            .provider()
            .route_by_name(&matched.route_name)
            .unwrap();
        Ok(e.route
            .requirements()
            .iter()
            .all(|(k, v)| !(k == "_access" && v == "FALSE")))
    }

    fn title(&self, matched: &MatchedPath) -> Result<Option<String>, MenuError> {
        let e = self
            .router
            .provider()
            .route_by_name(&matched.route_name)
            .unwrap();
        if e.route.default("_title_callback").is_some() {
            return Err(MenuError::NotImplemented("_title_callback".into()));
        }
        // `#[Route]` titles are TranslatableMarkup objects in the router
        // fixture; rupal-http has their strings.
        if let Some(t) = self.attribute_titles.get(&matched.route_name) {
            return Ok(Some(t.clone()));
        }
        Ok(e.route
            .default("_title")
            .and_then(Value::as_str)
            .map(str::to_owned))
    }
}

#[test]
fn breadcrumbs_match_php() {
    let data = load();
    let router = router();
    let env = Env {
        router: &router,
        generator: UrlGenerator::new(
            router.provider(),
            UrlContext::root("http", "rupal-ref.ddev.site"),
        ),
        attribute_titles: attribute_titles(),
    };
    let front = data["front"].as_str().unwrap();
    let (mut total, mut equal, mut skipped) = (0, 0, 0);
    let mut diffs = Vec::new();
    for p in data["paths"].as_array().unwrap() {
        if p.get("route").is_none() {
            continue;
        }
        total += 1;
        let path = p["path"].as_str().unwrap();
        match rupal_menu::breadcrumb::path_based(path, front, false, "/", &env) {
            Ok(crumbs) => {
                let rust: Vec<(String, String)> =
                    crumbs.links.into_iter().map(|c| (c.text, c.url)).collect();
                let php: Vec<(String, String)> = p["breadcrumb"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|c| {
                        (
                            c["text"].as_str().unwrap().to_owned(),
                            c["url"].as_str().unwrap().to_owned(),
                        )
                    })
                    .collect();
                if rust == php {
                    equal += 1;
                } else {
                    diffs.push(format!("{path}: rust {rust:?} php {php:?}"));
                }
            }
            Err(MenuError::NotImplemented(_)) => skipped += 1,
            Err(e) => panic!("{path}: {e}"),
        }
    }
    eprintln!("breadcrumbs: {equal}/{total} equal, {skipped} need a title callback");
    assert!(
        diffs.is_empty(),
        "{} differences:\n{}",
        diffs.len(),
        diffs.join("\n")
    );
    assert!(equal >= 30, "too few compared: {equal}");
}

/// uid 1: every permission; `SystemAdminMenuBlockAccessCheck` ported.
struct Uid1<'a> {
    storage: &'a MenuTreeStorage,
    router: &'a Router,
}

impl std::fmt::Debug for Uid1<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Uid1")
    }
}

impl RouteAccessChecker for Uid1<'_> {
    fn check_named_route(&self, route: &str, params: &PhpArray) -> Result<bool, MenuError> {
        let has = |r: &str| {
            self.router.provider().route_by_name(r).is_some_and(|e| {
                e.route
                    .requirements()
                    .iter()
                    .any(|(k, _)| rupal_menu::tree::ADMIN_BLOCK_REQUIREMENTS.contains(&k.as_str()))
            })
        };
        if !has(route) {
            return Ok(true);
        }
        let ctx = LinkContext {
            authenticated: true,
        };
        let url_access = |l: &rupal_menu::MenuLinkDefinition| {
            self.check_named_route(
                &rupal_menu::tree::link_route_name(l, &ctx),
                &l.route_parameters,
            )
        };
        Ok(rupal_menu::tree::admin_menu_block_access(
            self.storage,
            route,
            params,
            &ctx,
            &has,
            &url_access,
        )?
        .unwrap_or(false))
    }
}

#[test]
fn admin_blocks_match_php() {
    let data = load();
    let router = router();
    let rows = rebuild_rows(&definitions(&data, &router));
    let storage = MenuTreeStorage::new(rows);
    let generator = UrlGenerator::new(
        router.provider(),
        UrlContext::root("http", "rupal-ref.ddev.site"),
    );
    let ctx = LinkContext {
        authenticated: true,
    };
    for (id, php) in data["admin_blocks"].as_object().unwrap() {
        let params = MenuTreeParameters::default()
            .root(id)
            .exclude_root()
            .top_level_only()
            .only_enabled_links();
        let mut tree = storage.load_tree("", &params);
        let checker = Uid1 {
            storage: &storage,
            router: &router,
        };
        check_access(&mut tree, &checker, &ctx).unwrap();
        let tree = generate_index_and_sort(tree, &ctx);
        let rust: Vec<(String, String, String, String)> = tree
            .iter()
            .filter(|(_, e)| e.access == Some(true))
            .map(|(k, e)| {
                (
                    k.clone(),
                    link_title(&e.link, &ctx),
                    e.link.description.text().to_owned(),
                    generator
                        .to_string(&link_url(&e.link, &ctx, false))
                        .unwrap()
                        .url,
                )
            })
            .collect();
        let php: Vec<(String, String, String, String)> = php
            .as_array()
            .unwrap()
            .iter()
            .map(|b| {
                (
                    b["key"].as_str().unwrap().to_owned(),
                    b["title"].as_str().unwrap().to_owned(),
                    b["description"].as_str().unwrap().to_owned(),
                    b["url"].as_str().unwrap().to_owned(),
                )
            })
            .collect();
        assert_eq!(rust, php, "admin block {id}");
    }
    let _ = Title::default();
}

/// Route access of an anonymous user for the links of the main and account
/// menus on the reference site (PHP: `user.page` and `user.logout` need a
/// logged-in user; `<front>` and `user.login` are open).
#[derive(Debug)]
struct Anonymous;

impl RouteAccessChecker for Anonymous {
    fn check_named_route(&self, route: &str, _params: &PhpArray) -> Result<bool, MenuError> {
        Ok(!matches!(route, "user.page" | "user.logout"))
    }
}

fn menu_items_json(items: &[rupal_menu::block::MenuItem], generator: &UrlGenerator<'_>) -> Json {
    Json::Array(
        items
            .iter()
            .map(|i| {
                serde_json::json!({
                    "id": i.id,
                    "title": i.title,
                    "url": generator.to_string(&i.url).unwrap().url,
                    "is_expanded": i.is_expanded,
                    "is_collapsed": i.is_collapsed,
                    "in_active_trail": i.in_active_trail,
                    "below": menu_items_json(&i.below, generator),
                })
            })
            .collect(),
    )
}

/// `SystemMenuBlock` (golden `menu_block.json`, made by `menu_block.php` on
/// the reference site as anonymous): the block's cache contexts and tags,
/// the active trail of three routes (`/` is the front page), the levels,
/// depths, `expand_all_items` and `ignore_active_trail`, and the items and
/// `#cache` of `MenuLinkTree::build()`, for the main, account and footer
/// menus.
#[test]
fn system_menu_block_matches_php() {
    use rupal_menu::block::{MenuBlockConfig, build_items};
    let data = load();
    let router = router();
    let storage = MenuTreeStorage::new(rebuild_rows(&definitions(&data, &router)));
    let generator = UrlGenerator::new(
        router.provider(),
        UrlContext::root("http", "rupal-ref.ddev.site"),
    );
    let ctx = LinkContext {
        authenticated: false,
    };
    let golden: Json =
        serde_json::from_str(&std::fs::read_to_string(fixtures().join("menu_block.json")).unwrap())
            .unwrap();
    let mut checked = 0;
    for case in golden["cases"].as_array().unwrap() {
        let menu = case["menu"].as_str().unwrap();
        let name = format!("{} {menu} {}", case["path"], case["config"]);
        let config = MenuBlockConfig::from_settings(&to_array(&case["configuration"]));
        assert_eq!(
            config.cache_contexts(menu),
            strings(&case["contexts"]),
            "{name}"
        );
        assert_eq!(
            MenuBlockConfig::cache_tags(menu),
            strings(&case["tags"]),
            "{name}"
        );
        let trail = storage.active_trail_ids(
            menu,
            case["route"].as_str().unwrap(),
            &to_array(&case["raw_parameters"]),
            case["is_front"].as_bool().unwrap(),
        );
        let tree = config
            .tree(&storage, menu, &trail, &Anonymous, &ctx)
            .unwrap();
        match tree {
            None => assert!(case["build_cache"].is_null(), "{name}: PHP built a menu"),
            Some(tree) => {
                let (items, contexts) = build_items(&tree, &ctx);
                let want = if case["items"].is_null() {
                    Json::Array(Vec::new())
                } else {
                    case["items"].clone()
                };
                assert_eq!(menu_items_json(&items, &generator), want, "{name}");
                assert_eq!(
                    contexts,
                    strings(&case["build_cache"]["contexts"]),
                    "{name}"
                );
                let tags = if items.is_empty() {
                    Vec::new()
                } else {
                    MenuBlockConfig::cache_tags(menu)
                };
                assert_eq!(tags, strings(&case["build_cache"]["tags"]), "{name}");
            }
        }
        checked += 1;
    }
    assert_eq!(checked, 45);
}
