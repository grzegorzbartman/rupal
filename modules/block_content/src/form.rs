//! Content block forms: `BlockContentForm` (a
//! `ContentEntityForm`: form display, widgets, revision UI, validation
//! through rupal-entity, save), `BlockContentDeleteForm`
//! (`ContentEntityDeleteForm`), `BlockContentController::addForm()`
//! (`block_content.add_form`, the `theme`/`region` query of the block
//! library) and `EntityController::addPage()` for `block_content.add_page`.
//!
//! The form holds the shared `rupal_entity_form::ContentEntityForm` (form display widgets with field access, revision UI, copy of
//! the values, new revision, validation, save); the default_admin layout
//! comes from the theme alter of `block_content_form` in rupal-page.

use std::borrow::Cow;
use std::sync::Arc;

use async_trait::async_trait;
use rupal_database::Value as DbValue;
use rupal_entity::save::{ContentEntity, SaveContext};
use rupal_entity::sql::SqlContentEntityStorage;
use rupal_entity_form::{self as entity_form, ContentEntityForm, RevisionUi};
use rupal_field::definitions::{FieldConfigSet, FieldDefinition, field_definitions};
use rupal_field::entity_view::FieldDisplayDefault;
use rupal_field::widget::{WidgetEnv, collect_form_display};
use rupal_form::php::{self, set, t as tr};
use rupal_form::{FormContext, FormInterface, FormState};
use rupal_page::controller::{Controller, ControllerDefinition, HtmlController};
use rupal_page::{
    ControllerFuture, ControllerRequest, ControllerResponse, MainContent, PageContext, PageError,
    RequestServices,
};
use rupal_php_compat::{PhpArray, Value};
use rupal_plugin::{CreateArgs, CreatePlugin, PluginError, plugin};

pub(crate) fn arr(pairs: &[(&str, Value)]) -> PhpArray {
    let mut a = PhpArray::new();
    for (k, v) in pairs {
        a.insert(*k, v.clone());
    }
    a
}

pub(crate) fn list(items: &[&str]) -> Value {
    php::list(items)
}

pub(crate) fn setup(e: impl std::fmt::Display) -> PageError {
    PageError::Setup(e.to_string())
}

pub(crate) fn form_err(e: impl std::fmt::Display) -> rupal_form::FormError {
    rupal_form::FormError::Database(e.to_string())
}

/// The form display options of the block_content base fields
/// (`BlockContent::baseFieldDefinitions()`: `info` is display-configurable,
/// `langcode` and `revision_log` are not).
#[must_use]
pub fn base_field_form_options() -> Vec<FieldDisplayDefault> {
    let opt = |name: &str, configurable: bool, pairs: &[(&str, Value)]| FieldDisplayDefault {
        name: name.to_owned(),
        configurable,
        options: arr(pairs),
    };
    vec![
        opt(
            "langcode",
            false,
            &[
                ("type", Value::str("language_select")),
                ("weight", Value::Int(2)),
            ],
        ),
        opt(
            "revision_log",
            false,
            &[
                ("type", Value::str("string_textarea")),
                ("weight", Value::Int(25)),
                ("settings", Value::Array(arr(&[("rows", Value::Int(4))]))),
            ],
        ),
        opt(
            "info",
            true,
            &[
                ("type", Value::str("string_textfield")),
                ("weight", Value::Int(-5)),
            ],
        ),
    ]
}

/// The field definitions of a block type from the page config.
///
/// # Errors
///
/// Config errors.
pub fn bundle_fields(
    config: &rupal_page::PageConfig,
    bundle: &str,
) -> Result<Vec<FieldDefinition>, PageError> {
    let set = FieldConfigSet::from_config(
        config
            .objects
            .iter()
            .filter(|(n, _)| {
                n.starts_with("field.field.")
                    || n.starts_with("field.storage.")
                    || n.starts_with("core.base_field_override.")
            })
            .map(|(n, a)| (n.as_str(), a)),
    )
    .map_err(setup)?;
    field_definitions("block_content", bundle, &set).map_err(setup)
}

/// The form operation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Operation {
    /// `block_content.add_form` (`default`).
    Add,
    /// `entity.block_content.edit_form` (`edit`).
    Edit,
    /// content_translation's add form of a translation (the `add`
    /// operation).
    TranslationAdd,
}

/// `BlockContentForm` with what it reads before the build.
#[derive(Clone)]
pub struct BlockContentForm {
    /// The operation.
    pub op: Operation,
    /// The shared content entity form (the block, its form display,
    /// widgets, field access, services).
    pub base: ContentEntityForm,
    /// The block type label.
    pub type_label: String,
    /// `block_content.type.<bundle>:revision`.
    pub new_revision_default: bool,
    /// `$block->getTheme()`: the `theme` query of the block library (an
    /// installed theme).
    pub theme: Option<String>,
    /// `$request->query->has('theme')`.
    pub has_theme_query: bool,
    /// `$request->query->getString('region')`.
    pub region: String,
    /// `administer blocks`.
    pub administer_blocks: bool,
    /// `system.theme:default`.
    pub default_theme: String,
    /// The stored revision log (hidden in the form; kept by
    /// `BlockContent::preSaveRevision()` for an update without a new
    /// revision and an empty log).
    pub original_revision_log: Vec<rupal_entity::sql::Item>,
    /// `http://<host><request uri>` of the request (watchdog `location`).
    pub location: String,
    /// The client IP.
    pub ip: String,
    /// content_moderation: the workflow and state of a moderated block
    /// type.
    pub moderation: Option<entity_form::moderation::ModerationFormParts>,
    /// The current user (moderation transition permissions).
    pub account: rupal_page::PageAccount,
    /// content_translation: the facts of a block with translations.
    pub translation: Option<entity_form::translation::TranslationFacts>,
    /// The configurable languages (langcode, name).
    pub languages: Vec<(String, String)>,
}

impl std::fmt::Debug for BlockContentForm {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("BlockContentForm")
            .field("op", &self.op)
            .finish_non_exhaustive()
    }
}

/// `$entity->label()` of a content block.
pub(crate) fn label_of(block: &ContentEntity) -> String {
    block
        .get_value("info", "value")
        .and_then(DbValue::to_php_string)
        .unwrap_or_default()
}

impl BlockContentForm {
    fn bundle(&self) -> String {
        self.base.entity.bundle()
    }

    /// `ContentEntityForm::form()` + `BlockContentForm::form()`.
    fn form(&self, form: PhpArray) -> rupal_form::Result<PhpArray> {
        let mut form = self.base.form(
            form,
            RevisionUi::Shown {
                new_revision_default: self.new_revision_default,
            },
            &[],
        )?;
        // content_moderation: EntityTypeInfo::formAlter() (the add form
        // has the `default` operation, the edit form `edit`).
        if let Some(parts) = &self.moderation {
            entity_form::moderation::form_alter(
                &mut form,
                parts,
                entity_form::moderation::RevisionEnforcement::of("block_content"),
            );
        }
        // BlockContentForm::form().
        if self.op == Operation::Edit {
            set(
                &mut form,
                "#title",
                tr(
                    "Edit content block %label",
                    &[("%label", Value::str(&label_of(&self.base.entity)))],
                ),
            );
        }
        let class = format!(
            "block-{}-form",
            rupal_component::html::get_class(&self.bundle())
        );
        if let Some(Value::Array(attrs)) = form.get_mut("#attributes")
            && let Some(Value::Array(classes)) = attrs.get_mut("class")
        {
            classes.insert(0, Value::str(&class));
        }
        Ok(form)
    }

    /// `EntityForm::actionsElement()` with `BlockContentForm::actions()`.
    fn actions(&self) -> PhpArray {
        let mut actions = PhpArray::new();
        let Value::Array(mut submit) = entity_form::submit_button() else {
            return actions;
        };
        let block = &self.base.entity;
        if let (false, Some(id)) = (block.is_new(), block.id()) {
            actions.insert("submit", Value::Array(submit.clone()));
            actions.insert(
                "delete",
                entity_form::delete_link(
                    "entity.block_content.delete_form",
                    "block_content",
                    id,
                    &self.base.default_langcode,
                ),
            );
        }
        // BlockContentForm::actions().
        if self.has_theme_query {
            submit.insert("#value", tr("Save and configure", &[]));
        }
        actions.insert("submit", Value::Array(submit));
        if self.administer_blocks && !self.has_theme_query && block.is_new() {
            actions.insert(
                "configure_block",
                Value::Array(arr(&[
                    ("#type", Value::str("submit")),
                    ("#value", tr("Save and configure", &[])),
                    ("#weight", Value::Int(20)),
                    (
                        "#submit",
                        list(&["::submitForm", "::save", "::configureBlock"]),
                    ),
                ])),
            );
        }
        entity_form::actions_element(actions)
    }

    /// `ContentEntityForm::buildEntity()` + `copyFormValuesToEntity()`.
    fn build_entity(&self, state: &FormState) -> ContentEntity {
        let mut block = self.base.copy_form_values(state);
        self.base.set_new_revision(&mut block, state);
        // content_moderation: the `moderation_state` widget's value.
        if self.moderation.is_some()
            && let Some(s) = entity_form::moderation::submitted_state(state)
        {
            block.set_moderation_state(Some(s));
        }
        // content_translation: entityFormEntityBuild().
        if let Some(facts) = &self.translation {
            entity_form::translation::entity_build(
                &mut block,
                state,
                facts,
                self.base.services.time.request_time(),
            );
        }
        // BlockContent::preSaveRevision(): an update without a new revision
        // keeps the stored log when the submitted one is empty.
        let empty_log = block.get("revision_log").iter().all(|item| {
            item.iter()
                .all(|(_, v)| v.to_php_string().is_none_or(|t| t.is_empty()))
        });
        if !block.is_new() && !block.is_new_revision() && empty_log {
            block.set("revision_log", self.original_revision_log.clone());
        }
        block
    }

    /// `BlockContentForm::save()` (with `ContentEntityForm::submitForm()`'s
    /// `updateChangedTime()`).
    async fn save(&self, state: &mut FormState, ctx: &FormContext) -> rupal_form::Result<()> {
        let mut block = self.build_entity(state);
        self.base.update_changed_time(&mut block);
        let insert = block.is_new();
        let id = self.base.save(&mut block).await?;
        invalidate_block_content_tags(&self.base.services, id, &self.bundle(), insert).await;
        let label = label_of(&block);
        let t_args = [
            ("@type", Value::str(&self.type_label)),
            ("%info", Value::str(&label)),
        ];
        let context = [("@type", self.bundle()), ("%info", label.clone())];
        if insert {
            self.log("@type: added %info.", &context).await;
            ctx.messenger
                .add_message(tr("@type %info has been created.", &t_args), "status");
        } else {
            self.log("@type: updated %info.", &context).await;
            ctx.messenger
                .add_message(tr("@type %info has been updated.", &t_args), "status");
        }
        state.set_value("id", Value::Int(id));
        state.set("id", Value::Int(id));
        let uuid = block
            .get_value("uuid", "value")
            .and_then(DbValue::to_php_string)
            .unwrap_or_default();
        state.set("uuid", Value::str(&uuid));
        match (&self.theme, insert) {
            (Some(theme), true) => {
                let mut options = PhpArray::new();
                options.insert(
                    "query",
                    Value::Array(arr(&[("region", Value::str(&self.region))])),
                );
                state.redirect = Some(rupal_routing::Url::from_route(
                    "block.admin_add",
                    arr(&[
                        ("plugin_id", Value::str(&format!("block_content:{uuid}"))),
                        ("theme", Value::str(theme)),
                    ]),
                    options,
                ));
            }
            _ => state.set_redirect("entity.block_content.collection", PhpArray::new()),
        }
        // content_moderation: EntityTypeInfo::bundleFormRedirect() (after
        // `::save` of the Save button; "Save and configure" redirects after
        // it).
        if self.moderation.is_some() {
            entity_form::moderation::bundle_form_redirect(
                &self.base.services.conn,
                "block_content",
                id,
                state,
            )
            .await?;
        }
        Ok(())
    }

    /// `BlockContentForm::configureBlock()`.
    fn configure_block(&self, state: &mut FormState) {
        let uuid = state.get("uuid").map(php::to_str).unwrap_or_default();
        let theme = self
            .theme
            .clone()
            .unwrap_or_else(|| self.default_theme.clone());
        state.set_redirect(
            "block.admin_add",
            arr(&[
                ("plugin_id", Value::str(&format!("block_content:{uuid}"))),
                ("theme", Value::str(&theme)),
            ]),
        );
        state.ignore_destination = true;
    }

    async fn log(&self, message: &str, placeholders: &[(&str, String)]) {
        log_block_content(
            &self.base.services,
            rupal_logger::RfcLogLevel::Info,
            &self.location,
            &self.ip,
            message,
            placeholders,
        )
        .await;
    }
}

/// A `block_content` channel row in `watchdog`.
pub(crate) async fn log_block_content(
    services: &RequestServices,
    level: rupal_logger::RfcLogLevel,
    location: &str,
    ip: &str,
    message: &str,
    placeholders: &[(&str, String)],
) {
    let log = rupal_logger::DbLog::new(Arc::clone(&services.conn));
    let vars: Vec<(String, rupal_logger::LogValue)> = placeholders
        .iter()
        .map(|(k, v)| ((*k).to_owned(), rupal_logger::LogValue::Str(v.clone())))
        .collect();
    let meta = rupal_logger::LogMeta {
        channel: "block_content".into(),
        link: String::new(),
        uid: i64::try_from(services.session.uid()).unwrap_or(0),
        request_uri: location.into(),
        referer: String::new(),
        ip: ip.into(),
        timestamp: services.time.request_time(),
    };
    let _ = log.log(level, message, &vars, &meta).await;
}

/// `Cache::invalidateTags()` of a saved or deleted content block
/// (`getCacheTagsToInvalidate()` on update and delete, the list tags).
pub(crate) async fn invalidate_block_content_tags(
    services: &RequestServices,
    id: i64,
    bundle: &str,
    insert: bool,
) {
    let mut tags = vec![
        "block_content_list".to_owned(),
        format!("block_content_list:{bundle}"),
    ];
    if !insert {
        tags.insert(0, format!("block_content:{id}"));
    }
    let _ = rupal_cache::invalidate_tags_now(&services.conn, &tags).await;
}

#[async_trait]
impl FormInterface for BlockContentForm {
    fn as_any(&self) -> Option<&dyn std::any::Any> {
        Some(self)
    }

    fn form_id(&self) -> String {
        match self.op {
            Operation::Add => format!("block_content_{}_form", self.bundle()),
            Operation::Edit => format!("block_content_{}_edit_form", self.bundle()),
            Operation::TranslationAdd => format!("block_content_{}_add_form", self.bundle()),
        }
    }

    fn base_form_id(&self) -> Option<String> {
        Some("block_content_form".into())
    }

    async fn build_form(
        &self,
        form: PhpArray,
        state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<PhpArray> {
        // The widget state of unlimited fields ("Add another item", the
        // deltas posted back: `ContentEntityForm::rebuilt()`).
        let rebuilt = self.base.rebuilt(state).map(|base| Self {
            base,
            ..self.clone()
        });
        let this = rebuilt.as_ref().unwrap_or(self);
        let mut form = this.form(form)?;
        set(&mut form, "actions", Value::Array(self.actions()));
        // content_translation: ContentTranslationHandler::entityFormAlter()
        // (a form alter: after the actions).
        if let Some(facts) = &self.translation {
            let label = label_of(&self.base.entity);
            // entityFormTitle(): the label.
            entity_form::translation::form_alter(
                &mut form,
                facts,
                &self.base.entity,
                &self.languages,
                Value::str(&label),
                &label,
            );
        }
        Ok(form)
    }

    async fn validate_form(
        &self,
        _form: &mut PhpArray,
        state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        let block = self.build_entity(state);
        let violations = self.base.violations(&block).await?;
        self.base.flag_violations(state, violations)?;
        if let Some(parts) = &self.moderation {
            entity_form::moderation::validate(
                &self.base.services.conn,
                &self.account,
                &block,
                &parts.workflow,
                state,
            )
            .await?;
        }
        Ok(())
    }

    async fn submit_form(
        &self,
        _form: &mut PhpArray,
        _state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        Ok(())
    }

    async fn call_method(
        &self,
        method: &str,
        form: &mut PhpArray,
        state: &mut FormState,
        ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        match method {
            "validateForm" => self.validate_form(form, state, ctx).await,
            "submitForm" => Ok(()),
            "save" => self.save(state, ctx).await,
            "configureBlock" => {
                self.configure_block(state);
                Ok(())
            }
            other => Err(rupal_form::FormError::UnknownCallback(format!("::{other}"))),
        }
    }
}

fn default_langcode(ctx: &PageContext) -> String {
    ctx.config
        .string("system.site", &["default_langcode"])
        .unwrap_or_else(|| "en".into())
}

/// `ThemeHandler::listInfo()` has the theme: `core.extension`.
async fn installed_theme(req: &ControllerRequest, theme: &str) -> Result<bool, PageError> {
    let extension = rupal_config::DatabaseStorage::cached(&req.services.conn)
        .read("", "core.extension")
        .await
        .map_err(setup)?;
    Ok(matches!(
        extension,
        Some(Value::Array(e)) if matches!(e.get("theme"), Some(Value::Array(t)) if t.contains_key(theme))
    ))
}

async fn form_parts(
    ctx: &PageContext,
    req: &ControllerRequest,
    mut block: ContentEntity,
    op: Operation,
) -> Result<BlockContentForm, PageError> {
    let conn = &req.services.conn;
    let bundle = block.bundle();
    let mut fields = bundle_fields(&ctx.config, &bundle)?;
    let mut defaults = base_field_form_options();
    let workflow =
        entity_form::moderation::add_field(conn, &block, &mut fields, &mut defaults).await?;
    let mut display = collect_form_display(
        |n| ctx.config.get(n),
        "block_content",
        &bundle,
        "default",
        &defaults,
    );
    let moderation = match workflow {
        Some(w) => Some(
            entity_form::moderation::prepare_form(conn, &ctx.account, &mut block, w, &mut display)
                .await?,
        ),
        None => None,
    };
    let type_name = format!("block_content.type.{bundle}");
    let type_label = ctx
        .config
        .string(&type_name, &["label"])
        .unwrap_or_else(|| bundle.clone());
    let new_revision_default = ctx
        .config
        .value(&type_name, &["revision"])
        .is_some_and(|v| !rupal_render::markup::php_empty(v));
    let query = |k: &str| req.query.get(k).map(php::to_str);
    let has_theme_query = req.query.contains_key("theme");
    let theme = match (op, query("theme").filter(|t| !t.is_empty())) {
        (Operation::Add, Some(t)) if installed_theme(req, &t).await? => Some(t),
        _ => None,
    };
    let timezone = ctx
        .config
        .string("system.date", &["timezone", "default"])
        .unwrap_or_else(|| "UTC".into());
    let id = block.id();
    let env = WidgetEnv {
        entity_bundle: bundle.clone(),
        entity_langcode: block.langcode(),
        ckeditor5: ctx.modules.iter().any(|m| m == "ckeditor5"),
        media: ctx.module_exists("media"),
        layout_builder: ctx.module_exists("layout_builder"),
        text_formats: entity_form::text_formats(ctx),
        current_uid: i64::try_from(ctx.account.uid).unwrap_or(0),
        candidates: Vec::new(),
        entity_is_new: block.is_new(),
        entity_type: "block_content".into(),
        entity_id: id,
        internal_path: id.map(|i| format!("admin/content/block/{i}")),
        labels: Vec::new(),
        timezone,
        hash_salt: ctx.config.hash_salt.clone(),
        has_advanced: true,
        comment_counts: Vec::new(),
        ..WidgetEnv::default()
    };
    let edit_denied =
        entity_form::edit_denied_fields(&req.services.conn, &ctx.account, &block, &display).await?;
    let translation = translation_facts(ctx, conn, &block, &display, moderation.is_some()).await?;
    Ok(BlockContentForm {
        op,
        base: ContentEntityForm {
            entity: block,
            fields,
            display,
            env,
            edit_denied,
            services: req.services.clone(),
            default_langcode: default_langcode(ctx),
        },
        type_label,
        new_revision_default,
        theme,
        has_theme_query,
        region: query("region").unwrap_or_default(),
        administer_blocks: ctx.account.has_permission("administer blocks"),
        default_theme: ctx
            .config
            .string("system.theme", &["default"])
            .unwrap_or_else(|| ctx.theme.clone()),
        original_revision_log: Vec::new(),
        location: format!(
            "http://{}{}",
            rupal_page::form::http_host(ctx),
            req.request_uri
        ),
        ip: req.client_ip.clone(),
        moderation,
        account: ctx.account.clone(),
        translation,
        languages: entity_form::translation::language_names(ctx),
    })
}

/// `BlockContentAccessControlHandler` for `update`/`delete`: `administer
/// block content`, or `edit any <bundle> block content` / `delete any
/// <bundle> block content`.
fn block_access(ctx: &PageContext, bundle: &str, op: &str) -> bool {
    let verb = if op == "update" { "edit" } else { "delete" };
    ctx.account.has_permission("administer block content")
        || ctx
            .account
            .has_permission(&format!("{verb} any {bundle} block content"))
}

/// content_translation's facts of a block form (the permission granularity of block_content is the entity
/// type).
async fn translation_facts(
    ctx: &PageContext,
    conn: &rupal_database::Connection,
    block: &ContentEntity,
    display: &rupal_field::widget::FormDisplay,
    moderated: bool,
) -> Result<Option<entity_form::translation::TranslationFacts>, PageError> {
    let bundle = block.bundle();
    let mut facts = entity_form::translation::facts(
        ctx,
        conn,
        block,
        (
            block_access(ctx, &bundle, "update"),
            block_access(ctx, &bundle, "delete"),
        ),
        "translate block_content",
        entity_form::translation::Handler::Generic,
    )
    .await
    .map_err(setup)?;
    if let Some(facts) = &mut facts {
        facts.moderated = moderated;
        facts.affected_only |= moderated;
        if let Some(id) = block.id() {
            facts.original_edit_url = ctx.request.language.path_in_language(
                &format!("/admin/content/block/{id}"),
                &block.default_translation_langcode(),
            );
        }
        let untranslatable = block.untranslatable_fields();
        facts.hidden_fields = display
            .components
            .iter()
            .map(|c| c.name.clone())
            .filter(|n| untranslatable.contains(n))
            .collect();
    }
    Ok(facts)
}

/// Loads the content block of the `{block_content}` route parameter.
pub(crate) async fn load_block(
    req: &ControllerRequest,
    ctx: &PageContext,
) -> Result<ContentEntity, PageError> {
    let id = ctx
        .request
        .raw_parameter("block_content")
        .and_then(|n| n.parse::<i64>().ok())
        .ok_or_else(|| setup("no block_content parameter"))?;
    let t = rupal_entity::entity_type::entity_type("block_content")
        .ok_or_else(|| setup("no block_content entity type"))?;
    let storage = SqlContentEntityStorage::new(&req.services.conn, t)
        .await
        .map_err(setup)?;
    storage
        .load_entity(id)
        .await
        .map_err(setup)?
        .ok_or_else(|| setup(format!("block_content {id} vanished")))
}

/// The element callbacks of the widgets of a content block form: entity
/// autocomplete selection keys and the `link_default` widget's validation.
fn widget_callbacks(
    mut fctx: rupal_form::FormContext,
    form: &BlockContentForm,
) -> rupal_form::FormContext {
    entity_form::register_selection_settings_key(&mut fctx, form.base.env.hash_salt.clone());
    let mut callbacks = (*fctx.callbacks).clone();
    rupal_module_link::widget_form::register_callbacks(&mut callbacks);
    entity_form::translation::register_callbacks(&mut callbacks);
    fctx.callbacks = Arc::new(callbacks);
    fctx
}

fn needs_request() -> PageError {
    PageError::NotImplemented("block_content forms need the request".into())
}

/// `BlockContentController::addForm()` (`block_content.add_form`).
#[plugin(Controller, id = "Drupal\\block_content\\Controller\\BlockContentController.addForm", definition = ControllerDefinition {
    callable: Cow::Borrowed("Drupal\\block_content\\Controller\\BlockContentController::addForm"),
})]
#[derive(Debug)]
pub struct BlockContentAddController;

impl CreatePlugin<Controller> for BlockContentAddController {
    fn create(_args: CreateArgs<'_, Controller>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

impl HtmlController for BlockContentAddController {
    fn main_content(&self, _ctx: &PageContext) -> Result<MainContent, PageError> {
        Err(needs_request())
    }

    fn handle<'a>(
        &'a self,
        ctx: &'a PageContext,
        request: &'a Arc<ControllerRequest>,
    ) -> ControllerFuture<'a> {
        Box::pin(async move {
            let bundle = ctx
                .request
                .raw_parameter("block_content_type")
                .ok_or_else(|| setup("no block_content_type parameter"))?
                .to_owned();
            let t = rupal_entity::entity_type::entity_type("block_content")
                .ok_or_else(|| setup("no block_content entity type"))?;
            let storage = SqlContentEntityStorage::new(&request.services.conn, t)
                .await
                .map_err(setup)?;
            let langcode = default_langcode(ctx);
            let save_ctx = SaveContext {
                time: request.services.time.as_ref(),
                current_user: i64::try_from(ctx.account.uid).unwrap_or(0),
                default_langcode: &langcode,
            };
            let block = storage
                .create(&[("type".into(), Value::str(&bundle))], &save_ctx)
                .await
                .map_err(setup)?;
            let form = form_parts(ctx, request, block, Operation::Add).await?;
            let fctx = widget_callbacks(rupal_page::form::form_context(ctx, request), &form);
            let mut response = rupal_page::form::run_form(&form, fctx).await?;
            // The title closure of the route: "Add %type content block".
            if let ControllerResponse::Page(c) = &mut response {
                c.title = Some(tr(
                    "Add %type content block",
                    &[("%type", Value::str(&form.type_label))],
                ));
            }
            Ok(response)
        })
    }
}

/// `entity_form.block_content.edit` (`entity.block_content.canonical`,
/// `entity.block_content.edit_form`).
#[plugin(Controller, id = "entity_form.block_content.edit", definition = ControllerDefinition {
    callable: Cow::Borrowed("entity_form.block_content.edit"),
})]
#[derive(Debug)]
pub struct BlockContentEditController;

impl CreatePlugin<Controller> for BlockContentEditController {
    fn create(_args: CreateArgs<'_, Controller>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

impl HtmlController for BlockContentEditController {
    fn main_content(&self, _ctx: &PageContext) -> Result<MainContent, PageError> {
        Err(needs_request())
    }

    fn handle<'a>(
        &'a self,
        ctx: &'a PageContext,
        request: &'a Arc<ControllerRequest>,
    ) -> ControllerFuture<'a> {
        Box::pin(async move {
            // ContentModerationRouteSubscriber: the latest revision of a
            // moderated block.
            let mut block = entity_form::moderation::active_revision(
                &request.services.conn,
                load_block(request, ctx).await?,
                &ctx.request.language.content,
            )
            .await?;
            // EntityConverter: getTranslationFromContext().
            block.switch_translation(&ctx.request.language.content);
            // ContentEntityForm::prepareEntity(): the log is not shown.
            let original_revision_log = block.get("revision_log").to_vec();
            block.set("revision_log", Vec::new());
            let mut form = form_parts(ctx, request, block, Operation::Edit).await?;
            form.original_revision_log = original_revision_log;
            let fctx = widget_callbacks(rupal_page::form::form_context(ctx, request), &form);
            rupal_page::form::run_form(&form, fctx).await
        })
    }
}

/// `ContentTranslationController::edit()` for content blocks: the `edit` form of the translation `langcode`
/// with `content_translation.translation_form` set.
///
/// # Errors
///
/// Database and form errors.
pub async fn translation_edit_page(
    ctx: &PageContext,
    request: &Arc<ControllerRequest>,
    langcode: &str,
) -> Result<ControllerResponse, PageError> {
    let mut block = load_block(request, ctx).await?;
    block.switch_translation(langcode);
    let original_revision_log = block.get("revision_log").to_vec();
    block.set("revision_log", Vec::new());
    let mut form = form_parts(ctx, request, block, Operation::Edit).await?;
    form.original_revision_log = original_revision_log;
    if let Some(facts) = &mut form.translation {
        facts.translation_form = true;
    }
    let fctx = widget_callbacks(rupal_page::form::form_context(ctx, request), &form);
    rupal_page::form::run_form(&form, fctx).await
}

/// `ContentTranslationController::add()` for content blocks: `prepareTranslation()` and the `add` form, or a
/// redirect to the edit form of an existing translation.
///
/// # Errors
///
/// Database and form errors.
pub async fn translation_add_page(
    ctx: &PageContext,
    request: &Arc<ControllerRequest>,
    source: &str,
    target: &str,
) -> Result<ControllerResponse, PageError> {
    let mut block = load_block(request, ctx).await?;
    let id = block.id().unwrap_or(0);
    if block.has_translation(target) {
        return Ok(entity_form::translation::existing_translation_redirect(
            ctx,
            request,
            &format!("/admin/content/block/{id}"),
            target,
        ));
    }
    block.switch_translation(source);
    block.add_translation(target);
    block.set("revision_translation_affected", Vec::new());
    block.set(
        "content_translation_source",
        vec![vec![("value".to_owned(), DbValue::Str(source.to_owned()))]],
    );
    block.set("revision_log", Vec::new());
    let form = form_parts(ctx, request, block, Operation::TranslationAdd).await?;
    let fctx = widget_callbacks(rupal_page::form::form_context(ctx, request), &form);
    rupal_page::form::run_form(&form, fctx).await
}

/// `BlockContentDeleteForm` (`ContentEntityDeleteForm`).
#[derive(Clone)]
pub struct BlockContentDeleteForm {
    /// The block.
    pub block: ContentEntity,
    /// The placed blocks of the content block (`block.block.*` IDs).
    pub instances: Vec<String>,
    /// `administer blocks`.
    pub administer_blocks: bool,
    /// The services of the request.
    pub services: RequestServices,
    /// The site default language.
    pub default_langcode: String,
    /// `http://<host><request uri>`.
    pub location: String,
    /// The client IP.
    pub ip: String,
    /// The configurable languages (a translation's name).
    pub languages: Vec<(String, String)>,
    /// The current user (the save of a translation's removal).
    pub uid: i64,
}

impl std::fmt::Debug for BlockContentDeleteForm {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("BlockContentDeleteForm")
    }
}

#[async_trait]
impl FormInterface for BlockContentDeleteForm {
    fn form_id(&self) -> String {
        format!("block_content_{}_delete_form", self.block.bundle())
    }

    fn base_form_id(&self) -> Option<String> {
        Some("block_content_confirm_form".into())
    }

    async fn build_form(
        &self,
        mut form: PhpArray,
        _state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<PhpArray> {
        let id = self.block.id().unwrap_or(0);
        let cache = php::arr_mut(&mut form, "#cache");
        php::push(cache, "tags", Value::str(&format!("block_content:{id}")));
        cache.insert("max-age", Value::Int(-1));
        let translation = !self.block.is_default_translation();
        let language =
            entity_form::translation::language_name(&self.languages, &self.block.langcode());
        let question = if translation {
            entity_form::translation::delete_question(
                &language,
                "content block",
                &label_of(&self.block),
            )
        } else {
            tr(
                "Are you sure you want to delete the @entity-type %label?",
                &[
                    ("@entity-type", Value::str("content block")),
                    ("%label", Value::str(&label_of(&self.block))),
                ],
            )
        };
        set(&mut form, "#title", question);
        php::push(
            php::arr_mut(&mut form, "#attributes"),
            "class",
            Value::str("confirmation"),
        );
        // BlockContentDeleteForm::buildForm(): the placed blocks
        // (`formatPlural()`, shown with `administer blocks`).
        if !self.instances.is_empty() {
            let text = if self.instances.len() == 1 {
                tr("This will also remove 1 placed block instance.", &[])
            } else {
                tr(
                    "This will also remove @count placed block instances.",
                    &[(
                        "@count",
                        Value::Int(i64::try_from(self.instances.len()).unwrap_or(0)),
                    )],
                )
            };
            set(
                &mut form,
                "message",
                Value::Array(arr(&[
                    ("#markup", text),
                    ("#access", Value::Bool(self.administer_blocks)),
                ])),
            );
        }
        set(
            &mut form,
            "description",
            Value::Array(arr(&[(
                "#markup",
                tr("This action cannot be undone.", &[]),
            )])),
        );
        set(
            &mut form,
            "confirm",
            Value::Array(arr(&[
                ("#type", Value::str("hidden")),
                ("#value", Value::Int(1)),
            ])),
        );
        if !php::isset(&form, "#theme") {
            set(&mut form, "#theme", Value::str("confirm_form"));
        }
        // ContentEntityDeleteForm::getCancelUrl(): the canonical URL of a
        // translation.
        let url = if translation {
            rupal_routing::Url::from_route(
                "entity.block_content.canonical",
                arr(&[("block_content", Value::Int(id))]),
                arr(&[("language", Value::str(&self.block.langcode()))]),
            )
        } else {
            rupal_routing::Url::from_route(
                "entity.block_content.collection",
                PhpArray::new(),
                PhpArray::new(),
            )
        };
        let submit_label = if translation {
            entity_form::translation::delete_submit_label(&language)
        } else {
            tr("Delete", &[])
        };
        let mut actions = PhpArray::new();
        actions.insert(
            "submit",
            Value::Array(arr(&[
                ("#type", Value::str("submit")),
                ("#value", submit_label),
                ("#submit", list(&["::submitForm"])),
                ("#button_type", Value::str("primary")),
                ("#weight", Value::Int(5)),
                (
                    "#attributes",
                    Value::Array(arr(&[("class", list(&["button--danger"]))])),
                ),
            ])),
        );
        actions.insert(
            "cancel",
            Value::Array(arr(&[
                ("#type", Value::str("link")),
                ("#title", tr("Cancel", &[])),
                (
                    "#attributes",
                    Value::Array(arr(&[("class", list(&["button", "dialog-cancel"]))])),
                ),
                ("#url", rupal_theme::values::url_value(&url)),
                (
                    "#cache",
                    Value::Array(arr(&[("contexts", list(&["url.query_args:destination"]))])),
                ),
                ("#weight", Value::Int(10)),
            ])),
        );
        actions.insert("#type", Value::str("actions"));
        set(&mut form, "actions", Value::Array(actions));
        Ok(form)
    }

    async fn submit_form(
        &self,
        _form: &mut PhpArray,
        state: &mut FormState,
        ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        let id = self.block.id().unwrap_or(0);
        let bundle = self.block.bundle();
        if !self.block.is_default_translation() {
            return self.delete_translation(id, &bundle, state, ctx).await;
        }
        delete_block_content(&self.services, id, &bundle, &self.instances)
            .await
            .map_err(form_err)?;
        let label = label_of(&self.block);
        ctx.messenger.add_message(
            tr(
                "The @entity-type %label has been deleted.",
                &[
                    ("@entity-type", Value::str("content block")),
                    ("%label", Value::str(&label)),
                ],
            ),
            "status",
        );
        log_block_content(
            &self.services,
            rupal_logger::RfcLogLevel::Info,
            &self.location,
            &self.ip,
            "The @entity-type %label has been deleted.",
            &[
                ("@entity-type", "content block".into()),
                ("%label", label.clone()),
            ],
        )
        .await;
        state.set_redirect("entity.block_content.collection", PhpArray::new());
        Ok(())
    }
}

impl BlockContentDeleteForm {
    /// `ContentEntityDeleteForm::submitForm()` of a translation:
    /// `removeTranslation()` and `save()`, the message and log row of a
    /// translation, the redirect to the block in its original language.
    async fn delete_translation(
        &self,
        id: i64,
        bundle: &str,
        state: &mut FormState,
        ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        let langcode = self.block.langcode();
        let label = label_of(&self.block);
        let mut block = self.block.clone();
        block.remove_translation(&langcode);
        let save_ctx = SaveContext {
            time: self.services.time.as_ref(),
            current_user: self.uid,
            default_langcode: &self.default_langcode,
        };
        let t = rupal_entity::entity_type::entity_type("block_content")
            .ok_or_else(|| form_err("no block_content entity type"))?;
        SqlContentEntityStorage::new(&self.services.conn, t)
            .await
            .map_err(form_err)?
            .save(&mut block, &save_ctx)
            .await
            .map_err(form_err)?;
        invalidate_block_content_tags(&self.services, id, bundle, false).await;
        let language = entity_form::translation::language_name(&self.languages, &langcode);
        let message = "The @entity-type %label @language translation has been deleted.";
        ctx.messenger.add_message(
            tr(
                message,
                &[
                    ("@entity-type", Value::str("content block")),
                    ("%label", Value::str(&label)),
                    ("@language", Value::str(&language)),
                ],
            ),
            "status",
        );
        let log = rupal_logger::DbLog::new(Arc::clone(&self.services.conn));
        let vars = vec![
            (
                "@entity-type".to_owned(),
                rupal_logger::LogValue::Translatable("content block".to_owned()),
            ),
            ("%label".to_owned(), rupal_logger::LogValue::Str(label)),
            (
                "@language".to_owned(),
                rupal_logger::LogValue::Str(language),
            ),
        ];
        let meta = rupal_logger::LogMeta {
            channel: "block_content".into(),
            link: String::new(),
            uid: i64::try_from(self.services.session.uid()).unwrap_or(0),
            request_uri: self.location.clone(),
            referer: String::new(),
            ip: self.ip.clone(),
            timestamp: self.services.time.request_time(),
        };
        let _ = log
            .log(rupal_logger::RfcLogLevel::Info, message, &vars, &meta)
            .await;
        state.redirect = Some(rupal_routing::Url::from_route(
            "entity.block_content.canonical",
            arr(&[("block_content", Value::Int(id))]),
            arr(&[(
                "language",
                Value::str(&block.default_translation_langcode()),
            )]),
        ));
        Ok(())
    }
}

/// `$block_content->delete()`: the rows of the six tables, then
/// `ConfigManager::uninstall`-like removal of the placed blocks that depend
/// on it (`BlockContent::postDelete()` via config dependencies).
pub(crate) async fn delete_block_content(
    services: &RequestServices,
    id: i64,
    bundle: &str,
    instances: &[String],
) -> Result<(), String> {
    let conn = &services.conn;
    // EditorHooks::entityDelete(): the `editor` usages of the body's files.
    if let Some(t) = rupal_entity::entity_type::entity_type("block_content") {
        SqlContentEntityStorage::new(conn, t)
            .await
            .map_err(|e| e.to_string())?
            .editor_entity_delete(id)
            .await
            .map_err(|e| e.to_string())?;
    }
    let tx = conn
        .start_transaction(None)
        .await
        .map_err(|e| e.to_string())?;
    for (table, column) in [
        ("block_content_revision__body", "entity_id"),
        ("block_content__body", "entity_id"),
        ("block_content_field_revision", "id"),
        ("block_content_revision", "id"),
        ("block_content_field_data", "id"),
        ("block_content", "id"),
    ] {
        let mut q = conn.delete(table);
        q.condition(column, id, "=");
        if let Err(e) = conn.execute_delete(&q).await {
            let _ = tx.rollback(conn).await;
            return Err(e.to_string());
        }
    }
    // content_moderation `EntityOperations::entityDelete()`: the
    // `content_moderation_state` entity of a moderated block.
    let moderated = match conn.table_exists("content_moderation_state").await {
        Ok(exists) => exists,
        Err(e) => {
            let _ = tx.rollback(conn).await;
            return Err(e.to_string());
        }
    };
    if moderated
        && let Err(e) = rupal_entity::moderation::delete_state(conn, "block_content", id).await
    {
        let _ = tx.rollback(conn).await;
        return Err(e.to_string());
    }
    tx.commit(conn).await.map_err(|e| e.to_string())?;
    rupal_entity::memory_cache::reset_cache(conn, "block_content", &[id]).await;
    let storage = rupal_config::DatabaseStorage::cached(conn);
    for block in instances {
        storage
            .delete("", &format!("block.block.{block}"))
            .await
            .map_err(|e| e.to_string())?;
    }
    invalidate_block_content_tags(services, id, bundle, false).await;
    if !instances.is_empty() {
        let mut tags: Vec<String> = instances
            .iter()
            .map(|b| format!("config:block.block.{b}"))
            .collect();
        tags.push("config:block_list".into());
        rupal_cache::invalidate_tags_now(conn, &tags)
            .await
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// The placed blocks of a content block (`block.block.*` with the plugin
/// `block_content:<uuid>`), by ID.
pub(crate) fn placed_instances(ctx: &PageContext, uuid: &str) -> Vec<String> {
    let plugin = format!("block_content:{uuid}");
    ctx.config
        .with_prefix("block.block.")
        .filter(|(_, data)| data.get("plugin").map(php::to_str).as_deref() == Some(&plugin))
        .map(|(n, _)| n.trim_start_matches("block.block.").to_owned())
        .collect()
}

/// `entity_form.block_content.delete` (`entity.block_content.delete_form`).
#[plugin(Controller, id = "entity_form.block_content.delete", definition = ControllerDefinition {
    callable: Cow::Borrowed("entity_form.block_content.delete"),
})]
#[derive(Debug)]
pub struct BlockContentDeleteController;

impl CreatePlugin<Controller> for BlockContentDeleteController {
    fn create(_args: CreateArgs<'_, Controller>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

impl HtmlController for BlockContentDeleteController {
    fn main_content(&self, _ctx: &PageContext) -> Result<MainContent, PageError> {
        Err(needs_request())
    }

    fn handle<'a>(
        &'a self,
        ctx: &'a PageContext,
        request: &'a Arc<ControllerRequest>,
    ) -> ControllerFuture<'a> {
        Box::pin(async move {
            let mut block = load_block(request, ctx).await?;
            // EntityConverter: getTranslationFromContext().
            block.switch_translation(&ctx.request.language.content);
            let uuid = block
                .get_value("uuid", "value")
                .and_then(DbValue::to_php_string)
                .unwrap_or_default();
            let form = BlockContentDeleteForm {
                instances: placed_instances(ctx, &uuid),
                administer_blocks: ctx.account.has_permission("administer blocks"),
                block,
                services: request.services.clone(),
                default_langcode: default_langcode(ctx),
                location: format!(
                    "http://{}{}",
                    rupal_page::form::http_host(ctx),
                    request.request_uri
                ),
                ip: request.client_ip.clone(),
                languages: entity_form::translation::language_names(ctx),
                uid: i64::try_from(ctx.account.uid).unwrap_or(0),
            };
            let fctx = rupal_page::form::form_context(ctx, request);
            rupal_page::form::run_form(&form, fctx).await
        })
    }
}

/// `EntityController::addPage()` (`block_content.add_page`): one block type
/// redirects to its add form with the request's query (the `theme` and
/// `region` of the block library's action link).
#[plugin(Controller, id = "Drupal\\Core\\Entity\\Controller\\EntityController.addPage", definition = ControllerDefinition {
    callable: Cow::Borrowed("Drupal\\Core\\Entity\\Controller\\EntityController::addPage"),
})]
#[derive(Debug)]
pub struct EntityAddPageController;

impl CreatePlugin<Controller> for EntityAddPageController {
    fn create(_args: CreateArgs<'_, Controller>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

impl HtmlController for EntityAddPageController {
    fn main_content(&self, _ctx: &PageContext) -> Result<MainContent, PageError> {
        Err(needs_request())
    }

    fn handle<'a>(
        &'a self,
        ctx: &'a PageContext,
        request: &'a Arc<ControllerRequest>,
    ) -> ControllerFuture<'a> {
        Box::pin(async move {
            let entity_type = ctx
                .request
                .route_defaults
                .iter()
                .find(|(k, _)| k == "entity_type_id")
                .map(|(_, v)| v.clone())
                .unwrap_or_default();
            // The bundle config entity type, the bundle route parameter and
            // the singular labels of the entity type and the bundle type.
            let (prefix, argument, form_route, singular, bundle_singular) =
                match entity_type.as_str() {
                    "block_content" => (
                        "block_content.type.",
                        "block_content_type",
                        "block_content.add_form",
                        "content block",
                        "block type",
                    ),
                    "media" => (
                        "media.type.",
                        "media_type",
                        "entity.media.add_form",
                        "media item",
                        "media type",
                    ),
                    _ => {
                        return Err(PageError::NotImplemented(format!(
                            "EntityController::addPage() for {entity_type}"
                        )));
                    }
                };
            let t = rupal_entity::entity_type::entity_type(&entity_type)
                .ok_or_else(|| setup(format!("no {entity_type} entity type")))?;
            let account = entity_form::access_account(&ctx.account);
            // getBundleInfo() (config entities by ID) without the bundles
            // the user may not create.
            let mut types: Vec<String> = ctx
                .config
                .objects
                .keys()
                .filter_map(|k| k.strip_prefix(prefix).map(str::to_owned))
                .filter(|b| rupal_entity::access::create_access(t, Some(b), &account).is_allowed())
                .collect();
            types.sort();
            if types.len() != 1 {
                let _ = bundle_singular;
                // BlockContentThemeHooks::preprocessEntityAddList(): the
                // request's query goes to the block add links (a theme set
                // by the block library's "Add content block" link).
                let query = if entity_type == "block_content" {
                    request.query.clone()
                } else {
                    PhpArray::new()
                };
                return Ok(add_list(
                    ctx, prefix, argument, form_route, singular, &types, &query,
                ));
            }
            let host = rupal_page::form::http_host(ctx);
            let mut options = arr(&[("absolute", Value::Bool(true))]);
            if !request.query.is_empty() {
                options.insert("query", Value::Array(request.query.clone()));
            }
            let url = rupal_routing::Url::from_route(
                form_route,
                arr(&[(argument, Value::str(&types[0]))]),
                options,
            );
            let location = rupal_routing::UrlGenerator::new(
                &request.services.routes,
                rupal_routing::UrlContext::root("http", host),
            )
            .to_string(&url)
            .map_err(setup)?
            .url;
            Ok(ControllerResponse::Redirect {
                status: 302,
                location,
            })
        })
    }
}

/// `EntityController::addPage()` with more than one bundle: the
/// `entity_add_list` of the bundles the user may create, with
/// `SystemThemeHooks::preprocessEntityAddList()` (the description as
/// `#markup`) and default_admin's (an empty description removed) done
/// here; the title is `addTitle()` ("Add @entity-type").
fn add_list(
    ctx: &PageContext,
    prefix: &str,
    argument: &str,
    form_route: &str,
    singular: &str,
    types: &[String],
    query: &PhpArray,
) -> ControllerResponse {
    let mut bundles = PhpArray::new();
    for b in types {
        let name = format!("{prefix}{b}");
        let label = ctx
            .config
            .string(&name, &["label"])
            .unwrap_or_else(|| b.clone());
        let description = ctx
            .config
            .string(&name, &["description"])
            .unwrap_or_default();
        let mut options = PhpArray::new();
        if !query.is_empty() {
            options.insert("query", Value::Array(query.clone()));
        }
        let url =
            rupal_routing::Url::from_route(form_route, arr(&[(argument, Value::str(b))]), options);
        let description = if description.is_empty() {
            Value::Array(PhpArray::new())
        } else {
            Value::Array(arr(&[("#markup", Value::str(&description))]))
        };
        bundles.insert(
            b.as_str(),
            Value::Array(arr(&[
                ("label", Value::str(&label)),
                ("description", description),
                (
                    "add_link",
                    Value::Array(arr(&[
                        ("text", Value::str(&label)),
                        ("url", rupal_theme::values::url_value(&url)),
                    ])),
                ),
            ])),
        );
    }
    let bundle_type = prefix.trim_end_matches('.').replace('.', "_");
    let build = arr(&[
        ("#theme", Value::str("entity_add_list")),
        ("#bundles", Value::Array(bundles)),
        (
            "#cache",
            Value::Array(arr(&[(
                "tags",
                list(&[format!("config:{bundle_type}_list").as_str()]),
            )])),
        ),
    ]);
    let title = tr(
        "Add @entity-type",
        &[("@entity-type", Value::str(singular))],
    );
    match rupal_render::Element::from_php(&build) {
        Ok(element) => ControllerResponse::Page(Box::new(MainContent {
            element,
            title: Some(title),
            parameters: Vec::new(),
        })),
        Err(e) => ControllerResponse::Response {
            status: 500,
            body: e.to_string(),
        },
    }
}

/// The "Delete all content blocks" batch of the uninstall page
/// (`PrepareModulesEntityUninstallForm::deleteContentEntities()`): `$block_content->delete()` with the placed
/// blocks that depend on it.
fn delete_registered<'a>(
    ctx: &'a PageContext,
    request: &'a ControllerRequest,
    id: i64,
) -> rupal_page::entity_delete::DeleteFuture<'a> {
    Box::pin(async move {
        let conn = &request.services.conn;
        let rows = conn
            .fetch_all(
                "SELECT [type], [uuid] FROM {block_content} WHERE [id] = :id",
                &rupal_database::args![":id" => id],
            )
            .await
            .map_err(|e| e.to_string())?;
        let Some(row) = rows.first() else {
            return Ok(());
        };
        let text = |c: &str| {
            row.get(c)
                .and_then(DbValue::to_php_string)
                .unwrap_or_default()
        };
        let instances = placed_instances(ctx, &text("uuid"));
        delete_block_content(&request.services, id, &text("type"), &instances).await
    })
}

inventory::submit! {
    rupal_page::entity_delete::EntityDelete {
        entity_type: "block_content",
        delete: delete_registered,
    }
}
