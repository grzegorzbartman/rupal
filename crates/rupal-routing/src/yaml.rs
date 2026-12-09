//! `*.routing.yml` files: `YamlRouteDiscovery::collectRoutes()`.

use rupal_php_compat::{ArrayKey, PhpArray, Value};

use crate::route::{Route, RouteDefinition, RouteName};
use crate::{RouteCollection, RoutingError};

/// A route alias (`alias:` entry): another name for a route.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RouteAlias {
    /// The alias name.
    pub name: RouteName,
    /// The route it points to.
    pub target: RouteName,
    /// `deprecated: {package, version, message}`, if set.
    pub deprecated: Option<AliasDeprecation>,
}

/// The deprecation of a route alias.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AliasDeprecation {
    /// The package (`drupal/core`).
    pub package: String,
    /// The version that deprecates it.
    pub version: String,
    /// The message (empty: the Symfony default message).
    pub message: String,
}

/// The parsed content of one `<module>.routing.yml` file.
#[derive(Debug, Clone, Default)]
pub struct RoutingFile {
    /// The routes, in file order.
    pub routes: RouteCollection,
    /// The aliases, in file order.
    pub aliases: Vec<RouteAlias>,
    /// `route_callbacks:`: PHP callables that return more routes at router
    /// rebuild (dynamic routes). Rupal does not run them: each one needs a
    /// Rust port (see `docs/guides/routing.md`).
    pub route_callbacks: Vec<String>,
}

fn key_text(key: &ArrayKey) -> String {
    String::from_utf8_lossy(&key.to_php_string()).into_owned()
}

/// PHP string conversion of a scalar (`(string) $value`, as a `string`
/// parameter in coercive mode takes it).
fn php_string(value: &Value) -> Option<String> {
    match value {
        Value::String(s) => Some(String::from_utf8_lossy(s).into_owned()),
        Value::Int(i) => Some(i.to_string()),
        Value::Float(f) => Some(rupal_php_compat::format_php_float(*f)),
        Value::Bool(true) => Some("1".to_owned()),
        Value::Bool(false) => Some(String::new()),
        _ => None,
    }
}

/// `string|array` (`(array) $value`) as a list of strings.
fn string_list(route: &str, key: &str, value: Option<&Value>) -> Result<Vec<String>, RoutingError> {
    match value {
        None | Some(Value::Null) => Ok(Vec::new()),
        Some(Value::Array(a)) => a
            .iter()
            .map(|(_, v)| {
                php_string(v).ok_or_else(|| RoutingError::invalid(route, key, "a list of strings"))
            })
            .collect(),
        Some(v) => php_string(v)
            .map(|s| vec![s])
            .ok_or_else(|| RoutingError::invalid(route, key, "a string or a list")),
    }
}

fn array_or_empty(route: &str, key: &str, value: Option<&Value>) -> Result<PhpArray, RoutingError> {
    match value {
        None => Ok(PhpArray::new()),
        Some(Value::Array(a)) => Ok(a.clone()),
        // PHP: TypeError (`array` parameter).
        Some(_) => Err(RoutingError::invalid(route, key, "a map")),
    }
}

/// Parses one `*.routing.yml` file.
///
/// # Errors
///
/// [`RoutingError::Yaml`] for invalid YAML, [`RoutingError::InvalidRoute`]
/// where PHP would fail with a `TypeError` (no `path`, `defaults` that is not
/// a map, ...).
pub fn parse_routing_yml(raw: &[u8]) -> Result<RoutingFile, RoutingError> {
    let value = rupal_yaml::decode(raw).map_err(|e| RoutingError::Yaml(e.to_string()))?;
    let mut file = RoutingFile::default();
    let top = match value {
        Value::Array(a) => a,
        // YamlDiscovery: an empty file decodes to NULL: no routes.
        Value::Null => return Ok(file),
        _ => return Err(RoutingError::invalid("", "", "a map of routes")),
    };
    for (key, info) in top.iter() {
        let name = key_text(key);
        if name == "route_callbacks" {
            file.route_callbacks = string_list(&name, "route_callbacks", Some(info))?;
            continue;
        }
        let info = info
            .as_array()
            .ok_or_else(|| RoutingError::invalid(&name, "", "a map"))?;
        if let Some(target) = info.get("alias") {
            let target = php_string(target)
                .ok_or_else(|| RoutingError::invalid(&name, "alias", "a string"))?;
            let deprecated = match info.get("deprecated") {
                None | Some(Value::Null) => None,
                Some(d) => Some(AliasDeprecation {
                    package: d.get("package").and_then(php_string).unwrap_or_default(),
                    version: d.get("version").and_then(php_string).unwrap_or_default(),
                    message: d.get("message").and_then(php_string).unwrap_or_default(),
                }),
            };
            file.aliases.push(RouteAlias {
                name: RouteName::new(name),
                target: RouteName::new(target),
                deprecated,
            });
            continue;
        }
        let path = info
            .get("path")
            .and_then(php_string)
            .ok_or_else(|| RoutingError::invalid(&name, "path", "a string"))?;
        let mut requirements = Vec::new();
        for (k, v) in array_or_empty(&name, "requirements", info.get("requirements"))?.iter() {
            let v = php_string(v)
                .ok_or_else(|| RoutingError::invalid(&name, "requirements", "string values"))?;
            requirements.push((key_text(k), v));
        }
        let host = match info.get("host") {
            None | Some(Value::Null) => String::new(),
            Some(v) => {
                php_string(v).ok_or_else(|| RoutingError::invalid(&name, "host", "a string"))?
            }
        };
        let condition = match info.get("condition") {
            None | Some(Value::Null) => String::new(),
            Some(v) => php_string(v)
                .ok_or_else(|| RoutingError::invalid(&name, "condition", "a string"))?,
        };
        let route = Route::new(RouteDefinition {
            path,
            defaults: array_or_empty(&name, "defaults", info.get("defaults"))?,
            requirements,
            options: array_or_empty(&name, "options", info.get("options"))?,
            host,
            schemes: string_list(&name, "schemes", info.get("schemes"))?,
            methods: string_list(&name, "methods", info.get("methods"))?,
            condition,
        })
        .map_err(|e| match e {
            RoutingError::EmptyRequirement(k) => {
                RoutingError::invalid(&name, &k, "a non-empty requirement")
            }
            other => other,
        })?;
        file.routes.add(RouteName::new(name), route);
    }
    Ok(file)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::RouteHandler;

    #[test]
    fn parses_routes_aliases_and_callbacks() {
        let yml = br"
node.add:
  path: '/node/add/{node_type}'
  defaults:
    _controller: '\Drupal\node\Controller\NodeController::add'
    _title_callback: '\Drupal\node\Controller\NodeController::addPageTitle'
  requirements:
    _entity_create_access: 'node:{node_type}'
  options:
    _node_operation_route: TRUE
    parameters:
      node_type:
        with_config_overrides: TRUE
old.name:
  alias: node.add
route_callbacks:
  - '\Drupal\image\Routing\ImageStyleRoutes::routes'
";
        let file = parse_routing_yml(yml).unwrap();
        let route = file.routes.get("node.add").unwrap();
        assert_eq!(route.path(), "/node/add/{node_type}");
        assert_eq!(
            route.handler(),
            Some(RouteHandler::Controller(
                "\\Drupal\\node\\Controller\\NodeController::add"
            ))
        );
        assert_eq!(route.parameters()[0].name, "node_type");
        assert_eq!(file.aliases[0].target.as_str(), "node.add");
        assert_eq!(
            file.route_callbacks,
            ["\\Drupal\\image\\Routing\\ImageStyleRoutes::routes"]
        );
    }

    #[test]
    fn missing_path_is_an_error() {
        assert!(parse_routing_yml(b"a:\n  defaults: {}\n").is_err());
    }
}
