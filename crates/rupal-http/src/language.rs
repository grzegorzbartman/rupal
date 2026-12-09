//! The request's languages: the language module's
//! negotiation hook before routing (`LanguageRequestSubscriber`, priority
//! 255) and its config overrides (`LanguageConfigFactoryOverride`).
//!
//! Without the language module the request is monolingual
//! ([`PageLanguage::default`]).

use std::collections::BTreeMap;
use std::sync::Arc;

use rupal_page::language::{
    LanguageNegotiation, LanguageNegotiationArgs, NegotiatedLanguages, NegotiationRequest,
};
use rupal_php_compat::{PhpArray, Value};
use rupal_routing::MatchRequest;
use rupal_session::{AccountInterface, UserSession};

use crate::HttpSite;

/// The request facts that negotiation reads.
pub(crate) struct LanguageRequest<'a> {
    /// The path info (not decoded).
    pub path: &'a str,
    /// `getHost()`.
    pub host: &'a str,
    /// The port of the `Host` header (80 when none).
    pub port: u16,
    /// The query pairs.
    pub query: &'a [(String, String)],
    /// `Accept-Language`.
    pub accept_language: Option<&'a str>,
}

/// The `language.*` config objects and `system.site` (default collection).
async fn language_config(site: &HttpSite) -> Result<BTreeMap<String, PhpArray>, String> {
    let storage = rupal_config::DatabaseStorage::cached(&site.conn);
    let mut names = storage
        .list_all_prefixes("", &["language."])
        .await
        .map_err(|e| e.to_string())?;
    names.push("system.site".into());
    let mut out = BTreeMap::new();
    for (name, data) in storage
        .read_multiple("", &names)
        .await
        .map_err(|e| e.to_string())?
    {
        if let Value::Array(a) = data {
            out.insert(name, a);
        }
    }
    Ok(out)
}

/// `LanguageRequestSubscriber::onKernelRequestLanguage()`: `None` when the
/// language module is not enabled (or an error stops negotiation: the
/// request is then monolingual).
pub(crate) async fn negotiate(
    site: &HttpSite,
    request: &LanguageRequest<'_>,
    account: &UserSession,
) -> Option<NegotiatedLanguages> {
    if !site.module_enabled("language") {
        return None;
    }
    let config = language_config(site).await.ok()?;
    let (preferred, preferred_admin) = if account.id() > 0 {
        preferred_langcodes(site, account.id()).await
    } else {
        (String::new(), String::new())
    };
    let admin_pages = if account.id() > 0 {
        crate::pipeline::account_has_permission(site, account, "access administration pages").await
    } else {
        false
    };
    let decoded = rupal_component::php::urldecode(request.path.as_bytes());
    let router = site.routes.router();
    let is_admin_path = |path: &[u8]| -> bool {
        let Ok(path) = std::str::from_utf8(path) else {
            return false;
        };
        router
            .match_request(&MatchRequest::get(path))
            .ok()
            .and_then(|m| {
                router
                    .provider()
                    .route_by_name(m.route_name.as_str())
                    .map(|e| e.route.is_admin_route())
            })
            .unwrap_or(false)
    };
    let mut args = LanguageNegotiationArgs {
        config: &config,
        request: NegotiationRequest {
            path_info: &decoded,
            host: request.host,
            scheme: "http",
            port: request.port,
            query: request.query,
            accept_language: request.accept_language,
            authenticated: account.id() > 0,
            preferred_langcode: &preferred,
            preferred_admin_langcode: &preferred_admin,
            access_administration_pages: admin_pages,
            session_language: None,
            is_admin_path: &is_admin_path,
        },
        result: None,
    };
    let snapshot = rupal_kernel::RequestContext::with(|c| Arc::clone(&c.snapshot))?;
    snapshot
        .hooks()
        .invoke_all::<LanguageNegotiation>(&mut args);
    args.result
}

/// `getPreferredLangcode(FALSE)` and `getPreferredAdminLangcode(FALSE)`.
async fn preferred_langcodes(site: &HttpSite, uid: u64) -> (String, String) {
    let uid = i64::try_from(uid).unwrap_or(i64::MAX);
    let mut out = Vec::new();
    for column in ["preferred_langcode", "preferred_admin_langcode"] {
        let sql = format!(
            "SELECT [{column}] FROM {{users_field_data}} WHERE [uid] = :uid AND [default_langcode] = 1"
        );
        let value = site
            .conn
            .fetch_field(&sql, &rupal_database::args![":uid" => uid])
            .await
            .ok()
            .flatten()
            .and_then(|v| v.to_php_string())
            .unwrap_or_default();
        out.push(value);
    }
    let admin = out.pop().unwrap_or_default();
    let preferred = out.pop().unwrap_or_default();
    (preferred, admin)
}

/// `LanguageConfigFactoryOverride::loadOverrides()` merged into the loaded
/// objects (`NestedArray::mergeDeepArray([$data, $override], TRUE)`): the
/// `language.<langcode>` collection of the interface language.
pub(crate) async fn apply_overrides(
    site: &HttpSite,
    objects: &mut BTreeMap<String, PhpArray>,
    langcode: &str,
) -> Result<(), String> {
    let storage = rupal_config::DatabaseStorage::cached(&site.conn);
    let collection = rupal_config::LanguageConfigOverride::collection(langcode);
    let names: Vec<String> = objects.keys().cloned().collect();
    for (name, data) in storage
        .read_multiple(&collection, &names)
        .await
        .map_err(|e| e.to_string())?
    {
        if let (Value::Array(o), Some(base)) = (data, objects.get_mut(&name)) {
            *base = rupal_component::nested_array::merge_deep_array(&[base.clone(), o], true);
        }
    }
    Ok(())
}
