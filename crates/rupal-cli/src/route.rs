//! `rupal core:route` (drush 13's `core:route`): the routes of the site's
//! route table as Rupal builds it at boot (the declared routes of the enabled
//! extensions, the route subscribers of the module crates, the views routes
//! from config). The page crawl of phase 13
//! (`scripts/rupal-ui/route-crawl.js`) reads the JSON form to find the pages
//! in scope; it never asks the PHP site.

use rupal_http::HttpSite;
use rupal_php_compat::Value;
use rupal_routing::RouteHandler;
use serde_json::{Map, Value as Json, json};

/// The routes of `site` as a JSON array, in router order. Each item:
/// `name`, `path`, `methods` (empty: any), `module` (the provider),
/// `handler` (`controller`, `form`, `entity_form`, `entity_view`,
/// `entity_list` or `null`) and `handler_value`, `admin` (`_admin_route`),
/// `variables` (the path variables), `parameters` (variable → converter
/// type), `requirements`, `defaults`, `options`.
#[must_use]
pub fn routes_json(site: &HttpSite) -> Json {
    let table = site.routes();
    let mut out = Vec::new();
    for entry in table.router().provider().entries() {
        let name = entry.name.as_str();
        let route = &entry.route;
        let (handler, handler_value) = match route.handler() {
            Some(RouteHandler::Controller(c)) => (Some("controller"), Some(c)),
            Some(RouteHandler::Form(f)) => (Some("form"), Some(f)),
            Some(RouteHandler::EntityForm(f)) => (Some("entity_form"), Some(f)),
            Some(RouteHandler::EntityView(v)) => (Some("entity_view"), Some(v)),
            Some(RouteHandler::EntityList(l)) => (Some("entity_list"), Some(l)),
            None => (None, None),
        };
        let parameters: Map<String, Json> = route
            .parameters()
            .into_iter()
            .map(|p| (p.name.to_owned(), json!(p.kind)))
            .collect();
        let requirements: Map<String, Json> = route
            .requirements()
            .iter()
            .map(|(k, v)| (k.clone(), Json::String(v.clone())))
            .collect();
        out.push(json!({
            "name": name,
            "path": route.path(),
            "methods": route.methods(),
            "module": table.owner(name).map(|(m, _)| m),
            "handler": handler,
            "handler_value": handler_value,
            "admin": route.is_admin_route(),
            "variables": entry.compiled.path_variables,
            "parameters": parameters,
            "requirements": requirements,
            "defaults": crate::php_to_json(&Value::Array(route.defaults().clone())),
            "options": crate::php_to_json(&Value::Array(route.options().clone())),
        }));
    }
    Json::Array(out)
}

/// One line per route: name, methods (`ANY` when not limited), path.
#[must_use]
pub fn routes_table(site: &HttpSite) -> String {
    let mut out = String::new();
    for entry in site.routes().router().provider().entries() {
        let methods = entry.route.methods();
        let methods = if methods.is_empty() {
            "ANY".to_owned()
        } else {
            methods.join("|")
        };
        out.push_str(&format!(
            "{} {} {}\n",
            entry.name.as_str(),
            methods,
            entry.route.path()
        ));
    }
    out
}
