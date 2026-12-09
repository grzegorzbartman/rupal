//! Block visibility conditions (`plugin.manager.condition`):
//! `request_path` (system), `user_role` (user), `response_status` (system),
//! `entity_bundle:<entity type>` (core, with the context providers of core:
//! the route contexts of node and taxonomy terms, the current user and the
//! current language; a mapping to another entity type's context evaluates
//! that entity's bundle, `language`
//! (language, the contexts of `CurrentLanguageContext`).
//! `BlockAccessControlHandler::checkAccess()` and
//! `ConditionAccessResolverTrait::resolveConditions($conditions, 'and')`.

use rupal_page::context::php_text;
use rupal_page::{PageContext, PageError};
use rupal_php_compat::{PhpArray, Value};

/// Whether all visibility conditions of a block pass.
///
/// # Errors
///
/// [`PageError::NotImplemented`] for a condition plugin that is not ported.
pub fn visible(visibility: &PhpArray, ctx: &PageContext) -> Result<bool, PageError> {
    for (id, config) in visibility.iter() {
        let id = String::from_utf8_lossy(&id.to_php_string()).into_owned();
        let Value::Array(config) = config else {
            continue;
        };
        let negate = config
            .get("negate")
            .is_some_and(|v| !rupal_render::markup::php_empty(v));
        let result = match id.as_str() {
            "request_path" => request_path(config, ctx),
            "user_role" => user_role(config, ctx),
            "response_status" => response_status(config, ctx),
            "language" => match language(config, ctx) {
                Some(r) => r,
                // No context value, or a context that is not available
                // (`ContextException`): the block is forbidden.
                None => return Ok(false),
            },
            other if other.starts_with("entity_bundle:") => {
                match entity_bundle(other, config, negate, ctx)? {
                    Some(r) => r,
                    // A required context without a value (`MissingValueContextException`):
                    // the block is forbidden whatever `negate` says.
                    None => return Ok(false),
                }
            }
            other => {
                return Err(PageError::NotImplemented(format!(
                    "block visibility condition {other}"
                )));
            }
        };
        if result == negate {
            return Ok(false);
        }
    }
    Ok(true)
}

/// A route context of an entity type (`NodeRouteContext`,
/// `TermRouteContext`): the service context ID, the route parameter names
/// (first match wins), the bundle key of the parameter object, and the add
/// route whose raw parameter is the bundle of the new entity.
struct RouteContext {
    entity_type: &'static str,
    context: &'static str,
    parameters: &'static [&'static str],
    bundle_key: &'static str,
    add_route: (&'static str, &'static str),
}

const ROUTE_CONTEXTS: &[(&str, RouteContext)] = &[
    (
        "node",
        RouteContext {
            entity_type: "node",
            context: "@node.node_route_context:node",
            parameters: &["node_revision", "node"],
            bundle_key: "type",
            add_route: ("node.add", "node_type"),
        },
    ),
    (
        "taxonomy_term",
        RouteContext {
            entity_type: "taxonomy_term",
            context: "@taxonomy_term.taxonomy_term_route_context:taxonomy_term",
            parameters: &["taxonomy_term"],
            bundle_key: "vid",
            add_route: ("entity.taxonomy_term.add_form", "taxonomy_vocabulary"),
        },
    ),
];

/// The value of a runtime context for an `entity_bundle` condition.
enum ContextValue {
    /// The context has an entity value of this bundle.
    Bundle(String),
    /// The context has a value that is not an entity (a language of
    /// `CurrentLanguageContext`): `evaluate()` fails on `bundle()` when it
    /// gets that far (PHP's 500).
    NotAnEntity(String),
    /// The context exists without a value, or the mapping names a context
    /// that the provider does not offer: the block is forbidden
    /// (`MissingValueContextException`, `ContextException`).
    Missing,
}

/// `EntityBundle::evaluate()` after `ContextRepository::getRuntimeContexts()`
/// and `ContextHandler::applyContextMapping()`: `None` when the block is forbidden for a missing
/// context or context value.
///
/// The condition's one context (named after the entity type) gets the
/// context of its mapping, whatever entity type that context holds:
/// `evaluate()` reads `bundle()` of that entity (`@user...:current_user`
/// is the `user` bundle, a term route context the vocabulary). Without a
/// mapping the context has no value.
///
/// # Errors
///
/// [`PageError::Setup`] (PHP's 500) for a condition plugin that does not
/// exist (`PluginNotFoundException`: not an entity type with bundles of an
/// enabled module), a mapping to a context provider service that does not
/// exist, or to a language context when `evaluate()` reads the bundle
/// (`bundle()` of a `Language`);
/// [`PageError::NotImplemented`] for an entity route whose parameter object
/// the page did not load.
fn entity_bundle(
    id: &str,
    config: &PhpArray,
    negate: bool,
    ctx: &PageContext,
) -> Result<Option<bool>, PageError> {
    let entity_type = id.trim_start_matches("entity_bundle:");
    // The `entity_bundle` deriver: one derivative per entity type with a
    // bundle key.
    let exists = rupal_entity::entity_type::entity_type(entity_type)
        .is_some_and(|t| t.key("bundle").is_some() && ctx.module_exists(t.provider));
    if !exists {
        return Err(PageError::Setup(format!(
            "The \"{id}\" plugin does not exist (PluginNotFoundException)."
        )));
    }
    let mapping: Vec<(String, String)> = match config.get("context_mapping") {
        Some(Value::Array(m)) => m
            .iter()
            .map(|(k, v)| {
                (
                    String::from_utf8_lossy(&k.to_php_string()).into_owned(),
                    php_text(v),
                )
            })
            .collect(),
        _ => Vec::new(),
    };
    // getRuntimeContexts(array_values($mapping)): each value names a
    // context provider service.
    let mut mapped = None;
    for (slot, context_id) in &mapping {
        let value = runtime_context(context_id, ctx)?;
        if slot == entity_type {
            mapped = Some(value);
        }
    }
    // A mapping of another slot is not satisfied (`ContextException`).
    if mapping.iter().any(|(slot, _)| slot != entity_type) {
        return Ok(None);
    }
    let value = match mapped {
        Some(ContextValue::Missing) | None => return Ok(None),
        Some(value) => value,
    };
    let bundles = match config.get("bundles") {
        Some(Value::Array(b)) => b.clone(),
        _ => PhpArray::new(),
    };
    // TRUE when no bundles are selected and the condition is not negated,
    // before `evaluate()` reads the context value.
    if bundles.is_empty() && !negate {
        return Ok(Some(true));
    }
    let bundle = match value {
        ContextValue::Bundle(b) => b,
        ContextValue::NotAnEntity(id) => {
            return Err(PageError::Setup(format!(
                "Call to undefined method Drupal\\Core\\Language\\Language::bundle() ({id})"
            )));
        }
        ContextValue::Missing => return Ok(None),
    };
    // Negated without bundles: `evaluate()` is FALSE and `execute()` TRUE.
    if bundles.is_empty() {
        return Ok(Some(false));
    }
    Ok(Some(
        bundles
            .get(bundle.as_str())
            .is_some_and(|v| !rupal_render::markup::php_empty(v)),
    ))
}

/// A context of `LazyContextRepository::getRuntimeContexts()`: the context
/// that a `@service:context` ID names.
///
/// # Errors
///
/// [`PageError::Setup`] (PHP's 500) for an ID that is not in the
/// `@{service_id}:{unqualified_context_id}` format, a service that is not
/// a context provider of an enabled module;
/// [`PageError::NotImplemented`] for an entity route whose parameter object
/// the page did not load.
fn runtime_context(context_id: &str, ctx: &PageContext) -> Result<ContextValue, PageError> {
    let Some((service, name)) = context_id.strip_prefix('@').and_then(|s| s.split_once(':')) else {
        return Err(PageError::Setup(format!(
            "You must provide the context IDs in the @{{service_id}}:{{unqualified_context_id}} format ({context_id})."
        )));
    };
    let provider = ROUTE_CONTEXTS.iter().find(|(_, rc)| {
        rc.context
            .strip_prefix('@')
            .and_then(|c| c.split_once(':'))
            .is_some_and(|(s, _)| s == service)
    });
    if let Some((entity_type, rc)) = provider
        && rupal_entity::entity_type::entity_type(entity_type)
            .is_some_and(|t| ctx.module_exists(t.provider))
    {
        // The provider offers one context, named after its entity type.
        if format!("@{service}:{name}") != rc.context {
            return Ok(ContextValue::Missing);
        }
        return Ok(match route_bundle(rc, ctx)? {
            Some(b) => ContextValue::Bundle(b),
            None => ContextValue::Missing,
        });
    }
    match service {
        // `UserCurrentContext`: the current user's entity (also the
        // anonymous user), bundle `user`.
        "user.current_user_context" => Ok(if name == "current_user" {
            ContextValue::Bundle("user".into())
        } else {
            ContextValue::Missing
        }),
        // `CurrentLanguageContext`: the configurable language types.
        "language.current_language_context" => {
            if crate::visibility::configurable_language_types(ctx)
                .iter()
                .any(|t| t == name)
                && crate::visibility::language_type_name(name).is_some()
            {
                Ok(ContextValue::NotAnEntity(context_id.to_owned()))
            } else {
                Ok(ContextValue::Missing)
            }
        }
        _ => Err(PageError::Setup(format!(
            "You have requested a non-existent service \"{service}\"."
        ))),
    }
}

/// The bundle of the entity of a route context (`NodeRouteContext`,
/// `TermRouteContext`): the route parameter object, or the bundle of the
/// new entity of the add route; `None` without a value.
///
/// # Errors
///
/// [`PageError::NotImplemented`] for an entity route whose parameter object
/// the page did not load, or an object without a bundle.
fn route_bundle(rc: &RouteContext, ctx: &PageContext) -> Result<Option<String>, PageError> {
    let not_ported = |why: &str| {
        PageError::NotImplemented(format!("block visibility context {}: {why}", rc.context))
    };
    // An exception sub-request (`system.403`, `system.404`) has no entity
    // parameter.
    if ctx.request.status != 200 {
        return Ok(None);
    }
    // The routed entity that the request loaded (the access check, the
    // title, the form): its bundle field in the request's memory cache.
    let cached = || {
        let id = ctx
            .request
            .raw_parameters
            .iter()
            .find(|(k, _)| k == rc.entity_type)
            .and_then(|(_, v)| v.parse::<i64>().ok())?;
        rupal_entity::memory_cache::field_value(rc.entity_type, id, rc.bundle_key, "target_id")
            .and_then(|v| v.to_php_string())
    };
    let bundle = if let Some(object) = rc.parameters.iter().find_map(|p| {
        ctx.request
            .parameters
            .iter()
            .find(|(k, _)| k == p)
            .map(|(_, v)| v)
    }) {
        match object {
            Value::Object(o) => o.prop(rc.bundle_key).map(php_text).or_else(cached),
            _ => cached(),
        }
    } else if ctx.request.route == rc.add_route.0 {
        ctx.request
            .raw_parameters
            .iter()
            .find(|(k, _)| k == rc.add_route.1)
            .map(|(_, v)| v.clone())
    } else if ctx
        .request
        .raw_parameters
        .iter()
        .any(|(k, _)| rc.parameters.contains(&k.as_str()))
    {
        // The route has the entity, but the page did not upcast it.
        match cached() {
            Some(b) => Some(b),
            None => return Err(not_ported("route parameter not loaded")),
        }
    } else {
        return Ok(None);
    };
    match bundle {
        Some(b) => Ok(Some(b)),
        None => Err(not_ported("parameter without a bundle")),
    }
}

/// `Language::evaluate()` after `applyContextMapping()`: `None` when the
/// `language` slot has no context (unmapped: no value; mapped to a
/// language type that is not configurable: `CurrentLanguageContext` does
/// not offer it).
fn language(config: &PhpArray, ctx: &PageContext) -> Option<bool> {
    let mapped = match config.get("context_mapping") {
        Some(Value::Array(m)) => m.get("language").map(php_text),
        _ => None,
    }?;
    let language_type = mapped.strip_prefix("@language.current_language_context:")?;
    if !crate::visibility::configurable_language_types(ctx)
        .iter()
        .any(|t| t == language_type)
        || crate::visibility::language_type_name(language_type).is_none()
    {
        return None;
    }
    let current = ctx.request.language.of_type(language_type);
    Some(match config.get("langcodes") {
        Some(Value::Array(codes)) => codes
            .get(current)
            .is_some_and(|v| !rupal_render::markup::php_empty(v)),
        _ => false,
    })
}

/// `RequestPath::evaluate()`: the alias of the current path, then the path.
fn request_path(config: &PhpArray, ctx: &PageContext) -> bool {
    let pages = config
        .get("pages")
        .map(php_text)
        .unwrap_or_default()
        .to_lowercase();
    if pages.is_empty() {
        return true;
    }
    // `path.current` of the current request: an exception sub-request has no
    // processed path and reads its path info (`/de/user/1` with the language
    // prefix).
    let path = if ctx.request.status == 200 || ctx.request.path_info.is_empty() {
        &ctx.request.path
    } else {
        &ctx.request.path_info
    };
    let path = if path == "/" {
        path.clone()
    } else {
        path.trim_end_matches('/').to_owned()
    };
    let front = ctx
        .config
        .string("system.site", &["page", "front"])
        .unwrap_or_else(|| "/".into());
    // The alias of the path in the URL language,
    // then the system path.
    let alias = ctx.request.alias_by_path(&path).to_lowercase();
    match_path(&alias, &pages, &front) || (path != alias && match_path(&path, &pages, &front))
}

/// `PathMatcher::matchPath()`: one pattern per line, `*` is any text,
/// `<front>` is the front page path.
pub fn match_path(path: &str, patterns: &str, front: &str) -> bool {
    patterns
        .split(['\r', '\n'])
        .filter(|p| !p.is_empty())
        .any(|p| {
            let p = if p == "<front>" { front } else { p };
            wildcard(path.as_bytes(), p.as_bytes())
        })
}

fn wildcard(text: &[u8], pattern: &[u8]) -> bool {
    match pattern.split_first() {
        None => text.is_empty(),
        Some((b'*', rest)) => (0..=text.len()).any(|i| wildcard(&text[i..], rest)),
        Some((c, rest)) => text.first() == Some(c) && wildcard(&text[1..], rest),
    }
}

/// `UserRole::evaluate()`: one of the roles.
fn user_role(config: &PhpArray, ctx: &PageContext) -> bool {
    let Some(Value::Array(roles)) = config.get("roles") else {
        return true;
    };
    if roles.is_empty() {
        return true;
    }
    roles
        .iter()
        .any(|(_, r)| ctx.account.roles.contains(&php_text(r)))
}

/// `ResponseStatus::evaluate()`: the status code is one of `status_codes`
/// (200 when the request has no exception).
fn response_status(config: &PhpArray, ctx: &PageContext) -> bool {
    let Some(Value::Array(codes)) = config.get("status_codes") else {
        return true;
    };
    if codes.is_empty() {
        return true;
    }
    codes
        .iter()
        .any(|(_, c)| php_text(c) == ctx.request.status.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths() {
        assert!(match_path("/user", "/user\r\n/user/*", "/"));
        assert!(match_path("/user/login", "/user\r\n/user/*", "/"));
        assert!(!match_path("/does-not-exist", "/user\r\n/user/*", "/"));
        assert!(!match_path("/users", "/user\r\n/user/*", "/"));
        assert!(match_path("/node", "<front>", "/node"));
    }

    /// umami's `umami_views_block__articles_aside_block_1` visibility.
    fn article_only(negate: bool, bundles: &[&str]) -> PhpArray {
        let mut mapping = PhpArray::new();
        mapping.insert("node", Value::str("@node.node_route_context:node"));
        let mut b = PhpArray::new();
        for x in bundles {
            b.insert(*x, Value::str(x));
        }
        let mut c = PhpArray::new();
        c.insert("id", Value::str("entity_bundle:node"));
        c.insert("negate", Value::Bool(negate));
        c.insert("context_mapping", Value::Array(mapping));
        c.insert("bundles", Value::Array(b));
        let mut v = PhpArray::new();
        v.insert("entity_bundle:node", Value::Array(c));
        v
    }

    /// A page of a site with the modules of the entity types used here.
    fn site() -> PageContext {
        PageContext {
            modules: [
                "system",
                "user",
                "node",
                "taxonomy",
                "block_content",
                "media",
            ]
            .iter()
            .map(|m| (*m).to_owned())
            .collect(),
            ..PageContext::default()
        }
    }

    fn node_page(bundle: &str) -> PageContext {
        let mut props = PhpArray::new();
        props.insert("type", Value::str(bundle));
        let node = Value::Object(rupal_php_compat::PhpObject {
            class: rupal_php_compat::ClassName::new("Drupal\\node\\Entity\\Node"),
            props,
        });
        let mut ctx = site();
        ctx.request.status = 200;
        ctx.request.route = "entity.node.canonical".into();
        ctx.request.raw_parameters = vec![("node".into(), "1".into())];
        ctx.request.parameters = vec![("node".into(), node)];
        ctx
    }

    #[test]
    fn entity_bundle_node() {
        let article = article_only(false, &["article"]);
        assert!(visible(&article, &node_page("article")).unwrap());
        assert!(!visible(&article, &node_page("recipe")).unwrap());
        // Negated: every bundle but article.
        let not_article = article_only(true, &["article"]);
        assert!(!visible(&not_article, &node_page("article")).unwrap());
        assert!(visible(&not_article, &node_page("recipe")).unwrap());
        // No bundles: always TRUE (negated too, through execute()).
        assert!(visible(&article_only(false, &[]), &node_page("page")).unwrap());
        assert!(visible(&article_only(true, &[]), &node_page("page")).unwrap());
    }

    #[test]
    fn entity_bundle_without_a_node_hides_the_block_even_negated() {
        let mut front = site();
        front.request.status = 200;
        front.request.route = "view.frontpage.page_1".into();
        assert!(!visible(&article_only(false, &["article"]), &front).unwrap());
        assert!(!visible(&article_only(true, &["article"]), &front).unwrap());
        // The 404 sub-request of a node path.
        let mut not_found = node_page("article");
        not_found.request.status = 404;
        not_found.request.route = "system.404".into();
        assert!(!visible(&article_only(false, &["article"]), &not_found).unwrap());
        // node.add: the bundle of the new node.
        let mut add = site();
        add.request.status = 200;
        add.request.route = "node.add".into();
        add.request.raw_parameters = vec![("node_type".into(), "article".into())];
        assert!(visible(&article_only(false, &["article"]), &add).unwrap());
    }

    #[test]
    fn entity_bundle_errors() {
        // A node route whose node object the page did not load: 501.
        let mut edit = site();
        edit.request.status = 200;
        edit.request.route = "entity.node.edit_form".into();
        edit.request.raw_parameters = vec![("node".into(), "1".into())];
        assert!(matches!(
            visible(&article_only(false, &["article"]), &edit),
            Err(PageError::NotImplemented(_))
        ));
        // A plugin that does not exist (PluginNotFoundException): PHP's 500,
        // also for an entity type of a module that is not enabled.
        let mut unknown = PhpArray::new();
        unknown.insert("entity_bundle:no_such_type", Value::Array(PhpArray::new()));
        assert!(matches!(
            visible(&unknown, &site()),
            Err(PageError::Setup(_))
        ));
        let mut no_media = node_page("article");
        no_media.modules.retain(|m| m != "media");
        assert!(matches!(
            visible(
                &mapped(
                    "media",
                    "@node.node_route_context:node",
                    &["article"],
                    false
                ),
                &no_media
            ),
            Err(PageError::Setup(_))
        ));
        // A service that is not a context provider, an ID in another
        // format: 500.
        for id in ["@no_such.service:node", "node"] {
            let r = visible(&mapped("node", id, &[], false), &node_page("article"));
            assert!(matches!(r, Err(PageError::Setup(_))), "{id}");
        }
        // A language context: TRUE without bundles (PHP's scratch site:
        // the block is shown), 500 when `evaluate()` calls `bundle()`.
        let lang = "@language.current_language_context:language_interface";
        assert!(visible(&mapped("node", lang, &[], false), &node_page("article")).unwrap());
        assert!(matches!(
            visible(
                &mapped("node", lang, &["article"], false),
                &node_page("article")
            ),
            Err(PageError::Setup(_))
        ));
    }

    /// An `entity_bundle:<type>` condition mapped to `context`.
    fn mapped(entity_type: &str, context: &str, bundles: &[&str], negate: bool) -> PhpArray {
        let mut mapping = PhpArray::new();
        mapping.insert(entity_type, Value::str(context));
        let mut b = PhpArray::new();
        for x in bundles {
            b.insert(*x, Value::str(x));
        }
        let id = format!("entity_bundle:{entity_type}");
        let mut c = PhpArray::new();
        c.insert("id", Value::str(&id));
        c.insert("negate", Value::Bool(negate));
        c.insert("context_mapping", Value::Array(mapping));
        c.insert("bundles", Value::Array(b));
        let mut v = PhpArray::new();
        v.insert(id.as_str(), Value::Array(c));
        v
    }

    fn term_page(vid: &str) -> PageContext {
        let mut props = PhpArray::new();
        props.insert("vid", Value::str(vid));
        let term = Value::Object(rupal_php_compat::PhpObject {
            class: rupal_php_compat::ClassName::new("Drupal\\taxonomy\\Entity\\Term"),
            props,
        });
        let mut ctx = site();
        ctx.request.status = 200;
        ctx.request.route = "entity.taxonomy_term.canonical".into();
        ctx.request.raw_parameters = vec![("taxonomy_term".into(), "1".into())];
        ctx.request.parameters = vec![("taxonomy_term".into(), term)];
        ctx
    }

    /// PHP's block presence on the scratch site: a condition mapped to another entity type's context
    /// evaluates that entity's bundle; without a mapping, or mapped to a
    /// context ID that its provider does not offer, the block is hidden.
    #[test]
    fn entity_bundle_mapped_to_other_contexts() {
        let term = "@taxonomy_term.taxonomy_term_route_context:taxonomy_term";
        let node = "@node.node_route_context:node";
        let user = "@user.current_user_context:current_user";
        let mut front = site();
        front.request.status = 200;
        front.request.route = "view.frontpage.page_1".into();
        // node_on_term: shown on a tags term only.
        let c = mapped("node", term, &["tags"], false);
        assert!(visible(&c, &term_page("tags")).unwrap());
        assert!(!visible(&c, &term_page("other")).unwrap());
        assert!(!visible(&c, &node_page("article")).unwrap());
        assert!(!visible(&c, &front).unwrap());
        // Negated: hidden on the tags term and where the context has no value.
        let c = mapped("node", term, &["tags"], true);
        assert!(!visible(&c, &term_page("tags")).unwrap());
        assert!(visible(&c, &term_page("other")).unwrap());
        assert!(!visible(&c, &front).unwrap());
        // node_on_user: the user bundle; no bundles is TRUE everywhere.
        assert!(visible(&mapped("node", user, &[], false), &front).unwrap());
        let mut not_found = site();
        not_found.request.status = 404;
        assert!(visible(&mapped("node", user, &[], false), &not_found).unwrap());
        assert!(
            !visible(
                &mapped("node", user, &["article"], false),
                &node_page("article")
            )
            .unwrap()
        );
        // term_on_node, bc_on_node: the node's bundle.
        for et in ["taxonomy_term", "block_content", "media"] {
            let c = mapped(et, node, &["article"], false);
            assert!(visible(&c, &node_page("article")).unwrap(), "{et}");
            assert!(!visible(&c, &node_page("page")).unwrap(), "{et}");
            assert!(!visible(&c, &front).unwrap(), "{et}");
        }
        // A context ID the provider does not offer, a mapping of another
        // slot, no mapping at all: hidden.
        let bad = mapped("node", "@node.node_route_context:foo", &["article"], false);
        assert!(!visible(&bad, &node_page("article")).unwrap());
        let other_slot = mapped("node", node, &["article"], false);
        let mut other_slot_c = match other_slot.get("entity_bundle:node") {
            Some(Value::Array(a)) => a.clone(),
            _ => unreachable!(),
        };
        let mut m = PhpArray::new();
        m.insert("foo", Value::str(node));
        other_slot_c.insert("context_mapping", Value::Array(m));
        let mut v = PhpArray::new();
        v.insert("entity_bundle:node", Value::Array(other_slot_c.clone()));
        assert!(!visible(&v, &node_page("article")).unwrap());
        other_slot_c.remove("context_mapping");
        let mut v = PhpArray::new();
        v.insert("entity_bundle:node", Value::Array(other_slot_c));
        assert!(!visible(&v, &node_page("article")).unwrap());
    }

    /// An entity type with bundles and no context provider: the block is
    /// hidden (no context value), negated too.
    #[test]
    fn entity_bundle_without_a_context_provider_hides_the_block() {
        for negate in [false, true] {
            let mut c = PhpArray::new();
            c.insert("id", Value::str("entity_bundle:media"));
            c.insert("negate", Value::Bool(negate));
            c.insert(
                "bundles",
                Value::Array({
                    let mut b = PhpArray::new();
                    b.insert("image", Value::str("image"));
                    b
                }),
            );
            let mut v = PhpArray::new();
            v.insert("entity_bundle:media", Value::Array(c));
            assert!(!visible(&v, &node_page("article")).unwrap());
        }
    }

    fn language_condition(langcodes: &[&str], negate: bool, mapping: Option<&str>) -> PhpArray {
        let mut c = PhpArray::new();
        c.insert("id", Value::str("language"));
        c.insert("negate", Value::Bool(negate));
        if let Some(m) = mapping {
            let mut cm = PhpArray::new();
            cm.insert("language", Value::str(m));
            c.insert("context_mapping", Value::Array(cm));
        }
        let mut codes = PhpArray::new();
        for l in langcodes {
            codes.insert(*l, Value::str(l));
        }
        c.insert("langcodes", Value::Array(codes));
        let mut v = PhpArray::new();
        v.insert("language", Value::Array(c));
        v
    }

    fn page_in(interface: &str, content: &str) -> PageContext {
        let mut ctx = site();
        ctx.request.status = 200;
        ctx.request.language.interface = interface.into();
        ctx.request.language.content = content.into();
        ctx
    }

    #[test]
    fn language_by_interface_and_content_language() {
        let interface = Some("@language.current_language_context:language_interface");
        let de = language_condition(&["de"], false, interface);
        assert!(visible(&de, &page_in("de", "en")).unwrap());
        assert!(!visible(&de, &page_in("en", "de")).unwrap());
        // Negated: every language but German.
        let not_de = language_condition(&["de"], true, interface);
        assert!(!visible(&not_de, &page_in("de", "de")).unwrap());
        assert!(visible(&not_de, &page_in("en", "en")).unwrap());
        // No mapping: no context value, the block is hidden.
        assert!(
            !visible(
                &language_condition(&["de"], false, None),
                &page_in("de", "de")
            )
            .unwrap()
        );
        // The content language: offered only when the type is configurable.
        let content = Some("@language.current_language_context:language_content");
        let de_content = language_condition(&["de"], false, content);
        assert!(!visible(&de_content, &page_in("en", "de")).unwrap());
        let mut ctx = page_in("en", "de");
        let mut types = PhpArray::new();
        types.push(Value::str("language_interface"));
        types.push(Value::str("language_content"));
        let mut lt = PhpArray::new();
        lt.insert("configurable", Value::Array(types));
        ctx.config.objects.insert("language.types".into(), lt);
        assert!(visible(&de_content, &ctx).unwrap());
        assert!(!visible(&de, &ctx).unwrap());
    }
}
