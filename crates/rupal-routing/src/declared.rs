//! Routes of Rust declarations: the
//! [`rupal_extension::Route`] constants of an extension as
//! `StaticRouteDiscoveryBase::createRoute()` builds them.

use rupal_extension::RouteSource;

use crate::RoutingError;
use crate::route::{Route, RouteDefinition, RouteName};
use crate::yaml::{AliasDeprecation, RouteAlias, RoutingFile};

/// The routes of `extension` from one discovery, in declaration order, and
/// (for [`RouteSource::Static`]) its aliases and route callbacks.
///
/// # Errors
///
/// [`RoutingError::InvalidRoute`] for an empty requirement (PHP:
/// `InvalidArgumentException` in `Route::sanitizeRequirement()`).
pub fn declared_routes(
    extension: &rupal_extension::Extension,
    source: RouteSource,
) -> Result<RoutingFile, RoutingError> {
    let mut file = RoutingFile::default();
    for r in extension.routes.iter().filter(|r| r.source == source) {
        let route = Route::new(RouteDefinition {
            path: r.path.to_owned(),
            defaults: r.defaults_array(),
            requirements: r
                .requirements
                .iter()
                .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
                .collect(),
            options: r.options_array(),
            host: r.host.to_owned(),
            schemes: r.schemes.iter().map(|s| (*s).to_owned()).collect(),
            methods: r.methods.iter().map(|s| (*s).to_owned()).collect(),
            condition: r.condition.to_owned(),
        })
        .map_err(|e| match e {
            RoutingError::EmptyRequirement(k) => {
                RoutingError::invalid(r.name, &k, "a non-empty requirement")
            }
            other => other,
        })?;
        file.routes.add(RouteName::new(r.name), route);
    }
    if source == RouteSource::Static {
        file.aliases = extension
            .route_aliases
            .iter()
            .map(|a| RouteAlias {
                name: RouteName::new(a.name),
                target: RouteName::new(a.target),
                deprecated: a
                    .deprecated
                    .map(|(package, version, message)| AliasDeprecation {
                        package: package.to_owned(),
                        version: version.to_owned(),
                        message: message.to_owned(),
                    }),
            })
            .collect();
        file.route_callbacks = extension
            .route_callbacks
            .iter()
            .map(|c| (*c).to_owned())
            .collect();
    }
    Ok(file)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::RouteHandler;

    #[test]
    fn node_routes_and_aliases() {
        let node = rupal_extension::find("node").unwrap();
        let file = declared_routes(node, RouteSource::Static).unwrap();
        let route = file.routes.get("entity.node.version_history").unwrap();
        assert_eq!(route.path(), "/node/{node}/revisions");
        assert_eq!(
            route.handler(),
            Some(RouteHandler::Controller(
                "\\Drupal\\node\\Controller\\NodeController::revisionOverview"
            ))
        );
        assert!(
            file.aliases
                .iter()
                .any(|a| a.name.as_str() == "entity.node.add_form")
        );
        let dynamic = declared_routes(node, RouteSource::Dynamic).unwrap();
        assert!(dynamic.routes.get("entity.node.canonical").is_some());
        assert!(dynamic.aliases.is_empty());
    }
}
