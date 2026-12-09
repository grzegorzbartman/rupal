//! Drupal routing for Rupal (Drupal 12.0.0-rc1, Symfony Routing 8.2).
//!
//! - [`Route`]: the route model of `*.routing.yml` (path, defaults,
//!   requirements, options, methods) with typed accessors for the Drupal keys
//!   (`_controller`, `_form`, `_entity_*`, `_permission`, `_access`,
//!   `_format`, `_admin_route`, `parameters`, ...).
//! - [`parse_routing_yml`]: `YamlRouteDiscovery` for one file (routes,
//!   aliases, and the `route_callbacks:` that need a Rust port).
//! - [`compile`]: `Drupal\Core\Routing\RouteCompiler` (fit, pattern outline,
//!   number of parts) with the Symfony regex.
//! - [`RouteProvider`]: the router table: candidate routes by pattern outline
//!   (`getRoutesByPath()`, menu masks).
//! - [`Router`]: `Router::matchRequest()` with the method, content type and
//!   format filters, the fit order and the two regex passes.
//! - [`Url`], [`UrlGenerator`]: `Url::fromRoute()`, `Url::fromUri()` and
//!   `toString()` (`UrlGenerator::generateFromRoute()`,
//!   `UnroutedUrlAssembler`), with outbound path processors as a hook point.
//!
//! See `docs/guides/routing.md`.

mod alter;
mod compiler;
mod declared;
mod matcher;
mod provider;
mod route;
mod url;
mod yaml;

pub use alter::apply_default_methods;
pub use compiler::{CompiledRoute, compile, fit, path_without_defaults, pattern_outline};
pub use declared::declared_routes;
pub use matcher::{
    InboundPathProcessor, MatchError, MatchRequest, PathProcessorDecode, RouteMatch, Router,
    format_mime_type, mime_format, request_content_format, url_decode,
};
pub use provider::{RouteProvider, RouterEntry};
pub use route::{
    DRUPAL_ROUTE_COMPILER, ParameterDefinition, Route, RouteDefinition, RouteHandler, RouteName,
};
pub use url::{
    CurrentRoute, GeneratedUrl, NoPathValidator, OutboundPathProcessor, OutboundProcessors,
    PathValidator, RouterPathValidator, Url, UrlContext, UrlError, UrlGenerator, UrlTarget,
    default_filter_protocols,
};
pub use yaml::{AliasDeprecation, RouteAlias, RoutingFile, parse_routing_yml};

/// Errors of route parsing and compiling.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum RoutingError {
    /// The YAML file does not parse.
    #[error("invalid YAML: {0}")]
    Yaml(String),
    /// A route key has a value that PHP rejects (`TypeError`).
    #[error("route {route}: {key} must be {expected}")]
    InvalidRoute {
        /// The route name.
        route: String,
        /// The key.
        key: String,
        /// What PHP expects.
        expected: &'static str,
    },
    /// A requirement is empty after `^`/`$` are removed.
    #[error("Routing requirement for \"{0}\" cannot be empty.")]
    EmptyRequirement(String),
    /// The route compiler rejects the route.
    #[error("{0}")]
    Compile(String),
}

impl RoutingError {
    pub(crate) fn invalid(route: &str, key: &str, expected: &'static str) -> Self {
        Self::InvalidRoute {
            route: route.to_owned(),
            key: key.to_owned(),
            expected,
        }
    }
}

/// An ordered set of named routes (`Symfony\Component\Routing\RouteCollection`).
/// [`RouteCollection::add`] of an existing name removes the old route and
/// appends the new one, as PHP does.
#[derive(Debug, Clone, Default)]
pub struct RouteCollection {
    routes: Vec<(RouteName, Route)>,
}

impl RouteCollection {
    /// An empty collection.
    pub fn new() -> Self {
        Self::default()
    }

    /// `add()`: appends; an existing route of that name is removed first.
    pub fn add(&mut self, name: RouteName, route: Route) {
        self.routes.retain(|(n, _)| *n != name);
        self.routes.push((name, route));
    }

    /// `addCollection()`: adds each route of `other` in order.
    pub fn add_collection(&mut self, other: RouteCollection) {
        for (name, route) in other.routes {
            self.add(name, route);
        }
    }

    /// `get()`.
    pub fn get(&self, name: &str) -> Option<&Route> {
        self.routes
            .iter()
            .find(|(n, _)| n.as_str() == name)
            .map(|(_, r)| r)
    }

    /// `get()` for a route alter that changes the route in place.
    pub fn get_mut(&mut self, name: &str) -> Option<&mut Route> {
        self.routes
            .iter_mut()
            .find(|(n, _)| n.as_str() == name)
            .map(|(_, r)| r)
    }

    /// `remove()`.
    pub fn remove(&mut self, name: &str) -> Option<Route> {
        let pos = self.routes.iter().position(|(n, _)| n.as_str() == name)?;
        Some(self.routes.remove(pos).1)
    }

    /// The routes in order.
    pub fn iter(&self) -> impl Iterator<Item = (&RouteName, &Route)> {
        self.routes.iter().map(|(n, r)| (n, r))
    }

    /// The routes in order, mutable (for alter steps).
    pub fn iter_mut(&mut self) -> impl Iterator<Item = (&RouteName, &mut Route)> {
        self.routes.iter_mut().map(|(n, r)| (&*n, r))
    }

    /// The number of routes.
    pub fn len(&self) -> usize {
        self.routes.len()
    }

    /// True if there are no routes.
    pub fn is_empty(&self) -> bool {
        self.routes.is_empty()
    }
}
