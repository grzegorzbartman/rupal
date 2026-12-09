//! Language negotiation: `LanguageNegotiator::initializeType()`, the
//! negotiation method plugins and `ConfigurableLanguageManager::
//! getCurrentLanguage()`.
//!
//! The methods are pure functions of the request facts
//! ([`NegotiationRequest`]) and the `language.*` config: URL (path prefix or
//! domain), URL fallback, session, user, user admin, browser, selected,
//! interface (UI) and content entity.

use std::collections::BTreeMap;

use rupal_page::language::{NegotiationRequest, TYPE_CONTENT, TYPE_INTERFACE, TYPE_URL};
use rupal_php_compat::{PhpArray, Value};

use crate::language::{Language, LanguageList};

/// `LanguageNegotiationUrl::METHOD_ID`.
pub const METHOD_URL: &str = "language-url";
/// `LanguageNegotiationUrlFallback::METHOD_ID`.
pub const METHOD_URL_FALLBACK: &str = "language-url-fallback";
/// `LanguageNegotiationSession::METHOD_ID`.
pub const METHOD_SESSION: &str = "language-session";
/// `LanguageNegotiationUser::METHOD_ID`.
pub const METHOD_USER: &str = "language-user";
/// `LanguageNegotiationUserAdmin::METHOD_ID`.
pub const METHOD_USER_ADMIN: &str = "language-user-admin";
/// `LanguageNegotiationBrowser::METHOD_ID`.
pub const METHOD_BROWSER: &str = "language-browser";
/// `LanguageNegotiationSelected::METHOD_ID`.
pub const METHOD_SELECTED: &str = "language-selected";
/// `LanguageNegotiationUI::METHOD_ID`.
pub const METHOD_INTERFACE: &str = "language-interface";
/// `LanguageNegotiationContentEntity::METHOD_ID`.
pub const METHOD_CONTENT_ENTITY: &str = "language-content-entity";
/// `LanguageNegotiator::METHOD_ID` (the default language).
pub const METHOD_DEFAULT: &str = "language-default";

/// `url.source` of `language.negotiation`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UrlSource {
    /// `path_prefix`.
    PathPrefix,
    /// `domain`.
    Domain,
}

/// `language.negotiation` (plus `language.mappings`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NegotiationConfig {
    /// `session.parameter`.
    pub session_parameter: String,
    /// `url.source`.
    pub url_source: UrlSource,
    /// `url.prefixes`, by langcode.
    pub prefixes: BTreeMap<String, String>,
    /// `url.domains`, by langcode.
    pub domains: BTreeMap<String, String>,
    /// `selected_langcode` (`site_default` or a langcode).
    pub selected_langcode: String,
    /// `language.mappings:map` (browser langcode => site langcode), in
    /// config order.
    pub mappings: Vec<(String, String)>,
}

/// `language.types`: the enabled methods per language type, in config order.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LanguageTypes {
    /// `all`.
    pub all: Vec<String>,
    /// `configurable`.
    pub configurable: Vec<String>,
    /// `negotiation.<type>.enabled`: `(method, weight)` in config order.
    pub enabled: BTreeMap<String, Vec<(String, i64)>>,
}

fn text(v: Option<&Value>) -> String {
    v.map(rupal_page::context::php_text).unwrap_or_default()
}

fn string_map(v: Option<&Value>) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    if let Some(Value::Array(a)) = v {
        for (k, v) in a.iter() {
            out.insert(
                String::from_utf8_lossy(&k.to_php_string()).into_owned(),
                rupal_page::context::php_text(v),
            );
        }
    }
    out
}

impl NegotiationConfig {
    /// From the config objects (`language.negotiation`, `language.mappings`).
    pub fn from_config(config: &BTreeMap<String, PhpArray>) -> Self {
        let empty = PhpArray::new();
        let n = config.get("language.negotiation").unwrap_or(&empty);
        let url = match n.get("url") {
            Some(Value::Array(u)) => u.clone(),
            _ => PhpArray::new(),
        };
        let session = match n.get("session") {
            Some(Value::Array(s)) => s.clone(),
            _ => PhpArray::new(),
        };
        let mut mappings = Vec::new();
        if let Some(Value::Array(map)) = config.get("language.mappings").and_then(|m| m.get("map"))
        {
            for (k, v) in map.iter() {
                mappings.push((
                    String::from_utf8_lossy(&k.to_php_string()).into_owned(),
                    rupal_page::context::php_text(v),
                ));
            }
        }
        Self {
            session_parameter: text(session.get("parameter")),
            url_source: if text(url.get("source")) == "domain" {
                UrlSource::Domain
            } else {
                UrlSource::PathPrefix
            },
            prefixes: string_map(url.get("prefixes")),
            domains: string_map(url.get("domains")),
            selected_langcode: text(n.get("selected_langcode")),
            mappings,
        }
    }
}

impl LanguageTypes {
    /// From `language.types`.
    pub fn from_config(config: &BTreeMap<String, PhpArray>) -> Self {
        let empty = PhpArray::new();
        let t = config.get("language.types").unwrap_or(&empty);
        let list = |k: &str| -> Vec<String> {
            match t.get(k) {
                Some(Value::Array(a)) => a
                    .iter()
                    .map(|(_, v)| rupal_page::context::php_text(v))
                    .collect(),
                _ => Vec::new(),
            }
        };
        let mut enabled = BTreeMap::new();
        if let Some(Value::Array(n)) = t.get("negotiation") {
            for (ty, data) in n.iter() {
                let Value::Array(data) = data else { continue };
                let mut methods = Vec::new();
                if let Some(Value::Array(e)) = data.get("enabled") {
                    for (m, w) in e.iter() {
                        let weight = match w {
                            Value::Int(i) => *i,
                            other => rupal_page::context::php_text(other).parse().unwrap_or(0),
                        };
                        methods.push((
                            String::from_utf8_lossy(&m.to_php_string()).into_owned(),
                            weight,
                        ));
                    }
                }
                enabled.insert(
                    String::from_utf8_lossy(&ty.to_php_string()).into_owned(),
                    methods,
                );
            }
        }
        Self {
            all: list("all"),
            configurable: list("configurable"),
            enabled,
        }
    }

    /// `getLanguageTypes()`: the configurable types.
    pub fn configurable(&self) -> &[String] {
        &self.configurable
    }
}

/// The `types` of a method definition (`None`: every type).
fn method_types(method: &str) -> Option<&'static [&'static str]> {
    match method {
        METHOD_URL => Some(&[TYPE_INTERFACE, TYPE_CONTENT, TYPE_URL]),
        METHOD_URL_FALLBACK => Some(&[TYPE_URL]),
        METHOD_INTERFACE | METHOD_CONTENT_ENTITY => Some(&[TYPE_CONTENT]),
        _ => None,
    }
}

/// The definition weight of a method (`#[LanguageNegotiation(weight: ..)]`).
pub fn method_weight(method: &str) -> i64 {
    match method {
        METHOD_USER_ADMIN => -10,
        METHOD_CONTENT_ENTITY => -9,
        METHOD_URL => -8,
        METHOD_SESSION => -6,
        METHOD_USER => -4,
        METHOD_BROWSER => -2,
        METHOD_URL_FALLBACK => 8,
        METHOD_INTERFACE => 9,
        METHOD_SELECTED => 12,
        _ => 0,
    }
}

/// The negotiated languages of a request (`negotiatedLanguages` and
/// `negotiatedMethods` of the language manager).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Negotiated {
    /// Per type: the language and the method that found it.
    pub types: BTreeMap<String, (Language, String)>,
    /// The browser method ran (`page_cache_kill_switch->trigger()`).
    pub page_cache_kill: bool,
}

impl Negotiated {
    /// `getCurrentLanguage($type)`.
    pub fn language(&self, language_type: &str) -> Option<&Language> {
        self.types.get(language_type).map(|(l, _)| l)
    }
}

/// `LanguageNegotiator` for one request.
#[derive(Debug)]
pub struct Negotiator<'a> {
    /// The languages.
    pub languages: &'a LanguageList,
    /// `language.negotiation`.
    pub config: &'a NegotiationConfig,
    /// `language.types`.
    pub types: &'a LanguageTypes,
}

impl Negotiator<'_> {
    /// Negotiates every type of `language.types:all` (and the three core
    /// types), as `getCurrentLanguage()` does lazily: the interface first,
    /// because the UI method of the content type reads it.
    pub fn negotiate(&self, request: &NegotiationRequest<'_>) -> Negotiated {
        let mut out = Negotiated {
            types: BTreeMap::new(),
            page_cache_kill: false,
        };
        let default = self.languages.default_language();
        if !self.languages.is_multilingual() {
            for t in [TYPE_INTERFACE, TYPE_CONTENT, TYPE_URL] {
                out.types
                    .insert(t.to_owned(), (default.clone(), METHOD_DEFAULT.to_owned()));
            }
            return out;
        }
        // negotiatedLanguages per method: shared by the types.
        let mut cache: BTreeMap<String, Option<Language>> = BTreeMap::new();
        let mut order: Vec<String> =
            vec![TYPE_INTERFACE.into(), TYPE_CONTENT.into(), TYPE_URL.into()];
        for t in &self.types.all {
            if !order.contains(t) {
                order.push(t.clone());
            }
        }
        for t in order {
            let result = self.initialize_type(&t, request, &mut cache, &out);
            out.types.insert(t, result);
        }
        out.page_cache_kill = cache.contains_key(METHOD_BROWSER);
        out
    }

    /// `LanguageNegotiator::initializeType()`.
    fn initialize_type(
        &self,
        language_type: &str,
        request: &NegotiationRequest<'_>,
        cache: &mut BTreeMap<String, Option<Language>>,
        done: &Negotiated,
    ) -> (Language, String) {
        let methods = self
            .types
            .enabled
            .get(language_type)
            .cloned()
            .unwrap_or_default();
        for (method, _) in methods {
            if !cache.contains_key(&method) {
                let langcode =
                    if method_types(&method).is_none_or(|types| types.contains(&language_type)) {
                        self.langcode(&method, request, done)
                    } else {
                        None
                    };
                // negotiateLanguage(): only languages of getLanguages().
                let language =
                    langcode.and_then(|l| self.languages.configurable_language(&l).cloned());
                cache.insert(method.clone(), language);
            }
            if let Some(Some(language)) = cache.get(&method) {
                return (language.clone(), method);
            }
        }
        (self.languages.default_language(), METHOD_DEFAULT.to_owned())
    }

    /// `getLangcode($request)` of a method.
    fn langcode(
        &self,
        method: &str,
        request: &NegotiationRequest<'_>,
        done: &Negotiated,
    ) -> Option<String> {
        match method {
            METHOD_URL => url_langcode(self.languages, self.config, request),
            METHOD_URL_FALLBACK => {
                let default = self.languages.default_id();
                let conveys = match self.config.url_source {
                    UrlSource::PathPrefix => self.config.prefixes.get(default),
                    UrlSource::Domain => self.config.domains.get(default),
                }
                .is_some_and(|v| !v.is_empty() && v != "0");
                if conveys {
                    // The current interface language.
                    done.language(TYPE_INTERFACE)
                        .map(|l| l.id.clone())
                        .or_else(|| Some(default.to_owned()))
                } else {
                    Some(default.to_owned())
                }
            }
            METHOD_SESSION => {
                let param = &self.config.session_parameter;
                if param.is_empty() {
                    return None;
                }
                if let Some((_, v)) = request.query.iter().find(|(k, _)| k == param) {
                    return Some(v.clone());
                }
                request.session_language.map(str::to_owned)
            }
            METHOD_USER => (request.authenticated && !request.preferred_langcode.is_empty())
                .then(|| request.preferred_langcode.to_owned()),
            METHOD_USER_ADMIN => (request.authenticated
                && request.access_administration_pages
                && !request.preferred_admin_langcode.is_empty()
                && (request.is_admin_path)(request.path_info))
            .then(|| request.preferred_admin_langcode.to_owned()),
            METHOD_BROWSER => {
                let header = request.accept_language.filter(|h| !h.is_empty())?;
                let langcodes: Vec<&str> = self
                    .languages
                    .configurable()
                    .map(|l| l.id.as_str())
                    .collect();
                best_matching_langcode(header, &langcodes, &self.config.mappings)
            }
            METHOD_SELECTED => {
                let selected = &self.config.selected_langcode;
                if selected == "site_default" || selected.is_empty() {
                    Some(self.languages.default_id().to_owned())
                } else {
                    Some(selected.clone())
                }
            }
            METHOD_INTERFACE => done.language(TYPE_INTERFACE).map(|l| l.id.clone()),
            METHOD_CONTENT_ENTITY => request
                .query
                .iter()
                .find(|(k, _)| k == "language_content_entity")
                .map(|(_, v)| v.clone()),
            _ => None,
        }
    }
}

/// `LanguageNegotiationUrl::getLangcode()`.
pub fn url_langcode(
    languages: &LanguageList,
    config: &NegotiationConfig,
    request: &NegotiationRequest<'_>,
) -> Option<String> {
    match config.url_source {
        UrlSource::PathPrefix => {
            let path = String::from_utf8_lossy(request.path_info);
            let prefix = path.trim_matches('/').split('/').next().unwrap_or_default();
            languages
                .configurable()
                .find(|l| config.prefixes.get(&l.id).is_some_and(|p| p == prefix))
                .map(|l| l.id.clone())
        }
        UrlSource::Domain => languages
            .configurable()
            .find(|l| {
                config
                    .domains
                    .get(&l.id)
                    .filter(|d| !d.is_empty())
                    .is_some_and(|d| domain_host(d) == request.host)
            })
            .map(|l| l.id.clone()),
    }
}

/// `parse_url('http://' . str_replace(['http://', 'https://'], '', $domain), PHP_URL_HOST)`.
pub fn domain_host(domain: &str) -> String {
    let url = format!(
        "http://{}",
        domain.replace("http://", "").replace("https://", "")
    );
    rupal_component::php::parse_url(url.as_bytes())
        .and_then(|u| u.host)
        .map(|h| String::from_utf8_lossy(&h).into_owned())
        .unwrap_or_default()
}

/// `UserAgent::getBestMatchingLangcode()`.
pub fn best_matching_langcode(
    header: &str,
    langcodes: &[&str],
    mappings: &[(String, String)],
) -> Option<String> {
    // Parse "xx-yy;q=0.5, *" pairs (the PHP regex
    // `(?<=[, ]|^)([a-zA-Z-]+|\*)(?:;q=([0-9.]+))?(?:$|\s*,\s*)`).
    let mut ua: Vec<(String, f64)> = Vec::new();
    let set = |ua: &mut Vec<(String, f64)>, k: String, q: f64| {
        if let Some(slot) = ua.iter_mut().find(|(x, _)| *x == k) {
            slot.1 = slot.1.max(q);
        } else {
            ua.push((k, q));
        }
    };
    for part in header.trim().split(',') {
        let part = part.trim();
        let (tag, q) = match part.split_once(";q=") {
            Some((t, q)) => (t, q.trim()),
            None => (part, ""),
        };
        let valid = tag == "*"
            || (!tag.is_empty() && tag.bytes().all(|b| b.is_ascii_alphabetic() || b == b'-'));
        if !valid || (!q.is_empty() && !q.bytes().all(|b| b.is_ascii_digit() || b == b'.')) {
            continue;
        }
        let mut langcode = tag.to_ascii_lowercase();
        for (from, to) in mappings {
            if langcode == *from {
                langcode = to.to_ascii_lowercase();
            }
        }
        let qvalue = if q.is_empty() {
            1.0
        } else {
            q.parse::<f64>().unwrap_or(0.0)
        };
        // (int) ($qvalue * 1000)
        #[allow(clippy::cast_possible_truncation)]
        let v = (qvalue * 1000.0).trunc();
        set(&mut ua, langcode, v);
    }
    // asort(): by value, stable.
    ua.sort_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal));
    let snapshot = ua.clone();
    for (langcode, q) in snapshot {
        let generic = if langcode.len() > 7
            && (langcode.starts_with("zh-hant") || langcode.starts_with("zh-hans"))
        {
            langcode[..7].to_owned()
        } else {
            langcode
                .split('-')
                .find(|s| !s.is_empty())
                .unwrap_or_default()
                .to_owned()
        };
        if !generic.is_empty() && !ua.iter().any(|(k, _)| *k == generic) {
            ua.push((generic, q - 0.1));
        }
    }
    let get = |k: &str| ua.iter().find(|(x, _)| x == k).map(|(_, q)| *q);
    let mut best: Option<String> = None;
    let mut max = 0.0;
    for code in langcodes {
        let lower = code.to_ascii_lowercase();
        let mut q = get("*").unwrap_or(0.0);
        let mut prefix = lower.as_str();
        loop {
            if let Some(v) = get(prefix) {
                q = v;
                break;
            }
            match prefix.rfind('-') {
                Some(i) if i > 0 => prefix = &prefix[..i],
                _ => break,
            }
        }
        if q > max {
            best = Some((*code).to_owned());
            max = q;
        }
    }
    best
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn browser_matching() {
        let codes = ["en", "de", "pt-pt", "zh-hans"];
        assert_eq!(
            best_matching_langcode("de-DE,de;q=0.9,en;q=0.8", &codes, &[]).as_deref(),
            Some("de")
        );
        assert_eq!(
            best_matching_langcode("fr, en;q=0.1", &codes, &[]).as_deref(),
            Some("en")
        );
        let map = vec![("pt".to_owned(), "pt-pt".to_owned())];
        assert_eq!(
            best_matching_langcode("pt", &codes, &map).as_deref(),
            Some("pt-pt")
        );
        assert_eq!(best_matching_langcode("fr", &codes, &[]), None);
        assert_eq!(
            best_matching_langcode("*;q=0.5", &codes, &[]).as_deref(),
            Some("en")
        );
        assert_eq!(
            best_matching_langcode("zh-hans-cn", &codes, &[]).as_deref(),
            Some("zh-hans")
        );
    }

    #[test]
    fn domain_hosts() {
        assert_eq!(domain_host("de.example.com"), "de.example.com");
        assert_eq!(domain_host("https://de.example.com:8080"), "de.example.com");
    }
}
