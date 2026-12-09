//! content_moderation's runtime on entity saves: the states and transitions of a `content_moderation`
//! workflow, `EntityOperations::entityPresave()` (new revision, default
//! revision flag and published status from the moderation state),
//! `entityInsert()`/`entityUpdate()` (`updateOrCreateFromEntity()`: the
//! `content_moderation_state` entity and its revisions), `entityDelete()`,
//! `ModerationInformation::getOriginalState()` and the `ModerationState`
//! constraint (`ModerationStateConstraintValidator`).
//!
//! The access side (`update` access, `LatestRevisionCheck`) is in
//! [`crate::access`].

use rupal_database::{Connection, Value as DbValue};
use rupal_php_compat::Value;

use crate::access::{ModerationWorkflow, moderation_state_id};
use crate::save::{ContentEntity, SaveContext};
use crate::sql::{SqlContentEntityStorage, SqlStorageError};

/// A state of a `content_moderation` workflow (`ContentModerationState`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkflowState {
    /// The state ID.
    pub id: String,
    /// `label`.
    pub label: String,
    /// `weight`.
    pub weight: i64,
    /// `published`.
    pub published: bool,
    /// `default_revision`.
    pub default_revision: bool,
}

/// A transition of a workflow (`Transition`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkflowTransition {
    /// The transition ID.
    pub id: String,
    /// `label`.
    pub label: String,
    /// `from` (state IDs).
    pub from: Vec<String>,
    /// `to` (state ID).
    pub to: String,
    /// `weight`.
    pub weight: i64,
}

fn key_str(k: &rupal_php_compat::ArrayKey) -> String {
    String::from_utf8_lossy(&k.to_php_string()).into_owned()
}

fn as_bool(v: Option<&Value>) -> bool {
    matches!(v, Some(Value::Bool(true))) || matches!(v, Some(Value::Int(i)) if *i != 0)
}

fn as_int(v: Option<&Value>) -> i64 {
    match v {
        Some(Value::Int(i)) => *i,
        Some(v) => v.as_str().and_then(|s| s.parse().ok()).unwrap_or(0),
        None => 0,
    }
}

fn as_string(v: Option<&Value>) -> String {
    v.and_then(Value::as_str).unwrap_or_default().to_owned()
}

/// `WorkflowTypeBase::labelWeightMultisort()`: weight, then label.
fn sort_by_weight_label<T>(items: &mut [T], key: impl Fn(&T) -> (i64, String)) {
    items.sort_by_key(|a| key(a));
}

impl ModerationWorkflow {
    /// `getStates()` in PHP's order (weight, then label).
    #[must_use]
    pub fn states(&self) -> Vec<WorkflowState> {
        let Some(Value::Array(states)) = self.type_settings.get("states") else {
            return Vec::new();
        };
        let mut out: Vec<WorkflowState> = states
            .iter()
            .map(|(k, s)| WorkflowState {
                id: key_str(k),
                label: as_string(s.get("label")),
                weight: as_int(s.get("weight")),
                published: as_bool(s.get("published")),
                default_revision: as_bool(s.get("default_revision")),
            })
            .collect();
        sort_by_weight_label(&mut out, |s| (s.weight, s.label.clone()));
        out
    }

    /// `getState($id)`.
    #[must_use]
    pub fn state(&self, id: &str) -> Option<WorkflowState> {
        self.states().into_iter().find(|s| s.id == id)
    }

    /// `getTransitions()` in PHP's order (weight, then label).
    #[must_use]
    pub fn transitions(&self) -> Vec<WorkflowTransition> {
        let Some(Value::Array(transitions)) = self.type_settings.get("transitions") else {
            return Vec::new();
        };
        let mut out: Vec<WorkflowTransition> = transitions
            .iter()
            .map(|(k, t)| WorkflowTransition {
                id: key_str(k),
                label: as_string(t.get("label")),
                from: match t.get("from") {
                    Some(Value::Array(f)) => f.iter().map(|(_, v)| as_string(Some(v))).collect(),
                    _ => Vec::new(),
                },
                to: as_string(t.get("to")),
                weight: as_int(t.get("weight")),
            })
            .collect();
        sort_by_weight_label(&mut out, |t| (t.weight, t.label.clone()));
        out
    }

    /// `State::canTransitionTo()` / `getTransitionFromStateToState()`.
    #[must_use]
    pub fn transition_from_to(&self, from: &str, to: &str) -> Option<WorkflowTransition> {
        self.transitions()
            .into_iter()
            .find(|t| t.to == to && t.from.iter().any(|f| f == from))
    }

    /// `StateTransitionValidation::getValidTransitions()`: the transitions
    /// from `from` whose `use <workflow> transition <id>` permission the
    /// account has.
    #[must_use]
    pub fn valid_transitions(
        &self,
        from: &str,
        has_permission: impl Fn(&str) -> bool,
    ) -> Vec<WorkflowTransition> {
        self.transitions()
            .into_iter()
            .filter(|t| t.from.iter().any(|f| f == from))
            .filter(|t| has_permission(&format!("use {} transition {}", self.id, t.id)))
            .collect()
    }
}

/// `ModerationInformation::isDefaultRevisionPublished()`: the moderation
/// state of the stored default revision (of the entity itself when it is
/// new) is a published state.
///
/// # Errors
///
/// A database error.
pub async fn is_default_revision_published(
    conn: &Connection,
    entity: &ContentEntity,
    workflow: &ModerationWorkflow,
) -> Result<bool, SqlStorageError> {
    let stored = match entity.id() {
        Some(id) if !entity.is_new() => {
            let storage = SqlContentEntityStorage::new(conn, entity.entity_type()).await?;
            storage.load_entity(id).await?
        }
        _ => None,
    };
    let state = match &stored {
        Some(default) => moderation_state_id(conn, default, workflow).await,
        None => match entity.moderation_state() {
            Some(s) => Ok(s.to_owned()),
            None => moderation_state_id(conn, entity, workflow).await,
        },
    }
    .map_err(|e| SqlStorageError::Query(e.to_string()))?;
    Ok(workflow.state(&state).is_some_and(|s| s.published))
}

/// `ModerationStateFieldItemList::computeValue()`: the value set on the
/// entity, else the state of its `content_moderation_state` revision (the
/// initial state for a new entity); `None` for a bundle no workflow
/// moderates (an empty list).
///
/// # Errors
///
/// A database error.
pub async fn computed_state(
    conn: &Connection,
    entity: &ContentEntity,
) -> Result<Option<String>, SqlStorageError> {
    if let Some(s) = entity.moderation_state() {
        return Ok((!s.is_empty()).then(|| s.to_owned()));
    }
    let Some(workflow) =
        crate::access::moderation_workflow(conn, entity.entity_type().id, &entity.bundle())
            .await
            .map_err(|e| SqlStorageError::Query(e.to_string()))?
    else {
        return Ok(None);
    };
    moderation_state_id(conn, entity, &workflow)
        .await
        .map(Some)
        .map_err(|e| SqlStorageError::Query(e.to_string()))
}

/// `$entity->set('moderation_state', $state)` on a moderated entity:
/// `ModerationStateFieldItemList::setValue()` with
/// `updateModeratedEntity()`'s published status of a state the workflow
/// has (the default revision flag follows in [`presave`]).
pub fn set_state(entity: &mut ContentEntity, workflow: &ModerationWorkflow, state: &str) {
    if let Some(s) = workflow.state(state)
        && let Some(field) = entity.entity_type().key("published")
    {
        entity.set(
            field,
            vec![vec![("value".into(), DbValue::Int(i64::from(s.published)))]],
        );
    }
    entity.set_moderation_state(Some(state.to_owned()));
}

/// `ModerationInformation::getOriginalState()`: the state of the loaded
/// revision of an existing entity, else the initial state.
///
/// # Errors
///
/// A database error.
pub async fn original_state(
    conn: &Connection,
    entity: &ContentEntity,
    workflow: &ModerationWorkflow,
) -> Result<WorkflowState, SqlStorageError> {
    let initial = || workflow.state(&workflow.initial_state(entity));
    let mut state = None;
    if !entity.is_new()
        && let Some(loaded) = entity.loaded_revision_id()
    {
        let storage = SqlContentEntityStorage::new(conn, entity.entity_type()).await?;
        if let Some(original) = storage.load_revision_entity(loaded).await? {
            let id = moderation_state_id(conn, &original, workflow)
                .await
                .map_err(|e| SqlStorageError::Query(e.to_string()))?;
            state = workflow.state(&id);
        }
    }
    state.or_else(initial).ok_or_else(|| {
        SqlStorageError::Config(format!("workflow {}: no initial state", workflow.id))
    })
}

/// The violation of the `ModerationState` constraint
/// (`ModerationStateConstraintValidator::validate()`), as the message with
/// its placeholders replaced, or `None`.
///
/// # Errors
///
/// A database error.
pub async fn validate_state(
    conn: &Connection,
    entity: &ContentEntity,
    workflow: &ModerationWorkflow,
    has_permission: impl Fn(&str) -> bool,
) -> Result<Option<String>, SqlStorageError> {
    let new_id = match entity.moderation_state() {
        Some(s) => s.to_owned(),
        None => moderation_state_id(conn, entity, workflow)
            .await
            .map_err(|e| SqlStorageError::Query(e.to_string()))?,
    };
    if new_id.is_empty() {
        return Ok(Some("This value should not be null.".into()));
    }
    let esc = rupal_component::html::escape;
    let Some(new_state) = workflow.state(&new_id) else {
        return Ok(Some(format!(
            "State <em class=\"placeholder\">{}</em> does not exist on <em class=\"placeholder\">{}</em> workflow",
            esc(&new_id),
            esc(&workflow.label)
        )));
    };
    let original = original_state(conn, entity, workflow).await?;
    let Some(transition) = workflow.transition_from_to(&original.id, &new_state.id) else {
        return Ok(Some(format!(
            "Invalid state transition from <em class=\"placeholder\">{}</em> to <em class=\"placeholder\">{}</em>",
            esc(&original.label),
            esc(&new_state.label)
        )));
    };
    // StateTransitionValidation::isTransitionValid().
    if !has_permission(&format!("use {} transition {}", workflow.id, transition.id)) {
        return Ok(Some(format!(
            "You do not have access to transition from <em class=\"placeholder\">{}</em> to <em class=\"placeholder\">{}</em>",
            esc(&original.label),
            esc(&new_state.label)
        )));
    }
    Ok(None)
}

/// `EntityOperations::entityPresave()` with `ModerationHandler::onPresave()`
/// (and `ModerationStateFieldItemList::updateModeratedEntity()`): a new
/// revision, the default revision flag (new entity, a default revision
/// state, or an unpublished default revision) and the published status of
/// the state. Returns the moderation state ID.
///
/// # Errors
///
/// A database error.
pub async fn presave(
    conn: &Connection,
    entity: &mut ContentEntity,
    workflow: &ModerationWorkflow,
) -> Result<String, SqlStorageError> {
    let state_id = match entity.moderation_state() {
        Some(s) if !s.is_empty() => s.to_owned(),
        _ => moderation_state_id(conn, entity, workflow)
            .await
            .map_err(|e| SqlStorageError::Query(e.to_string()))?,
    };
    let Some(state) = workflow.state(&state_id) else {
        return Err(SqlStorageError::Config(format!(
            "content_moderation: state {state_id} does not exist on the workflow {}",
            workflow.id
        )));
    };
    let update_default = entity.is_new()
        || state.default_revision
        || !is_default_revision_published(conn, entity, workflow).await?;
    entity.set_new_revision(true);
    entity.set_default_revision(update_default);
    if let Some(field) = entity.entity_type().key("published") {
        entity.set(
            field,
            vec![vec![(
                "value".into(),
                DbValue::Int(i64::from(state.published)),
            )]],
        );
    }
    entity.set_moderation_state(Some(state_id.clone()));
    Ok(state_id)
}

/// `EntityOperations::updateOrCreateFromEntity()` after the moderated
/// entity was saved: loads the `content_moderation_state` revision of the
/// entity's loaded revision (`loaded_revision`, `None` for a new entity),
/// adds a revision when the entity has a new revision (default when the
/// entity's revision is), or creates the entity; sets
/// `content_entity_revision_id` and `moderation_state` and saves it.
///
/// # Errors
///
/// A database error.
pub async fn update_or_create_state(
    conn: &Connection,
    entity: &ContentEntity,
    langcode: &str,
    loaded_revision: Option<i64>,
    workflow: &ModerationWorkflow,
    state: &str,
    ctx: &SaveContext<'_>,
) -> Result<(), SqlStorageError> {
    let Some(t) = crate::entity_type::entity_type("content_moderation_state") else {
        return Err(SqlStorageError::Config(
            "no content_moderation_state entity type".into(),
        ));
    };
    let storage = SqlContentEntityStorage::new(conn, t).await?;
    let id = entity.id().unwrap_or(0);
    let vid = entity.revision_id().unwrap_or(id);
    let lookup = loaded_revision.unwrap_or(vid);
    let existing = conn
        .fetch_field(
            "SELECT [revision_id] FROM {content_moderation_state_field_revision} \
             WHERE [content_entity_type_id] = :type AND [content_entity_id] = :id \
             AND [workflow] = :workflow AND [content_entity_revision_id] = :rev \
             ORDER BY [revision_id]",
            &rupal_database::args![
                ":type" => entity.entity_type().id,
                ":id" => id,
                ":workflow" => workflow.id.as_str(),
                ":rev" => lookup,
            ],
        )
        .await?
        .and_then(|v| v.as_i64().or_else(|| v.to_php_string()?.parse().ok()));
    let mut new_revision = false;
    let mut cms = match existing {
        Some(rev) => {
            let mut cms = storage.load_revision_entity(rev).await?.ok_or_else(|| {
                SqlStorageError::Config(format!("content_moderation_state revision {rev}"))
            })?;
            let linked = cms
                .get_value("content_entity_revision_id", "value")
                .and_then(DbValue::as_i64);
            new_revision = linked != Some(vid);
            // loadFromModeratedEntity(): the translation of the saved one.
            cms.switch_translation(langcode);
            cms
        }
        None => {
            storage
                .create(
                    &[
                        (
                            "content_entity_type_id".into(),
                            Value::str(entity.entity_type().id),
                        ),
                        ("content_entity_id".into(), Value::Int(id)),
                        ("langcode".into(), Value::str(&entity.langcode())),
                        ("workflow".into(), Value::str(&workflow.id)),
                    ],
                    ctx,
                )
                .await?
        }
    };
    // Sync translations: the default translation's language, or the
    // translation of the saved (non-default) translation.
    if langcode == entity.langcode() {
        cms.switch_translation(langcode);
        cms.set(
            "langcode",
            vec![vec![("value".into(), DbValue::Str(entity.langcode()))]],
        );
    } else if !cms.switch_translation(langcode) {
        cms.add_translation(langcode);
    }
    if new_revision {
        // createRevision($state, $entity->isDefaultRevision()): the active
        // translation is affected (enforced).
        cms.set_new_revision(true);
        cms.set_default_revision(entity.is_default_revision());
        cms.set(
            "revision_translation_affected",
            vec![vec![("value".into(), DbValue::Int(1))]],
        );
    }
    cms.set(
        "content_entity_revision_id",
        vec![vec![("value".into(), DbValue::Int(vid))]],
    );
    cms.set(
        "moderation_state",
        vec![vec![("value".into(), DbValue::Str(state.to_owned()))]],
    );
    Box::pin(storage.save(&mut cms, ctx)).await?;
    Ok(())
}

/// `EntityOperations::entityDelete()`: deletes the `content_moderation_state`
/// entity of a deleted moderated entity (all its revisions and
/// translations).
///
/// # Errors
///
/// A database error.
pub async fn delete_state(
    conn: &Connection,
    entity_type: &str,
    id: i64,
) -> Result<(), SqlStorageError> {
    let ids: Vec<i64> = conn
        .fetch_all(
            "SELECT DISTINCT [id] FROM {content_moderation_state_field_revision} \
             WHERE [content_entity_type_id] = :type AND [content_entity_id] = :id",
            &rupal_database::args![":type" => entity_type, ":id" => id],
        )
        .await?
        .iter()
        .filter_map(|r| r.get("id").and_then(DbValue::as_i64))
        .collect();
    for cms in &ids {
        for table in [
            "content_moderation_state_field_revision",
            "content_moderation_state_field_data",
            "content_moderation_state_revision",
            "content_moderation_state",
        ] {
            let mut q = conn.delete(table);
            q.condition("id", *cms, "=");
            conn.execute_delete(&q).await?;
        }
    }
    if !ids.is_empty() {
        let mut tags = vec!["content_moderation_state_list".to_owned()];
        tags.extend(ids.iter().map(|i| format!("content_moderation_state:{i}")));
        rupal_cache::invalidate_tags_now(conn, &tags)
            .await
            .map_err(|e| SqlStorageError::Config(format!("cache tags: {e}")))?;
        crate::memory_cache::reset_cache(conn, "content_moderation_state", &ids).await;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The `editorial` workflow of the standard profile (from the Drupal
    /// source of the oracle tier; `None`, a recorded skip, without it).
    fn editorial() -> Option<ModerationWorkflow> {
        let root = rupal_test_support::drupal_root()?;
        let raw = std::fs::read(
            root.join("core/profiles/standard/config/optional/workflows.workflow.editorial.yml"),
        )
        .expect("editorial workflow");
        let value = rupal_yaml::decode(&raw).expect("editorial yaml");
        Some(ModerationWorkflow {
            id: "editorial".into(),
            label: "Editorial".into(),
            type_settings: value.get("type_settings").cloned().expect("type_settings"),
        })
    }

    #[test]
    fn states_and_transitions_in_weight_order() {
        let Some(w) = editorial() else {
            return;
        };
        let ids: Vec<String> = w.states().into_iter().map(|s| s.id).collect();
        assert_eq!(ids, ["draft", "published", "archived"]);
        let draft = w.state("draft").expect("draft");
        assert!(!draft.published && !draft.default_revision);
        let archived = w.state("archived").expect("archived");
        assert!(!archived.published && archived.default_revision);
        let ids: Vec<String> = w.transitions().into_iter().map(|t| t.id).collect();
        assert_eq!(
            ids,
            [
                "create_new_draft",
                "publish",
                "archive",
                "archived_draft",
                "archived_published"
            ]
        );
    }

    #[test]
    fn valid_transitions_need_the_permission() {
        let Some(w) = editorial() else {
            return;
        };
        let all: Vec<String> = w
            .valid_transitions("published", |_| true)
            .into_iter()
            .map(|t| t.id)
            .collect();
        assert_eq!(all, ["create_new_draft", "publish", "archive"]);
        let some: Vec<String> = w
            .valid_transitions("published", |p| p == "use editorial transition archive")
            .into_iter()
            .map(|t| t.id)
            .collect();
        assert_eq!(some, ["archive"]);
        assert_eq!(
            w.transition_from_to("archived", "draft").map(|t| t.id),
            Some("archived_draft".into())
        );
        assert!(w.transition_from_to("draft", "archived").is_none());
    }
}
