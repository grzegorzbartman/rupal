//! Workspaces in the entity layer (`docs/guides/modules/workspaces.md`): the active workspace of a request,
//! `WorkspaceInformation` (supported and ignored entity types), the
//! `workspace` revision metadata field, `WorkspaceTracker` on the
//! `workspace_association*` tables, the `EntityOperations` hooks of
//! `WorkspaceProviderBase` (preload, presave, insert, update, delete) and
//! `WorkspacePublisher::publish()`.
//!
//! The active workspace is a `tokio::task_local!` scope like the entity
//! memory cache: rupal-http negotiates it per request
//! (`SessionWorkspaceNegotiator`, `QueryParameterWorkspaceNegotiator`) and
//! runs the request in [`scope`]. Outside a scope the site is in Live.
//! [`outside`] is `WorkspaceManager::executeOutsideWorkspace()`; it also
//! gives the closure a new entity memory cache (`WorkspaceSwitchSubscriber`
//! invalidates `entity.memory_cache:<type>` of the supported types).

use std::future::Future;

use rupal_database::{Args, Connection, Value as DbValue};

use crate::base_field::BaseFieldDefinition;
use crate::entity_type::EntityTypeDefinition;
use crate::save::ContentEntity;
use crate::sql::SqlStorageError;

/// The name of the revision metadata field (`workspace` key).
pub const FIELD: &str = "workspace";

/// `workspace_association`.
pub const TABLE: &str = "workspace_association";

/// `workspace_association_revision`.
pub const REVISION_TABLE: &str = "workspace_association_revision";

/// The active workspace of a request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActiveWorkspace {
    /// The workspace ID.
    pub id: String,
    /// The label.
    pub label: String,
    /// The owner (`uid`).
    pub owner: i64,
    /// The parent workspace ID.
    pub parent: Option<String>,
}

tokio::task_local! {
    static ACTIVE: Option<ActiveWorkspace>;
}

/// Runs `fut` with `workspace` as the active workspace (`None`: Live).
pub async fn scope<F: Future>(workspace: Option<ActiveWorkspace>, fut: F) -> F::Output {
    ACTIVE.scope(workspace, fut).await
}

/// The active workspace on a template thread (`rupal_kernel::thread_scope`).
struct EnteredWorkspace(Option<ActiveWorkspace>);

impl rupal_kernel::thread_scope::Entered for EnteredWorkspace {
    fn enter(self: Box<Self>, f: &mut dyn FnMut()) {
        ACTIVE.sync_scope(self.0, f);
    }
}

inventory::submit! {
    rupal_kernel::thread_scope::Carrier {
        capture: || {
            ACTIVE.try_with(Clone::clone).ok().map(|w| {
                Box::new(EnteredWorkspace(w)) as Box<dyn rupal_kernel::thread_scope::Entered>
            })
        },
    }
}

/// `WorkspaceManager::getActiveWorkspace()`: `None` in Live and outside a
/// scope.
#[must_use]
pub fn active() -> Option<ActiveWorkspace> {
    ACTIVE.try_with(Clone::clone).ok().flatten()
}

/// The ID of the active workspace (`workspace` cache context; `None`:
/// `live`).
#[must_use]
pub fn active_id() -> Option<String> {
    active().map(|w| w.id)
}

/// `WorkspaceManager::executeOutsideWorkspace()`: `fut` runs in Live with a
/// new entity memory cache.
pub async fn outside<F: Future>(fut: F) -> F::Output {
    let cache = crate::memory_cache::EntityMemoryCache::new();
    ACTIVE.scope(None, cache.scope(fut)).await
}

/// `WorkspaceInformation::isEntityTypeSupported()`: the revisionable and
/// publishable entity types (`EntityTypeInfo::entityTypeBuild()`), except
/// `file` and the internal ones (`content_moderation_state`).
#[must_use]
pub fn is_entity_type_supported(t: &EntityTypeDefinition) -> bool {
    t.revisionable
        && t.key("published").is_some()
        && !matches!(t.id, "file" | "content_moderation_state" | "workspace")
}

/// `WorkspaceInformation::isEntityTypeIgnored()`: `file`, the internal
/// entity types and `workspace` itself (`IgnoredWorkspaceHandler`).
#[must_use]
pub fn is_entity_type_ignored(t: &EntityTypeDefinition) -> bool {
    matches!(t.id, "file" | "content_moderation_state" | "workspace")
}

/// `WorkspaceInformation::isEntitySupported()`: a supported type, and for
/// `block_content` a reusable block (`BlockContentWorkspaceHandler`).
#[must_use]
pub fn is_entity_supported(entity: &ContentEntity) -> bool {
    let t = entity.entity_type();
    if !is_entity_type_supported(t) {
        return false;
    }
    if t.id == "block_content" {
        return entity
            .get_value("reusable", "value")
            .is_none_or(|v| v.as_i64().unwrap_or(1) != 0);
    }
    true
}

/// The `workspace` revision metadata field
/// (`EntityTypeInfo::entityBaseFieldInfo()`).
#[must_use]
pub fn revision_metadata_field() -> BaseFieldDefinition {
    BaseFieldDefinition::create("entity_reference")
        .name(FIELD)
        .provider("workspaces")
        .label("Workspace")
        .description("Indicates the workspace that this revision belongs to.")
        .revisionable(true)
        .setting("target_type", rupal_php_compat::Value::str("workspace"))
        .item_constraint(
            "EntityReferenceSupportedNewEntities",
            rupal_php_compat::Value::Array(rupal_php_compat::PhpArray::new()),
        )
}

/// True if `field` is a revision metadata field of `t`: its
/// `revision_metadata_keys`, plus `workspace` of a supported type (the key
/// that `EntityTypeInfo::entityTypeAlter()` adds).
#[must_use]
pub fn is_revision_metadata_field(t: &EntityTypeDefinition, field: &str) -> bool {
    t.revision_metadata_keys.iter().any(|(_, f)| *f == field)
        || (field == FIELD && is_entity_type_supported(t))
}

/// True if the `workspaces` module is installed (`core.extension`).
///
/// # Errors
///
/// A database error.
pub async fn installed(conn: &Connection) -> Result<bool, SqlStorageError> {
    let data = conn
        .fetch_field(
            "SELECT data FROM {config} WHERE collection = '' AND name = 'core.extension'",
            &Args::new(),
        )
        .await?;
    let text = match data {
        Some(DbValue::Bytes(b)) => String::from_utf8_lossy(&b).into_owned(),
        Some(v) => v.to_php_string().unwrap_or_default(),
        None => String::new(),
    };
    Ok(text.contains("s:10:\"workspaces\";i:"))
}

fn text(v: Option<&DbValue>) -> String {
    match v {
        Some(DbValue::Bytes(b)) => String::from_utf8_lossy(b).into_owned(),
        Some(v) => v.to_php_string().unwrap_or_default(),
        None => String::new(),
    }
}

/// `(id, parent)` of every workspace.
async fn workspace_parents(
    conn: &Connection,
) -> Result<Vec<(String, Option<String>)>, SqlStorageError> {
    let rows = conn
        .fetch_all("SELECT id, parent FROM {workspace}", &Args::new())
        .await?;
    Ok(rows
        .iter()
        .map(|r| {
            let parent = text(r.get("parent"));
            (text(r.get("id")), (!parent.is_empty()).then_some(parent))
        })
        .collect())
}

/// `WorkspaceRepository::getDescendantsAndSelf()`.
///
/// # Errors
///
/// A database error.
pub async fn descendants_and_self(
    conn: &Connection,
    workspace: &str,
) -> Result<Vec<String>, SqlStorageError> {
    let all = workspace_parents(conn).await?;
    let mut out = vec![workspace.to_owned()];
    let mut i = 0;
    while i < out.len() {
        let current = out[i].clone();
        for (id, parent) in &all {
            if parent.as_deref() == Some(current.as_str()) && !out.contains(id) {
                out.push(id.clone());
            }
        }
        i += 1;
    }
    Ok(out)
}

/// `AliasRepository::getBaseQuery()` and, in a workspace,
/// `WorkspacesAliasRepository::getBaseQuery()`: the published aliases as `base_table`. In a workspace
/// `base_table` is the `path_alias_revision` row of the workspace's revision
/// (`COALESCE()` of the tracked revision and Live's), joined to `path_alias`
/// (`original_base_table`).
#[must_use]
pub fn path_alias_base_query(
    driver: rupal_database::Driver,
    workspace: Option<&str>,
) -> rupal_database::Select {
    let Some(ws) = workspace else {
        let mut query = rupal_database::Select::new(driver, "path_alias", Some("base_table"));
        query.condition("base_table.status", DbValue::Int(1), "=");
        return query;
    };
    let mut query = rupal_database::Select::new(driver, "path_alias", Some("original_base_table"));
    let wa = query.left_join(
        TABLE,
        None,
        "[%alias].[target_entity_type_id] = 'path_alias' AND [%alias].[target_entity_id] = [original_base_table].[id] AND [%alias].[workspace] = :active_workspace_id",
        rupal_database::args![":active_workspace_id" => ws],
    );
    query.inner_join(
        "path_alias_revision",
        Some("base_table"),
        &format!(
            "[%alias].[revision_id] = COALESCE([{wa}].[target_entity_revision_id], [original_base_table].[revision_id])"
        ),
        Args::new(),
    );
    query.condition("base_table.status", DbValue::Int(1), "=");
    query
}

/// [`path_alias_base_query`] of the active workspace (Live outside a
/// workspace).
#[must_use]
pub fn active_path_alias_base_query(driver: rupal_database::Driver) -> rupal_database::Select {
    path_alias_base_query(driver, active_id().as_deref())
}

/// The `ON` condition of workspaces' `LEFT JOIN workspace_association` for
/// the base table alias of an entity type (`QueryTrait::prepare()`,
/// `Tables::addWorkspaceTrackerJoin()`): PHP writes the entity type and
/// workspace IDs into the SQL text.
#[must_use]
pub fn association_join(
    t: &EntityTypeDefinition,
    base_table_alias: &str,
    workspace: &str,
) -> String {
    format!(
        "[%alias].[target_entity_type_id] = '{}' AND [%alias].[{}] = [{base_table_alias}].[{}] AND [%alias].[workspace] = '{workspace}'",
        t.id,
        id_field(t),
        t.key("id").unwrap_or("id")
    )
}

fn id_field(t: &EntityTypeDefinition) -> &'static str {
    if t.id == "workspace" {
        "target_entity_id_string"
    } else {
        "target_entity_id"
    }
}

/// One tracked entity: `(entity type, revision ID, entity ID)`.
pub type Tracked = (String, i64, i64);

/// `WorkspaceTracker::getTrackedEntities($workspace_id)`: in revision ID
/// order.
///
/// # Errors
///
/// A database error.
pub async fn tracked_entities(
    conn: &Connection,
    workspace: &str,
) -> Result<Vec<Tracked>, SqlStorageError> {
    let rows = conn
        .fetch_all(
            "SELECT target_entity_type_id, target_entity_id, target_entity_revision_id FROM {workspace_association} WHERE workspace = :ws ORDER BY target_entity_revision_id ASC",
            &rupal_database::args![":ws" => workspace],
        )
        .await?;
    Ok(rows
        .iter()
        .map(|r| {
            (
                text(r.get("target_entity_type_id")),
                r.get("target_entity_revision_id")
                    .and_then(DbValue::as_i64)
                    .unwrap_or(0),
                r.get("target_entity_id")
                    .and_then(DbValue::as_i64)
                    .unwrap_or(0),
            )
        })
        .collect())
}

/// The revision of `id` that `workspace` tracks (`getTrackedEntities()`
/// for one entity).
///
/// # Errors
///
/// A database error.
pub async fn tracked_revision(
    conn: &Connection,
    workspace: &str,
    entity_type: &str,
    id: i64,
) -> Result<Option<i64>, SqlStorageError> {
    let v = conn
        .fetch_field(
            "SELECT target_entity_revision_id FROM {workspace_association} WHERE workspace = :ws AND target_entity_type_id = :t AND target_entity_id = :id",
            &rupal_database::args![":ws" => workspace, ":t" => entity_type, ":id" => id],
        )
        .await?;
    Ok(v.and_then(|v| v.as_i64()))
}

/// The revision that the active workspace tracks for an entity of a
/// supported type (`EntityOperations::entityPreload()`); `None` in Live.
///
/// # Errors
///
/// A database error.
pub async fn active_revision(
    conn: &Connection,
    t: &EntityTypeDefinition,
    id: i64,
) -> Result<Option<i64>, SqlStorageError> {
    let Some(ws) = active() else {
        return Ok(None);
    };
    if !is_entity_type_supported(t) {
        return Ok(None);
    }
    tracked_revision(conn, &ws.id, t.id, id).await
}

/// `WorkspaceTracker::trackEntity()`.
///
/// # Errors
///
/// A database error.
pub async fn track_entity(
    conn: &Connection,
    workspace: &str,
    t: &EntityTypeDefinition,
    id: i64,
    revision_id: i64,
    is_default_revision: bool,
) -> Result<(), SqlStorageError> {
    let affected = descendants_and_self(conn, workspace).await?;
    let idf = id_field(t);
    let tracked = tracked_revision(conn, workspace, t.id, id).await?;
    if let Some(tracked) = tracked {
        for ws in &affected {
            conn.query(
                &format!(
                    "UPDATE {{workspace_association}} SET target_entity_revision_id = :rev WHERE workspace = :ws AND target_entity_type_id = :t AND {idf} = :id AND target_entity_revision_id = :old"
                ),
                &rupal_database::args![":rev" => revision_id, ":ws" => ws.as_str(), ":t" => t.id, ":id" => id, ":old" => tracked],
            )
            .await?;
        }
    }
    // getEntityTrackingWorkspaceIds(): the workspaces (in tree order) that
    // track the entity.
    let rows = conn
        .fetch_all(
            &format!(
                "SELECT workspace FROM {{workspace_association}} WHERE target_entity_type_id = :t AND {idf} = :id"
            ),
            &rupal_database::args![":t" => t.id, ":id" => id],
        )
        .await?;
    let tracking: Vec<String> = rows.iter().map(|r| text(r.get("workspace"))).collect();
    for ws in affected.iter().filter(|w| !tracking.contains(w)) {
        conn.query(
            "INSERT INTO {workspace_association} (workspace, target_entity_type_id, target_entity_id, target_entity_revision_id) VALUES (:ws, :t, :id, :rev)",
            &rupal_database::args![":ws" => ws.as_str(), ":t" => t.id, ":id" => id, ":rev" => revision_id],
        )
        .await?;
    }
    conn.query(
        "INSERT INTO {workspace_association_revision} (workspace, target_entity_type_id, target_entity_id, target_entity_revision_id, initial_revision) VALUES (:ws, :t, :id, :rev, :initial)",
        &rupal_database::args![":ws" => workspace, ":t" => t.id, ":id" => id, ":rev" => revision_id, ":initial" => i64::from(is_default_revision)],
    )
    .await?;
    Ok(())
}

/// `WorkspaceTracker::deleteTrackedEntities()`: the rows of a workspace
/// (`entity_type: None`) or of entities of one type (in all workspaces when
/// `workspace` is `None`), optionally of some revisions only.
///
/// # Errors
///
/// A database error.
pub async fn delete_tracked_entities(
    conn: &Connection,
    workspace: Option<&str>,
    entity_type: Option<(&str, &[i64])>,
    revision_ids: &[i64],
) -> Result<(), SqlStorageError> {
    for table in [TABLE, REVISION_TABLE] {
        let mut sql = format!("DELETE FROM {{{table}}} WHERE 1 = 1");
        let mut args = Args::new();
        if let Some(ws) = workspace {
            sql.push_str(" AND workspace = :ws");
            args.add(":ws", ws);
        }
        if let Some((t, ids)) = entity_type {
            sql.push_str(" AND target_entity_type_id = :t");
            args.add(":t", t);
            if !ids.is_empty() {
                let list: Vec<String> = ids.iter().map(i64::to_string).collect();
                sql.push_str(&format!(" AND target_entity_id IN ({})", list.join(", ")));
            }
            if !revision_ids.is_empty() {
                let list: Vec<String> = revision_ids.iter().map(i64::to_string).collect();
                sql.push_str(&format!(
                    " AND target_entity_revision_id IN ({})",
                    list.join(", ")
                ));
            }
        }
        conn.query(&sql, &args).await?;
    }
    Ok(())
}

/// `WorkspaceTracker::initializeWorkspace()`: a new child workspace copies
/// the associations of its parent.
///
/// # Errors
///
/// A database error.
pub async fn initialize_workspace(
    conn: &Connection,
    workspace: &str,
    parent: &str,
) -> Result<(), SqlStorageError> {
    conn.query(
        "INSERT INTO {workspace_association} (workspace, target_entity_type_id, target_entity_id, target_entity_id_string, target_entity_revision_id) SELECT :new_id AS workspace, target_entity_type_id, target_entity_id, target_entity_id_string, target_entity_revision_id FROM {workspace_association} WHERE workspace = :parent",
        &rupal_database::args![":new_id" => workspace, ":parent" => parent],
    )
    .await?;
    Ok(())
}

/// What [`presave`] decided for one save.
#[derive(Debug, Clone, Default)]
pub struct WorkspaceSave {
    /// The active workspace.
    pub workspace: Option<String>,
    /// The entity was new and published (`initialPublished`).
    pub initial_published: bool,
}

/// `EntityOperations::entityPresave()` → `WorkspaceProviderBase::entityPresave()`.
///
/// # Errors
///
/// `NotImplemented` for an entity type that cannot be saved in a workspace
/// (PHP throws a `RuntimeException` with the same message).
pub fn presave(entity: &mut ContentEntity) -> Result<WorkspaceSave, SqlStorageError> {
    let Some(ws) = active() else {
        return Ok(WorkspaceSave::default());
    };
    let t = entity.entity_type();
    if is_entity_type_ignored(t) {
        return Ok(WorkspaceSave::default());
    }
    if !is_entity_supported(entity) {
        return Err(SqlStorageError::NotImplemented(format!(
            "The \"{}\" entity type can only be saved in the default workspace.",
            t.id
        )));
    }
    let syncing = entity.is_syncing();
    if !entity.is_new() && !syncing {
        entity.set_new_revision(true);
        entity.set_default_revision(false);
    }
    if entity.is_new() {
        entity.set_default_revision(true);
    }
    if !syncing {
        entity.set(
            FIELD,
            vec![vec![("target_id".to_owned(), DbValue::Str(ws.id.clone()))]],
        );
    }
    let mut initial_published = false;
    if entity.is_new()
        && let Some(key) = t.key("published")
        && entity
            .get_value(key, "value")
            .is_some_and(|v| v.as_i64().unwrap_or(0) != 0)
    {
        initial_published = true;
        entity.set(key, vec![vec![("value".to_owned(), DbValue::Int(0))]]);
    }
    Ok(WorkspaceSave {
        workspace: Some(ws.id),
        initial_published,
    })
}

/// `WorkspacePublisher::publish()`: every tracked revision becomes the
/// default revision in Live (syncing, `changed` = request time, `workspace`
/// = NULL), then `WorkspaceTracker::onPostPublish()` deletes the
/// associations of the workspace and its descendants.
///
/// # Errors
///
/// `NotImplemented` for a child workspace (PHP's `WorkspacePublishException`)
/// and for a tracked entity of a moderated bundle (content_moderation's
/// `WorkspaceSubscriber` is not ported); a database error.
pub async fn publish(
    conn: &Connection,
    workspace: &crate::workspace_storage::Workspace,
    ctx: &crate::save::SaveContext<'_>,
) -> Result<(), SqlStorageError> {
    if workspace.has_parent() {
        return Err(SqlStorageError::NotImplemented(
            "Only top-level workspaces can be published.".into(),
        ));
    }
    let tracked = tracked_entities(conn, &workspace.id).await?;
    // getTrackedEntities() groups the revisions by entity type, in the order
    // of the first revision of each type.
    let mut types: Vec<String> = Vec::new();
    for (t, _, _) in &tracked {
        if !types.contains(t) {
            types.push(t.clone());
        }
    }
    let request_time = ctx.time.request_time();
    outside(async {
        for type_id in &types {
            let Some(t) = crate::entity_type::entity_type(type_id) else {
                continue;
            };
            let storage = crate::sql::SqlContentEntityStorage::new(conn, t).await?;
            for (_, rev, _) in tracked.iter().filter(|(x, _, _)| x == type_id) {
                let Some(mut entity) = storage.load_revision_entity(*rev).await? else {
                    continue;
                };
                entity.set_syncing(true);
                entity.set_default_revision(true);
                if t.base_field("changed").is_some() {
                    entity.set(
                        "changed",
                        vec![vec![("value".to_owned(), DbValue::Int(request_time))]],
                    );
                }
                entity.set(FIELD, Vec::new());
                storage.save(&mut entity, ctx).await?;
            }
        }
        Ok::<(), SqlStorageError>(())
    })
    .await?;
    for ws in descendants_and_self(conn, &workspace.id).await? {
        delete_tracked_entities(conn, Some(&ws), None, &[]).await?;
    }
    Ok(())
}

/// The 501 guard of the reads that Rupal does not alter for a workspace:
/// today the views of `block_content`,
/// `taxonomy_term` and `media` (their row loaders read the data tables).
/// The views query alteration (revision 1), the entity query, the path
/// alias repository and the menu tree storage (revision 2) are ported.
/// An unaltered read differs from PHP's only for the entities that the
/// active workspace tracks, so a read of `entity_type` answers
/// `NotImplemented` only while the active workspace tracks an entity of
/// that type.
///
/// # Errors
///
/// `NotImplemented` as described; a database error.
pub async fn guard_tracked(
    conn: &Connection,
    entity_type: &str,
    what: &str,
) -> Result<(), SqlStorageError> {
    let Some(ws) = active() else {
        return Ok(());
    };
    if !crate::entity_type::entity_type(entity_type).is_some_and(is_entity_type_supported) {
        return Ok(());
    }
    let n = conn
        .fetch_field(
            "SELECT COUNT(*) FROM {workspace_association} WHERE workspace = :ws AND target_entity_type_id = :t",
            &rupal_database::args![":ws" => ws.id.as_str(), ":t" => entity_type],
        )
        .await?
        .and_then(|v| v.to_php_string())
        .and_then(|v| v.parse::<i64>().ok())
        .unwrap_or(0);
    if n > 0 {
        return Err(SqlStorageError::NotImplemented(format!(
            "{what} of `{entity_type}` entities in a workspace that changes them"
        )));
    }
    Ok(())
}
