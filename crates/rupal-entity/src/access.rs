//! Entity access (`EntityAccessControlHandler` and the access control
//! handlers of the core content entity types), field access
//! (`fieldAccess()`) and the node access grant system
//! (`NodeGrantDatabaseStorage`, `hook_node_grants()`,
//! `hook_node_access_records()`, `query_node_access_alter`).
//!
//! guide `docs/guides/access.md`. The access result model and
//! the permission calculation are in `rupal-access`.
//!
//! Hooks: the node module's own `hook_node_access()` is part of the node
//! handler here. `hook_node_grants()` and `hook_node_access_records()` are
//! typed hooks ([`NodeGrants`], [`NodeAccessRecords`]) dispatched through
//! the [`HookRegistry`] of the context. `hook_entity_access()`,
//! `hook_ENTITY_TYPE_access()` of other modules, `hook_entity_create_access()`
//! and `hook_entity_field_access()` are not dispatched: no module of the
//! standard profile implements them (workspaces, media, content_moderation,
//! layout_builder and language do). content_moderation's
//! `hook_entity_access()` is ported here behind
//! [`EntityAccessContext::content_moderation`].

use std::future::Future;
use std::pin::Pin;

use rupal_access::{AccessResult, Account, Conjunction, PermissionAccount};
use rupal_cache::{CacheableMetadata, MaxAge};
use rupal_database::{Args, CondValue, Condition, Connection, Select, Value as DbValue};
use rupal_hook::HookRegistry;
use rupal_session::AccountInterface;

use crate::entity_type::EntityTypeDefinition;
use crate::save::ContentEntity;

/// What the access checks need besides the entity and the account.
#[derive(Debug, Clone, Copy)]
pub struct EntityAccessContext<'a> {
    /// The database (node grants, file usage, node type settings).
    pub conn: &'a Connection,
    /// The hook registry of the enabled modules (`hook_node_grants()`,
    /// `hook_node_access_records()`); `None`: no module implements them.
    pub hooks: Option<&'a HookRegistry>,
    /// `LanguageManager::isMultilingual()` (more than one language).
    pub multilingual: bool,
    /// The `content_moderation` module is enabled: its `hook_entity_access()`
    /// runs (view of unpublished entities; update of a moderated entity is
    /// [`EntityAccessError::Unsupported`]).
    pub content_moderation: bool,
}

/// Errors of the access checks.
#[derive(Debug, thiserror::Error)]
pub enum EntityAccessError {
    /// A database error.
    #[error("database: {0}")]
    Database(#[from] rupal_database::Error),
    /// A case that Rupal does not port yet (the text says which).
    #[error("not supported: {0}")]
    Unsupported(String),
}

/// A storage error of a revision access check as an access error.
fn storage_error(e: crate::sql::SqlStorageError) -> EntityAccessError {
    match e {
        crate::sql::SqlStorageError::Database(e) => EntityAccessError::Database(e),
        e => EntityAccessError::Unsupported(e.to_string()),
    }
}

type AccessFuture<'a> =
    Pin<Box<dyn Future<Output = Result<AccessResult, EntityAccessError>> + Send + 'a>>;

/// One row of the grants that a node gets (`hook_node_access_records()`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NodeGrant {
    /// `realm`.
    pub realm: String,
    /// `gid`.
    pub gid: i64,
    /// `grant_view`.
    pub grant_view: bool,
    /// `grant_update`.
    pub grant_update: bool,
    /// `grant_delete`.
    pub grant_delete: bool,
    /// `langcode` (`None`: every translation).
    pub langcode: Option<String>,
}

/// The arguments of `hook_node_grants($account, $operation)`.
#[derive(Debug)]
pub struct NodeGrantsArgs<'a> {
    /// The account.
    pub account: &'a Account,
    /// `view`, `update` or `delete`.
    pub operation: &'a str,
}

/// The argument of `hook_node_access_records($node)`.
#[derive(Debug)]
pub struct NodeAccessRecordsArgs<'a> {
    /// The node.
    pub node: &'a ContentEntity,
}

rupal_hook::declare_hook! {
    /// `hook_node_grants()`: the realms and grant IDs of an account.
    pub struct NodeGrants: "node_grants" {
        context<'a> = NodeGrantsArgs<'a>;
        output = Vec<(String, Vec<i64>)>;
    }
}

rupal_hook::declare_hook! {
    /// `hook_node_access_records()`: the grants of a node.
    pub struct NodeAccessRecords: "node_access_records" {
        context<'a> = NodeAccessRecordsArgs<'a>;
        output = Vec<NodeGrant>;
    }
}

/// The cacheability of an entity (`EntityBase::getCacheTags()`: no tags for
/// a new entity; no contexts; permanent).
#[must_use]
pub fn entity_cacheability(entity: &ContentEntity) -> CacheableMetadata {
    let mut m = CacheableMetadata::new();
    if let (false, Some(id)) = (entity.is_new(), entity.id()) {
        m.tags.push(format!("{}:{id}", entity.entity_type().id));
    }
    m
}

fn text(entity: &ContentEntity, field: &str, property: &str) -> Option<String> {
    entity
        .get_value(field, property)
        .and_then(DbValue::to_php_string)
}

fn int(entity: &ContentEntity, field: &str, property: &str) -> Option<i64> {
    entity.get_value(field, property).and_then(|v| match v {
        DbValue::Int(i) => Some(*i),
        DbValue::Float(f) => Some(*f as i64),
        DbValue::Str(s) => s.trim().parse::<i64>().ok(),
        _ => None,
    })
}

/// `EntityPublishedInterface::isPublished()`: `(bool)` of the `published` key.
fn is_published(entity: &ContentEntity) -> bool {
    entity
        .entity_type()
        .key("published")
        .and_then(|f| text(entity, f, "value"))
        .is_some_and(|v| !v.is_empty() && v != "0")
}

/// `EntityOwnerInterface::getOwnerId()` (the `owner` key).
fn owner_id(entity: &ContentEntity) -> Option<i64> {
    let field = entity.entity_type().key("owner")?;
    int(entity, field, "target_id")
}

/// PHP `$account->id() == $entity->getOwnerId()` (`NULL == 0` is true).
fn is_owner(account: &Account, entity: &ContentEntity) -> bool {
    i64::try_from(account.id()).ok() == Some(owner_id(entity).unwrap_or(0))
}

fn uid(account: &Account) -> i64 {
    i64::try_from(account.id()).unwrap_or(i64::MAX)
}

/// `$entity->access($operation, $account, TRUE)`.
///
/// # Errors
///
/// A database error, or an unported case ([`EntityAccessError::Unsupported`]).
pub async fn access(
    ctx: &EntityAccessContext<'_>,
    entity: &ContentEntity,
    operation: &str,
    account: &Account,
) -> Result<AccessResult, EntityAccessError> {
    access_boxed(*ctx, entity, operation.to_owned(), account).await
}

fn access_boxed<'a>(
    ctx: EntityAccessContext<'a>,
    entity: &'a ContentEntity,
    operation: String,
    account: &'a Account,
) -> AccessFuture<'a> {
    Box::pin(async move {
        let t = entity.entity_type();
        if t.id == "node" {
            // NodeAccessControlHandler::access().
            let revision_op = revision_operation(&operation).is_some();
            if account.has_permission("bypass node access") && !revision_op {
                return Ok(AccessResult::allowed().cache_per_permissions());
            }
            if !account.has_permission("access content") {
                return Ok(AccessResult::forbidden(Some(
                    "The 'access content' permission is required.",
                ))
                .cache_per_permissions());
            }
            return Ok(base_access(&ctx, entity, &operation, account)
                .await?
                .cache_per_permissions());
        }
        base_access(&ctx, entity, &operation, account).await
    })
}

/// `EntityAccessControlHandler::access()` (hooks and `checkAccess()`).
async fn base_access(
    ctx: &EntityAccessContext<'_>,
    entity: &ContentEntity,
    operation: &str,
    account: &Account,
) -> Result<AccessResult, EntityAccessError> {
    let t = entity.entity_type();
    // `$viewLabelOperation` is TRUE only for users.
    let operation = if operation == "view label" && t.id != "user" {
        "view"
    } else {
        operation
    };
    // It is not possible to delete or revert the default revision.
    if entity.is_default_revision() && (operation == "revert" || operation == "delete revision") {
        return Ok(AccessResult::forbidden(None));
    }
    // hook_entity_access() (content_moderation), then
    // hook_ENTITY_TYPE_access() (node's own): `processAccessHookResults()`.
    let entity_hook = if ctx.content_moderation {
        content_moderation_access(ctx, entity, operation, account).await?
    } else {
        AccessResult::neutral(None)
    };
    let hooks = if t.id == "node" {
        entity_hook.or_if(&node_hook_access(entity, operation, account))
    } else {
        entity_hook
    };
    if hooks.is_forbidden() {
        return Ok(hooks);
    }
    let check = check_access(ctx, entity, operation, account).await?;
    Ok(hooks.or_if(&check))
}

/// `ContentModerationHooks::entityAccess()`: `view` of an unpublished
/// entity needs `view any unpublished content`; `update` of a moderated
/// entity is forbidden when the account may use no transition from the
/// entity's moderation state (`StateTransitionValidation`).
async fn content_moderation_access(
    ctx: &EntityAccessContext<'_>,
    entity: &ContentEntity,
    operation: &str,
    account: &Account,
) -> Result<AccessResult, EntityAccessError> {
    let t = entity.entity_type();
    match operation {
        "view" => {
            let result = if t.key("published").is_some() && !is_published(entity) {
                AccessResult::allowed_if_has_permission(account, "view any unpublished content")
            } else {
                AccessResult::neutral(None)
            };
            Ok(result.with_dependency(&entity_cacheability(entity)))
        }
        "update" => {
            let Some(workflow) = moderation_workflow(ctx.conn, t.id, &entity.bundle()).await?
            else {
                return Ok(AccessResult::neutral(None));
            };
            // `StateTransitionValidation::getValidTransitions()`.
            let state = moderation_state_id(ctx.conn, entity, &workflow).await?;
            let valid = workflow
                .transitions_from(&state)
                .iter()
                .any(|tr| account.has_permission(&format!("use {} transition {tr}", workflow.id)));
            let result = if valid {
                AccessResult::neutral(None)
            } else {
                AccessResult::forbidden(Some("No valid transitions exist for given account."))
            };
            let mut workflow_deps = CacheableMetadata::new();
            workflow_deps
                .tags
                .push(format!("config:workflows.workflow.{}", workflow.id));
            Ok(result
                .with_dependency(&entity_cacheability(entity))
                .with_dependency(&workflow_deps)
                .cache_per_permissions())
        }
        _ => Ok(AccessResult::neutral(None)),
    }
}

/// A `content_moderation` workflow: the parts that access and the moderation
/// state need (`workflows.workflow.<id>`).
#[derive(Debug, Clone)]
pub struct ModerationWorkflow {
    /// The workflow ID.
    pub id: String,
    /// The workflow label.
    pub label: String,
    /// `type_settings` of the workflow config.
    pub type_settings: rupal_php_compat::Value,
}

impl ModerationWorkflow {
    /// The IDs of the transitions whose `from` lists `state`
    /// (`State::getTransitions()`), in config order.
    #[must_use]
    pub fn transitions_from(&self, state: &str) -> Vec<String> {
        let Some(rupal_php_compat::Value::Array(transitions)) =
            self.type_settings.get("transitions")
        else {
            return Vec::new();
        };
        transitions
            .iter()
            .filter(|(_, t)| {
                matches!(t.get("from"), Some(rupal_php_compat::Value::Array(from))
                    if from.iter().any(|(_, f)| f.as_str() == Some(state)))
            })
            .map(|(k, _)| String::from_utf8_lossy(&k.to_php_string()).into_owned())
            .collect()
    }

    /// `ContentModeration::getInitialState()`: an existing published entity
    /// is `published`, an existing unpublished one `draft`, a new one
    /// `default_moderation_state` (or `draft`).
    #[must_use]
    pub fn initial_state(&self, entity: &ContentEntity) -> String {
        if entity.entity_type().key("published").is_some() && !entity.is_new() {
            return if is_published(entity) {
                "published".into()
            } else {
                "draft".into()
            };
        }
        self.type_settings
            .get("default_moderation_state")
            .and_then(rupal_php_compat::Value::as_str)
            .filter(|s| !s.is_empty())
            .unwrap_or("draft")
            .to_owned()
    }
}

/// `ModerationInformation::hasPendingRevision()` of a loaded default
/// revision: the latest translation-affected revision of the entity in its
/// language is not the default revision and was never a default revision.
/// Returns that latest revision ID when it is pending.
///
/// # Errors
///
/// A database error.
pub async fn pending_revision(
    conn: &Connection,
    entity: &ContentEntity,
) -> Result<Option<i64>, EntityAccessError> {
    let t = entity.entity_type();
    let (Some(id), Some(default_rev), Some(rev_key), Some(id_key)) = (
        entity.id(),
        entity.revision_id(),
        t.key("revision"),
        t.key("id"),
    ) else {
        return Ok(None);
    };
    if moderation_workflow(conn, t.id, &entity.bundle())
        .await?
        .is_none()
    {
        return Ok(None);
    }
    let Some(data) = t.revision_data_table.or(t.revision_table) else {
        return Ok(None);
    };
    // `getLatestTranslationAffectedRevisionId()`.
    let latest = conn
        .fetch_field(
            &format!(
                "SELECT MAX([{rev_key}]) FROM {{{data}}} WHERE [{id_key}] = :id \
                 AND [langcode] = :langcode AND [revision_translation_affected] = 1"
            ),
            &rupal_database::args![":id" => id, ":langcode" => entity.langcode()],
        )
        .await?
        .and_then(|v| v.to_php_string())
        .and_then(|v| v.parse::<i64>().ok());
    let Some(latest) = latest.filter(|l| *l != default_rev) else {
        return Ok(None);
    };
    let Some(revision_table) = t.revision_table else {
        return Ok(None);
    };
    let was_default = conn
        .fetch_field(
            &format!(
                "SELECT [revision_default] FROM {{{revision_table}}} WHERE [{rev_key}] = :rev"
            ),
            &rupal_database::args![":rev" => latest],
        )
        .await?
        .and_then(|v| v.to_php_string())
        .is_some_and(|v| !v.is_empty() && v != "0");
    Ok((!was_default).then_some(latest))
}

/// `LatestRevisionCheck::access()` (`_content_moderation_latest_version`) on the default revision of the entity: forbidden without a pending
/// revision; else `view latest version` with `view any unpublished
/// content`, or with `view own unpublished content` for the owner of the
/// latest revision.
///
/// # Errors
///
/// A database error.
pub async fn latest_version_access(
    conn: &Connection,
    entity: &ContentEntity,
    account: &Account,
) -> Result<AccessResult, EntityAccessError> {
    let deps = entity_cacheability(entity);
    let Some(latest) = pending_revision(conn, entity).await? else {
        return Ok(
            AccessResult::forbidden(Some("No pending revision for moderated entity."))
                .with_dependency(&deps),
        );
    };
    let any = AccessResult::allowed_if_has_permissions(
        account,
        &["view latest version", "view any unpublished content"],
        Conjunction::And,
    );
    if any.is_allowed() {
        return Ok(any.with_dependency(&deps));
    }
    let t = entity.entity_type();
    let owner = match (t.key("owner"), t.key("revision"), t.revision_data_table) {
        (Some(owner), Some(rev_key), Some(table)) => conn
            .fetch_field(
                &format!(
                    "SELECT [{owner}] FROM {{{table}}} WHERE [{rev_key}] = :rev AND [langcode] = :langcode"
                ),
                &rupal_database::args![":rev" => latest, ":langcode" => entity.langcode()],
            )
            .await?
            .and_then(|v| v.to_php_string())
            .and_then(|v| v.parse::<i64>().ok()),
        _ => None,
    };
    let own = AccessResult::allowed_if_has_permissions(
        account,
        &["view latest version", "view own unpublished content"],
        Conjunction::And,
    )
    .and_if(&AccessResult::allowed_if(
        t.key("owner").is_some() && owner.unwrap_or(0) == uid(account),
        None,
    ));
    Ok(any.or_if(&own).with_dependency(&deps))
}

/// `ModerationStateFieldItemList::getModerationStateId()` of a moderated
/// entity: the state of its newest `content_moderation_state` revision for
/// the entity's revision, workflow and language, or the initial state.
///
/// # Errors
///
/// A database error.
pub async fn moderation_state_id(
    conn: &Connection,
    entity: &ContentEntity,
    workflow: &ModerationWorkflow,
) -> Result<String, EntityAccessError> {
    if !entity.is_new()
        && let (Some(id), Some(rev)) = (entity.id(), entity.revision_id())
    {
        let state = conn
            .fetch_field(
                "SELECT [moderation_state] FROM {content_moderation_state_field_revision} \
                 WHERE [content_entity_type_id] = :type AND [content_entity_id] = :id \
                 AND [content_entity_revision_id] = :rev AND [workflow] = :workflow \
                 AND [langcode] = :langcode ORDER BY [revision_id] DESC",
                &rupal_database::args![
                    ":type" => entity.entity_type().id,
                    ":id" => id,
                    ":rev" => rev,
                    ":workflow" => workflow.id.as_str(),
                    ":langcode" => entity.langcode(),
                ],
            )
            .await?
            .and_then(|v| v.to_php_string());
        if let Some(state) = state {
            return Ok(state);
        }
    }
    Ok(workflow.initial_state(entity))
}

/// `ModerationInformation::getWorkflowForEntityTypeAndBundle()`: the
/// `content_moderation` workflow that lists the bundle in
/// `type_settings.entity_types.<entity type>`, if any.
///
/// # Errors
///
/// A database error or a workflow config that does not unserialize.
pub async fn moderation_workflow(
    conn: &Connection,
    entity_type: &str,
    bundle: &str,
) -> Result<Option<ModerationWorkflow>, EntityAccessError> {
    let rows = conn
        .fetch_all(
            "SELECT [name], [data] FROM {config} WHERE [collection] = '' AND [name] LIKE :prefix ORDER BY [name]",
            &rupal_database::args![":prefix" => "workflows.workflow.%"],
        )
        .await?;
    for row in rows {
        let Some(data) = row.get("data").and_then(DbValue::to_php_string) else {
            continue;
        };
        let value = rupal_php_compat::unserialize(data.as_bytes())
            .map_err(|e| EntityAccessError::Unsupported(format!("workflow config: {e}")))?;
        if value.get("type").and_then(rupal_php_compat::Value::as_str) != Some("content_moderation")
        {
            continue;
        }
        let Some(type_settings) = value.get("type_settings").cloned() else {
            continue;
        };
        let bundles = type_settings
            .get("entity_types")
            .and_then(|e| e.get(entity_type));
        if let Some(rupal_php_compat::Value::Array(b)) = bundles
            && b.iter().any(|(_, v)| v.as_str() == Some(bundle))
        {
            let id = value
                .get("id")
                .and_then(rupal_php_compat::Value::as_str)
                .map(str::to_owned)
                .unwrap_or_default();
            let label = value
                .get("label")
                .and_then(rupal_php_compat::Value::as_str)
                .map(str::to_owned)
                .unwrap_or_default();
            return Ok(Some(ModerationWorkflow {
                id,
                label,
                type_settings,
            }));
        }
    }
    Ok(None)
}

/// The node module's `hook_node_access()` (`NodeEntityHooks::nodeAccess()`).
fn node_hook_access(node: &ContentEntity, operation: &str, account: &Account) -> AccessResult {
    let bundle = node.bundle();
    let deps = entity_cacheability(node);
    match operation {
        "update" => {
            let access = AccessResult::allowed_if_has_permission(
                account,
                &format!("edit any {bundle} content"),
            );
            if !access.is_allowed() && account.has_permission(&format!("edit own {bundle} content"))
            {
                let own = AccessResult::allowed_if(is_owner(account, node), None)
                    .cache_per_user()
                    .with_dependency(&deps);
                return access.or_if(&own);
            }
            access
        }
        "delete" => {
            let access = AccessResult::allowed_if_has_permission(
                account,
                &format!("delete any {bundle} content"),
            );
            if !access.is_allowed()
                && account.has_permission(&format!("delete own {bundle} content"))
            {
                return access
                    .or_if(&AccessResult::allowed_if(is_owner(account, node), None))
                    .cache_per_user()
                    .with_dependency(&deps);
            }
            access
        }
        _ => AccessResult::neutral(None),
    }
}

/// `checkAccess()` of each entity type's handler.
async fn check_access(
    ctx: &EntityAccessContext<'_>,
    entity: &ContentEntity,
    operation: &str,
    account: &Account,
) -> Result<AccessResult, EntityAccessError> {
    let deps = entity_cacheability(entity);
    let bundle = entity.bundle();
    let perm = |p: &str| account.has_permission(p);
    let allowed_perms = || AccessResult::allowed().cache_per_permissions();
    Ok(match entity.entity_type().id {
        "node" => node_check_access(ctx, entity, operation, account).await?,
        "comment" => comment_check_access(ctx, entity, operation, account).await?,
        "media" => media_check_access(entity, operation, account)?,
        "user" => user_check_access(
            entity.id().unwrap_or(0),
            int(entity, "status", "value") == Some(1),
            &deps,
            operation,
            account,
        ),
        "taxonomy_term" => {
            if perm("administer taxonomy") {
                return Ok(allowed_perms());
            }
            let need = |what: &str| {
                AccessResult::neutral(None)
                    .with_reason(&format!("The following permissions are required: {what}."))
            };
            match operation {
                "view" => {
                    let mut r = AccessResult::allowed_if(
                        perm("access content") && is_published(entity),
                        None,
                    )
                    .cache_per_permissions()
                    .with_dependency(&deps);
                    if !r.is_allowed() {
                        r.set_reason("The 'access content' permission is required and the taxonomy term must be published.");
                    }
                    r
                }
                "update" if perm(&format!("edit terms in {bundle}")) => allowed_perms(),
                "update" => need(&format!(
                    "'edit terms in {bundle}' OR 'administer taxonomy'"
                )),
                "delete" if perm(&format!("delete terms in {bundle}")) => allowed_perms(),
                "delete" => need(&format!(
                    "'delete terms in {bundle}' OR 'administer taxonomy'"
                )),
                "view revision" | "view all revisions" => {
                    if perm(&format!("view term revisions in {bundle}"))
                        || perm("view all taxonomy revisions")
                    {
                        allowed_perms()
                    } else {
                        need(&format!(
                            "'view revisions in {bundle}' OR 'view all taxonomy revisions'"
                        ))
                    }
                }
                "revert" => {
                    if (perm(&format!("revert term revisions in {bundle}"))
                        && perm(&format!("edit terms in {bundle}")))
                        || perm("revert all taxonomy revisions")
                    {
                        allowed_perms()
                    } else {
                        need(&format!(
                            "'revert term revisions in {bundle}' OR 'revert all taxonomy revisions'"
                        ))
                    }
                }
                "delete revision" => {
                    if (perm(&format!("delete term revisions in {bundle}"))
                        && perm(&format!("delete terms in {bundle}")))
                        || perm("delete all taxonomy revisions")
                    {
                        allowed_perms()
                    } else {
                        need(&format!(
                            "'delete term revisions in {bundle}' OR 'delete all taxonomy revisions'"
                        ))
                    }
                }
                _ => AccessResult::neutral(None).cache_per_permissions(),
            }
        }
        "file" => file_check_access(ctx, entity, operation, account).await?,
        "block_content" => {
            let reusable = int(entity, "reusable", "value").unwrap_or(0) != 0;
            let forbid_if_not_reusable = || {
                AccessResult::forbidden_if(
                    !reusable,
                    Some(&format!(
                        "Block content must be reusable to use `{operation}` operation"
                    )),
                    None,
                )
            };
            let mut access = AccessResult::allowed_if_has_permissions(
                account,
                &["administer block content"],
                Conjunction::And,
            );
            if !access.is_allowed() {
                access = match operation {
                    "view" => AccessResult::allowed_if(is_published(entity), None)
                        .or_if(&AccessResult::allowed_if_has_permissions(
                            account,
                            &["access block library", "view unpublished block content"],
                            Conjunction::Or,
                        ))
                        .with_dependency(&deps),
                    "update" => AccessResult::allowed_if_has_permission(
                        account,
                        &format!("edit any {bundle} block content"),
                    ),
                    "delete" => AccessResult::allowed_if_has_permission(
                        account,
                        &format!("delete any {bundle} block content"),
                    ),
                    "view revision" | "view all revisions" => {
                        AccessResult::allowed_if_has_permission(
                            account,
                            &format!("view any {bundle} block content history"),
                        )
                    }
                    "revert" => AccessResult::allowed_if_has_permission(
                        account,
                        &format!("revert any {bundle} block content revisions"),
                    )
                    .or_if(&forbid_if_not_reusable()),
                    "delete revision" => AccessResult::allowed_if_has_permission(
                        account,
                        &format!("delete any {bundle} block content revisions"),
                    )
                    .or_if(&forbid_if_not_reusable()),
                    _ => default_check_access(entity, operation, account),
                };
            }
            access.add_cacheable_dependency(&deps);
            if !reusable && !access.is_forbidden() {
                // No access dependency is set on a loaded entity, and no
                // core module of the standard profile subscribes to
                // BlockContentGetDependencyEvent (layout_builder does).
                return Ok(AccessResult::forbidden(Some(
                    "Non-reusable blocks must set an access dependency for access control.",
                )));
            }
            access
        }
        "menu_link_content" => match operation {
            "view" => AccessResult::allowed_if_has_permission(account, "administer menu"),
            "update" => {
                if !perm("administer menu") {
                    AccessResult::neutral(Some("The 'administer menu' permission is required."))
                        .cache_per_permissions()
                } else {
                    let access = allowed_perms().with_dependency(&deps);
                    let uri = text(entity, "link", "uri").unwrap_or_default();
                    let routed = ["internal:", "entity:", "route:"]
                        .iter()
                        .any(|s| uri.starts_with(s));
                    if !perm("link to any page") && routed {
                        return Err(EntityAccessError::Unsupported(format!(
                            "menu link route access for {uri} (AccessManager::checkNamedRoute)"
                        )));
                    }
                    access
                }
            }
            "delete" => AccessResult::allowed_if_has_permission(account, "administer menu")
                .and_if(&AccessResult::allowed_if(!entity.is_new(), None).with_dependency(&deps)),
            _ => default_check_access(entity, operation, account),
        },
        _ => default_check_access(entity, operation, account),
    })
}

/// `MediaAccessControlHandler::checkAccess()`. The
/// revision operations of a non-default revision are not reached (a
/// loaded entity is its default revision).
fn media_check_access(
    entity: &ContentEntity,
    operation: &str,
    account: &Account,
) -> Result<AccessResult, EntityAccessError> {
    let perm = |p: &str| account.has_permission(p);
    let allowed = || AccessResult::allowed().cache_per_permissions();
    if perm("administer media") {
        return Ok(allowed());
    }
    let deps = entity_cacheability(entity);
    let t = entity.bundle();
    let owner = account.id() != 0 && is_owner(account, entity);
    let own = || allowed().cache_per_user().with_dependency(&deps);
    Ok(match operation {
        "view" => {
            if is_published(entity) {
                let mut r = AccessResult::allowed_if_has_permission(account, "view media")
                    .cache_per_permissions()
                    .with_dependency(&deps);
                if !r.is_allowed() {
                    r.set_reason(
                        "The 'view media' permission is required when the media item is published.",
                    );
                }
                r
            } else {
                let reason = "The user must be the owner and the 'view own unpublished media' permission is required when the media item is unpublished.";
                if perm("view own unpublished media") {
                    let mut r = AccessResult::allowed_if(owner, None)
                        .cache_per_permissions()
                        .cache_per_user()
                        .with_dependency(&deps);
                    if !r.is_allowed() {
                        r.set_reason(reason);
                    }
                    r
                } else {
                    AccessResult::neutral(Some(reason))
                        .cache_per_permissions()
                        .with_dependency(&deps)
                }
            }
        }
        "update" | "delete" => {
            let (verb, legacy) = if operation == "update" {
                ("edit", "update")
            } else {
                ("delete", "delete")
            };
            if perm(&format!("{verb} any {t} media")) {
                allowed()
            } else if perm(&format!("{verb} own {t} media")) && owner {
                own()
            } else if perm(&format!("{legacy} any media")) {
                allowed()
            } else if perm(&format!("{legacy} media")) && owner {
                own()
            } else {
                AccessResult::neutral(Some(&format!(
                    "The following permissions are required: '{legacy} any media' OR '{legacy} own media' OR '{t}: {verb} any media' OR '{t}: {verb} own media'."
                )))
                .cache_per_permissions()
            }
        }
        "view all revisions" | "view revision" => {
            if perm(&format!("view any {t} media revisions")) || perm("view all media revisions") {
                let view = media_check_access(entity, "view", account)?;
                allowed().and_if(&view)
            } else {
                AccessResult::neutral(None).cache_per_permissions()
            }
        }
        "revert" | "delete revision" => {
            let p = if operation == "revert" {
                format!("revert any {t} media revisions")
            } else {
                format!("delete any {t} media revisions")
            };
            AccessResult::allowed_if_has_permission(account, &p)
                .cache_per_permissions()
                .with_dependency(&deps)
        }
        _ => AccessResult::neutral(None).cache_per_permissions(),
    })
}

/// `EntityAccessControlHandler::checkAccess()`.
fn default_check_access(
    entity: &ContentEntity,
    operation: &str,
    account: &Account,
) -> AccessResult {
    if operation == "delete" && entity.is_new() {
        return AccessResult::forbidden(None).with_dependency(&entity_cacheability(entity));
    }
    match entity.entity_type().admin_permission {
        Some(p) => AccessResult::allowed_if_has_permission(account, p),
        None => AccessResult::neutral(None),
    }
}

/// `NodeAccessControlHandler::REVISION_OPERATION_MAP`.
fn revision_operation(operation: &str) -> Option<(&'static str, &'static str)> {
    match operation {
        "view all revisions" | "view revision" => Some(("view", "view")),
        "revert revision" => Some(("revert", "update")),
        "delete revision" => Some(("delete", "delete")),
        _ => None,
    }
}

/// `NodeAccessControlHandler::checkAccess()`.
/// `CommentAccessControlHandler::checkAccess()`. The
/// commented entity's `view` access is checked for `view` (it must be a
/// node: the only commented entity type of the ported sites).
async fn comment_check_access(
    ctx: &EntityAccessContext<'_>,
    entity: &ContentEntity,
    operation: &str,
    account: &Account,
) -> Result<AccessResult, EntityAccessError> {
    let deps = entity_cacheability(entity);
    let admin = account.has_permission("administer comments");
    if operation == "approve" {
        return Ok(
            AccessResult::allowed_if(admin && !is_published(entity), None)
                .cache_per_permissions()
                .with_dependency(&deps),
        );
    }
    let host_view = || async {
        let host_type = entity
            .get_value("entity_type", "value")
            .and_then(DbValue::to_php_string)
            .unwrap_or_default();
        let host_id = int(entity, "entity_id", "target_id").unwrap_or(0);
        let Some(t) = crate::entity_type::entity_type(&host_type) else {
            return Err(EntityAccessError::Unsupported(format!(
                "comment on {host_type}"
            )));
        };
        let storage = crate::sql::SqlContentEntityStorage::new(ctx.conn, t)
            .await
            .map_err(|e| EntityAccessError::Unsupported(e.to_string()))?;
        match storage
            .load_entity(host_id)
            .await
            .map_err(|e| EntityAccessError::Unsupported(e.to_string()))?
        {
            Some(host) => access_boxed(*ctx, &host, "view".to_owned(), account).await,
            None => Ok(AccessResult::neutral(None)),
        }
    };
    if admin {
        let access = AccessResult::allowed().cache_per_permissions();
        if operation != "view" {
            return Ok(access);
        }
        return Ok(access.and_if(&host_view().await?));
    }
    Ok(match operation {
        "view" => {
            let mut r = AccessResult::allowed_if(
                account.has_permission("access comments") && is_published(entity),
                None,
            )
            .cache_per_permissions()
            .with_dependency(&deps)
            .and_if(&host_view().await?);
            if !r.is_allowed() {
                r.set_reason("The 'access comments' permission is required and the comment must be published.");
            }
            r
        }
        "update" => {
            let uid = i64::try_from(account.id()).unwrap_or(0);
            let mut r = AccessResult::allowed_if(
                uid != 0
                    && Some(uid) == int(entity, "uid", "target_id")
                    && is_published(entity)
                    && account.has_permission("edit own comments"),
                None,
            )
            .cache_per_permissions()
            .cache_per_user()
            .with_dependency(&deps);
            if !r.is_allowed() {
                r.set_reason("The 'edit own comments' permission is required, the user must be the comment author, and the comment must be published.");
            }
            r
        }
        _ => AccessResult::neutral(None).cache_per_permissions(),
    })
}

async fn node_check_access(
    ctx: &EntityAccessContext<'_>,
    node: &ContentEntity,
    operation: &str,
    account: &Account,
) -> Result<AccessResult, EntityAccessError> {
    let mut cacheability = CacheableMetadata::new();
    if operation == "view"
        && let Some(r) = node_check_view_access(ctx, node, account, &mut cacheability)
    {
        return Ok(r);
    }
    if let Some((revision_op, entity_op)) = revision_operation(operation) {
        cacheability.add_contexts(&["user.permissions".to_owned()]);
        let bundle = node.bundle();
        if !account.has_permission(&format!("{revision_op} all revisions"))
            && !account.has_permission(&format!("{revision_op} {bundle} revisions"))
            && !account.has_permission("administer nodes")
        {
            return Ok(AccessResult::neutral(None).with_dependency(&cacheability));
        }
        if operation == "view all revisions" {
            return Ok(AccessResult::allowed().with_dependency(&cacheability));
        }
        cacheability.add_dependency(&entity_cacheability(node));
        // The default revision cannot be reverted or deleted.
        if node.is_default_revision()
            && (operation == "revert revision" || operation == "delete revision")
        {
            return Ok(AccessResult::forbidden(None).with_dependency(&cacheability));
        }
        if account.has_permission("administer nodes") {
            return Ok(AccessResult::allowed().with_dependency(&cacheability));
        }
        // The access to the default revision, and for another revision
        // also to that revision.
        let mut access = if node.is_default_revision() {
            access_boxed(*ctx, node, entity_op.to_owned(), account).await?
        } else {
            let t = node.entity_type();
            let storage = crate::sql::SqlContentEntityStorage::new(ctx.conn, t)
                .await
                .map_err(storage_error)?;
            let id = node.id().unwrap_or(0);
            match storage.load_entity(id).await.map_err(storage_error)? {
                Some(default) => {
                    access_boxed(*ctx, &default, entity_op.to_owned(), account).await?
                }
                None => AccessResult::neutral(None),
            }
        };
        if !node.is_default_revision() {
            let own = access_boxed(*ctx, node, entity_op.to_owned(), account).await?;
            access = access.and_if(&own);
        }
        return Ok(access.with_dependency(&cacheability));
    }
    let mut result = grant_access(ctx, node, operation, account).await?;
    result.add_cacheable_dependency(&cacheability);
    Ok(result)
}

/// `NodeAccessControlHandler::checkViewAccess()`.
fn node_check_view_access(
    ctx: &EntityAccessContext<'_>,
    node: &ContentEntity,
    account: &Account,
    cacheability: &mut CacheableMetadata,
) -> Option<AccessResult> {
    cacheability.add_dependency(&entity_cacheability(node));
    if is_published(node) {
        return None;
    }
    cacheability.add_contexts(&["user.permissions".to_owned()]);
    if !account.has_permission("view own unpublished content") {
        return None;
    }
    cacheability.add_contexts(&["user.roles:authenticated".to_owned()]);
    if !account.is_authenticated() {
        return None;
    }
    cacheability.add_contexts(&["user".to_owned()]);
    if has_node_grants(ctx) {
        cacheability.add_contexts(&["user.node_grants:view".to_owned()]);
    }
    if !is_owner(account, node) {
        return None;
    }
    Some(AccessResult::allowed().with_dependency(cacheability))
}

/// `UserAccessControlHandler::checkAccess()`.
/// `$user->access($operation, $account, TRUE)` from the user's ID and
/// status (`UserAccessControlHandler`; no module implements
/// `hook_user_access()` in the standard profile). For callers that have no
/// loaded entity (route access in `rupal-http`).
pub fn user_access(target: i64, active: bool, operation: &str, account: &Account) -> AccessResult {
    let deps = CacheableMetadata {
        tags: vec![format!("user:{target}")],
        ..CacheableMetadata::new()
    };
    AccessResult::neutral(None).or_if(&user_check_access(
        target, active, &deps, operation, account,
    ))
}

fn user_check_access(
    target: i64,
    active: bool,
    deps: &CacheableMetadata,
    operation: &str,
    account: &Account,
) -> AccessResult {
    if operation == "view label" {
        return AccessResult::allowed();
    }
    if target == 0 {
        return AccessResult::forbidden(None);
    }
    if account.has_permission("administer users") {
        return AccessResult::allowed().cache_per_permissions();
    }
    let own = uid(account) == target;
    match operation {
        "view" | "view linked label" => {
            let mut result =
                AccessResult::allowed_if_has_permission(account, "access user profiles");
            if result.is_allowed() {
                result =
                    result.and_if(&AccessResult::allowed_if(active, None).with_dependency(deps));
                result.set_reason(
                    "The 'access user profiles' permission is required and the user must be active.",
                );
                if result.is_allowed() {
                    return result;
                }
            }
            if operation == "view linked label" {
                return result;
            }
            result.or_if(&AccessResult::allowed_if(own, None).with_contexts(&["user"]))
        }
        "update" => {
            let mut r = AccessResult::allowed_if(own, None).cache_per_user();
            if !r.is_allowed() {
                r.set_reason("Users can only update their own account, unless they have the 'administer users' permission.");
            }
            r
        }
        "delete" => AccessResult::allowed_if_has_permission(account, "cancel account")
            .and_if(&AccessResult::allowed_if(own, None).cache_per_user()),
        _ => AccessResult::neutral(None),
    }
}

/// `FileAccessControlHandler::checkAccess()`.
async fn file_check_access(
    ctx: &EntityAccessContext<'_>,
    file: &ContentEntity,
    operation: &str,
    account: &Account,
) -> Result<AccessResult, EntityAccessError> {
    match operation {
        "download" | "view" => {
            let uri = text(file, "uri", "value").unwrap_or_default();
            let scheme = uri.split_once("://").map(|(s, _)| s);
            if scheme == Some("public") {
                return Ok(if operation == "download" {
                    AccessResult::allowed()
                } else {
                    AccessResult::allowed_if_has_permission(account, "access content")
                });
            }
            let references = file_references(ctx, file.id().unwrap_or(0)).await?;
            for reference in &references {
                // Default revisions only (a reference that only a past revision
                // has is an Unsupported error in file_references()).
                let entity_access =
                    access_boxed(*ctx, &reference.entity, "view".to_owned(), account).await?;
                if entity_access.is_allowed() {
                    let field = field_access(
                        ctx,
                        reference.entity.entity_type(),
                        "view",
                        &reference.field_name,
                        account,
                        Some(&reference.entity),
                    )
                    .await?;
                    let result = entity_access.and_if(&field);
                    if result.is_allowed() {
                        return Ok(result);
                    }
                }
            }
            if references.is_empty() && is_owner(account, file) {
                if account.is_anonymous() {
                    // `anonymous_allowed_file_ids` of the session: not ported;
                    // a new session has none.
                    return Ok(AccessResult::neutral(None));
                }
                return Ok(AccessResult::allowed().with_contexts(&["user"]));
            }
            Ok(AccessResult::neutral(None))
        }
        "update" => {
            let owner = int(file, "uid", "target_id");
            Ok(if owner.is_some() && owner == Some(uid(account)) {
                AccessResult::allowed()
            } else {
                AccessResult::forbidden(Some("Only the file owner can update the file entity."))
            })
        }
        "delete" => {
            let access = AccessResult::allowed_if_has_permission(account, "delete any file");
            if !access.is_allowed() && account.has_permission("delete own files") {
                return Ok(access
                    .or_if(&AccessResult::allowed_if(is_owner(account, file), None))
                    .cache_per_user()
                    .with_dependency(&entity_cacheability(file)));
            }
            Ok(access)
        }
        _ => Ok(AccessResult::neutral(None)),
    }
}

/// One reference to a file (`FileReferenceUsage`): the entity (its default
/// revision) and the file or image field that holds the file.
#[derive(Debug, Clone)]
pub struct FileReference {
    /// The referencing entity.
    pub entity: ContentEntity,
    /// The field name.
    pub field_name: String,
}

/// `FileReferenceResolver::getReferences()`: the `file_usage` rows of the
/// file module, each entity loaded, and every file reference field (field
/// types `file` and `image`: the core types whose schema has a foreign key to
/// `file_managed.fid`) that holds the file in any translation of the default
/// revision. An entity whose default revision does not hold the file but has
/// file fields is an [`EntityAccessError::Unsupported`]: PHP then looks for a
/// past revision and checks `view revision` access (not ported).
///
/// # Errors
///
/// A database error, or the unported revision case.
pub async fn file_references(
    ctx: &EntityAccessContext<'_>,
    fid: i64,
) -> Result<Vec<FileReference>, EntityAccessError> {
    let rows = ctx
        .conn
        .fetch_all(
            "SELECT [type], [id] FROM {file_usage} WHERE [fid] = :fid AND [module] = 'file' AND [count] > 0 ORDER BY [type], [id]",
            &rupal_database::args![":fid" => fid],
        )
        .await?;
    let unsupported =
        |e: crate::sql::SqlStorageError| EntityAccessError::Unsupported(e.to_string());
    let fid_text = fid.to_string();
    let mut out = Vec::new();
    for row in rows {
        let text = |k: &str| {
            row.get(k)
                .and_then(DbValue::to_php_string)
                .unwrap_or_default()
        };
        let (type_id, id) = (text("type"), text("id"));
        let Some(t) = crate::entity_type::entity_type(&type_id) else {
            return Err(EntityAccessError::Unsupported(format!(
                "file usage by the entity type {type_id}"
            )));
        };
        let Ok(id) = id.parse::<i64>() else {
            continue;
        };
        let storage = crate::sql::SqlContentEntityStorage::new(ctx.conn, t)
            .await
            .map_err(unsupported)?;
        let Some(entity) = storage.load_entity(id).await.map_err(unsupported)? else {
            // A stale usage row: no entity.
            continue;
        };
        let mapping = storage.table_mapping();
        let mut found = false;
        let mut file_fields = 0;
        for s in mapping.storages() {
            if !matches!(s.field_type.as_str(), "file" | "image")
                || !entity.values().iter().any(|(name, _)| *name == s.name)
            {
                continue;
            }
            file_fields += 1;
            let column = mapping
                .column_names(&s.name)
                .into_iter()
                .find(|(p, _)| p == "target_id")
                .map(|(_, c)| c);
            let held = if crate::table_mapping::requires_dedicated_table_storage(s)
                && let Some(column) = column
            {
                // Every translation: the dedicated table has all langcodes.
                let table = mapping.dedicated_data_table_name(s);
                ctx.conn
                    .fetch_field(
                        &format!(
                            "SELECT 1 FROM {{{table}}} WHERE [entity_id] = :id AND [deleted] = 0 AND [{column}] = :fid"
                        ),
                        &rupal_database::args![":id" => id, ":fid" => fid],
                    )
                    .await?
                    .is_some()
            } else {
                entity.get(&s.name).iter().any(|item| {
                    item.iter().any(|(p, v)| {
                        p == "target_id" && v.to_php_string().as_deref() == Some(fid_text.as_str())
                    })
                })
            };
            if held {
                found = true;
                out.push(FileReference {
                    entity: entity.clone(),
                    field_name: s.name.clone(),
                });
            }
        }
        if !found && file_fields > 0 && t.key("revision").is_some() {
            return Err(EntityAccessError::Unsupported(
                "a file that only a past revision references (FileReferenceResolver::getReferencingRevision)"
                    .into(),
            ));
        }
    }
    Ok(out)
}

/// `$access_control_handler->createAccess($bundle, $account, [], TRUE)`.
pub fn create_access(
    entity_type: &EntityTypeDefinition,
    bundle: Option<&str>,
    account: &Account,
) -> AccessResult {
    let bundle_text = bundle.unwrap_or_default();
    if entity_type.id == "node" {
        if account.has_permission("bypass node access") {
            return AccessResult::allowed().cache_per_permissions();
        }
        if !account.has_permission("access content") {
            return AccessResult::forbidden(Some("The 'access content' permission is required."))
                .cache_per_permissions();
        }
    }
    let check = match entity_type.id {
        "node" => AccessResult::allowed_if(
            account.has_permission(&format!("create {bundle_text} content")),
            None,
        )
        .cache_per_permissions(),
        "taxonomy_term" => AccessResult::allowed_if_has_permissions(
            account,
            &[
                &format!("create terms in {bundle_text}"),
                "administer taxonomy",
            ],
            Conjunction::Or,
        ),
        "block_content" => AccessResult::allowed_if_has_permissions(
            account,
            &[
                &format!("create {bundle_text} block content"),
                "administer block content",
            ],
            Conjunction::Or,
        ),
        "file" => AccessResult::neutral(None),
        // MediaAccessControlHandler::checkCreateAccess().
        "media" => AccessResult::allowed_if_has_permissions(
            account,
            &[
                "administer media",
                "create media",
                &format!("create {bundle_text} media"),
            ],
            Conjunction::Or,
        ),
        _ => match entity_type.admin_permission {
            Some(p) => AccessResult::allowed_if_has_permission(account, p),
            None => AccessResult::neutral(None),
        },
    };
    // No hook_entity_create_access() results: neutral()->orIf(check).
    let result = AccessResult::neutral(None).or_if(&check);
    if entity_type.id == "node" {
        result.cache_per_permissions()
    } else {
        result
    }
}

/// `fieldAccess($operation, $field_definition, $account, $items, TRUE)` for
/// a field of `entity_type` (`items` = the entity's field, or `None` for a
/// check without items).
///
/// # Errors
///
/// A database error, or an unported case.
pub async fn field_access(
    ctx: &EntityAccessContext<'_>,
    entity_type: &'static EntityTypeDefinition,
    operation: &str,
    field_name: &str,
    account: &Account,
    entity: Option<&ContentEntity>,
) -> Result<AccessResult, EntityAccessError> {
    let base = entity_type.base_field(field_name);
    // `CommentFieldItemList::access()` overrides `FieldItemList::access()`
    // for the view and edit operations of a `comment` field (a
    // configurable field): no access handler, no field access hooks.
    if base.is_none()
        && entity.is_some()
        && matches!(operation, "view" | "edit")
        && configurable_field_type(ctx.conn, entity_type, field_name)
            .await?
            .as_deref()
            == Some("comment")
    {
        return Ok(if operation == "edit" {
            AccessResult::allowed_if_has_permission(account, "administer comments")
        } else {
            AccessResult::allowed_if_has_permission(account, "access comments").or_if(
                &AccessResult::allowed_if_has_permission(account, "post comments"),
            )
        });
    }
    let field_type = base.map(|f| f.field_type).unwrap_or_default();
    // $items->defaultAccess().
    let default = match (entity, field_type) {
        (None, _) => AccessResult::allowed(),
        (Some(_), "changed") => AccessResult::allowed_if(operation != "edit", None),
        (Some(_), "path") if operation == "view" => AccessResult::allowed(),
        (Some(_), "path") => AccessResult::allowed_if_has_permissions(
            account,
            &["create url aliases", "administer url aliases"],
            Conjunction::Or,
        )
        .cache_per_permissions(),
        _ => AccessResult::allowed(),
    };
    if let (Some(e), "edit") = (entity, operation) {
        if Some(field_name) == entity_type.key("id") {
            if !(e.is_new() && field_type == "string") {
                return Ok(
                    AccessResult::forbidden(Some("The entity ID cannot be changed."))
                        .with_dependency(&entity_cacheability(e)),
                );
            }
        } else if Some(field_name) == entity_type.key("uuid") && !e.is_new() {
            return Ok(
                AccessResult::forbidden(Some("The entity UUID cannot be changed."))
                    .with_dependency(&entity_cacheability(e)),
            );
        }
    }
    let entity_default =
        check_field_access(ctx, entity_type, operation, field_name, account, entity).await?;
    let result = default.and_if(&entity_default);
    // content_moderation's hook_entity_field_access() (the one hook result
    // Rupal has, `orIf()` with the default): no edit of the published field
    // of a moderated entity.
    if ctx.content_moderation
        && operation == "edit"
        && entity_type.key("published") == Some(field_name)
        && let Some(e) = entity
        && moderation_workflow(ctx.conn, entity_type.id, &e.bundle())
            .await?
            .is_some()
    {
        return Ok(result.or_if(&AccessResult::forbidden(Some(
            "Cannot edit the published field of moderated entities.",
        ))));
    }
    Ok(result)
}

/// The field type of a configurable field (`field.storage.<type>.<name>`),
/// from the request's field storages ([`crate::memory_cache`]) or the
/// `config` table.
async fn configurable_field_type(
    conn: &Connection,
    entity_type: &'static EntityTypeDefinition,
    field_name: &str,
) -> Result<Option<String>, EntityAccessError> {
    let find = |storages: &[crate::base_field::FieldStorage]| {
        storages
            .iter()
            .find(|s| s.name == field_name)
            .map(|s| s.field_type.clone())
    };
    if let Some(storages) = crate::memory_cache::storages(entity_type.id) {
        return Ok(find(&storages));
    }
    let storages = crate::sql::configurable_field_storages(conn, entity_type.id)
        .await
        .map_err(storage_error)?;
    Ok(find(&storages))
}

/// `checkFieldAccess()` of each handler.
async fn check_field_access(
    ctx: &EntityAccessContext<'_>,
    entity_type: &'static EntityTypeDefinition,
    operation: &str,
    field_name: &str,
    account: &Account,
    entity: Option<&ContentEntity>,
) -> Result<AccessResult, EntityAccessError> {
    let edit = operation == "edit";
    match entity_type.id {
        "node" => {
            if edit && field_name == "status" {
                return Ok(AccessResult::allowed_if_has_permissions(
                    account,
                    &["administer node published status", "administer nodes"],
                    Conjunction::Or,
                ));
            }
            if edit && ["uid", "created", "promote", "sticky"].contains(&field_name) {
                return Ok(AccessResult::allowed_if_has_permission(
                    account,
                    "administer nodes",
                ));
            }
            if edit && ["revision_timestamp", "revision_uid"].contains(&field_name) {
                return Ok(AccessResult::forbidden(None));
            }
            if edit && field_name == "revision_log" {
                if account.has_permission("administer nodes") {
                    return Ok(AccessResult::allowed().cache_per_permissions());
                }
                let Some(node) = entity else {
                    return Err(EntityAccessError::Unsupported(
                        "node revision_log edit access without items (PHP error)".into(),
                    ));
                };
                let new_revision = node_type_new_revision(ctx.conn, &node.bundle()).await?;
                return Ok(AccessResult::allowed_if(new_revision, None).cache_per_permissions());
            }
        }
        "user" => {
            return Ok(user_check_field_access(
                operation, field_name, account, entity,
            ));
        }
        "file" => {
            let create_only = ["uri", "filemime", "filesize"];
            if edit && entity.is_some_and(|e| !e.is_new()) && create_only.contains(&field_name) {
                return Ok(AccessResult::forbidden(None));
            }
            if edit && field_name == "status" {
                return Ok(AccessResult::forbidden(None));
            }
        }
        _ => {}
    }
    base_check_field_access(ctx, entity_type, operation, field_name, account, entity).await
}

/// `EntityAccessControlHandler::checkFieldAccess()`.
async fn base_check_field_access(
    ctx: &EntityAccessContext<'_>,
    entity_type: &'static EntityTypeDefinition,
    operation: &str,
    field_name: &str,
    account: &Account,
    entity: Option<&ContentEntity>,
) -> Result<AccessResult, EntityAccessError> {
    let Some(entity) = entity.filter(|_| operation == "view") else {
        return Ok(AccessResult::allowed());
    };
    if Some(field_name) == entity_type.revision_metadata_key("revision_log_message") {
        let view_revision = access_boxed(*ctx, entity, "view revision".into(), account).await?;
        let update = access_boxed(*ctx, entity, "update".into(), account).await?;
        return Ok(view_revision.or_if(&update));
    }
    Ok(AccessResult::allowed())
}

/// `UserAccessControlHandler::checkFieldAccess()` (no parent call is
/// reached for the fields it names; the others go to the base check, which
/// returns allowed for fields without a revision log).
fn user_check_field_access(
    operation: &str,
    field_name: &str,
    account: &Account,
    entity: Option<&ContentEntity>,
) -> AccessResult {
    if field_name != "pass" && account.has_permission("administer users") {
        return AccessResult::allowed().cache_per_permissions();
    }
    let is_own = entity.is_some_and(|e| e.id().unwrap_or(0) == uid(account));
    match field_name {
        "name" => {
            if operation == "view" || entity.is_some_and(ContentEntity::is_new) {
                AccessResult::allowed().cache_per_permissions()
            } else if is_own && account.has_permission("change own username") {
                AccessResult::allowed()
                    .cache_per_permissions()
                    .cache_per_user()
            } else {
                AccessResult::neutral(None)
            }
        }
        "mail" if operation == "view" && account.has_permission("view user email addresses") => {
            AccessResult::allowed().cache_per_permissions()
        }
        "mail" | "preferred_langcode" | "preferred_admin_langcode" | "timezone" => {
            if operation == "view" {
                AccessResult::allowed_if(is_own, None).cache_per_user()
            } else {
                AccessResult::allowed().cache_per_permissions()
            }
        }
        "pass" if operation == "edit" => AccessResult::allowed(),
        "pass" => AccessResult::forbidden(None),
        "created" if operation == "view" => AccessResult::allowed(),
        "created" | "roles" | "status" | "access" | "login" | "init" => AccessResult::neutral(None),
        _ => AccessResult::allowed(),
    }
}

/// `NodeType::shouldCreateNewRevision()` (`node.type.<bundle>:new_revision`).
async fn node_type_new_revision(
    conn: &Connection,
    bundle: &str,
) -> Result<bool, EntityAccessError> {
    let row = conn
        .fetch_field(
            "SELECT [data] FROM {config} WHERE [collection] = '' AND [name] = :name",
            &rupal_database::args![":name" => format!("node.type.{bundle}")],
        )
        .await?;
    let Some(data) = row.and_then(|v| v.to_php_string()) else {
        return Ok(false);
    };
    let value = rupal_php_compat::unserialize(data.as_bytes())
        .map_err(|e| EntityAccessError::Unsupported(format!("node type config: {e}")))?;
    Ok(matches!(
        value.get("new_revision"),
        Some(rupal_php_compat::Value::Bool(true) | rupal_php_compat::Value::Int(1))
    ))
}

// ---------------------------------------------------------------------------
// Node access grants (`NodeGrantDatabaseStorage`).
// ---------------------------------------------------------------------------

/// `hasImplementations('node_grants')`.
#[must_use]
pub fn has_node_grants(ctx: &EntityAccessContext<'_>) -> bool {
    ctx.hooks
        .is_some_and(HookRegistry::has_implementations::<NodeGrants>)
}

/// `NodeGrantsHelper::nodeAccessGrants($operation, $account)`: the
/// `invokeAll()` results merged per realm (`array_merge_recursive()`), after
/// `['all' => [0]]` (a module's `all` realm replaces it).
#[must_use]
pub fn node_access_grants(
    ctx: &EntityAccessContext<'_>,
    operation: &str,
    account: &Account,
) -> Vec<(String, Vec<i64>)> {
    let mut merged: Vec<(String, Vec<i64>)> = Vec::new();
    if let Some(hooks) = ctx.hooks {
        let mut args = NodeGrantsArgs { account, operation };
        for result in hooks.invoke_all::<NodeGrants>(&mut args) {
            for (realm, gids) in result {
                match merged.iter_mut().find(|(r, _)| *r == realm) {
                    Some((_, list)) => list.extend(gids),
                    None => merged.push((realm, gids)),
                }
            }
        }
    }
    let mut grants = vec![("all".to_owned(), vec![0])];
    for (realm, gids) in merged {
        match grants.iter_mut().find(|(r, _)| *r == realm) {
            Some((_, list)) => *list = gids,
            None => grants.push((realm, gids)),
        }
    }
    grants
}

/// `buildGrantsQueryCondition()`: `(gid IN (...) AND realm = ...) OR ...`.
fn grants_condition(grants: &[(String, Vec<i64>)], prefix: &str) -> Condition {
    let mut or = Condition::or();
    for (realm, gids) in grants {
        if gids.is_empty() {
            continue;
        }
        let mut and = Condition::and();
        and.condition(
            format!("{prefix}gid"),
            CondValue::List(gids.iter().map(|g| DbValue::Int(*g)).collect()),
            "IN",
        );
        and.condition(format!("{prefix}realm"), realm.as_str(), "=");
        or.group(and);
    }
    or
}

/// `NodeGrantDatabaseStorage::access()`.
async fn grant_access(
    ctx: &EntityAccessContext<'_>,
    node: &ContentEntity,
    operation: &str,
    account: &Account,
) -> Result<AccessResult, EntityAccessError> {
    if !["view", "update", "delete"].contains(&operation) {
        return Ok(AccessResult::neutral(None));
    }
    if !has_node_grants(ctx) || node.is_new() {
        if operation == "view" {
            let mut r = AccessResult::allowed_if(is_published(node), None);
            if !node.is_new() {
                r.add_cacheable_dependency(&entity_cacheability(node));
            }
            return Ok(r);
        }
        return Ok(AccessResult::neutral(None));
    }
    let mut query = ctx.conn.select("node_access", None);
    query.add_expression("1", None, Args::new());
    query.condition(&format!("grant_{operation}"), 1, ">=");
    let mut nids = Condition::and();
    nids.condition("nid", node.id().unwrap_or(0), "=");
    nids.condition("langcode", node.langcode(), "=");
    if is_published(node) {
        let mut or = Condition::or();
        or.group(nids);
        or.condition("nid", 0, "=");
        query.condition_group(or);
    } else {
        query.condition_group(nids);
    }
    query.range(0, 1);
    let grants = grants_condition(&node_access_grants(ctx, operation, account), "");
    if !grants.is_empty() {
        query.condition_group(grants);
    }
    let rows = ctx.conn.execute_select(&query).await?;
    let found = rows
        .first()
        .and_then(|r| r.columns().first().map(|(_, v)| v.clone()));
    let truthy =
        found.is_some_and(|v| v.to_php_string().is_some_and(|s| !s.is_empty() && s != "0"));
    let mut result = if truthy {
        AccessResult::allowed()
    } else {
        AccessResult::neutral(None)
    };
    result.add_cache_contexts(&[&format!("user.node_grants:{operation}")]);
    if operation != "view" {
        result.set_cache_max_age(MaxAge::UNCACHEABLE);
    }
    Ok(result)
}

/// `NodeGrantDatabaseStorage::checkAll()`: the number of `nid = 0` view
/// grants of the account (1 without grant modules).
///
/// # Errors
///
/// A database error.
pub async fn check_all_grants(
    ctx: &EntityAccessContext<'_>,
    account: &Account,
) -> Result<i64, EntityAccessError> {
    if !has_node_grants(ctx) {
        return Ok(1);
    }
    let mut query = ctx.conn.select("node_access", None);
    query.add_expression("COUNT(*)", None, Args::new());
    query.condition("nid", 0, "=");
    query.condition("grant_view", 1, ">=");
    let grants = grants_condition(&node_access_grants(ctx, "view", account), "");
    if !grants.is_empty() {
        query.condition_group(grants);
    }
    let rows = ctx.conn.execute_select(&query).await?;
    Ok(rows
        .first()
        .and_then(|r| r.columns().first().and_then(|(_, v)| v.as_i64()))
        .unwrap_or(0))
}

/// The `EXISTS` condition that `query_node_access_alter` adds to a query
/// whose base table alias is `alias` (`node` table), or `None` when the
/// query is not altered (`bypass node access`, no grant modules, or a
/// global view grant).
///
/// # Errors
///
/// A database error.
pub async fn node_access_query_condition(
    ctx: &EntityAccessContext<'_>,
    operation: &str,
    account: &Account,
    alias: &str,
    langcode: Option<&str>,
) -> Result<Option<Select>, EntityAccessError> {
    if account.has_permission("bypass node access") || !has_node_grants(ctx) {
        return Ok(None);
    }
    if operation == "view" && check_all_grants(ctx, account).await? != 0 {
        return Ok(None);
    }
    let grants = grants_condition(&node_access_grants(ctx, operation, account), "na.");
    let mut sub = ctx.conn.select("node_access", Some("na"));
    sub.fields("na", &["nid"]);
    if !grants.is_empty() {
        sub.condition_group(grants);
    }
    sub.condition(&format!("na.grant_{operation}"), 1, ">=");
    if ctx.multilingual {
        match langcode {
            None => sub.condition("na.fallback", 1, "="),
            Some(l) => sub.condition("na.langcode", l, "="),
        };
    }
    sub.where_(&format!("[{alias}].[nid] = [na].[nid]"), Args::new());
    Ok(Some(sub))
}

/// `NodeAccessControlHandler::acquireGrants()`: the grants of the modules
/// (`hook_node_access_records()`), else the default `all` view grant for a
/// published node.
#[must_use]
pub fn acquire_grants(ctx: &EntityAccessContext<'_>, node: &ContentEntity) -> Vec<NodeGrant> {
    let mut grants = Vec::new();
    if let Some(hooks) = ctx.hooks {
        let mut args = NodeAccessRecordsArgs { node };
        for result in hooks.invoke_all::<NodeAccessRecords>(&mut args) {
            grants.extend(result);
        }
    }
    if grants.is_empty() && is_published(node) {
        grants.push(NodeGrant {
            realm: "all".into(),
            gid: 0,
            grant_view: true,
            grant_update: false,
            grant_delete: false,
            langcode: None,
        });
    }
    grants
}

/// `NodeGrantDatabaseStorage::write($node, $grants)` (delete, then insert;
/// only while a module implements `hook_node_grants()`). Default
/// translation only (no language module).
///
/// # Errors
///
/// A database error.
pub async fn write_grants(
    ctx: &EntityAccessContext<'_>,
    node: &ContentEntity,
    grants: &[NodeGrant],
) -> Result<(), EntityAccessError> {
    let nid = node.id().unwrap_or(0);
    ctx.conn
        .query(
            "DELETE FROM {node_access} WHERE [nid] = :nid",
            &rupal_database::args![":nid" => nid],
        )
        .await?;
    if grants.is_empty() || !has_node_grants(ctx) {
        return Ok(());
    }
    let fallback = node.langcode();
    for g in grants {
        if !(g.grant_view || g.grant_update || g.grant_delete) {
            continue;
        }
        let langcode = g.langcode.clone().unwrap_or_else(|| fallback.clone());
        ctx.conn
            .query(
                "INSERT INTO {node_access} ([nid], [langcode], [fallback], [realm], [gid], [grant_view], [grant_update], [grant_delete]) VALUES (:nid, :langcode, :fallback, :realm, :gid, :v, :u, :d)",
                &rupal_database::args![
                    ":nid" => nid,
                    ":langcode" => langcode.clone(),
                    ":fallback" => i64::from(langcode == fallback),
                    ":realm" => g.realm.clone(),
                    ":gid" => g.gid,
                    ":v" => i64::from(g.grant_view),
                    ":u" => i64::from(g.grant_update),
                    ":d" => i64::from(g.grant_delete),
                ],
            )
            .await?;
    }
    Ok(())
}
