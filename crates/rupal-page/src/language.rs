//! The languages of a request (`language_manager` after
//! `LanguageRequestSubscriber`).
//!
//! Core without the language module is monolingual: every type is the site
//! default language `en`, `ltr`, no path prefix and no outbound processor
//! ([`PageLanguage::default`]). The language module negotiates the request
//! in its [`LanguageNegotiation`] hook: rupal-http calls it before routing
//! (`LanguageRequestSubscriber` runs at priority 255, before the router)
//! and gives the result to page assembly ([`crate::context::PageRequest`]).

use std::collections::BTreeMap;

use rupal_php_compat::PhpArray;
use rupal_routing::{OutboundProcessors, UrlContext};

/// `LanguageInterface::TYPE_INTERFACE`.
pub const TYPE_INTERFACE: &str = "language_interface";
/// `LanguageInterface::TYPE_CONTENT`.
pub const TYPE_CONTENT: &str = "language_content";
/// `LanguageInterface::TYPE_URL`.
pub const TYPE_URL: &str = "language_url";

/// The negotiated languages of one request.
#[derive(Debug, Clone, PartialEq)]
pub struct PageLanguage {
    /// `getCurrentLanguage(TYPE_INTERFACE)->getId()`.
    pub interface: String,
    /// Its direction (`ltr`, `rtl`).
    pub direction: String,
    /// `getCurrentLanguage(TYPE_CONTENT)->getId()`.
    pub content: String,
    /// `getCurrentLanguage(TYPE_URL)->getId()`.
    pub url: String,
    /// `drupalSettings.path.pathPrefix` (`de/`; `''` for the default
    /// language): `system_js_settings_alter()`.
    pub path_prefix: String,
    /// `ConfigurableLanguageManager::isMultilingual()`.
    pub multilingual: bool,
    /// The outbound path processors (`PathProcessorLanguage`).
    pub outbound: OutboundProcessors,
}

impl Default for PageLanguage {
    fn default() -> Self {
        Self {
            interface: "en".into(),
            direction: "ltr".into(),
            content: "en".into(),
            url: "en".into(),
            path_prefix: String::new(),
            multilingual: false,
            outbound: OutboundProcessors::default(),
        }
    }
}

impl PageLanguage {
    /// The language of a type (`getCurrentLanguage($type)->getId()`).
    pub fn of_type(&self, language_type: &str) -> &str {
        match language_type {
            TYPE_CONTENT => &self.content,
            TYPE_URL => &self.url,
            _ => &self.interface,
        }
    }

    /// An internal path (`/node/1`) with the outbound path processing of a
    /// URL in a language (`$options['language']`): `/de/node/1` for a
    /// German entity on a site with path prefixes.
    pub fn path_in_language(&self, path: &str, langcode: &str) -> String {
        self.path_in_language_with(path, langcode, false)
    }

    /// [`PageLanguage::path_in_language`] with the `alias` option (`TRUE`:
    /// no path alias, the `shortlink` of `EntityViewController::view()`).
    pub fn path_in_language_with(&self, path: &str, langcode: &str, no_alias: bool) -> String {
        let mut options = PhpArray::new();
        options.insert("prefix", rupal_php_compat::Value::str(""));
        options.insert("language", rupal_php_compat::Value::str(langcode));
        if no_alias {
            options.insert("alias", rupal_php_compat::Value::Bool(true));
        }
        let mut metadata = rupal_routing::GeneratedUrl::default();
        let mut path = path.to_owned();
        for p in &self.outbound.0 {
            path = p.process_outbound(&path, &mut options, &mut metadata);
        }
        let prefix = options
            .get("prefix")
            .map(crate::context::php_text)
            .unwrap_or_default();
        if prefix.is_empty() {
            return path;
        }
        let rest = path.trim_start_matches('/');
        if rest.is_empty() {
            format!("/{}", prefix.trim_end_matches('/'))
        } else {
            format!("/{prefix}{rest}")
        }
    }

    /// The URL context of the request (`http://<host>` at the site root)
    /// with the request's outbound path processors.
    pub fn url_context(&self, host: &str) -> UrlContext {
        UrlContext::root("http", host).with_outbound(self.outbound.clone())
    }
}

/// The request facts that the negotiation methods read.
pub struct NegotiationRequest<'a> {
    /// `Request::getPathInfo()`, URL-decoded (`/de/node/1`).
    pub path_info: &'a [u8],
    /// `Request::getHost()`.
    pub host: &'a str,
    /// `Request::getScheme()`.
    pub scheme: &'a str,
    /// `Request::getPort()`.
    pub port: u16,
    /// `$request->query->all()`.
    pub query: &'a [(String, String)],
    /// The `Accept-Language` header.
    pub accept_language: Option<&'a str>,
    /// `AccountInterface::isAuthenticated()`.
    pub authenticated: bool,
    /// `getPreferredLangcode(FALSE)` of the account (empty: none).
    pub preferred_langcode: &'a str,
    /// `getPreferredAdminLangcode(FALSE)` of the account (empty: none).
    pub preferred_admin_langcode: &'a str,
    /// `hasPermission('access administration pages')`.
    pub access_administration_pages: bool,
    /// The session value of the session method's parameter.
    pub session_language: Option<&'a str>,
    /// `AdminContext::isAdminRoute()` of the route that a path matches
    /// (`LanguageNegotiationUserAdmin::isAdminPath()`).
    pub is_admin_path: &'a (dyn Fn(&[u8]) -> bool + Sync),
}

impl std::fmt::Debug for NegotiationRequest<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("NegotiationRequest")
            .field("path_info", &String::from_utf8_lossy(self.path_info))
            .field("host", &self.host)
            .finish_non_exhaustive()
    }
}

/// What the language module answers.
#[derive(Debug, Clone)]
pub struct NegotiatedLanguages {
    /// The languages of the request.
    pub page: PageLanguage,
    /// `PathProcessorLanguage::processInbound()` (removes the prefix).
    pub inbound: std::sync::Arc<dyn rupal_routing::InboundPathProcessor>,
    /// `page_cache_kill_switch->trigger()` (the browser method).
    pub page_cache_kill: bool,
}

/// What [`LanguageNegotiation`] implementations get.
#[derive(Debug)]
pub struct LanguageNegotiationArgs<'a> {
    /// The `language.*` config objects and `system.site`.
    pub config: &'a BTreeMap<String, PhpArray>,
    /// The request.
    pub request: NegotiationRequest<'a>,
    /// The result (`None`: core's monolingual default).
    pub result: Option<NegotiatedLanguages>,
}

rupal_hook::declare_hook! {
    /// Rupal hook: `LanguageRequestSubscriber::onKernelRequestLanguage()`
    /// and `PathProcessorLanguage::processInbound()` of the language module.
    pub struct LanguageNegotiation: "rupal_language_negotiation" {
        context<'a> = LanguageNegotiationArgs<'a>;
        output = ();
    }
}
