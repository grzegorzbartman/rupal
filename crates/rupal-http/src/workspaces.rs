//! `WorkspaceManager::getActiveWorkspace()` of a request: the negotiators of the workspaces module in priority order,
//! `QueryParameterWorkspaceNegotiator` (100: `?workspace=<id>&token=<8
//! chars>`, persisted in the session unless `persist=0`) then
//! `SessionWorkspaceNegotiator` (50: the session's `active_workspace_id`),
//! both for authenticated users only. A negotiated workspace that does not
//! exist or that the user may not view falls through to the next
//! negotiator; none: Live.

use rupal_entity::workspace_storage::{self, Workspace};
use rupal_entity::workspaces::ActiveWorkspace;
use rupal_session::{AccountInterface, Session, UserSession};

use crate::HttpSite;

/// The session key of `SessionWorkspaceNegotiator`.
pub(crate) const SESSION_KEY: &str = "active_workspace_id";

async fn viewable(
    site: &HttpSite,
    account: &UserSession,
    id: &str,
) -> Result<Option<Workspace>, String> {
    let Some(ws) = workspace_storage::load(&site.conn, id)
        .await
        .map_err(|e| e.to_string())?
    else {
        return Ok(None);
    };
    let permissions = crate::pipeline::account_permissions(site, account).await?;
    let has = |p: &str| permissions.is_admin || permissions.names.iter().any(|n| n == p);
    let uid = i64::try_from(account.id()).unwrap_or(0);
    Ok(workspace_storage::check_access(&ws, "view", uid, &has)
        .unwrap_or(false)
        .then_some(ws))
}

/// The active workspace of the request; `None`: Live.
///
/// # Errors
///
/// A database error.
pub(crate) async fn negotiate(
    site: &HttpSite,
    session: Option<&Session>,
    account: &UserSession,
    query: &[(String, String)],
) -> Result<Option<ActiveWorkspace>, String> {
    if account.id() == 0 {
        return Ok(None);
    }
    let get = |k: &str| query.iter().find(|(n, _)| n == k).map(|(_, v)| v.as_str());
    if let (Some(id), Some(token)) = (get("workspace"), get("token")) {
        // `(bool) $request->query->get('persist', TRUE)`.
        let persist = get("persist").is_none_or(|p| !p.is_empty() && p != "0");
        let valid = workspace_storage::query_token(id, &site.settings.hash_salt) == token;
        if valid && let Some(ws) = viewable(site, account, id).await? {
            if persist && let Some(s) = session {
                s.set(SESSION_KEY, serde_json::Value::String(ws.id.clone()));
            }
            return Ok(Some(ws.active()));
        }
    }
    let Some(session) = session else {
        return Ok(None);
    };
    let Some(serde_json::Value::String(id)) = session.get(SESSION_KEY) else {
        return Ok(None);
    };
    Ok(viewable(site, account, &id).await?.map(|ws| ws.active()))
}

/// `WorkspaceAccessControlHandler::checkAccess()` for the `workspace` route
/// parameter: `None` without one.
///
/// # Errors
///
/// A database error.
pub(crate) async fn workspace_access(
    site: &HttpSite,
    operation: &str,
    raw: &rupal_php_compat::PhpArray,
    account: &UserSession,
    permissions: &crate::access::Permissions,
) -> Result<Option<crate::access::AccessResult>, String> {
    let Some(id) = raw.get("workspace").map(crate::access::php_text) else {
        return Ok(None);
    };
    let Some(ws) = workspace_storage::load(&site.conn, &id)
        .await
        .map_err(|e| e.to_string())?
    else {
        return Ok(None);
    };
    let uid = i64::try_from(account.id()).unwrap_or(0);
    Ok(Some(
        match workspace_storage::check_access(&ws, operation, uid, &|p| permissions.has(p)) {
            Ok(allowed) => crate::access::AccessResult::allowed_if(allowed),
            Err(_) => crate::access::AccessResult::Forbidden,
        },
    ))
}

/// workspaces' `EntityAccess::entityAccess()` / `entityCreateAccess()`:
/// neutral outside a workspace and for entity types that cannot belong to
/// one; in a workspace, allowed for its owner with `bypass entity access own
/// workspace`. `None` (not ported): `delete` in a workspace
/// (`isEntityDeletable()`).
pub(crate) fn entity_access_hook(
    entity_type: &str,
    operation: &str,
    account: &UserSession,
    permissions: &crate::access::Permissions,
) -> Option<crate::access::AccessResult> {
    let neutral = Some(crate::access::AccessResult::Neutral);
    let Some(active) = rupal_entity::workspaces::active() else {
        return neutral;
    };
    if !rupal_entity::entity_type::entity_type(entity_type)
        .is_some_and(rupal_entity::workspaces::is_entity_type_supported)
    {
        return neutral;
    }
    if operation == "delete" {
        return None;
    }
    let uid = i64::try_from(account.id()).unwrap_or(0);
    Some(crate::access::AccessResult::allowed_if(
        active.owner == uid && permissions.has("bypass entity access own workspace"),
    ))
}

/// The `_custom_access` callable of `entity.workspace.activate_form`.
pub(crate) const ACTIVATE_ACCESS: &str =
    "Drupal\\workspaces_ui\\Form\\WorkspaceActivateForm::checkAccess";

/// `WorkspaceActivateForm::checkAccess()`: allowed unless the workspace is
/// the active one.
pub(crate) fn activate_access(raw: &rupal_php_compat::PhpArray) -> crate::access::AccessResult {
    let id = raw
        .get("workspace")
        .map(crate::access::php_text)
        .unwrap_or_default();
    crate::access::AccessResult::allowed_if(
        rupal_entity::workspaces::active_id().is_none_or(|a| a != id),
    )
}

/// `WorkspacesMenuTreeStorage`: the menu
/// tree storage over `rows`; in a workspace, with the plugin definitions of
/// the `menu_link_content` revisions that the workspace tracks
/// (`loadLinks()`). The path validator of their `internal:` URIs is the
/// site's router, like the deriver's.
pub(crate) async fn menu_tree_storage(
    site: &HttpSite,
    rows: Vec<rupal_menu::links::MenuTreeRow>,
) -> Result<rupal_menu::MenuTreeStorage, String> {
    let storage = rupal_menu::MenuTreeStorage::new(rows);
    let Some(ws) = rupal_entity::workspaces::active() else {
        return Ok(storage);
    };
    let revisions: Vec<i64> = rupal_entity::workspaces::tracked_entities(&site.conn, &ws.id)
        .await
        .map_err(|e| e.to_string())?
        .into_iter()
        .filter(|(t, _, _)| t == "menu_link_content")
        .map(|(_, rev, _)| rev)
        .collect();
    if revisions.is_empty() {
        return Ok(storage);
    }
    let router = site.routes.router();
    let match_path = |path: &str| {
        router
            .match_request(&rupal_routing::MatchRequest::get(path))
            .ok()
            .map(|m| (m.route_name.as_str().to_owned(), m.raw_variables()))
    };
    let definitions =
        rupal_menu::content::revision_definitions(&site.conn, &revisions, &match_path)
            .await
            .map_err(|e| e.to_string())?;
    Ok(storage.with_workspace_definitions(definitions))
}
