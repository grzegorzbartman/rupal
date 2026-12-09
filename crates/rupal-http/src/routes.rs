//! The route table of the HTTP layer.
//!
//! Drupal builds its router table from the static discoveries of the enabled
//! modules (`*.routing.yml`, PHP `#[Route]` attributes), dynamic route
//! providers and alter subscribers (`docs/guides/routing.md`). Rupal reads
//! no routing file: the routes are Rust declarations
//! ([`rupal_extension::Extension::routes`]). For each module that
//! `core.extension` enables, in module order:
//!
//! 1. the routes of its routing file ([`RouteSource::Static`]);
//! 2. its `#[Route]` attribute routes ([`RouteSource::Attribute`]);
//! 3. the entity routes that the page set needs ([`RouteSource::Dynamic`]);
//!
//! then the routes of the caller, the route subscribers of the module
//! crates, `RouteMethodSubscriber` (`GET`, `POST` for routes without
//! methods) and `ModuleRouteSubscriber` (`_module_dependencies`).
//!
//! Each route remembers its module. A route without a Rust controller
//! answers 501 with `X-Rupal-Not-Implemented` after routing, parameter
//! conversion and access checks.

use rupal_routing::{
    RouteAlias, RouteCollection, RouteProvider, Router, RoutingError, apply_default_methods,
    declared_routes, parse_routing_yml,
};
use std::collections::HashMap;
use std::path::Path;

pub use rupal_extension::RouteSource as DeclaredSource;

/// `PathProcessorImageStyles::processInbound()` (image module) for the public files path: the path of a derivative
/// (`/sites/default/files/styles/<style>/<scheme>/<file>`) becomes the
/// route path without the file. The controller reads the file part from
/// the request path (PHP sets it as the `file` query parameter).
#[derive(Debug, Clone)]
pub struct PathProcessorImageStyles {
    /// `/<public files path>/styles/`.
    pub prefix: Vec<u8>,
}

impl rupal_routing::InboundPathProcessor for PathProcessorImageStyles {
    fn process_inbound(&self, path: Vec<u8>) -> Vec<u8> {
        let Some(rest) = path.strip_prefix(self.prefix.as_slice()) else {
            return path;
        };
        let mut parts = rest.splitn(3, |b| *b == b'/');
        match (parts.next(), parts.next(), parts.next()) {
            (Some(style), Some(scheme), Some(_file)) => {
                let mut out = self.prefix.clone();
                out.extend_from_slice(style);
                out.push(b'/');
                out.extend_from_slice(scheme);
                out
            }
            _ => path,
        }
    }
}

/// `ImageStyleRoutes::routes()`: the path of `image.style_public` is
/// `/<public files path>/styles/{image_style}/{scheme}` of the site (the
/// generated route file has the default site's `sites/default/files`). An
/// absolute public path (outside the docroot) keeps the generated path.
///
/// # Errors
///
/// A path that does not compile.
pub fn image_style_routes(
    collection: &mut RouteCollection,
    public_files: &Path,
) -> Result<(), RoutingError> {
    if public_files.is_absolute() {
        return Ok(());
    }
    let dir = public_files.to_string_lossy();
    let path = format!(
        "/{}/styles/{{image_style}}/{{scheme}}",
        dir.trim_matches('/')
    );
    for (name, route) in collection.iter_mut() {
        if name.as_str() == "image.style_public" && route.path() != path {
            route.set_path(&path)?;
        }
    }
    Ok(())
}

/// `PathProcessorFiles::processInbound()` (system module): `/system/files/<path>` becomes `/system/files` (the `system.files`
/// route); the pipeline sets the stripped path as the `file` query parameter.
/// It runs after [`PathProcessorImageStyles`] (priority 200 < 300), so
/// `/system/files/styles/<style>/<scheme>/<file>` of the private image style
/// route is already processed when it is reached.
#[derive(Debug, Clone, Copy)]
pub struct PathProcessorFiles;

/// The prefix that [`PathProcessorFiles`] strips.
pub const SYSTEM_FILES_PREFIX: &[u8] = b"/system/files/";

impl rupal_routing::InboundPathProcessor for PathProcessorFiles {
    fn process_inbound(&self, path: Vec<u8>) -> Vec<u8> {
        if path.starts_with(SYSTEM_FILES_PREFIX) {
            return SYSTEM_FILES_PREFIX[..SYSTEM_FILES_PREFIX.len() - 1].to_vec();
        }
        path
    }
}

/// Where a route came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RouteSource {
    /// The routes of the extension's routing file (declared in Rust).
    StaticYaml,
    /// A PHP `#[Route]` attribute (declared in Rust).
    Attribute,
    /// An entity route provider (declared in Rust), or a route subscriber.
    Dynamic,
    /// Given by the caller ([`RouteTable::build`] `extra`).
    Extra,
}

/// The router and the module of each route.
#[derive(Debug)]
pub struct RouteTable {
    router: Router,
    owners: HashMap<String, (String, RouteSource)>,
}

/// An error while building the route table.
#[derive(Debug, thiserror::Error)]
pub enum RouteTableError {
    /// A routing file or a declared route does not parse.
    #[error("{file}: {error}")]
    Parse {
        /// The file.
        file: String,
        /// The error.
        error: RoutingError,
    },
    /// The route provider could not be built.
    #[error(transparent)]
    Build(#[from] RoutingError),
}

impl RouteTable {
    /// Builds the table for the enabled modules (in module list order) from
    /// their declared routes. `extra` are more routing files as
    /// `(module, YAML)` (Rupal's own routes of a caller, tests).
    ///
    /// # Errors
    ///
    /// A file that does not parse, or a route that does not compile.
    pub fn build(enabled: &[String], extra: &[(String, String)]) -> Result<Self, RouteTableError> {
        Self::build_with(enabled, extra, |_| {})
    }

    /// [`RouteTable::build`] with the route subscribers of the module crates
    /// (`alter` runs after the discoveries and before
    /// `RouteMethodSubscriber`, like `RoutingEvents::DYNAMIC`/`ALTER`; the
    /// routes it adds belong to `views`).
    ///
    /// # Errors
    ///
    /// As [`RouteTable::build`].
    pub fn build_with(
        enabled: &[String],
        extra: &[(String, String)],
        alter: impl FnOnce(&mut RouteCollection),
    ) -> Result<Self, RouteTableError> {
        let mut collection = RouteCollection::new();
        let mut aliases: Vec<RouteAlias> = Vec::new();
        let mut owners = HashMap::new();
        let mut add_file =
            |module: &str, source: RouteSource, parsed: rupal_routing::RoutingFile| {
                for (name, _) in parsed.routes.iter() {
                    owners.insert(name.as_str().to_owned(), (module.to_owned(), source));
                }
                collection.add_collection(parsed.routes);
                aliases.extend(parsed.aliases);
            };
        for module in enabled {
            let Some(ext) = rupal_extension::find(module) else {
                continue;
            };
            for (declared, source) in [
                (DeclaredSource::Static, RouteSource::StaticYaml),
                (DeclaredSource::Attribute, RouteSource::Attribute),
                (DeclaredSource::Dynamic, RouteSource::Dynamic),
            ] {
                let parsed =
                    declared_routes(ext, declared).map_err(|error| RouteTableError::Parse {
                        file: module.clone(),
                        error,
                    })?;
                add_file(module, source, parsed);
            }
        }
        for (module, yaml) in extra {
            let parsed =
                parse_routing_yml(yaml.as_bytes()).map_err(|error| RouteTableError::Parse {
                    file: module.clone(),
                    error,
                })?;
            add_file(module, RouteSource::Extra, parsed);
        }
        let before: std::collections::HashSet<String> = collection
            .iter()
            .map(|(n, _)| n.as_str().to_owned())
            .collect();
        alter(&mut collection);
        for (name, _) in collection.iter() {
            if !before.contains(name.as_str()) {
                owners.insert(
                    name.as_str().to_owned(),
                    ("views".to_owned(), RouteSource::Dynamic),
                );
            }
        }
        apply_default_methods(&mut collection);
        access_admin_menu_block_page(&mut collection);
        remove_missing_dependencies(&mut collection, enabled);
        remove_moderation_routes_of_missing_types(&mut collection, enabled);
        aliases.retain(|a| collection.get(a.target.as_str()).is_some());
        let styles_prefix = collection.get("image.style_public").and_then(|r| {
            r.path()
                .strip_suffix("/{image_style}/{scheme}")
                .map(|p| format!("{p}/"))
        });
        let private_styles = collection.get("image.style_private").is_some();
        let system_files = collection.get("system.files").is_some();
        let provider = RouteProvider::build(&collection, &aliases)?;
        let mut router = Router::new(provider);
        if let Some(prefix) = styles_prefix {
            router.add_processor(Box::new(PathProcessorImageStyles {
                prefix: prefix.into_bytes(),
            }));
        }
        if private_styles {
            // PathProcessorImageStyles also handles the private derivatives.
            router.add_processor(Box::new(PathProcessorImageStyles {
                prefix: b"/system/files/styles/".to_vec(),
            }));
        }
        if system_files {
            router.add_processor(Box::new(PathProcessorFiles));
        }
        Ok(Self { router, owners })
    }

    /// The router.
    pub fn router(&self) -> &Router {
        &self.router
    }

    /// The module that provides a route, and the source.
    pub fn owner(&self, route: &str) -> Option<(&str, RouteSource)> {
        self.owners.get(route).map(|(m, s)| (m.as_str(), *s))
    }

    /// The number of routes.
    pub fn len(&self) -> usize {
        self.router.provider().entries().len()
    }

    /// True if there are no routes.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

/// `AccessRouteAlterSubscriber::accessAdminMenuBlockPage()` (system): the
/// admin block pages get `_access_admin_menu_block_page`, the overview page
/// `_access_admin_overview_page` (`SystemAdminMenuBlockAccessCheck`).
fn access_admin_menu_block_page(collection: &mut RouteCollection) {
    for (_, route) in collection.iter_mut() {
        let key = match route
            .default("_controller")
            .and_then(rupal_php_compat::Value::as_str)
            .map(|c| c.trim_start_matches('\\'))
        {
            Some("Drupal\\system\\Controller\\SystemController::systemAdminMenuBlockPage") => {
                "_access_admin_menu_block_page"
            }
            Some("Drupal\\system\\Controller\\SystemController::overview") => {
                "_access_admin_overview_page"
            }
            _ => continue,
        };
        // "TRUE" is not empty: sanitizeRequirement() cannot fail.
        if route.set_requirement(key, "TRUE").is_err() {
            continue;
        }
    }
}

/// `ModuleRouteSubscriber::alterRoutes()`: removes routes whose
/// `_module_dependencies` are not enabled (`a+b`: one of them, `a,b`: all).
fn remove_missing_dependencies(collection: &mut RouteCollection, enabled: &[String]) {
    let on = |m: &str| enabled.iter().any(|e| e == m);
    let remove: Vec<String> = collection
        .iter()
        .filter_map(|(name, route)| {
            let deps = route.requirement("_module_dependencies")?;
            let ok = if deps.contains('+') {
                deps.split('+').any(on)
            } else {
                deps.split(',').all(on)
            };
            (!ok).then(|| name.as_str().to_owned())
        })
        .collect();
    for name in remove {
        collection.remove(&name);
    }
}

/// `EntityModerationRouteProvider` adds the latest version route of every
/// entity type that exists: content_moderation's declared routes (one per
/// moderatable core entity type) whose entity type's module is not enabled
/// are removed (`_content_moderation_entity_type`).
fn remove_moderation_routes_of_missing_types(collection: &mut RouteCollection, enabled: &[String]) {
    let remove: Vec<String> = collection
        .iter()
        .filter_map(|(name, route)| {
            let entity_type = route
                .option("_content_moderation_entity_type")
                .and_then(rupal_php_compat::Value::as_str)?;
            let provider = rupal_entity::entity_type::entity_type(entity_type)
                .map(|t| t.provider)
                .unwrap_or(entity_type);
            (!enabled.iter().any(|m| m == provider)).then(|| name.as_str().to_owned())
        })
        .collect();
    for name in remove {
        collection.remove(&name);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn declared_routes_of_enabled_modules() {
        let enabled: Vec<String> = ["system", "user", "node", "block", "views", "views_ui"]
            .iter()
            .map(|s| (*s).to_owned())
            .collect();
        let table = RouteTable::build(&enabled, &[]).unwrap();
        assert!(table.len() >= 60, "{}", table.len());
        assert_eq!(
            table.owner("system.admin"),
            Some(("system", RouteSource::Attribute))
        );
        assert_eq!(
            table.owner("entity.node.canonical"),
            Some(("node", RouteSource::Dynamic))
        );
        assert_eq!(
            table.owner("system.cron_settings"),
            Some(("system", RouteSource::StaticYaml))
        );
        // block_content is not enabled: its attribute route is not there.
        assert!(table.owner("block_content.add_form").is_none());
    }

    #[test]
    fn image_style_route_follows_the_public_files_path() {
        let enabled: Vec<String> = ["system", "image"]
            .iter()
            .map(|s| (*s).to_owned())
            .collect();
        let table = RouteTable::build_with(&enabled, &[], |c| {
            image_style_routes(c, Path::new("sites/umami/files")).unwrap();
        })
        .unwrap();
        let m = table
            .router()
            .match_request(&rupal_routing::MatchRequest::get(
                "/sites/umami/files/styles/large/public/a.png",
            ))
            .unwrap();
        assert_eq!(m.route_name.as_str(), "image.style_public");
    }
}
