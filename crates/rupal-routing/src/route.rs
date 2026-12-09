//! The route model: `Symfony\Component\Routing\Route` as Drupal uses it.

use std::fmt;

use rupal_php_compat::{ArrayKey, PhpArray, Value};

use crate::RoutingError;

/// The machine name of a route (`entity.node.canonical`, `<front>`).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct RouteName(String);

impl RouteName {
    /// Makes a route name.
    pub fn new(name: impl Into<String>) -> Self {
        Self(name.into())
    }

    /// The name as text.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for RouteName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// The class name that Drupal stores in the `compiler_class` option.
pub const DRUPAL_ROUTE_COMPILER: &str = "Drupal\\Core\\Routing\\RouteCompiler";

/// A route: path pattern, defaults, requirements and options.
///
/// The constructor [`Route::new`] applies the same rules as the PHP
/// constructor: inline defaults and requirements in the path
/// (`{page?1}`, `{id<\d+>}`), path normalization (one leading slash),
/// requirement cleanup (`^` and `$` removed), upper-case methods and
/// lower-case schemes. Defaults and options keep the PHP value model and
/// order; the typed accessors give the keys that Drupal uses.
#[derive(Debug, Clone, PartialEq)]
pub struct Route {
    path: String,
    defaults: PhpArray,
    requirements: Vec<(String, String)>,
    options: PhpArray,
    host: String,
    schemes: Vec<String>,
    methods: Vec<String>,
    condition: String,
}

/// What a route serves (the default that names the handler).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RouteHandler<'a> {
    /// `_controller`: a controller (`\Class::method`, `service:method`).
    Controller(&'a str),
    /// `_form`: a form class.
    Form(&'a str),
    /// `_entity_form`: `<entity type>.<form mode>`.
    EntityForm(&'a str),
    /// `_entity_view`: `<entity type>.<view mode>`.
    EntityView(&'a str),
    /// `_entity_list`: an entity type ID.
    EntityList(&'a str),
}

/// One entry of the `parameters` option (parameter converter definition).
#[derive(Debug, Clone, PartialEq)]
pub struct ParameterDefinition<'a> {
    /// The path variable name.
    pub name: &'a str,
    /// `type` (`entity:node`, `entity_revision:node`, `tempstore`, ...).
    pub kind: Option<&'a str>,
    /// `converter` (a service ID), set by the parameter converter manager.
    pub converter: Option<&'a str>,
    /// All keys of the definition.
    pub definition: &'a PhpArray,
}

/// The input of [`Route::new`]: the keys of one route in a `*.routing.yml` file.
#[derive(Debug, Clone, Default)]
pub struct RouteDefinition {
    /// `path`.
    pub path: String,
    /// `defaults`.
    pub defaults: PhpArray,
    /// `requirements` (values are PHP strings).
    pub requirements: Vec<(String, String)>,
    /// `options`.
    pub options: PhpArray,
    /// `host`.
    pub host: String,
    /// `schemes`.
    pub schemes: Vec<String>,
    /// `methods`.
    pub methods: Vec<String>,
    /// `condition` (an expression; not evaluated by Rupal).
    pub condition: String,
}

impl Route {
    /// Makes a route as `new Route($path, $defaults, $requirements, $options + ['compiler_class' => RouteCompiler::class], $host, $schemes, $methods, $condition)`
    /// in `StaticRouteDiscoveryBase::createRoute()`.
    ///
    /// # Errors
    ///
    /// [`RoutingError::EmptyRequirement`] when a requirement is empty after
    /// `^`/`$` are removed (PHP `InvalidArgumentException`).
    pub fn new(definition: RouteDefinition) -> Result<Self, RoutingError> {
        let mut route = Self {
            path: String::new(),
            defaults: PhpArray::new(),
            requirements: Vec::new(),
            options: PhpArray::new(),
            host: String::new(),
            schemes: Vec::new(),
            methods: Vec::new(),
            condition: String::new(),
        };
        route.set_path(&definition.path)?;
        for (key, value) in definition.defaults.iter() {
            route.defaults.insert(key.clone(), value.clone());
        }
        for (key, regex) in &definition.requirements {
            route.set_requirement(key, regex)?;
        }
        // setOptions(): compiler_class first, then the given options.
        route
            .options
            .insert("compiler_class", Value::str(DRUPAL_ROUTE_COMPILER));
        for (key, value) in definition.options.iter() {
            route.options.insert(key.clone(), value.clone());
        }
        route.host = extract_inline(&mut route, &definition.host)?;
        route.schemes = definition
            .schemes
            .iter()
            .map(|s| s.to_ascii_lowercase())
            .collect();
        route.methods = definition
            .methods
            .iter()
            .map(|m| m.to_ascii_uppercase())
            .collect();
        route.condition = definition.condition;
        Ok(route)
    }

    /// `setPath()`: inline defaults/requirements are extracted, then the path
    /// gets exactly one leading slash. Route callbacks whose path depends on
    /// the site use it (`ImageStyleRoutes`: the public files path).
    ///
    /// # Errors
    ///
    /// As [`Route::new`] for an inline requirement.
    pub fn set_path(&mut self, pattern: &str) -> Result<(), RoutingError> {
        let pattern = extract_inline(self, pattern)?;
        let trimmed = pattern.trim_matches(PHP_TRIM);
        self.path = format!("/{}", trimmed.trim_start_matches('/'));
        Ok(())
    }

    /// `setRequirement()` with `sanitizeRequirement()`. Route alters may use
    /// it for keys that do not change the compiled route (access checks).
    ///
    /// # Errors
    ///
    /// [`RoutingError::EmptyRequirement`] for an empty requirement.
    pub fn set_requirement(&mut self, key: &str, regex: &str) -> Result<(), RoutingError> {
        let mut regex = regex;
        if let Some(rest) = regex.strip_prefix('^') {
            regex = rest;
        } else if let Some(rest) = regex.strip_prefix("\\A") {
            regex = rest;
        }
        if let Some(rest) = regex.strip_suffix('$') {
            regex = rest;
        } else if regex.len() >= 2 && regex.find("\\z") == Some(regex.len() - 2) {
            regex = &regex[..regex.len() - 2];
        }
        if regex.is_empty() {
            return Err(RoutingError::EmptyRequirement(key.to_owned()));
        }
        if let Some(entry) = self.requirements.iter_mut().find(|(k, _)| k == key) {
            entry.1 = regex.to_owned();
        } else {
            self.requirements.push((key.to_owned(), regex.to_owned()));
        }
        Ok(())
    }

    /// The path pattern (`/node/{node}/edit`).
    pub fn path(&self) -> &str {
        &self.path
    }

    /// All defaults, in PHP order.
    pub fn defaults(&self) -> &PhpArray {
        &self.defaults
    }

    /// One default.
    pub fn default(&self, name: &str) -> Option<&Value> {
        self.defaults.get(name)
    }

    /// `hasDefault()`: the key exists (also with a `NULL` value).
    pub fn has_default(&self, name: &str) -> bool {
        self.defaults.contains_key(name)
    }

    /// All requirements, in PHP order.
    pub fn requirements(&self) -> &[(String, String)] {
        &self.requirements
    }

    /// One requirement (`getRequirement()`).
    pub fn requirement(&self, key: &str) -> Option<&str> {
        self.requirements
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.as_str())
    }

    /// All options, in PHP order.
    pub fn options(&self) -> &PhpArray {
        &self.options
    }

    /// One option.
    pub fn option(&self, name: &str) -> Option<&Value> {
        self.options.get(name)
    }

    /// `setOption($name, $value)` (route alters).
    pub fn set_option(&mut self, name: &str, value: Value) {
        self.options.insert(name, value);
    }

    /// The host pattern (empty: any host).
    pub fn host(&self) -> &str {
        &self.host
    }

    /// The schemes (lower case; empty: any scheme).
    pub fn schemes(&self) -> &[String] {
        &self.schemes
    }

    /// The HTTP methods (upper case; empty: any method).
    pub fn methods(&self) -> &[String] {
        &self.methods
    }

    /// `setMethods()`: replaces the methods (upper-cased).
    pub fn set_methods(&mut self, methods: Vec<String>) {
        self.methods = methods
            .into_iter()
            .map(|m| m.to_ascii_uppercase())
            .collect();
    }

    /// The `condition` expression (empty: none).
    pub fn condition(&self) -> &str {
        &self.condition
    }

    fn default_str(&self, name: &str) -> Option<&str> {
        self.default(name).and_then(Value::as_str)
    }

    /// The handler default, checked in this order: `_controller`, `_form`,
    /// `_entity_form`, `_entity_view`, `_entity_list`.
    pub fn handler(&self) -> Option<RouteHandler<'_>> {
        if let Some(c) = self.default_str("_controller") {
            return Some(RouteHandler::Controller(c));
        }
        if let Some(f) = self.default_str("_form") {
            return Some(RouteHandler::Form(f));
        }
        if let Some(f) = self.default_str("_entity_form") {
            return Some(RouteHandler::EntityForm(f));
        }
        if let Some(v) = self.default_str("_entity_view") {
            return Some(RouteHandler::EntityView(v));
        }
        self.default_str("_entity_list")
            .map(RouteHandler::EntityList)
    }

    /// `_title` (a string; a `TranslatableMarkup` object from a PHP attribute route is not text).
    pub fn title(&self) -> Option<&str> {
        self.default_str("_title")
    }

    /// `_title_callback`.
    pub fn title_callback(&self) -> Option<&str> {
        self.default_str("_title_callback")
    }

    /// `_permission` (`a+b`: all, `a,b`: any).
    pub fn permission(&self) -> Option<&str> {
        self.requirement("_permission")
    }

    /// `_access` (`'TRUE'` or `'FALSE'`).
    pub fn access(&self) -> Option<&str> {
        self.requirement("_access")
    }

    /// `_entity_access` (`node.update`).
    pub fn entity_access(&self) -> Option<&str> {
        self.requirement("_entity_access")
    }

    /// `_custom_access` (a callable).
    pub fn custom_access(&self) -> Option<&str> {
        self.requirement("_custom_access")
    }

    /// `_format` split on `|` (empty entries removed, as `array_filter()`).
    pub fn formats(&self) -> Option<Vec<&str>> {
        self.requirement("_format")
            .map(|f| f.split('|').filter(|s| php_truthy_str(s)).collect())
    }

    /// `_content_type_format` split on `|`.
    pub fn content_type_formats(&self) -> Option<Vec<&str>> {
        self.requirement("_content_type_format")
            .map(|f| f.split('|').filter(|s| php_truthy_str(s)).collect())
    }

    /// The requirements of path variables (keys without a leading `_`).
    pub fn parameter_requirements(&self) -> impl Iterator<Item = (&str, &str)> {
        self.requirements
            .iter()
            .filter(|(k, _)| !k.starts_with('_'))
            .map(|(k, v)| (k.as_str(), v.as_str()))
    }

    /// `_admin_route` option is truthy.
    pub fn is_admin_route(&self) -> bool {
        self.option("_admin_route").is_some_and(php_truthy)
    }

    /// `no_cache` option is truthy.
    pub fn no_cache(&self) -> bool {
        self.option("no_cache").is_some_and(php_truthy)
    }

    /// `_auth`: the authentication providers allowed for the route.
    pub fn auth(&self) -> Vec<&str> {
        match self.option("_auth") {
            Some(Value::Array(a)) => a.iter().filter_map(|(_, v)| v.as_str()).collect(),
            Some(v) => v.as_str().into_iter().collect(),
            None => Vec::new(),
        }
    }

    /// The `parameters` option (parameter converter definitions).
    pub fn parameters(&self) -> Vec<ParameterDefinition<'_>> {
        let Some(Value::Array(params)) = self.option("parameters") else {
            return Vec::new();
        };
        params
            .iter()
            .filter_map(|(key, value)| {
                let ArrayKey::Str(name) = key else {
                    return None;
                };
                let name = std::str::from_utf8(name).ok()?;
                let definition = value.as_array()?;
                Some(ParameterDefinition {
                    name,
                    kind: definition.get("type").and_then(Value::as_str),
                    converter: definition.get("converter").and_then(Value::as_str),
                    definition,
                })
            })
            .collect()
    }
}

/// The characters of PHP `trim()` without a second argument.
pub(crate) const PHP_TRIM: &[char] = &[' ', '\t', '\n', '\r', '\0', '\x0B'];

/// PHP truthiness of a string (`""` and `"0"` are false).
pub(crate) fn php_truthy_str(s: &str) -> bool {
    !s.is_empty() && s != "0"
}

/// PHP truthiness of a value.
pub(crate) fn php_truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Int(i) => *i != 0,
        Value::Float(f) => *f != 0.0,
        Value::String(s) => !(s.is_empty() || s == b"0"),
        Value::Array(a) => !a.is_empty(),
        _ => true,
    }
}

/// `Route::extractInlineDefaultsAndRequirements()`: `{name<regex>?default}`
/// and `{name:argument}` in a path or host. Sets the defaults and
/// requirements on the route and returns the plain pattern (`{name}`).
fn extract_inline(route: &mut Route, pattern: &str) -> Result<String, RoutingError> {
    if !pattern.contains(['?', '<', ':']) {
        return Ok(pattern.to_owned());
    }
    let mut out = String::with_capacity(pattern.len());
    let mut mapping = PhpArray::new();
    let mut rest = pattern;
    while let Some(open) = rest.find('{') {
        out.push_str(&rest[..open]);
        let after = &rest[open..];
        match parse_inline_placeholder(after) {
            Some(p) => {
                if let Some(default) = p.default {
                    let value = if default.is_empty() {
                        Value::Null
                    } else {
                        Value::str(default)
                    };
                    route.defaults.insert(p.name, value);
                }
                if let Some(req) = p.requirement {
                    route.set_requirement(p.name, req)?;
                }
                if let Some(arg) = p.argument {
                    let value = match p.property {
                        Some(prop) => {
                            let mut pair = PhpArray::new();
                            pair.push(Value::str(arg));
                            pair.push(Value::str(prop));
                            Value::Array(pair)
                        }
                        None => Value::str(arg),
                    };
                    mapping.insert(p.name, value);
                }
                out.push('{');
                out.push_str(p.important);
                out.push_str(p.name);
                out.push('}');
                rest = &after[p.len..];
            }
            None => {
                out.push('{');
                rest = &after[1..];
            }
        }
    }
    out.push_str(rest);
    if !mapping.is_empty() {
        let mut merged = match route.defaults.get("_route_mapping") {
            Some(Value::Array(a)) => a.clone(),
            _ => PhpArray::new(),
        };
        for (k, v) in mapping.iter() {
            merged.insert(k.clone(), v.clone());
        }
        route
            .defaults
            .insert("_route_mapping", Value::Array(merged));
    }
    Ok(out)
}

struct InlinePlaceholder<'a> {
    important: &'a str,
    name: &'a str,
    argument: Option<&'a str>,
    property: Option<&'a str>,
    requirement: Option<&'a str>,
    /// The text after `?` (empty for `{x?}`, which is a `NULL` default).
    default: Option<&'a str>,
    len: usize,
}

/// A word character of the PHP pattern `[\w\x80-\xFF]` (bytes, no `/u`).
pub(crate) fn is_name_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_' || !c.is_ascii()
}

fn take_name(s: &str) -> usize {
    s.char_indices()
        .find(|&(_, c)| !is_name_char(c))
        .map_or(s.len(), |(i, _)| i)
}

/// Parses `{(!?)(name)(:arg(.prop)?)?(<.*?>)?(\?[^}]*)?}` at the start of `s`.
fn parse_inline_placeholder(s: &str) -> Option<InlinePlaceholder<'_>> {
    let mut pos = 1;
    let important = if s[pos..].starts_with('!') {
        pos += 1;
        "!"
    } else {
        ""
    };
    let n = take_name(&s[pos..]);
    if n == 0 {
        return None;
    }
    let name = &s[pos..pos + n];
    pos += n;
    let (mut argument, mut property) = (None, None);
    if s[pos..].starts_with(':') {
        let n = take_name(&s[pos + 1..]);
        if n > 0 {
            argument = Some(&s[pos + 1..pos + 1 + n]);
            pos += 1 + n;
            if s[pos..].starts_with('.') {
                let m = take_name(&s[pos + 1..]);
                if m > 0 {
                    property = Some(&s[pos + 1..pos + 1 + m]);
                    pos += 1 + m;
                }
            }
        }
    }
    // `(<.*?>)?` is lazy: try each `>` from the left until the rest matches.
    let tail_from = |pos: usize| -> Option<(Option<&str>, usize)> {
        let rest = &s[pos..];
        if let Some(after_q) = rest.strip_prefix('?') {
            let end = after_q.find('}')?;
            Some((Some(&after_q[..end]), pos + 1 + end + 1))
        } else if rest.starts_with('}') {
            Some((None, pos + 1))
        } else {
            None
        }
    };
    let mut requirement = None;
    let mut found = None;
    if s[pos..].starts_with('<') {
        let inner_start = pos + 1;
        let mut search = inner_start;
        while let Some(rel) = s[search..].find('>') {
            let close = search + rel;
            if let Some(t) = tail_from(close + 1) {
                requirement = Some(&s[inner_start..close]);
                found = Some(t);
                break;
            }
            search = close + 1;
        }
    }
    let (default, len) = match found {
        Some(t) => t,
        None => {
            requirement = None;
            tail_from(pos)?
        }
    };
    Some(InlinePlaceholder {
        important,
        name,
        argument,
        property,
        requirement,
        default,
        len,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn route(path: &str) -> Route {
        Route::new(RouteDefinition {
            path: path.to_owned(),
            ..RouteDefinition::default()
        })
        .unwrap()
    }

    #[test]
    fn path_is_normalized() {
        assert_eq!(route("node/{node}").path(), "/node/{node}");
        assert_eq!(route("///a/").path(), "/a/");
        assert_eq!(route(" /x ").path(), "/x");
    }

    #[test]
    fn inline_defaults_and_requirements() {
        let r = route("/blog/{page<\\d+>?1}/{slug?}");
        assert_eq!(r.path(), "/blog/{page}/{slug}");
        assert_eq!(r.requirement("page"), Some("\\d+"));
        assert_eq!(r.default("page"), Some(&Value::str("1")));
        assert_eq!(r.default("slug"), Some(&Value::Null));
    }

    #[test]
    fn requirements_are_sanitized() {
        let r = Route::new(RouteDefinition {
            path: "/a/{b}".into(),
            requirements: vec![("b".into(), "^\\d+$".into())],
            methods: vec!["get".into()],
            ..RouteDefinition::default()
        })
        .unwrap();
        assert_eq!(r.requirement("b"), Some("\\d+"));
        assert_eq!(r.methods(), ["GET"]);
        assert!(
            Route::new(RouteDefinition {
                path: "/a".into(),
                requirements: vec![("b".into(), "^$".into())],
                ..RouteDefinition::default()
            })
            .is_err()
        );
    }
}
