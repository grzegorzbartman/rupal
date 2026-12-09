//! `Drupal\Core\Url` for the link module: rupal-routing's [`Url`] (one URL type), with routing, access and tokens behind
//! [`LinkEnvironment`]. [`from_uri`] is `Url::fromUri()` with the
//! environment's path validator; [`LinkUrl`] adds `isExternal()`,
//! `isRouted()`, `access()` and `toString()` over the environment.
//!
//! Tests use a fake environment built from PHP fixtures.

use rupal_component::php::to_php_string;
use rupal_component::url_helper::{self, AllowedProtocols};
use rupal_php_compat::{ArrayKey, PhpArray, Value};
use rupal_routing::{PathValidator, RouteProvider, UrlContext, UrlGenerator};

pub use rupal_routing::{Url, UrlTarget, default_filter_protocols};

/// Route parameters in order (`Url::getRouteParameters()`), as strings.
pub type RouteParams = Vec<(String, String)>;

/// Why a routed URL could not be generated (the Symfony routing exceptions
/// that `LinkNotExistingInternalConstraintValidator` catches).
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum RouteError {
    /// `RouteNotFoundException`
    #[error("route not found")]
    NotFound,
    /// `InvalidParameterException`
    #[error("invalid route parameter")]
    InvalidParameter,
    /// `MissingMandatoryParametersException`
    #[error("missing mandatory route parameter")]
    MissingParameters,
}

/// Errors of [`LinkUrl::to_url_string`].
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum UrlError {
    /// URL generation failed for a routed URL.
    #[error(transparent)]
    Route(#[from] RouteError),
    /// `UnroutedUrlAssembler::assemble()` refuses the URI (`InvalidArgumentException`),
    /// for example `javascript:` URIs.
    #[error(
        "The URI '{0}' is invalid. You must use a valid URI scheme. Use base: for a path, e.g., to a Drupal file that needs the base path. Do not use this for internal paths controlled by Drupal."
    )]
    InvalidUnrouted(String),
}

/// `Url::fromUri()` threw `InvalidArgumentException` with this message.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{0}")]
pub struct InvalidUri(pub String);

/// The services the link module needs from routing, access, entities and
/// tokens.
pub trait LinkEnvironment {
    /// `PathValidator::getUrlIfValidWithoutAccessCheck($path)`: the route of an
    /// internal path without leading slash (`node/1`, `<front>`, `<none>`).
    fn match_path(&self, path: &str) -> Option<(String, RouteParams)>;

    /// `UrlGenerator`: the processed path of a route with the base path, without
    /// query and fragment (`/node/1`, `/` for `<front>`, empty for `<none>`).
    fn generate(&self, route: &str, params: &RouteParams) -> Result<String, RouteError>;

    /// `AccessManager::checkNamedRoute()` for the current user.
    fn route_access(&self, route: &str, params: &RouteParams) -> bool;

    /// `AccountInterface::hasPermission()` for the current user.
    fn has_permission(&self, permission: &str) -> bool;

    /// `EntityAutocomplete::getEntityLabels([$node])` for node `$id`, or `None`
    /// if the node does not exist.
    fn node_autocomplete_label(&self, id: &str) -> Option<String>;

    /// The `filter_protocols` container parameter.
    fn allowed_protocols(&self) -> AllowedProtocols {
        default_filter_protocols()
    }

    /// `$request->getBasePath() . '/'`.
    fn base_path(&self) -> &str {
        "/"
    }

    /// `\Drupal::token()->replace($text, [...], ['clear' => TRUE])`. The default
    /// knows no tokens, so it removes every token (the `clear` behavior).
    fn replace_tokens(&self, text: &str) -> String {
        clear_tokens(text)
    }
}

/// Removes `[type:name]` tokens (`Token::scan()` pattern
/// `\[([^\s\[\]:]+):([^\[\]]+)\]`), as `Token::replace()` with `clear` does
/// when no module provides a value.
pub fn clear_tokens(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(open) = rest.find('[') {
        out.push_str(&rest[..open]);
        let after = &rest[open + 1..];
        if let Some(len) = token_len(after) {
            rest = &after[len..];
        } else {
            out.push('[');
            rest = after;
        }
    }
    out.push_str(rest);
    out
}

/// Length of `type:name]` after a `[`, if it is a token.
fn token_len(s: &str) -> Option<usize> {
    let type_end = s.find(|c: char| c.is_whitespace() || matches!(c, '[' | ']' | ':'))?;
    if type_end == 0 || !s[type_end..].starts_with(':') {
        return None;
    }
    let name = &s[type_end + 1..];
    let name_end = name.find(['[', ']'])?;
    if name_end == 0 || !name[name_end..].starts_with(']') {
        return None;
    }
    Some(type_end + 1 + name_end + 1)
}

/// PHP `(string) $value` of a scalar; arrays give `''`.
pub(crate) fn php_text(v: &Value) -> String {
    String::from_utf8_lossy(&to_php_string(v).unwrap_or_default()).into_owned()
}

/// Route parameters as a PHP array (string values).
fn params_array(params: &RouteParams) -> PhpArray {
    let mut out = PhpArray::new();
    for (k, v) in params {
        out.insert(ArrayKey::php(k.as_bytes()), Value::str(v));
    }
    out
}

/// `getRouteParameters()` as strings, in order.
#[must_use]
pub fn route_params(parameters: &PhpArray) -> RouteParams {
    parameters
        .iter()
        .map(|(k, v)| {
            (
                String::from_utf8_lossy(&k.to_php_string()).into_owned(),
                php_text(v),
            )
        })
        .collect()
}

/// The environment's path matching as rupal-routing's path validator.
struct EnvPathValidator<'a>(&'a dyn LinkEnvironment);

impl PathValidator for EnvPathValidator<'_> {
    fn url_if_valid_without_access_check(&self, path: &str) -> Option<Url> {
        let (route, params) = self.0.match_path(path)?;
        Some(Url::from_route(
            &route,
            params_array(&params),
            PhpArray::new(),
        ))
    }
}

/// `Url::fromUri($uri, $options)` (rupal-routing) with the environment's
/// path validator and allowed protocols.
///
/// # Errors
///
/// `InvalidArgumentException` of PHP, with its message.
pub fn from_uri(
    uri: &str,
    options: &PhpArray,
    env: &dyn LinkEnvironment,
) -> Result<Url, InvalidUri> {
    Url::from_uri(
        uri,
        options.clone(),
        &EnvPathValidator(env),
        &env.allowed_protocols(),
    )
    .map_err(|e| match e {
        rupal_routing::UrlError::InvalidArgument(message) => InvalidUri(message),
        other => InvalidUri(other.to_string()),
    })
}

/// The `Url` methods that the link module calls, over a [`LinkEnvironment`].
pub trait LinkUrl {
    /// `isExternal()`
    fn is_external(&self) -> bool;
    /// `isRouted()`
    fn is_routed(&self) -> bool;
    /// `getRouteName()` for routed URLs.
    fn route_name(&self) -> Option<&str>;
    /// `getUri()` for unrouted URLs.
    fn uri(&self) -> Option<&str>;
    /// `access()`: route access for routed URLs, `TRUE` for unrouted URLs.
    fn access(&self, env: &dyn LinkEnvironment) -> bool;
    /// `toString()`.
    ///
    /// # Errors
    ///
    /// Route generation errors, or an unrouted URI that the assembler refuses.
    fn to_url_string(&self, env: &dyn LinkEnvironment) -> Result<String, UrlError>;
}

impl LinkUrl for Url {
    fn is_external(&self) -> bool {
        matches!(self.target, UrlTarget::Unrouted { external: true, .. })
    }

    fn is_routed(&self) -> bool {
        matches!(self.target, UrlTarget::Route { .. })
    }

    fn route_name(&self) -> Option<&str> {
        match &self.target {
            UrlTarget::Route { name, .. } => Some(name),
            UrlTarget::Unrouted { .. } => None,
        }
    }

    fn uri(&self) -> Option<&str> {
        match &self.target {
            UrlTarget::Unrouted { uri, .. } => Some(uri),
            UrlTarget::Route { .. } => None,
        }
    }

    fn access(&self, env: &dyn LinkEnvironment) -> bool {
        match &self.target {
            UrlTarget::Route { name, parameters } => {
                env.route_access(name, &route_params(parameters))
            }
            UrlTarget::Unrouted { .. } => true,
        }
    }

    fn to_url_string(&self, env: &dyn LinkEnvironment) -> Result<String, UrlError> {
        match &self.target {
            UrlTarget::Route { name, parameters } => {
                // The environment generates the processed path; query and
                // fragment as in `UrlGenerator::generateFromRoute()`.
                let path = env.generate(name, &route_params(parameters))?;
                let mut out = path;
                if let Some(Value::Array(q)) = self.options.get("query")
                    && !q.is_empty()
                {
                    out.push('?');
                    out.push_str(&url_helper::build_query(q));
                }
                if let Some(f) = self.options.get("fragment").map(php_text)
                    && !f.is_empty()
                {
                    out.push('#');
                    out.push_str(&f);
                }
                Ok(out)
            }
            UrlTarget::Unrouted { uri, .. } => {
                // `UnroutedUrlAssembler::assemble()`: no routes needed.
                let routes = RouteProvider::default();
                let mut context = UrlContext::root("http", "");
                context.base_path = env.base_path().trim_end_matches('/').to_owned();
                let mut generator = UrlGenerator::new(&routes, context);
                generator.set_allowed_protocols(env.allowed_protocols());
                generator
                    .assemble(uri, &self.options)
                    .map(|g| g.url)
                    .map_err(|_| UrlError::InvalidUnrouted(uri.clone()))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokens_are_cleared() {
        assert_eq!(clear_tokens("a [node:title] b"), "a  b");
        assert_eq!(clear_tokens("[not a token] [x:]"), "[not a token] [x:]");
        assert_eq!(clear_tokens("[a:b[c]"), "[a:b[c]");
    }
}
