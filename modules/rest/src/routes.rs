//! `ResourceRoutes::alterRoutes()` for entity resources: one route per
//! method and resource config (`rest.<config id>.<METHOD>`).

use rupal_php_compat::{PhpArray, Value};
use rupal_routing::{Route, RouteDefinition, RouteName};

/// The `_controller` of every REST route.
pub const CONTROLLER: &str = "Drupal\\rest\\RequestHandler::handle";

/// The canonical and create paths of the content entity types that REST
/// exposes (`getLinkTemplate('canonical')`, `'create'`), with the route
/// parameter name.
#[must_use]
pub fn entity_paths(entity_type: &str) -> Option<(&'static str, &'static str)> {
    match entity_type {
        "node" => Some(("/node/{node}", "/node")),
        "taxonomy_term" => Some(("/taxonomy/term/{taxonomy_term}", "/taxonomy/term")),
        "user" => Some(("/user/{user}", "/user")),
        "comment" => Some(("/comment/{comment}", "/comment")),
        _ => None,
    }
}

fn text(v: Option<&Value>) -> String {
    v.and_then(rupal_typed_data::php::to_string)
        .unwrap_or_default()
}

fn list(v: Option<&Value>) -> Vec<String> {
    match v {
        Some(Value::Array(a)) => a.iter().map(|(_, v)| text(Some(v))).collect(),
        _ => Vec::new(),
    }
}

/// The methods of a resource config with their formats and providers
/// (`RestResourceConfig::getMethods()`, `getFormats()`,
/// `getAuthenticationProviders()`).
#[must_use]
pub fn methods(config: &PhpArray) -> Vec<(String, Vec<String>, Vec<String>)> {
    let configuration = match config.get("configuration") {
        Some(Value::Array(c)) => c.clone(),
        _ => PhpArray::new(),
    };
    if text(config.get("granularity")) == "resource" {
        let formats = list(configuration.get("formats"));
        let auth = list(configuration.get("authentication"));
        return list(configuration.get("methods"))
            .into_iter()
            .map(|m| (m, formats.clone(), auth.clone()))
            .collect();
    }
    configuration
        .iter()
        .filter_map(|(k, v)| {
            let m = String::from_utf8_lossy(&k.to_php_string()).into_owned();
            let Value::Array(c) = v else {
                return None;
            };
            Some((
                m,
                list(c.get("supported_formats")),
                list(c.get("supported_auth")),
            ))
        })
        .collect()
}

/// Adds the routes of the enabled `rest.resource.*` configs.
pub fn add_routes(
    configs: &std::collections::BTreeMap<String, PhpArray>,
    collection: &mut rupal_routing::RouteCollection,
) {
    for (name, config) in configs {
        let Some(id) = name.strip_prefix("rest.resource.") else {
            continue;
        };
        if matches!(config.get("status"), Some(Value::Bool(false))) {
            continue;
        }
        let plugin = text(config.get("plugin_id"));
        let Some(entity_type) = plugin.strip_prefix("entity:") else {
            continue;
        };
        let Some((canonical, create)) = entity_paths(entity_type) else {
            continue;
        };
        for (method, formats, auth) in methods(config) {
            let path = if method == "POST" { create } else { canonical };
            let mut defaults = PhpArray::new();
            defaults.insert("_controller", Value::str(CONTROLLER));
            defaults.insert("_rest_resource_config", Value::str(id));
            let mut requirements = vec![
                ("_access".to_owned(), "TRUE".to_owned()),
                ("_format".to_owned(), formats.join("|")),
            ];
            if matches!(method.as_str(), "POST" | "PATCH") {
                requirements.push(("_content_type_format".to_owned(), formats.join("|")));
            }
            let mut options = PhpArray::new();
            let mut providers = PhpArray::new();
            for a in &auth {
                providers.push(Value::str(a));
            }
            options.insert("_auth", Value::Array(providers));
            // The controller converts `{<entity type>}` and answers PHP's
            // 404 in the request format (rupal-http's converter would answer
            // an HTML page): a parameter definition without a `type`.
            if path.contains('{') {
                let mut params = PhpArray::new();
                let mut p = PhpArray::new();
                p.insert("rest_entity", Value::Bool(true));
                params.insert(entity_type, Value::Array(p));
                options.insert("parameters", Value::Array(params));
            }
            let Ok(route) = Route::new(RouteDefinition {
                path: path.to_owned(),
                defaults,
                requirements,
                options,
                methods: vec![method.clone()],
                ..RouteDefinition::default()
            }) else {
                continue;
            };
            collection.add(RouteName::new(format!("rest.{id}.{method}")), route);
        }
    }
}

inventory::submit! { rupal_page::hooks::RouteConfigPrefix("rest.resource.") }

/// `ResourceRoutes::alterRoutes()` (a route subscriber of `rest`).
#[rupal_hook::hook(rupal_page::hooks::RoutesAlter)]
pub fn routes_alter(args: &mut rupal_page::hooks::RoutesAlterArgs<'_>) {
    let enabled = args
        .config
        .get("core.extension")
        .and_then(|c| c.get("module"))
        .and_then(|m| match m {
            Value::Array(a) => Some(a.get("rest").is_some()),
            _ => None,
        })
        .unwrap_or(false);
    if !enabled {
        return;
    }
    add_routes(args.config, args.collection);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resource_granularity_lists_every_method() {
        let mut c = PhpArray::new();
        c.insert("granularity", Value::str("resource"));
        let mut conf = PhpArray::new();
        let l = |items: &[&str]| {
            let mut a = PhpArray::new();
            for i in items {
                a.push(Value::str(i));
            }
            Value::Array(a)
        };
        conf.insert("methods", l(&["GET", "POST"]));
        conf.insert("formats", l(&["json"]));
        conf.insert("authentication", l(&["basic_auth", "cookie"]));
        c.insert("configuration", Value::Array(conf));
        let m = methods(&c);
        assert_eq!(m.len(), 2);
        assert_eq!(m[1].0, "POST");
        assert_eq!(m[1].2, vec!["basic_auth".to_owned(), "cookie".to_owned()]);
    }
}

// `RestResourceConfig::postSave()`/`postDelete()`.
inventory::submit! {
    rupal_page::hooks::RouterRebuildConfig {
        module: "rest",
        prefixes: &["rest.resource."],
        needs: rupal_page::hooks::RouterRebuildConfig::always,
    }
}
