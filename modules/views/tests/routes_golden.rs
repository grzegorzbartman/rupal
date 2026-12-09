//! The routes of the reference site's views (`ViewsRouteSubscriber`) equal
//! PHP's router table (`crates/rupal-routing/tests/fixtures/routes.json`):
//! path, methods, defaults, requirements and options (without the options
//! that the route compiler, the access manager and `AdminRouteSubscriber`
//! add) of the 8 `view.*` routes and the 5 routes that views take over.
//!
//! The view configs are `drush cget` exports of the reference site
//! (`fixtures/site_views/`); the routes they take over start as their
//! module definitions (system `#[Route]`, `dblog.routing.yml`, the entity
//! route providers).

// Test helpers unwrap fixture data.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use rupal_module_views::ViewConfig;
use rupal_module_views::routes::add_and_alter;
use rupal_render::php_json::value_to_json;
use rupal_routing::{Route, RouteCollection, parse_routing_yml};
use serde_json::{Map, Value as J};

const ORIGINALS: &str = r"
system.admin_content:
  path: '/admin/content'
  defaults:
    _controller: 'Drupal\system\Controller\SystemController::systemAdminMenuBlockPage'
    _title: 'Content'
  requirements:
    _permission: 'access administration pages'
dblog.overview:
  path: '/admin/reports/dblog'
  defaults:
    _controller: '\Drupal\dblog\Controller\DbLogController::overview'
    _title: 'Recent log messages'
  requirements:
    _permission: 'access site reports'
entity.user.collection:
  path: '/admin/people'
  defaults:
    _entity_list: 'user'
    _title: 'People'
  requirements:
    _permission: 'administer users'
entity.block_content.collection:
  path: '/admin/content/block'
  defaults:
    _entity_list: 'block_content'
    _title: 'Content blocks'
  requirements:
    _permission: 'access block library'
entity.taxonomy_term.canonical:
  path: '/taxonomy/term/{taxonomy_term}'
  defaults:
    _entity_view: 'taxonomy_term.full'
    _title_callback: '\Drupal\taxonomy\Controller\TaxonomyController::termTitle'
  requirements:
    _entity_access: 'taxonomy_term.view'
    taxonomy_term: '\d+'
  options:
    parameters:
      taxonomy_term:
        type: 'entity:taxonomy_term'
        converter: 'paramconverter.entity'
";

const DROP_OPTIONS: [&str; 4] = ["compiler_class", "utf8", "_access_checks", "_admin_route"];

fn normalize(path: &str, methods: J, defaults: J, requirements: J, options: J) -> J {
    let mut o = options.as_object().cloned().unwrap_or_default();
    for k in DROP_OPTIONS {
        o.remove(k);
    }
    let mut m = Map::new();
    m.insert("path".into(), J::from(path));
    m.insert("methods".into(), methods);
    m.insert("defaults".into(), defaults);
    m.insert("requirements".into(), requirements);
    m.insert("options".into(), J::Object(o));
    J::Object(m)
}

fn rust_route(route: &Route) -> J {
    let mut req = Map::new();
    for (k, v) in route.requirements() {
        req.insert(k.clone(), J::from(v.clone()));
    }
    normalize(
        route.path(),
        J::from(route.methods().to_vec()),
        value_to_json(&rupal_php_compat::Value::Array(route.defaults().clone())),
        J::Object(req),
        value_to_json(&rupal_php_compat::Value::Array(route.options().clone())),
    )
}

#[test]
fn view_routes_equal_php_router() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/site_views");
    let mut views = Vec::new();
    for entry in std::fs::read_dir(&dir).unwrap() {
        let yaml = std::fs::read_to_string(entry.unwrap().path()).unwrap();
        views.push(ViewConfig::from_yaml(&yaml).unwrap());
    }
    views.sort_by(|a, b| a.id.cmp(&b.id));
    assert_eq!(views.len(), 7);

    let mut collection: RouteCollection = parse_routing_yml(ORIGINALS.as_bytes()).unwrap().routes;
    add_and_alter(&views, &mut collection);

    let php: J = serde_json::from_str(
        &std::fs::read_to_string(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../crates/rupal-routing/tests/fixtures/routes.json"),
        )
        .unwrap(),
    )
    .unwrap();
    let mut checked = 0;
    for r in php["routes"].as_array().unwrap() {
        let name = r["name"].as_str().unwrap();
        let is_view =
            r["defaults"]["_controller"] == "Drupal\\views\\Routing\\ViewPageController::handle";
        if !is_view {
            continue;
        }
        let expected = normalize(
            r["path"].as_str().unwrap(),
            r["methods"].clone(),
            r["defaults"].clone(),
            r["requirements"].clone(),
            r["options"].clone(),
        );
        let route = collection
            .get(name)
            .unwrap_or_else(|| panic!("{name}: no route"));
        assert_eq!(rust_route(route), expected, "{name}");
        checked += 1;
    }
    assert_eq!(checked, 13);
    // No view route that PHP does not have (promoted_content is disabled).
    let rust_views = collection
        .iter()
        .filter(|(_, r)| {
            r.default("_controller")
                .and_then(rupal_php_compat::Value::as_str)
                == Some("Drupal\\views\\Routing\\ViewPageController::handle")
        })
        .count();
    assert_eq!(rust_views, 13);
}
