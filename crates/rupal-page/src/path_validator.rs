//! `path.validator` of a page request:
//! `PathValidator::getUrlIfValidWithoutAccessCheck()` with the inbound path
//! processors of the site, for `internal:` URIs that formatters render
//! (`Url::fromUri()` of the `link` field items).
//!
//! The inbound chain is PHP's order: `path_processor_decode` (1000), the
//! language prefix of `LanguageNegotiationUrl::processInbound()` (300, path
//! prefixes only), then `AliasPathProcessor` (100) in the current URL
//! language (`AliasManager::getPathByAlias()` without a langcode). The
//! front page processor (200) is not needed for `internal:` paths: `/`
//! matches the `<front>` route of the router itself.

use std::sync::Arc;

use rupal_component::url_helper::AllowedProtocols;
use rupal_php_compat::Value;
use rupal_routing::{
    InboundPathProcessor, PathValidator, RouteProvider, Router, RouterPathValidator, Url,
};

use crate::context::PageContext;
use crate::path_alias::AliasMap;

/// `LanguageNegotiationUrl::processInbound()` with the path prefix source:
/// a first path segment that is the prefix of a configured language is cut.
#[derive(Debug)]
struct LanguagePrefixInbound {
    prefixes: Vec<String>,
}

impl InboundPathProcessor for LanguagePrefixInbound {
    fn process_inbound(&self, path: Vec<u8>) -> Vec<u8> {
        let text = String::from_utf8_lossy(&path).into_owned();
        let trimmed = text.trim_matches('/');
        let (prefix, rest) = trimmed.split_once('/').unwrap_or((trimmed, ""));
        if self.prefixes.iter().any(|p| p == prefix) {
            format!("/{rest}").into_bytes()
        } else {
            path
        }
    }
}

/// `AliasPathProcessor::processInbound()` in one language.
#[derive(Debug)]
struct AliasInbound {
    aliases: Arc<AliasMap>,
    langcode: String,
}

impl InboundPathProcessor for AliasInbound {
    fn process_inbound(&self, path: Vec<u8>) -> Vec<u8> {
        match std::str::from_utf8(&path) {
            Ok(p) => self
                .aliases
                .path_by_alias(p, &self.langcode)
                .as_bytes()
                .to_vec(),
            Err(_) => path,
        }
    }
}

/// The path prefixes of the configured languages (`language.negotiation`
/// `url.prefixes` when `url.source` is `path_prefix`), non-empty only.
fn language_prefixes(ctx: &PageContext) -> Vec<String> {
    if !ctx.module_exists("language") {
        return Vec::new();
    }
    let source = ctx
        .config
        .value("language.negotiation", &["url", "source"])
        .map(crate::context::php_text)
        .unwrap_or_else(|| "path_prefix".into());
    if source != "path_prefix" {
        return Vec::new();
    }
    let Some(Value::Array(prefixes)) = ctx
        .config
        .value("language.negotiation", &["url", "prefixes"])
    else {
        return Vec::new();
    };
    prefixes
        .iter()
        .filter(|(langcode, _)| {
            let id = String::from_utf8_lossy(&langcode.to_php_string()).into_owned();
            ctx.config.get(&format!("language.entity.{id}")).is_some()
        })
        .map(|(_, p)| crate::context::php_text(p))
        .filter(|p| !p.is_empty())
        .collect()
}

/// A router on the site's routes with the inbound path processors of the
/// page request (decode, language prefix, alias): `getRequestForPath()` of
/// `PathBasedBreadcrumbBuilder` and the path validator.
pub fn page_router(ctx: &PageContext, routes: &Arc<RouteProvider>) -> Router {
    let mut router = Router::shared(Arc::clone(routes));
    let prefixes = language_prefixes(ctx);
    if !prefixes.is_empty() {
        router.add_processor(Box::new(LanguagePrefixInbound { prefixes }));
    }
    if let Some(aliases) = &ctx.request.aliases {
        router.add_processor(Box::new(AliasInbound {
            aliases: Arc::clone(aliases),
            langcode: ctx.request.language.url.clone(),
        }));
    }
    router
}

/// The path validator of a page request.
#[derive(Debug)]
pub struct PagePathValidator {
    router: Router,
    protocols: AllowedProtocols,
}

impl PagePathValidator {
    /// A validator on the site's routes with the page's inbound processors.
    pub fn new(ctx: &PageContext, routes: &Arc<RouteProvider>) -> Self {
        Self {
            router: page_router(ctx, routes),
            protocols: rupal_render::default_filter_protocols(),
        }
    }

    /// The allowed protocols of `Url::fromUri()`.
    pub fn protocols(&self) -> &AllowedProtocols {
        &self.protocols
    }
}

impl PathValidator for PagePathValidator {
    fn url_if_valid_without_access_check(&self, path: &str) -> Option<Url> {
        RouterPathValidator::new(&self.router, self.protocols.clone())
            .url_if_valid_without_access_check(path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn language_prefix_is_cut_only_for_known_prefixes() {
        let p = LanguagePrefixInbound {
            prefixes: vec!["en".into(), "es".into()],
        };
        assert_eq!(p.process_inbound(b"/es/recipes/a".to_vec()), b"/recipes/a");
        assert_eq!(p.process_inbound(b"/en".to_vec()), b"/");
        assert_eq!(p.process_inbound(b"/fr/recipes".to_vec()), b"/fr/recipes");
        assert_eq!(p.process_inbound(b"/about-umami".to_vec()), b"/about-umami");
    }
}
