//! content_moderation in entity forms:
//! the computed `moderation_state` base field and its form display default
//! (`EntityTypeInfo::entityBaseFieldInfo()`), the request data of the
//! `moderation_state_default` widget (`ModerationStateWidget::formElement()`),
//! `EntityTypeInfo::entityPrepareForm()` and `formAlter()`, the
//! `ModerationState` constraint and `bundleFormRedirect()`.

use rupal_database::Value as DbValue;
use rupal_entity::access::ModerationWorkflow;
use rupal_entity::moderation::{WorkflowState, original_state, validate_state};
use rupal_entity::save::ContentEntity;
use rupal_field::definitions::{FieldDefinition, FieldDefinitionKind, FieldStorageDefinition};
use rupal_field::entity_view::FieldDisplayDefault;
use rupal_field::widget::{FormDisplay, MODERATION_WIDGET_DATA, moderation_widget_data};
use rupal_form::FormState;
use rupal_form::php::{self, t as tr};
use rupal_page::{PageAccount, PageError};
use rupal_php_compat::{PhpArray, Value};

/// The entity types whose forms build the moderation parts; a moderated bundle of another type
/// answers 501 ([`crate::edit_denied_fields`]).
pub const FORM_ENTITY_TYPES: &[&str] = &["node", "taxonomy_term", "block_content", "media"];

/// The moderation parts of an entity form.
#[derive(Debug, Clone)]
pub struct ModerationFormParts {
    /// The workflow that moderates the bundle.
    pub workflow: ModerationWorkflow,
    /// The moderation state of the form's entity (the `moderation_state`
    /// value: the loaded revision's state, the initial state of a new one).
    pub entity_state: WorkflowState,
}

fn setup(e: impl std::fmt::Display) -> PageError {
    PageError::Setup(e.to_string())
}

/// The workflow that moderates the entity's bundle, if any.
///
/// # Errors
///
/// A database error.
pub async fn workflow(
    conn: &rupal_database::Connection,
    entity: &ContentEntity,
) -> Result<Option<ModerationWorkflow>, PageError> {
    rupal_entity::access::moderation_workflow(conn, entity.entity_type().id, &entity.bundle())
        .await
        .map_err(setup)
}

/// The `form` display default of the computed `moderation_state` base field
/// (`moderation_state_default`, weight 100, display configurable).
#[must_use]
pub fn form_display_default() -> FieldDisplayDefault {
    let mut options = PhpArray::new();
    options.insert("type", Value::str("moderation_state_default"));
    options.insert("weight", Value::Int(100));
    options.insert("settings", Value::Array(PhpArray::new()));
    FieldDisplayDefault {
        name: "moderation_state".into(),
        configurable: true,
        options,
    }
}

/// The `moderation_state` base field definition (`string`, computed,
/// translatable).
#[must_use]
pub fn field_definition() -> FieldDefinition {
    FieldDefinition {
        name: "moderation_state".into(),
        kind: FieldDefinitionKind::BaseField,
        field_type: "string".into(),
        label: Some("Moderation state".into()),
        description: Some("The moderation state of this piece of content.".into()),
        required: false,
        translatable: true,
        computed: true,
        read_only: false,
        target_bundle: None,
        settings: PhpArray::new(),
        default_value: PhpArray::new(),
        default_value_callback: None,
        storage: FieldStorageDefinition {
            provider: "content_moderation".into(),
            base_field: true,
            cardinality: 1,
            revisionable: false,
            translatable: true,
            custom_storage: true,
            unique_storage_id: "moderation_state".into(),
            main_property: Some("value"),
            property_names: vec!["value".into()],
            settings: PhpArray::new(),
            schema: None,
        },
    }
}

/// `EntityTypeInfo::entityPrepareForm()` (edit forms of existing entities:
/// `createRevision($entity, FALSE)` with the loaded revision ID kept) and
/// the widget data of the `moderation_state` component of `display`
/// (`ModerationStateWidget::formElement()`: the original state, the valid
/// transitions of the account from the loaded revision's state).
///
/// # Errors
///
/// A database error.
pub async fn prepare_form(
    conn: &rupal_database::Connection,
    account: &PageAccount,
    entity: &mut ContentEntity,
    workflow: ModerationWorkflow,
    display: &mut FormDisplay,
) -> Result<ModerationFormParts, PageError> {
    if !entity.is_new() {
        entity.set_new_revision(true);
        entity.set_default_revision(false);
        entity.set(
            "revision_translation_affected",
            vec![vec![("value".into(), DbValue::Int(1))]],
        );
    }
    // The widget: getOriginalState() and the transitions of the original
    // entity (the loaded revision; a new entity's original state).
    let original = original_state(conn, entity, &workflow)
        .await
        .map_err(setup)?;
    let entity_state = original.clone();
    let transitions = workflow.valid_transitions(&original.id, |p| account.has_permission(p));
    let mut options = Vec::new();
    let mut default_value = entity_state.id.clone();
    for t in &transitions {
        let Some(to) = workflow.state(&t.to) else {
            continue;
        };
        if to.id == original.id {
            default_value.clone_from(&original.id);
        }
        if !options
            .iter()
            .any(|(id, _): &(String, String)| *id == to.id)
        {
            options.push((to.id.clone(), to.label.clone()));
        }
    }
    if let Some(c) = display
        .components
        .iter_mut()
        .find(|c| c.name == "moderation_state")
    {
        c.settings.insert(
            MODERATION_WIDGET_DATA,
            moderation_widget_data(&original.label, &options, &default_value, entity.is_new()),
        );
    }
    Ok(ModerationFormParts {
        workflow,
        entity_state,
    })
}

/// `ModerationHandlerInterface::enforceRevisionsEntityFormAlter()` of the
/// moderation handler of an entity type.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RevisionEnforcement {
    /// `NodeModerationHandler`: "Revisions are required."
    Node,
    /// `BlockContentModerationHandler`, `TaxonomyTermModerationHandler`:
    /// "Revisions must be required when moderation is enabled."
    Required,
    /// `ModerationHandler` (media and the other entity types): nothing.
    Generic,
}

impl RevisionEnforcement {
    /// The moderation handler of `entity_type` (the `moderation_handlers`
    /// of `EntityTypeInfo`).
    #[must_use]
    pub fn of(entity_type: &str) -> Self {
        match entity_type {
            "node" => Self::Node,
            "block_content" | "taxonomy_term" => Self::Required,
            _ => Self::Generic,
        }
    }
}

/// The first step of the moderation parts of the form of an entity that
/// is not a node: the workflow of the
/// bundle, and the computed `moderation_state` field with its form display
/// default added to `fields` and `defaults`
/// (`EntityTypeInfo::entityBaseFieldInfo()`). Call it before the form
/// display is collected, then [`prepare_form`] with the display.
///
/// # Errors
///
/// A database error.
pub async fn add_field(
    conn: &rupal_database::Connection,
    entity: &ContentEntity,
    fields: &mut Vec<FieldDefinition>,
    defaults: &mut Vec<FieldDisplayDefault>,
) -> Result<Option<ModerationWorkflow>, PageError> {
    let w = workflow(conn, entity).await?;
    if w.is_some() {
        fields.push(field_definition());
        defaults.push(form_display_default());
    }
    Ok(w)
}

/// `ContentModerationRouteSubscriber`: the entity form routes of a
/// moderated entity type load the latest translation-affecting revision
/// (`load_latest_revision`, `EntityRepository::getActive()`). `entity` is
/// the default revision the route loaded.
///
/// # Errors
///
/// A database error.
pub async fn active_revision(
    conn: &rupal_database::Connection,
    entity: ContentEntity,
    langcode: &str,
) -> Result<ContentEntity, PageError> {
    let Some(id) = entity.id() else {
        return Ok(entity);
    };
    if workflow(conn, &entity).await?.is_none() {
        return Ok(entity);
    }
    let storage = rupal_entity::sql::SqlContentEntityStorage::new(conn, entity.entity_type())
        .await
        .map_err(setup)?;
    Ok(storage
        .load_active_entity(id, Some(langcode))
        .await
        .map_err(setup)?
        .unwrap_or(entity))
}

/// `EntityTypeInfo::bundleFormRedirect()` after the save of a moderated
/// entity edit form: the latest version route of the saved entity `id`
/// when it now has a pending revision.
///
/// # Errors
///
/// A database error.
pub async fn bundle_form_redirect(
    conn: &rupal_database::Connection,
    entity_type: &'static str,
    id: i64,
    state: &mut FormState,
) -> rupal_form::Result<()> {
    let form_err = |e: PageError| rupal_form::FormError::Logic(format!("{e:?}"));
    let t = rupal_entity::entity_type::entity_type(entity_type)
        .ok_or_else(|| rupal_form::FormError::Logic(format!("no entity type {entity_type}")))?;
    let storage = rupal_entity::sql::SqlContentEntityStorage::new(conn, t)
        .await
        .map_err(|e| form_err(setup(e)))?;
    let Some(default) = storage
        .load_entity(id)
        .await
        .map_err(|e| form_err(setup(e)))?
    else {
        return Ok(());
    };
    if rupal_entity::access::pending_revision(conn, &default)
        .await
        .map_err(|e| form_err(setup(e)))?
        .is_some()
    {
        let mut params = PhpArray::new();
        params.insert(entity_type, Value::Int(id));
        state.set_redirect(&format!("entity.{entity_type}.latest_version"), params);
    }
    Ok(())
}

/// `EntityTypeInfo::formAlter()` of a moderated entity edit form
/// (`enforceRevisionsEntityFormAlter()` of the entity type's moderation
/// handler: the revision checkbox disabled and checked; the widget in the
/// footer of the `edit`/`default` operations; the state label in place of
/// the published status of the meta region).
pub fn form_alter(
    form: &mut PhpArray,
    parts: &ModerationFormParts,
    revisions: RevisionEnforcement,
) {
    // Literal strings: the catalog extractor reads `t()` calls.
    let description = match revisions {
        RevisionEnforcement::Node => Some(tr("Revisions are required.", &[])),
        RevisionEnforcement::Required => Some(tr(
            "Revisions must be required when moderation is enabled.",
            &[],
        )),
        RevisionEnforcement::Generic => None,
    };
    if let Some(description) = description
        && let Some(Value::Array(revision)) = form.get_mut("revision")
    {
        revision.insert("#disabled", Value::Bool(true));
        revision.insert("#default_value", Value::Bool(true));
        revision.insert("#description", description);
    }
    if form.contains_key("footer")
        && let Some(Value::Array(widget)) = form.get_mut("moderation_state")
    {
        widget.insert("#group", Value::str("footer"));
    }
    if let Some(Value::Array(meta)) = form.get_mut("meta")
        && let Some(Value::Array(published)) = meta.get_mut("published")
    {
        published.insert("#markup", Value::str(&parts.entity_state.label));
    }
}

/// The submitted moderation state (`moderation_state[0][state]`, set as
/// the item value by `ModerationStateWidget::validateElement()`).
#[must_use]
pub fn submitted_state(state: &FormState) -> Option<String> {
    match state.values.get("moderation_state") {
        Some(Value::Array(deltas)) => match deltas.get(0) {
            Some(Value::Array(item)) => item
                .get("state")
                .or_else(|| item.get("value"))
                .map(php::to_str),
            _ => None,
        },
        _ => None,
    }
}

/// `ContentEntityForm::validateForm()` for the `ModerationState`
/// constraint: the violation message, flagged on the widget.
///
/// # Errors
///
/// A database error.
pub async fn validate(
    conn: &rupal_database::Connection,
    account: &PageAccount,
    entity: &ContentEntity,
    workflow: &ModerationWorkflow,
    state: &mut FormState,
) -> rupal_form::Result<()> {
    let violation = validate_state(conn, entity, workflow, |p| account.has_permission(p))
        .await
        .map_err(|e| rupal_form::FormError::Logic(e.to_string()))?;
    if let Some(message) = violation {
        state.set_error_by_name(
            "moderation_state",
            rupal_render::markup::markup_value(&message),
        )?;
    }
    Ok(())
}

/// `EntityTypeInfo::bundleFormRedirect()`: the latest version route of a
/// saved entity that now has a pending revision.
///
/// # Errors
///
/// A database error.
pub async fn has_pending_revision(
    conn: &rupal_database::Connection,
    entity: &ContentEntity,
) -> Result<bool, PageError> {
    let Some(id) = entity.id() else {
        return Ok(false);
    };
    let storage = rupal_entity::sql::SqlContentEntityStorage::new(conn, entity.entity_type())
        .await
        .map_err(setup)?;
    let Some(default) = storage.load_entity(id).await.map_err(setup)? else {
        return Ok(false);
    };
    Ok(rupal_entity::access::pending_revision(conn, &default)
        .await
        .map_err(setup)?
        .is_some())
}

/// `EntityModerationForm` (`content_moderation_entity_moderation_form`):
/// the moderation control of the latest version page and of the
/// canonical page of an unpublished latest revision
/// (`EntityOperations::entityView()`, the `content_moderation_control`
/// extra field).
#[derive(Clone)]
pub struct EntityModerationForm {
    /// The viewed revision (the latest translation-affecting one).
    pub entity: ContentEntity,
    /// The workflow of the entity's bundle.
    pub workflow: ModerationWorkflow,
    /// `$entity->moderation_state->value` with its label.
    pub current: Option<WorkflowState>,
    /// The target states of the valid transitions (ID, label), without
    /// self-transitions.
    pub target_states: Vec<(String, String)>,
    /// The services of the request.
    pub services: rupal_page::RequestServices,
    /// The site default language.
    pub default_langcode: String,
}

impl std::fmt::Debug for EntityModerationForm {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("EntityModerationForm")
            .field("entity_type", &self.entity.entity_type().id)
            .field("id", &self.entity.id())
            .finish_non_exhaustive()
    }
}

impl EntityModerationForm {
    /// The form of `entity` for `account`
    /// (`StateTransitionValidation::getValidTransitions()`).
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn new(
        account: &PageAccount,
        entity: ContentEntity,
        workflow: ModerationWorkflow,
        services: rupal_page::RequestServices,
        default_langcode: String,
    ) -> Result<Self, PageError> {
        let current_id =
            rupal_entity::access::moderation_state_id(&services.conn, &entity, &workflow)
                .await
                .map_err(setup)?;
        let mut target_states: Vec<(String, String)> = Vec::new();
        for t in workflow.valid_transitions(&current_id, |p| account.has_permission(p)) {
            if t.to == current_id {
                continue;
            }
            let Some(to) = workflow.state(&t.to) else {
                continue;
            };
            match target_states.iter_mut().find(|(id, _)| *id == to.id) {
                Some(existing) => existing.1 = to.label,
                None => target_states.push((to.id, to.label)),
            }
        }
        Ok(Self {
            current: workflow.state(&current_id),
            entity,
            workflow,
            target_states,
            services,
            default_langcode,
        })
    }
}

fn form_error(e: impl std::fmt::Display) -> rupal_form::FormError {
    rupal_form::FormError::Logic(e.to_string())
}

#[async_trait::async_trait]
impl rupal_form::FormInterface for EntityModerationForm {
    fn form_id(&self) -> String {
        "content_moderation_entity_moderation_form".into()
    }

    async fn build_form(
        &self,
        mut form: PhpArray,
        _state: &mut FormState,
        _ctx: &rupal_form::FormContext,
    ) -> rupal_form::Result<PhpArray> {
        if self.target_states.is_empty() {
            return Ok(form);
        }
        if let Some(current) = &self.current {
            let mut item = PhpArray::new();
            item.insert("#type", Value::str("item"));
            item.insert("#title", tr("Moderation state", &[]));
            item.insert("#markup", Value::str(&current.label));
            form.insert("current", Value::Array(item));
        }
        let mut options = PhpArray::new();
        for (id, label) in &self.target_states {
            options.insert(id.as_str(), Value::str(label));
        }
        let mut select = PhpArray::new();
        select.insert("#type", Value::str("select"));
        select.insert("#title", tr("Change to", &[]));
        select.insert("#options", Value::Array(options));
        form.insert("new_state", Value::Array(select));
        let mut log = PhpArray::new();
        log.insert("#type", Value::str("textfield"));
        log.insert("#title", tr("Log message", &[]));
        log.insert("#size", Value::Int(30));
        form.insert("revision_log", Value::Array(log));
        let mut submit = PhpArray::new();
        submit.insert("#type", Value::str("submit"));
        submit.insert("#value", tr("Apply", &[]));
        form.insert("submit", Value::Array(submit));
        let mut theme = PhpArray::new();
        theme.push(Value::str("entity_moderation_form"));
        form.insert("#theme", Value::Array(theme));
        let mut libraries = PhpArray::new();
        libraries.push(Value::str("content_moderation/content_moderation"));
        let mut attached = PhpArray::new();
        attached.insert("library", Value::Array(libraries));
        form.insert("#attached", Value::Array(attached));
        Ok(form)
    }

    async fn submit_form(
        &self,
        _form: &mut PhpArray,
        state: &mut FormState,
        ctx: &rupal_form::FormContext,
    ) -> rupal_form::Result<()> {
        // createRevision($entity, $entity->isDefaultRevision()): a new
        // revision, the current translation marked as affected.
        let mut entity = self.entity.clone();
        let default = entity.is_default_revision();
        entity.set_new_revision(true);
        entity.set_default_revision(default);
        entity.set(
            "revision_translation_affected",
            vec![vec![("value".into(), DbValue::Int(1))]],
        );
        let new_state = state
            .get_value("new_state")
            .map(php::to_str)
            .unwrap_or_default();
        entity.set_moderation_state(Some(new_state.clone()));
        // RevisionLogInterface: creation time, log message, user.
        let t = entity.entity_type();
        let uid = i64::try_from(self.services.session.uid()).unwrap_or(0);
        let log = state
            .get_value("revision_log")
            .map(php::to_str)
            .unwrap_or_default();
        if let Some(f) = t.revision_metadata_key("revision_created") {
            entity.set(
                f,
                vec![vec![(
                    "value".into(),
                    DbValue::Int(self.services.time.request_time()),
                )]],
            );
        }
        if let Some(f) = t.revision_metadata_key("revision_log_message") {
            entity.set(f, vec![vec![("value".into(), DbValue::Str(log))]]);
        }
        if let Some(f) = t.revision_metadata_key("revision_user") {
            entity.set(f, vec![vec![("target_id".into(), DbValue::Int(uid))]]);
        }
        let storage = rupal_entity::sql::SqlContentEntityStorage::new(&self.services.conn, t)
            .await
            .map_err(form_error)?;
        let save_ctx = rupal_entity::save::SaveContext {
            time: self.services.time.as_ref(),
            current_user: uid,
            default_langcode: &self.default_langcode,
        };
        let id = storage
            .save(&mut entity, &save_ctx)
            .await
            .map_err(form_error)?;
        crate::invalidate_tags(
            &self.services,
            &[format!("{}:{id}", t.id), format!("{}_list", t.id)],
        )
        .await;
        ctx.messenger
            .add_message(tr("The moderation state has been updated.", &[]), "status");
        // A default revision state: the latest version tab is gone.
        if self
            .workflow
            .state(&new_state)
            .is_some_and(|s| s.default_revision)
        {
            let mut params = PhpArray::new();
            params.insert(t.id, Value::Int(id));
            state.set_redirect(&format!("entity.{}.canonical", t.id), params);
        }
        Ok(())
    }
}

/// `EntityOperations::entityView()` of an entity that is not a node:
/// the `content_moderation_control`
/// form (`EntityModerationForm`) of a moderated entity whose `view_mode`
/// display has the component (the extra field: weight -20, visible unless
/// the display hides it), unless it is a published (formerly) default
/// revision, when it is the latest (translation-affecting) revision. Adds
/// the form to `build`; `Some` is the response of a submitted form.
///
/// # Errors
///
/// A database error, or a form error.
pub async fn entity_view_control(
    ctx: &rupal_page::PageContext,
    req: &rupal_page::controller::ControllerRequest,
    entity: &ContentEntity,
    view_mode: &str,
    build: &mut PhpArray,
) -> Result<Option<rupal_page::controller::ControllerResponse>, PageError> {
    let conn = &req.services.conn;
    let Some(w) = workflow(conn, entity).await? else {
        return Ok(None);
    };
    let t = entity.entity_type();
    let bundle = entity.bundle();
    // EntityDisplayBase::init(): the extra field is a component unless the
    // display hides it; `full` falls back to `default`.
    let display = [view_mode, "default"].iter().find_map(|m| {
        ctx.config
            .objects
            .get(&format!("core.entity_view_display.{}.{bundle}.{m}", t.id))
            .filter(|d| {
                d.get("status")
                    .is_none_or(|s| !rupal_render::markup::php_empty(s))
            })
    });
    let mut weight = Value::Int(-20);
    if let Some(d) = display {
        if d.get("hidden")
            .and_then(|h| h.get("content_moderation_control"))
            .is_some()
        {
            return Ok(None);
        }
        if let Some(w) = d
            .get("content")
            .and_then(|c| c.get("content_moderation_control"))
            .and_then(|c| c.get("weight"))
        {
            weight = w.clone();
        }
    }
    let int = |v: Option<&DbValue>| {
        v.and_then(DbValue::to_php_string)
            .and_then(|s| s.parse::<i64>().ok())
            .unwrap_or(0)
    };
    let published = t
        .key("published")
        .is_none_or(|k| int(entity.get_value(k, "value")) == 1);
    let was_default = int(entity.get_value("revision_default", "value")) == 1;
    if (entity.is_default_revision() || was_default) && published {
        return Ok(None);
    }
    let (Some(id), Some(vid), Some(id_key), Some(rev_key), Some(revision_table)) = (
        entity.id(),
        entity.revision_id(),
        t.key("id"),
        t.key("revision"),
        t.revision_table,
    ) else {
        return Ok(None);
    };
    // isLatestRevision() || isLatestTranslationAffectedRevision().
    let latest = conn
        .fetch_field(
            &format!("SELECT MAX([{rev_key}]) FROM {{{revision_table}}} WHERE [{id_key}] = :id"),
            &rupal_database::args![":id" => id],
        )
        .await
        .map_err(setup)?;
    if int(latest.as_ref()) != vid {
        let Some(data) = t.revision_data_table else {
            return Ok(None);
        };
        let affected = conn
            .fetch_field(
                &format!(
                    "SELECT MAX([{rev_key}]) FROM {{{data}}} WHERE [{id_key}] = :id AND [langcode] = :langcode AND [revision_translation_affected] = 1"
                ),
                &rupal_database::args![":id" => id, ":langcode" => entity.langcode()],
            )
            .await
            .map_err(setup)?;
        if int(affected.as_ref()) != vid {
            return Ok(None);
        }
    }
    let default_langcode = ctx
        .config
        .string("system.site", &["default_langcode"])
        .unwrap_or_else(|| "en".into());
    let form = EntityModerationForm::new(
        &ctx.account,
        entity.clone(),
        w,
        req.services.clone(),
        default_langcode,
    )
    .await?;
    match rupal_page::form::get_form(&form, ctx, req).await? {
        Ok(mut element) => {
            element.insert("#weight", weight);
            build.insert("content_moderation_control", Value::Array(element));
            Ok(None)
        }
        Err(response) => Ok(Some(response)),
    }
}

/// The entity of a latest version page (`entity.<type>.latest_version`,
/// `EntityModerationRouteProvider`): the latest translation-affecting
/// revision of the `{<type>}` parameter (`load_latest_revision`).
///
/// # Errors
///
/// `NotFound` for a missing entity, a database error.
pub async fn latest_version_entity(
    ctx: &rupal_page::PageContext,
    req: &rupal_page::controller::ControllerRequest,
    entity_type: &str,
) -> Result<ContentEntity, PageError> {
    let id = ctx
        .request
        .raw_parameter(entity_type)
        .and_then(|v| v.parse::<i64>().ok())
        .ok_or(PageError::NotFound)?;
    let t = rupal_entity::entity_type::entity_type(entity_type).ok_or(PageError::NotFound)?;
    let storage = rupal_entity::sql::SqlContentEntityStorage::new(&req.services.conn, t)
        .await
        .map_err(setup)?;
    storage
        .load_active_entity(id, Some(&ctx.request.language.content))
        .await
        .map_err(setup)?
        .ok_or(PageError::NotFound)
}

/// The latest version page of an entity that is not a node: `build` (the
/// entity of [`latest_version_entity`] in `full` through the entity type's
/// view builder) with the moderation control; the title is the label
/// (`EntityController::title()`).
///
/// # Errors
///
/// A database, form or render error.
pub async fn latest_version_page(
    ctx: &rupal_page::PageContext,
    req: &rupal_page::controller::ControllerRequest,
    entity: &ContentEntity,
    mut build: PhpArray,
) -> Result<rupal_page::controller::ControllerResponse, PageError> {
    let entity_type = entity.entity_type().id;
    let t = entity.entity_type();
    // EntityViewBuilder::getBuildDefaults(): render cache keys only for the
    // default revision.
    if !entity.is_default_revision()
        && let Some(Value::Array(cache)) = build.get_mut("#cache")
    {
        cache.remove("keys");
    }
    if let Some(response) = entity_view_control(ctx, req, entity, "full", &mut build).await? {
        return Ok(response);
    }
    build.insert("#entity_type", Value::str(entity_type));
    let label = t
        .key("label")
        .and_then(|k| entity.get_value(k, "value"))
        .and_then(DbValue::to_php_string)
        .unwrap_or_default();
    Ok(rupal_page::controller::ControllerResponse::Page(Box::new(
        rupal_page::controller::MainContent {
            element: rupal_render::Element::from_php(&build)?,
            title: Some(Value::str(&label)),
            parameters: Vec::new(),
        },
    )))
}
