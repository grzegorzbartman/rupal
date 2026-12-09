//! Cache context values of one request (`cache_context.*` services of core,
//! system, node and user), for the dynamic page cache's variation cache.
//!
//! The render cache uses PHP's cache IDs, so the
//! values of the contexts that render cache items vary by are PHP's strings:
//! `route` (route name + SHA-256 of `serialize()` of the raw parameters),
//! `user.permissions` (`PermissionsHashGenerator::generate()`),
//! `user.roles:<role>` (`true`/`false`), `route.name.is_layout_builder_ui`,
//! `layout_builder_is_active:<entity type>`, `url.site`, `timezone`,
//! `theme`, `languages`, `user`. The others only need to be equal for two
//! requests that render the same output (the dynamic page cache rows are
//! Rupal-only); `session` is a SHA-256 of the ID.

use std::sync::Arc;

use rupal_cache::{CacheContext, CacheContextsManager, CacheableMetadata};
use rupal_php_compat::{PhpArray, Value};
use sha2::{Digest, Sha256};

/// The request facts that the cache contexts read.
#[derive(Debug, Clone, Default)]
pub struct RequestContextFacts {
    /// The route name (`route.name`).
    pub route_name: String,
    /// The raw route parameters as text pairs (`route`).
    pub route_parameters: Vec<(String, String)>,
    /// The request format (`request_format`, `html`).
    pub format: String,
    /// The scheme and host with port (`url.site`: `http://example.com`).
    pub scheme_and_http_host: String,
    /// The host without port (`url.host`... kept for completeness).
    pub host: String,
    /// The path info (`url.path`).
    pub path: String,
    /// The query string pairs (`url.query_args`).
    pub query: Vec<(String, String)>,
    /// `url.path.is_front`.
    pub is_front: bool,
    /// The user ID (`user`).
    pub uid: u64,
    /// The roles (`user.roles`).
    pub roles: Vec<String>,
    /// `PermissionsHashGenerator::generate()` of the account
    /// (`user.permissions`; `rupal_page::permissions_hash()`).
    pub permissions_hash: String,
    /// The entity types whose routed entity's `full` display allows layout
    /// overrides (`layout_builder_is_active:<type>` is `1` for them).
    pub layout_builder_overridable: Vec<String>,
    /// The theme (`theme`).
    pub theme: String,
    /// The language (`languages`).
    pub langcode: String,
    /// The current language of each language type (`languages:<type>`:
    /// `language_url` => `es`); a type that is not listed has
    /// [`Self::langcode`].
    pub language_types: Vec<(String, String)>,
    /// The time zone (`timezone`).
    pub timezone: String,
    /// The active workspace (`workspace`; `None`: Live).
    pub workspace: Option<String>,
    /// The session ID, if a session exists (`session`, `session.exists`).
    pub session_id: Option<String>,
    /// `SessionConfiguration::hasSession()`: the request has the session
    /// cookie, whether or not a session of that ID exists
    /// (`session.exists`).
    pub has_session_cookie: bool,
    /// The request cookies (`cookies:<name>`).
    pub cookies: Vec<(String, String)>,
    /// The request headers, lower-case names (`headers:<name>`).
    pub headers: Vec<(String, String)>,
    /// The client IP (`ip`).
    pub client_ip: String,
    /// The protocol version (`protocol_version`, `HTTP/1.1`).
    pub protocol_version: String,
}

/// The context IDs that [`manager`] registers.
pub const CONTEXT_IDS: [&str; 29] = [
    "cookies",
    "headers",
    "ip",
    "languages",
    "layout_builder_is_active",
    "protocol_version",
    "request_format",
    "route",
    "route.menu_active_trails",
    "route.name",
    "route.name.is_layout_builder_ui",
    "session",
    "session.exists",
    "theme",
    "timezone",
    "url",
    "url.host",
    "url.path",
    "url.path.is_front",
    "url.path.parent",
    "url.query_args",
    "url.query_args.pagers",
    "url.site",
    "user",
    "user.is_super_user",
    "user.node_grants",
    "user.permissions",
    "user.roles",
    "workspace",
];

#[derive(Debug)]
struct RequestCacheContext {
    id: &'static str,
    facts: Arc<RequestContextFacts>,
}

fn sha(text: &str) -> String {
    let digest = Sha256::digest(text.as_bytes());
    digest.iter().map(|b| format!("{b:02x}")).collect()
}

fn lookup<'a>(pairs: &'a [(String, String)], name: &str) -> Option<&'a str> {
    pairs
        .iter()
        .find(|(k, _)| k == name)
        .map(|(_, v)| v.as_str())
}

impl RequestCacheContext {
    fn query_string(&self) -> String {
        let mut pairs: Vec<String> = self
            .facts
            .query
            .iter()
            .map(|(k, v)| format!("{k}={v}"))
            .collect();
        pairs.sort();
        pairs.join("&")
    }

    /// `RouteCacheContext::getContext()`: the route name and
    /// `hash('sha256', serialize($route_match->getRawParameters()->all()))`.
    fn route(&self) -> String {
        let mut params = PhpArray::new();
        for (k, v) in &self.facts.route_parameters {
            params.insert(k.as_str(), Value::str(v));
        }
        let serialized = rupal_php_compat::serialize(&Value::Array(params));
        let digest = Sha256::digest(&serialized);
        let hex: String = digest.iter().map(|b| format!("{b:02x}")).collect();
        format!("{}{hex}", self.facts.route_name)
    }
}

impl CacheContext for RequestCacheContext {
    fn context(&self, parameter: Option<&str>) -> String {
        let f = &self.facts;
        match self.id {
            "cookies" => parameter
                .and_then(|p| lookup(&f.cookies, p))
                .unwrap_or_default()
                .to_owned(),
            "headers" => match parameter {
                Some(p) => lookup(&f.headers, &p.to_ascii_lowercase())
                    .unwrap_or_default()
                    .to_owned(),
                None => sha(&format!("{:?}", f.headers)),
            },
            "ip" => f.client_ip.clone(),
            "languages" => parameter
                .and_then(|p| lookup(&f.language_types, p))
                .unwrap_or(f.langcode.as_str())
                .to_owned(),
            // LayoutBuilderIsActiveCacheContext.
            "layout_builder_is_active" => {
                let overridable =
                    parameter.is_some_and(|t| f.layout_builder_overridable.iter().any(|x| x == t));
                if overridable { "1" } else { "0" }.to_owned()
            }
            "protocol_version" => f.protocol_version.clone(),
            "request_format" => f.format.clone(),
            // The active trail is a function of the route match (and of
            // the menu tree, whose changes invalidate config:system.menu.*).
            "route" | "route.menu_active_trails" => self.route(),
            "route.name" => f.route_name.clone(),
            // LayoutBuilderUiCacheContext.
            "route.name.is_layout_builder_ui" => if f.route_name.starts_with("layout_builder.") {
                "is_layout_builder_ui.0"
            } else {
                "is_layout_builder_ui.1"
            }
            .to_owned(),
            "session" => f.session_id.as_deref().map(sha).unwrap_or_default(),
            // SessionExistsCacheContext: cookie presence, like big_pipe's
            // `hasSession()` (a cookie that names no session is "1": the
            // page carries big_pipe's <noscript> refresh).
            "session.exists" => if f.has_session_cookie { "1" } else { "0" }.to_owned(),
            "theme" => f.theme.clone(),
            "timezone" => f.timezone.clone(),
            "url" => format!(
                "{}{}?{}",
                f.scheme_and_http_host,
                f.path,
                self.query_string()
            ),
            "url.host" => f.host.clone(),
            "url.path" => f.path.clone(),
            "url.path.is_front" => if f.is_front {
                "is_front.1"
            } else {
                "is_front.0"
            }
            .to_owned(),
            "url.path.parent" => {
                let p = f.path.trim_matches('/');
                p.rsplit_once('/')
                    .map(|(a, _)| a.to_owned())
                    .unwrap_or_default()
            }
            "url.query_args" => match parameter {
                Some(p) => lookup(&f.query, p).unwrap_or_default().to_owned(),
                None => self.query_string(),
            },
            "url.query_args.pagers" => {
                format!("pager.{}", lookup(&f.query, "page").unwrap_or_default())
            }
            "url.site" => f.scheme_and_http_host.clone(),
            "user" => f.uid.to_string(),
            "user.is_super_user" => if f.uid == 1 { "1" } else { "0" }.to_owned(),
            // No module implements hook_node_grants(): NodeAccessGrantsCacheContext.
            "user.node_grants" => format!("all:{}", parameter.unwrap_or("view")),
            "user.permissions" => f.permissions_hash.clone(),
            "user.roles" => match parameter {
                Some(role) => if f.roles.iter().any(|r| r == role) {
                    "true"
                } else {
                    "false"
                }
                .to_owned(),
                None => f.roles.join(","),
            },
            // WorkspaceCacheContext: the active workspace or `live`.
            "workspace" => f.workspace.clone().unwrap_or_else(|| "live".into()),
            _ => String::new(),
        }
    }

    fn cacheable_metadata(&self, _parameter: Option<&str>) -> CacheableMetadata {
        // UserRolesCacheContext: the roles of an authenticated user change
        // with the user entity.
        if self.id == "user.roles" && self.facts.uid != 0 {
            let mut m = CacheableMetadata::new();
            m.add_tags(&[format!("user:{}", self.facts.uid)]);
            return m;
        }
        CacheableMetadata::new()
    }
}

/// A `CacheContextsManager` with the contexts of [`CONTEXT_IDS`] for one
/// request. A context that Rupal does not know fails
/// `validate_tokens()`: callers must treat that as "do not cache".
pub fn manager(facts: RequestContextFacts) -> CacheContextsManager {
    let facts = Arc::new(facts);
    let mut m = CacheContextsManager::new();
    for id in CONTEXT_IDS {
        m.register(
            id,
            Arc::new(RequestCacheContext {
                id,
                facts: Arc::clone(&facts),
            }),
        );
    }
    m
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(v: &[&str]) -> Vec<String> {
        v.iter().map(|x| (*x).to_owned()).collect()
    }

    #[test]
    fn keys_vary_by_request() {
        let facts = RequestContextFacts {
            route_name: "entity.node.canonical".into(),
            route_parameters: vec![("node".into(), "1".into())],
            format: "html".into(),
            roles: s(&["anonymous"]),
            ..Default::default()
        };
        let a = manager(facts.clone());
        let b = manager(RequestContextFacts {
            route_parameters: vec![("node".into(), "2".into())],
            ..facts.clone()
        });
        let tokens = s(&["route", "request_format", "user.roles:anonymous"]);
        let ka = a.convert_tokens_to_keys(&tokens).unwrap().keys;
        let kb = b.convert_tokens_to_keys(&tokens).unwrap().keys;
        assert_ne!(ka, kb);
        assert!(ka.contains(&"[request_format]=html".to_owned()));
        assert!(ka.contains(&"[user.roles:anonymous]=true".to_owned()));
        assert!(a.validate_tokens(&s(&["no.such.context"])).is_err());
    }

    /// Context keys of PHP's `cache_render` rows for `/node/1` on the
    /// reference site.
    #[test]
    fn values_are_php_strings() {
        let m = manager(RequestContextFacts {
            route_name: "entity.node.canonical".into(),
            route_parameters: vec![("node".into(), "1".into())],
            roles: s(&["anonymous"]),
            permissions_hash: "is-admin".into(),
            ..Default::default()
        });
        let tokens = s(&[
            "route",
            "user.roles:authenticated",
            "route.name.is_layout_builder_ui",
            "layout_builder_is_active:node",
            "user.permissions",
        ]);
        assert_eq!(
            m.convert_tokens_to_keys(&tokens).unwrap().keys,
            s(&[
                "[layout_builder_is_active:node]=0",
                "[route]=entity.node.canonical02d270e527ee2db38f14edbd305a4fea048b224ab212dd8a734fefc49e4a04ab",
                // route.name.is_layout_builder_ui: optimized away by route.
                "[user.permissions]=is-admin",
                "[user.roles:authenticated]=false",
            ])
        );
        assert_eq!(
            m.convert_tokens_to_keys(&s(&["route.name.is_layout_builder_ui"]))
                .unwrap()
                .keys,
            s(&["[route.name.is_layout_builder_ui]=is_layout_builder_ui.1"])
        );
    }
}
