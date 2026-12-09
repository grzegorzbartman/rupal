//! The access checks of content_translation's routes: `ContentTranslationOverviewAccess`
//! (`_access_content_translation_overview`) and
//! `ContentTranslationManageAccessCheck` (`_access_content_translation_manage`)
//! for nodes. Other entity types: not computed (`None`, the check then
//! falls back to the neutral answer without a translate permission).

use rupal_access::Permissions;
use rupal_php_compat::PhpArray;
use rupal_session::UserSession;

use crate::HttpSite;
use crate::access::{AccessResult, php_text};

/// The pseudo operation under which the precomputed entity access list of a
/// page keeps the overview access (the "Translate" tab).
pub(crate) const OVERVIEW: &str = "content_translation:overview";

/// `content_translation_translate_access()` / `ContentTranslationManager::access()`.
fn translate_access(
    info: &rupal_entity::translation::TranslationInfo,
    permissions: &Permissions,
    view: bool,
    update: bool,
) -> bool {
    view && info.is_translatable()
        && (permissions.has("create content translations")
            || permissions.has("update content translations")
            || permissions.has("delete content translations")
            || (permissions.has("translate editable entities") && update))
}

/// The entity type's translate permission: `translate <bundle> <type>` for
/// the types of [`BUNDLE_GRANULARITY`], else `translate <type>`.
fn translate_permission(entity_type: &str, bundle: &str) -> String {
    if BUNDLE_GRANULARITY.contains(&entity_type) {
        format!("translate {bundle} {entity_type}")
    } else {
        format!("translate {entity_type}")
    }
}

/// `ContentTranslationHandler::getTranslationAccess($entity, $op)`.
fn translation_access(
    entity_type: &str,
    info: &rupal_entity::translation::TranslationInfo,
    permissions: &Permissions,
    op: &str,
    update: bool,
) -> bool {
    let translate = permissions.has("translate any entity")
        || permissions.has(&translate_permission(entity_type, &info.bundle));
    (translate && permissions.has(&format!("{op} content translations")))
        || (permissions.has("translate editable entities") && update)
}

async fn node_op(site: &HttpSite, nid: &str, op: &str, account: &UserSession) -> bool {
    let mut params = PhpArray::new();
    params.insert("node", rupal_php_compat::Value::str(nid));
    matches!(
        crate::pipeline::node_access_for(site, op, &params, account).await,
        Ok(Some(AccessResult::Allowed))
    )
}

/// The result of the route's content translation requirement, for a node
/// route (`entity_type_id` default `node`); `None` when not computed.
pub(crate) async fn access(
    site: &HttpSite,
    route: &rupal_routing::Route,
    raw: &PhpArray,
    account: &UserSession,
    permissions: &Permissions,
    content_langcode: &str,
) -> Option<AccessResult> {
    let overview = route.requirement("_access_content_translation_overview");
    let manage = route.requirement("_access_content_translation_manage");
    if overview.is_none() && manage.is_none() {
        return None;
    }
    let entity_type = route
        .default("entity_type_id")
        .and_then(rupal_php_compat::Value::as_str)
        .or(overview)?;
    if entity_type != "node" {
        let id = raw.get(entity_type).map(php_text)?;
        return match overview {
            Some(_) => overview_other(site, entity_type, &id, account, permissions).await,
            // The ported translation forms.
            None if matches!(entity_type, "taxonomy_term" | "block_content" | "media") => {
                let facts = manage_facts_other(site, entity_type, &id, account).await?;
                Some(manage_access(
                    &facts,
                    manage.unwrap_or_default(),
                    raw,
                    content_langcode,
                    permissions,
                ))
            }
            None => None,
        };
    }
    let nid = raw.get("node").map(php_text)?;
    let t = rupal_entity::entity_type::entity_type("node")?;
    let info = rupal_entity::translation::translation_info(&site.conn, t, nid.parse().ok()?)
        .await
        .ok()
        .flatten()?;
    if overview.is_some() {
        return Some(overview_access(site, &nid, &info, account, permissions).await);
    }
    let facts = ManageFacts {
        nid: nid.clone(),
        entity_type: "node".into(),
        update: node_op(site, &nid, "update", account).await,
        delete: node_op(site, &nid, "delete", account).await,
        info,
    };
    Some(manage_access(
        &facts,
        manage.unwrap_or_default(),
        raw,
        content_langcode,
        permissions,
    ))
}

/// What `ContentTranslationManageAccessCheck` reads about a node, loaded
/// once (the route check and the links of a page: breadcrumb, tabs).
#[derive(Debug, Clone)]
pub(crate) struct ManageFacts {
    /// The translation facts of the node.
    pub info: rupal_entity::translation::TranslationInfo,
    /// The entity ID.
    pub nid: String,
    /// The entity type ID.
    pub entity_type: String,
    /// `$entity->access('update')`.
    pub update: bool,
    /// `$entity->access('delete')`.
    pub delete: bool,
}

/// Loads the [`ManageFacts`] of a node (`None`: content_translation off or
/// no node).
pub(crate) async fn manage_facts(
    site: &HttpSite,
    nid: &str,
    account: &UserSession,
) -> Option<ManageFacts> {
    if !site.module_enabled("content_translation") {
        return None;
    }
    let t = rupal_entity::entity_type::entity_type("node")?;
    let info = rupal_entity::translation::translation_info(&site.conn, t, nid.parse().ok()?)
        .await
        .ok()
        .flatten()?;
    Some(ManageFacts {
        nid: nid.to_owned(),
        entity_type: "node".into(),
        update: node_op(site, nid, "update", account).await,
        delete: node_op(site, nid, "delete", account).await,
        info,
    })
}

/// The [`ManageFacts`] of an entity of another type than node, with its
/// access handler's `update` and `delete` answers.
async fn manage_facts_other(
    site: &HttpSite,
    entity_type: &str,
    id: &str,
    account: &UserSession,
) -> Option<ManageFacts> {
    let t = rupal_entity::entity_type::entity_type(entity_type)?;
    let info = rupal_entity::translation::translation_info(&site.conn, t, id.parse().ok()?)
        .await
        .ok()
        .flatten()?;
    let mut raw = PhpArray::new();
    raw.insert(entity_type, rupal_php_compat::Value::str(id));
    let allowed = |op: &'static str| {
        let raw = raw.clone();
        async move {
            matches!(
                crate::pipeline::content_entity_access_for(site, entity_type, op, &raw, account)
                    .await,
                Ok(Some(AccessResult::Allowed))
            )
        }
    };
    let update = allowed("update").await;
    let delete = allowed("delete").await;
    Some(ManageFacts {
        info,
        nid: id.to_owned(),
        entity_type: entity_type.to_owned(),
        update,
        delete,
    })
}

/// `ContentTranslationManageAccessCheck::access()` for `create`, `update`
/// or `delete` with the route's `source`/`target`/`language` parameters
/// (missing: the original language as source, the content language as
/// target and language).
pub(crate) fn manage_access(
    facts: &ManageFacts,
    operation: &str,
    raw: &PhpArray,
    content_langcode: &str,
    permissions: &Permissions,
) -> AccessResult {
    let info = &facts.info;
    let param = |k: &str| raw.get(k).map(php_text).filter(|v| !v.is_empty());
    let language = param("language").unwrap_or_else(|| content_langcode.to_owned());
    if matches!(operation, "update" | "delete") {
        if language == info.default_langcode {
            return AccessResult::Forbidden;
        }
        // Editors use the entity's own edit and delete forms.
        let own = if operation == "update" {
            facts.update
        } else {
            facts.delete
        };
        if own {
            return AccessResult::Forbidden;
        }
    }
    if permissions.has("translate any entity") {
        return AccessResult::Allowed;
    }
    let update = facts.update;
    match operation {
        "create" => {
            let source = param("source").unwrap_or_else(|| info.default_langcode.clone());
            let target = param("target").unwrap_or_else(|| content_langcode.to_owned());
            let new = source != target
                && info.languages.contains(&source)
                && info.languages.contains(&target)
                && !info.langcodes.contains(&target);
            AccessResult::allowed_if(
                new && translation_access(&facts.entity_type, info, permissions, "create", update),
            )
        }
        // checkAccess(): the translation exists and the translation access.
        op => AccessResult::allowed_if(
            info.langcodes.contains(&language)
                && info.is_translatable()
                && translation_access(&facts.entity_type, info, permissions, op, update),
        ),
    }
}

/// `ContentTranslationOverviewAccess::access()`.
pub(crate) async fn overview_access(
    site: &HttpSite,
    nid: &str,
    info: &rupal_entity::translation::TranslationInfo,
    account: &UserSession,
    permissions: &Permissions,
) -> AccessResult {
    if !info.is_translatable() {
        return AccessResult::Neutral;
    }
    let view = node_op(site, nid, "view", account).await;
    let update = node_op(site, nid, "update", account).await;
    if translate_access(info, permissions, view, update)
        || permissions.has("translate any entity")
        || permissions.has(&format!("translate {} node", info.bundle))
    {
        AccessResult::Allowed
    } else {
        AccessResult::Neutral
    }
}

/// The entity types whose `permission_granularity` is `bundle` (the
/// per-entity translate permission `translate <bundle> <entity type>`);
/// the others use `translate <entity type>`.
const BUNDLE_GRANULARITY: [&str; 3] = ["node", "media", "taxonomy_term"];

/// `ContentTranslationOverviewAccess::access()` for an entity of another
/// type than node: the neutral answer ("no opinion") of an entity that is
/// not translatable (`ContentEntityBase::isTranslatable()`: translation not
/// enabled for its bundle, a locked language, one language only); for a
/// translatable one `ContentTranslationManager::access()` (view access and
/// a translation permission, or `translate editable entities` with update
/// access), then `translate any entity`, then the entity type's (or
/// bundle's) translate permission. `None` for an unknown entity or an
/// entity type without a ported access handler.
pub(crate) async fn overview_other(
    site: &HttpSite,
    entity_type: &str,
    id: &str,
    account: &UserSession,
    permissions: &Permissions,
) -> Option<AccessResult> {
    let t = rupal_entity::entity_type::entity_type(entity_type)?;
    let info = rupal_entity::translation::translation_info(&site.conn, t, id.parse().ok()?)
        .await
        .ok()
        .flatten()?;
    if !info.is_translatable() {
        return Some(AccessResult::Neutral);
    }
    let mut raw = PhpArray::new();
    raw.insert(entity_type, rupal_php_compat::Value::str(id));
    let op = |op: &'static str| {
        let raw = raw.clone();
        async move {
            crate::pipeline::content_entity_access_for(site, entity_type, op, &raw, account)
                .await
                .ok()
                .flatten()
        }
    };
    let view = op("view").await? == AccessResult::Allowed;
    let update = if permissions.has("translate editable entities") {
        op("update").await? == AccessResult::Allowed
    } else {
        false
    };
    let permission = translate_permission(entity_type, &info.bundle);
    Some(AccessResult::allowed_if(
        translate_access(&info, permissions, view, update)
            || permissions.has("translate any entity")
            || permissions.has(&permission),
    ))
}

/// The overview access of the content entities of a page's parameters
/// other than node (the "Translate" tab of their local tasks), as entries
/// of the page's entity access list.
pub(crate) async fn overview_others_for_page(
    site: &HttpSite,
    raw: &PhpArray,
    account: &UserSession,
    permissions: &Permissions,
) -> Vec<(String, String, String, AccessResult)> {
    let mut out = Vec::new();
    if !site.module_enabled("content_translation") {
        return out;
    }
    for (key, value) in raw.iter() {
        let key = String::from_utf8_lossy(&key.to_php_string()).into_owned();
        if key == "node" || rupal_entity::entity_type::entity_type(&key).is_none() {
            continue;
        }
        let id = php_text(value);
        if let Some(r) = overview_other(site, &key, &id, account, permissions).await {
            out.push((key, id, OVERVIEW.to_owned(), r));
        }
    }
    out
}

pub(crate) async fn overview_for_page(
    site: &HttpSite,
    nid: &str,
    account: &UserSession,
    permissions: &Permissions,
) -> Option<AccessResult> {
    if !site.module_enabled("content_translation") {
        return None;
    }
    let t = rupal_entity::entity_type::entity_type("node")?;
    let info = rupal_entity::translation::translation_info(&site.conn, t, nid.parse().ok()?)
        .await
        .ok()
        .flatten()?;
    Some(overview_access(site, nid, &info, account, permissions).await)
}
