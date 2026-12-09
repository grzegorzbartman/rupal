//! `PathProcessorLanguage`: the inbound and outbound path processors of the
//! URL and session negotiation methods.

use rupal_php_compat::{PhpArray, Value};
use rupal_routing::{GeneratedUrl, OutboundPathProcessor};

use crate::language::{LANGCODE_NOT_SPECIFIED, LanguageList};
use crate::negotiation::{NegotiationConfig, UrlSource};

/// `LanguageNegotiationUrl::processInbound()`: removes the language prefix
/// (path prefix source only).
pub fn process_inbound(
    path: &[u8],
    languages: &LanguageList,
    config: &NegotiationConfig,
) -> Vec<u8> {
    if config.url_source != UrlSource::PathPrefix || path.is_empty() {
        return path.to_vec();
    }
    let text = String::from_utf8_lossy(path);
    let trimmed = text.trim_matches('/');
    let mut parts = trimmed.split('/');
    let prefix = parts.next().unwrap_or_default();
    let matches = languages
        .configurable()
        .any(|l| config.prefixes.get(&l.id).is_some_and(|p| p == prefix));
    if matches {
        let rest: Vec<&str> = parts.collect();
        return format!("/{}", rest.join("/")).into_bytes();
    }
    path.to_vec()
}

/// `PathProcessorLanguage::processInbound()` as a router processor.
#[derive(Debug, Clone)]
pub struct LanguageInbound {
    /// The languages.
    pub languages: LanguageList,
    /// `language.negotiation`.
    pub config: NegotiationConfig,
}

impl rupal_routing::InboundPathProcessor for LanguageInbound {
    fn process_inbound(&self, path: Vec<u8>) -> Vec<u8> {
        process_inbound(&path, &self.languages, &self.config)
    }
}

/// `PathProcessorLanguage::processOutbound()` with the outbound methods of
/// the enabled negotiation methods (URL, then session: weight order).
#[derive(Debug, Clone)]
pub struct LanguageOutbound {
    /// `getCurrentLanguage(TYPE_URL)`.
    pub url_language: String,
    /// The ids of `getLanguages()`.
    pub languages: Vec<String>,
    /// `language.negotiation`.
    pub config: NegotiationConfig,
    /// The URL method is enabled for some type.
    pub url_method: bool,
    /// The session method is enabled for some type.
    pub session_method: bool,
    /// `isMultilingual()`.
    pub multilingual: bool,
    /// `Request::getHost()`.
    pub request_host: String,
    /// `Request::getScheme()`.
    pub scheme: String,
    /// `Request::getPort()`.
    pub port: u16,
    /// The session query rewrite (`queryRewrite`): the parameter and the
    /// value of an anonymous request's valid `?language=`.
    pub session_query: Option<(String, String)>,
}

fn language_option(options: &PhpArray) -> Option<String> {
    rupal_page::context::language_option_id(options.get("language"))
}

impl LanguageOutbound {
    /// `LanguageNegotiationUrl::processOutbound()`.
    fn url_outbound(
        &self,
        path: &str,
        options: &mut PhpArray,
        metadata: &mut GeneratedUrl,
    ) -> String {
        let language = match language_option(options) {
            None => {
                options.insert("language", Value::str(&self.url_language));
                self.url_language.clone()
            }
            Some(l) if l == LANGCODE_NOT_SPECIFIED => {
                options.insert("language", Value::str(&self.url_language));
                self.url_language.clone()
            }
            Some(l) if !self.languages.contains(&l) => return path.to_owned(),
            Some(l) => l,
        };
        match self.config.url_source {
            UrlSource::PathPrefix => {
                if let Some(prefix) = self.config.prefixes.get(&language)
                    && !prefix.is_empty()
                    && prefix != "0"
                {
                    options.insert("prefix", Value::str(&format!("{prefix}/")));
                    metadata.add_context("languages:language_url");
                }
            }
            UrlSource::Domain => {
                let Some(domain) = self.config.domains.get(&language).filter(|d| !d.is_empty())
                else {
                    return path.to_owned();
                };
                let base_url = options.get("base_url").map(rupal_page::context::php_text);
                if let Some(b) = &base_url
                    && rupal_component::php::parse_url(b.as_bytes())
                        .and_then(|u| u.host)
                        .is_some_and(|h| h == self.request_host.as_bytes())
                {
                    return path.to_owned();
                }
                let normalized = base_url
                    .filter(|b| !b.is_empty())
                    .map(|b| b.replace("https://", "").replace("http://", ""));
                if self.request_host != *domain {
                    options.insert("absolute", Value::Bool(true));
                    let mut base = format!("{}://{domain}", self.scheme);
                    if let Some(n) = normalized.as_deref().filter(|n| n.contains(':')) {
                        let port = n.split(':').nth(1).unwrap_or_default();
                        base.push(':');
                        base.push_str(port);
                    } else if (self.scheme == "http" && self.port != 80)
                        || (self.scheme == "https" && self.port != 443)
                    {
                        base.push_str(&format!(":{}", self.port));
                    }
                    match options.get("https") {
                        Some(Value::Bool(true)) => base = base.replace("http://", "https://"),
                        Some(Value::Bool(false)) => base = base.replace("https://", "http://"),
                        _ => {}
                    }
                    // rtrim(base_path(), '/'): the site is at the root.
                    options.insert("base_url", Value::str(&base));
                    metadata.add_context("languages:language_url");
                    metadata.add_context("url.site");
                }
            }
        }
        path.to_owned()
    }

    /// `LanguageNegotiationSession::processOutbound()`.
    fn session_outbound(&self, options: &mut PhpArray, metadata: &mut GeneratedUrl) {
        let Some((param, value)) = &self.session_query else {
            return;
        };
        let mut query = match options.get("query") {
            Some(Value::Array(q)) => q.clone(),
            _ => PhpArray::new(),
        };
        if !query.contains_key(param.as_str()) {
            query.insert(param.as_str(), Value::str(value));
        }
        options.insert("query", Value::Array(query));
        metadata.add_context(&format!("url.query_args:{param}"));
    }

    /// `drupalSettings.path.pathPrefix`: the prefix that the processors set
    /// for `/` (`system_js_settings_alter()`).
    pub fn path_prefix(&self) -> String {
        let mut options = PhpArray::new();
        options.insert("prefix", Value::str(""));
        let mut metadata = GeneratedUrl::default();
        self.process_outbound("/", &mut options, &mut metadata);
        options
            .get("prefix")
            .map(rupal_page::context::php_text)
            .unwrap_or_default()
    }
}

impl OutboundPathProcessor for LanguageOutbound {
    fn process_outbound(
        &self,
        path: &str,
        options: &mut PhpArray,
        metadata: &mut GeneratedUrl,
    ) -> String {
        if !self.multilingual {
            return path.to_owned();
        }
        let mut path = path.to_owned();
        if self.url_method {
            path = self.url_outbound(&path, options, metadata);
        }
        if self.session_method {
            self.session_outbound(options, metadata);
        }
        if !self.url_method && !self.session_method {
            options.remove("language");
        }
        path
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;

    fn setup() -> (LanguageList, NegotiationConfig) {
        let mut c = BTreeMap::new();
        for (id, label) in [("en", "English"), ("de", "German"), ("pl", "Polish")] {
            let mut a = PhpArray::new();
            a.insert("id", Value::str(id));
            a.insert("label", Value::str(label));
            c.insert(format!("language.entity.{id}"), a);
        }
        let mut n = PhpArray::new();
        let mut url = PhpArray::new();
        url.insert("source", Value::str("path_prefix"));
        let mut p = PhpArray::new();
        p.insert("en", Value::str(""));
        p.insert("de", Value::str("de"));
        p.insert("pl", Value::str("pl"));
        url.insert("prefixes", Value::Array(p));
        n.insert("url", Value::Array(url));
        c.insert("language.negotiation".into(), n);
        (
            LanguageList::from_config(&c),
            NegotiationConfig::from_config(&c),
        )
    }

    #[test]
    fn inbound_strips_known_prefixes() {
        let (l, c) = setup();
        assert_eq!(process_inbound(b"/de/node/1", &l, &c), b"/node/1");
        assert_eq!(process_inbound(b"/de", &l, &c), b"/");
        assert_eq!(process_inbound(b"/fr/node/1", &l, &c), b"/fr/node/1");
        assert_eq!(process_inbound(b"/node/1", &l, &c), b"/node/1");
    }

    #[test]
    fn outbound_prefix_and_language_option() {
        let (l, c) = setup();
        let out = LanguageOutbound {
            url_language: "de".into(),
            languages: l.configurable().map(|x| x.id.clone()).collect(),
            config: c,
            url_method: true,
            session_method: false,
            multilingual: true,
            request_host: "example.com".into(),
            scheme: "http".into(),
            port: 80,
            session_query: None,
        };
        assert_eq!(out.path_prefix(), "de/");
        let mut o = PhpArray::new();
        o.insert("language", Value::str("en"));
        o.insert("prefix", Value::str(""));
        let mut m = GeneratedUrl::default();
        out.process_outbound("/node/1", &mut o, &mut m);
        assert_eq!(rupal_page::context::php_text(o.get("prefix").unwrap()), "");
        assert!(m.cache_contexts.is_empty());

        // `EntityBase::toUrl()` passes the entity's `Language` object (the
        // umami term links lost their prefix when it read as text).
        let mut o = PhpArray::new();
        let mut props = PhpArray::new();
        props.insert(
            rupal_php_compat::ArrayKey::Str(b"\0*\0id".to_vec()),
            Value::str("pl"),
        );
        o.insert(
            "language",
            Value::Object(rupal_php_compat::PhpObject {
                class: rupal_php_compat::ClassName::new("Drupal\\Core\\Language\\Language"),
                props,
            }),
        );
        let mut m = GeneratedUrl::default();
        out.process_outbound("/node/1", &mut o, &mut m);
        assert_eq!(
            rupal_page::context::php_text(o.get("prefix").unwrap()),
            "pl/"
        );
    }
}
