//! Rupal port of the Drupal core module `language` (`docs/guides/modules/language.md`).
//!
//! - [`language`]: `ConfigurableLanguage` config entities as runtime
//!   languages (`getLanguages()`, `getDefaultLanguage()`, `isMultilingual()`).
//! - [`negotiation`]: `language.types`, `language.negotiation`, the
//!   negotiation methods and `LanguageNegotiator::initializeType()`.
//! - [`path`]: `PathProcessorLanguage` (inbound prefix removal, outbound
//!   prefix or domain, session query).
//! - [`switcher`]: the `language_block` block plugin and
//!   `getLanguageSwitchLinks()`.
//! - [`content_settings`]: `ContentLanguageSettingsForm` (the content
//!   language settings page).
//! - [`negotiate`]: the [`LanguageNegotiation`] hook that rupal-http calls
//!   before routing (`LanguageRequestSubscriber`).

rupal_hook::module!("language");

pub mod add;
pub mod admin;
pub mod content_settings;
pub mod delete;
pub mod help;
pub mod hook_theme;
pub mod language;
pub mod negotiation;
pub mod negotiation_configure;
pub mod negotiation_forms;
pub mod negotiation_url_browser;
pub mod path;
pub mod switcher;

use std::sync::Arc;

use rupal_page::language::{
    LanguageNegotiation, LanguageNegotiationArgs, NegotiatedLanguages, PageLanguage, TYPE_CONTENT,
    TYPE_INTERFACE, TYPE_URL,
};
use rupal_routing::OutboundProcessors;

use crate::language::LanguageList;
use crate::negotiation::{
    LanguageTypes, METHOD_SESSION, METHOD_URL, NegotiationConfig, Negotiator,
};
use crate::path::LanguageOutbound;

/// `LanguageRequestSubscriber::onKernelRequestLanguage()` and
/// `PathProcessorLanguage::processInbound()`.
#[rupal_hook::hook(LanguageNegotiation)]
pub fn negotiate(args: &mut LanguageNegotiationArgs<'_>) {
    args.result = Some(negotiate_request(args));
}

/// The negotiation of one request.
pub fn negotiate_request(args: &LanguageNegotiationArgs<'_>) -> NegotiatedLanguages {
    let languages = LanguageList::from_config(args.config);
    let config = NegotiationConfig::from_config(args.config);
    let types = LanguageTypes::from_config(args.config);
    let request = &args.request;
    let negotiated = Negotiator {
        languages: &languages,
        config: &config,
        types: &types,
    }
    .negotiate(request);
    let default = languages.default_language();
    let of = |t: &str| {
        negotiated
            .language(t)
            .cloned()
            .unwrap_or_else(|| default.clone())
    };
    let interface = of(TYPE_INTERFACE);
    let url = of(TYPE_URL);
    let enabled = |method: &str| {
        types
            .enabled
            .values()
            .any(|m| m.iter().any(|(id, _)| id == method))
    };
    let session_method = enabled(METHOD_SESSION);
    let session_query = (session_method && !request.authenticated)
        .then(|| {
            let param = &config.session_parameter;
            request
                .query
                .iter()
                .find(|(k, _)| k == param)
                .filter(|(_, v)| languages.configurable_language(v).is_some())
                .map(|(k, v)| (k.clone(), v.clone()))
        })
        .flatten();
    let outbound = LanguageOutbound {
        url_language: url.id.clone(),
        languages: languages.configurable().map(|l| l.id.clone()).collect(),
        config: config.clone(),
        url_method: enabled(METHOD_URL),
        session_method,
        multilingual: languages.is_multilingual(),
        request_host: request.host.to_owned(),
        scheme: request.scheme.to_owned(),
        port: request.port,
        session_query,
    };
    let page = PageLanguage {
        interface: interface.id.clone(),
        direction: interface.direction.clone(),
        content: of(TYPE_CONTENT).id,
        url: url.id.clone(),
        path_prefix: outbound.path_prefix(),
        multilingual: languages.is_multilingual(),
        outbound: OutboundProcessors(vec![Arc::new(outbound)]),
    };
    NegotiatedLanguages {
        page,
        inbound: Arc::new(path::LanguageInbound {
            languages: languages.clone(),
            config: config.clone(),
        }),
        page_cache_kill: negotiated.page_cache_kill,
    }
}

// Config schema and default config of the module.
mod config_schema;
rupal_config::default_config!("language", include_str!("../default_config/language.yml"));

// Update registrations of the module.
mod updates;

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use rupal_page::language::NegotiationRequest;
    use rupal_php_compat::{PhpArray, Value};

    use super::*;

    fn config() -> BTreeMap<String, PhpArray> {
        let mut c = BTreeMap::new();
        for (id, label) in [("en", "English"), ("de", "German"), ("pl", "Polish")] {
            let mut a = PhpArray::new();
            a.insert("id", Value::str(id));
            a.insert("label", Value::str(label));
            a.insert("direction", Value::str("ltr"));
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
        let mut s = PhpArray::new();
        s.insert("parameter", Value::str("language"));
        n.insert("session", Value::Array(s));
        n.insert("selected_langcode", Value::str("site_default"));
        c.insert("language.negotiation".into(), n);
        let mut t = PhpArray::new();
        let list = |items: &[&str]| {
            let mut a = PhpArray::new();
            for i in items {
                a.push(Value::str(i));
            }
            Value::Array(a)
        };
        t.insert(
            "all",
            list(&["language_interface", "language_content", "language_url"]),
        );
        t.insert("configurable", list(&["language_interface"]));
        let mut neg = PhpArray::new();
        let enabled = |m: &[(&str, i64)]| {
            let mut e = PhpArray::new();
            for (k, w) in m {
                e.insert(*k, Value::Int(*w));
            }
            let mut x = PhpArray::new();
            x.insert("enabled", Value::Array(e));
            Value::Array(x)
        };
        neg.insert("language_content", enabled(&[("language-interface", 0)]));
        neg.insert(
            "language_url",
            enabled(&[("language-url", 0), ("language-url-fallback", 1)]),
        );
        neg.insert("language_interface", enabled(&[("language-url", 0)]));
        t.insert("negotiation", Value::Array(neg));
        c.insert("language.types".into(), t);
        c
    }

    fn run(path: &[u8]) -> NegotiatedLanguages {
        let c = config();
        let admin = |_: &[u8]| false;
        let args = LanguageNegotiationArgs {
            config: &c,
            request: NegotiationRequest {
                path_info: path,
                host: "lang-scratch",
                scheme: "http",
                port: 80,
                query: &[],
                accept_language: None,
                authenticated: false,
                preferred_langcode: "",
                preferred_admin_langcode: "",
                access_administration_pages: false,
                session_language: None,
                is_admin_path: &admin,
            },
            result: None,
        };
        negotiate_request(&args)
    }

    #[test]
    fn url_prefix_negotiation() {
        let r = run(b"/de/node/1");
        assert_eq!(r.page.interface, "de");
        assert_eq!(r.page.content, "de");
        assert_eq!(r.page.url, "de");
        assert_eq!(r.page.path_prefix, "de/");
        assert_eq!(
            r.inbound.process_inbound(b"/de/node/1".to_vec()),
            b"/node/1"
        );
        let r = run(b"/node/1");
        assert_eq!(r.page.interface, "en");
        assert_eq!(r.page.url, "en");
        assert_eq!(r.page.path_prefix, "");
        let r = run(b"/pl");
        assert_eq!(r.page.interface, "pl");
        assert_eq!(r.inbound.process_inbound(b"/pl".to_vec()), b"/");
    }
}

/// `LanguageHooks::help()` (`help.page.language` and
/// the other routes of `help::route()`.
#[rupal_hook::hook(rupal_page::help::Help)]
pub fn help(args: &mut rupal_page::help::HelpArgs<'_>) -> rupal_page::help::HelpOutput {
    if let Some(text) = help::route(&*args, args.route_name) {
        return Ok(Some(text));
    }
    Ok(match args.route_name {
        "help.page.language" => Some(help::page(&*args)),
        "entity.block.edit_form" => {
            let plugin = args
                .ctx
                .config
                .get(&format!("block.block.{}", args.raw("block")))
                .and_then(|b| {
                    b.get("plugin")
                        .and_then(rupal_php_compat::Value::as_str)
                        .map(str::to_owned)
                });
            (plugin.as_deref() == Some("language_block:language_interface"))
                .then(help::language_block)
        }
        "block.admin_add" => (args.raw("plugin_id") == "language_block:language_interface")
            .then(help::language_block),
        "language.add" => Some(format!(
            "<p>{}</p>",
            rupal_page::help::t(
                "Add a language to be supported by your site. If your desired language is not available, pick <em>Custom language...</em> at the end and provide a language code and other details manually.",
                &[],
            )
        )),
        "language.negotiation" => Some(format!(
            "<p>{}</p>",
            rupal_page::help::t(
                "Define how to decide which language is used to display page elements (primarily text provided by modules, such as field labels and help text). This decision is made by evaluating a series of detection methods for languages; the first detection method that gets a result will determine which language is used for that type of text. Be aware that some language detection methods are unreliable under certain conditions, such as browser detection when page-caching is enabled and a user is not currently logged in. Define the order of evaluation of language detection methods on this page. The default language can be changed in the <a href=\":admin-change-language\">list of languages</a>.",
                &[(
                    ":admin-change-language",
                    rupal_php_compat::Value::str(&args.url("/admin/config/regional/language")),
                )],
            )
        )),
        "entity.configurable_language.collection" => {
            use rupal_page::help::t;
            let detection = rupal_php_compat::Value::str(
                &args.url("/admin/config/regional/language/detection"),
            );
            Some(format!(
                "<p>{}</p><p>{}</p>",
                t(
                    "Reorder the configured languages to set their order in the language switcher block and, when editing content, in the list of selectable languages. This ordering does not impact <a href=\":detection\">detection and selection</a>.",
                    &[(":detection", detection.clone())],
                ),
                t(
                    "The site default language can also be set. It is not recommended to change the default language on a working site. <a href=\":language-detection\">Configure the Selected language</a> setting on the detection and selection page to change the fallback language for language selection.",
                    &[(":language-detection", detection)],
                )
            ))
        }
        _ => None,
    })
}
