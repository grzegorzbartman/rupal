//! The 5 validation constraints of the `link` field type. Each validator
//! takes one item and returns its violations, in the order of the field type
//! attribute (`LinkType`, `LinkAccess`, `LinkExternalProtocols`,
//! `LinkNotExistingInternal`, `LinkTitleRequired`).
//!
//! Messages are the rendered `TranslatableMarkup` (English): `@uri` and
//! `@field-label` are HTML-escaped, as in PHP.

use rupal_twig::php::html_escape;

use crate::item::{LinkFieldDefinition, LinkItem, LinkTitleVisibility};
use crate::url::{LinkEnvironment, LinkUrl, RouteError, UrlError};

/// A constraint violation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Violation {
    /// The constraint plugin ID, for example `LinkType`.
    pub constraint: &'static str,
    /// The property path inside the item: `uri` or `title`.
    pub property: &'static str,
    /// The rendered message.
    pub message: String,
}

fn violation(constraint: &'static str, property: &'static str, message: String) -> Violation {
    Violation {
        constraint,
        property,
        message,
    }
}

fn uri_of(item: &LinkItem) -> String {
    html_escape(item.uri.as_deref().unwrap_or_default())
}

/// `LinkTypeConstraintValidator`.
pub fn validate_link_type(
    item: &LinkItem,
    def: &LinkFieldDefinition,
    env: &dyn LinkEnvironment,
) -> Vec<Violation> {
    if item.is_empty() {
        return Vec::new();
    }
    let link_type = def.settings.link_type;
    match item.get_url(env) {
        Err(_) => vec![violation(
            "LinkType",
            "uri",
            format!("The URL '{}' is invalid.", uri_of(item)),
        )],
        Ok(url) if url.is_external() && !link_type.allows_external() => vec![violation(
            "LinkType",
            "uri",
            format!(
                "The URL '{}' is external, but the {} field only supports internal paths.",
                uri_of(item),
                html_escape(&def.label)
            ),
        )],
        Ok(url) if !url.is_external() && !link_type.allows_internal() => vec![violation(
            "LinkType",
            "uri",
            format!(
                "The URL '{}' is internal, but the {} field only supports external URLs.",
                uri_of(item),
                html_escape(&def.label)
            ),
        )],
        Ok(_) => Vec::new(),
    }
}

/// `LinkAccessConstraintValidator`: the user needs `link to any page` or access to the URL.
pub fn validate_link_access(item: &LinkItem, env: &dyn LinkEnvironment) -> Vec<Violation> {
    if item.is_empty() {
        return Vec::new();
    }
    let Ok(url) = item.get_url(env) else {
        return Vec::new();
    };
    if env.has_permission("link to any page") || url.access(env) {
        return Vec::new();
    }
    vec![violation(
        "LinkAccess",
        "uri",
        format!("The URL '{}' is inaccessible.", uri_of(item)),
    )]
}

/// `LinkExternalProtocolsConstraintValidator`.
pub fn validate_external_protocols(item: &LinkItem, env: &dyn LinkEnvironment) -> Vec<Violation> {
    if item.is_empty() {
        return Vec::new();
    }
    let Ok(url) = item.get_url(env) else {
        return Vec::new();
    };
    if !url.is_external() {
        return Vec::new();
    }
    let scheme = url
        .uri()
        .and_then(|u| rupal_component::php::parse_url(u.as_bytes()))
        .and_then(|p| p.scheme);
    let allowed = scheme.is_some_and(|s| {
        env.allowed_protocols()
            .as_slice()
            .iter()
            .any(|p| p.as_bytes() == s.as_slice())
    });
    if allowed {
        return Vec::new();
    }
    vec![violation(
        "LinkExternalProtocols",
        "uri",
        format!("The URL '{}' has an invalid protocol.", uri_of(item)),
    )]
}

/// `LinkNotExistingInternalConstraintValidator`: routed URLs must generate.
pub fn validate_not_existing_internal(
    item: &LinkItem,
    env: &dyn LinkEnvironment,
) -> Vec<Violation> {
    if item.is_empty() {
        return Vec::new();
    }
    let Ok(url) = item.get_url(env) else {
        return Vec::new();
    };
    if !url.is_routed() {
        return Vec::new();
    }
    let message = match url.to_url_string(env) {
        Ok(_) | Err(UrlError::InvalidUnrouted(_)) => return Vec::new(),
        Err(UrlError::Route(RouteError::NotFound)) => "The URL '@uri' doesn't exist.",
        Err(UrlError::Route(RouteError::InvalidParameter)) => {
            "The URL '@uri' has an invalid parameter."
        }
        Err(UrlError::Route(RouteError::MissingParameters)) => {
            "The URL '@uri' is missing a required parameter."
        }
    };
    vec![violation(
        "LinkNotExistingInternal",
        "uri",
        message.replace("@uri", &uri_of(item)),
    )]
}

/// `LinkTitleRequiredConstraintValidator`. It runs for empty items too: the
/// PHP check is `uri !== '' && title === ''` (NULL is neither).
pub fn validate_title_required(item: &LinkItem, def: &LinkFieldDefinition) -> Vec<Violation> {
    let required = def.settings.title_visibility() == Some(LinkTitleVisibility::Required);
    if required && item.uri.as_deref() != Some("") && item.title.as_deref() == Some("") {
        return vec![violation(
            "LinkTitleRequired",
            "title",
            "The Link text field is required if there is URL input.".to_owned(),
        )];
    }
    Vec::new()
}

/// All 5 link constraints for one item, in the order of the field type.
pub fn validate_item(
    item: &LinkItem,
    def: &LinkFieldDefinition,
    env: &dyn LinkEnvironment,
) -> Vec<Violation> {
    let mut out = validate_link_type(item, def, env);
    out.extend(validate_link_access(item, env));
    out.extend(validate_external_protocols(item, env));
    out.extend(validate_not_existing_internal(item, env));
    out.extend(validate_title_required(item, def));
    out
}
