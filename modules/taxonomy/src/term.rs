//! `TermForm` (`entity.taxonomy_term.add_form` through
//! `TaxonomyController::addForm()`, `entity.taxonomy_term.edit_form`) and
//! `TermDeleteForm` (`entity.taxonomy_term.delete_form`).
//!
//! The form is `ContentEntityForm` with the form display widgets of
//! rupal-field (like the node form), the `relations` details (parents,
//! weight), the revision fields and default_admin's content form layout
//! (a theme form alter in rupal-page).

use std::borrow::Cow;
use std::sync::Arc;

use async_trait::async_trait;
use rupal_database::Value as DbValue;
use rupal_entity::save::{ContentEntity, SaveContext};
use rupal_entity::sql::SqlContentEntityStorage;
use rupal_entity_form::{self as entity_form, ContentEntityForm, RevisionUi, text};
use rupal_field::definitions::{FieldConfigSet, FieldDefinition, field_definitions};
use rupal_field::entity_view::FieldDisplayDefault;
use rupal_field::widget::{WidgetEnv, collect_form_display};
use rupal_form::php::{self, set, t};
use rupal_form::{FormContext, FormInterface, FormState};
use rupal_page::config_entity::LogContext;
use rupal_page::controller::{Controller, ControllerDefinition, HtmlController};
use rupal_page::{
    ControllerFuture, ControllerRequest, ControllerResponse, MainContent, PageContext, PageError,
    RequestServices,
};
use rupal_php_compat::{PhpArray, Value};
use rupal_plugin::{CreateArgs, CreatePlugin, PluginError, plugin};

use crate::tree::{Hierarchy, TreeData};
use crate::vocabulary::{Vocabulary, route_vocabulary};
use crate::{arr, form_err, list, setup};

/// The `form` display options of the term base fields
/// (`Term::baseFieldDefinitions()`, `ContentEntityBase` (langcode),
/// `RevisionLogEntityTrait`, `path`). `description` asks for
/// `text_textfield`, which does not apply to `text_long`: the widget
/// manager falls back to the field type's default widget `text_textarea`.
#[must_use]
pub fn term_base_field_form_options() -> Vec<FieldDisplayDefault> {
    let opt = |name: &str, pairs: &[(&str, Value)]| FieldDisplayDefault {
        name: name.to_owned(),
        configurable: true,
        options: arr(pairs),
    };
    vec![
        opt(
            "langcode",
            &[
                ("type", Value::str("language_select")),
                ("weight", Value::Int(2)),
            ],
        ),
        opt(
            "revision_log_message",
            &[
                ("type", Value::str("string_textarea")),
                ("weight", Value::Int(25)),
                ("settings", Value::Array(arr(&[("rows", Value::Int(4))]))),
            ],
        ),
        opt(
            "status",
            &[
                ("type", Value::str("boolean_checkbox")),
                (
                    "settings",
                    Value::Array(arr(&[("display_label", Value::Bool(true))])),
                ),
                ("weight", Value::Int(100)),
            ],
        ),
        opt(
            "name",
            &[
                ("type", Value::str("string_textfield")),
                ("weight", Value::Int(-5)),
            ],
        ),
        opt(
            "description",
            &[
                ("type", Value::str("text_textarea")),
                ("weight", Value::Int(0)),
            ],
        ),
        opt(
            "path",
            &[("type", Value::str("path")), ("weight", Value::Int(30))],
        ),
    ]
}

/// `TermForm`.
#[derive(Clone)]
pub struct TermForm {
    /// The shared content entity form parts.
    base: ContentEntityForm,
    vocabulary: Vocabulary,
    hierarchy: Hierarchy,
    /// `<root>` and the tree (`str_repeat('-', depth) . name`).
    parent_options: Vec<(i64, String)>,
    parent_default: Vec<i64>,
    has_destination: bool,
    overview_access: bool,
    /// The `watchdog` row's request facts.
    log: LogContext,
    /// content_moderation: the workflow and state of a moderated
    /// vocabulary.
    moderation: Option<entity_form::moderation::ModerationFormParts>,
    /// The current user (moderation transition permissions).
    account: rupal_page::PageAccount,
    /// content_translation: the facts of a term with translations.
    translation: Option<entity_form::translation::TranslationFacts>,
    /// The configurable languages (langcode, name).
    languages: Vec<(String, String)>,
    /// The term's paths in its language: canonical, edit form (of a new
    /// term: with the language prefix and the ID 0, replaced on insert).
    paths: (String, String),
}

impl std::fmt::Debug for TermForm {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("TermForm")
    }
}

impl TermForm {
    fn term(&self) -> &ContentEntity {
        &self.base.entity
    }

    fn form(&self, mut form: PhpArray) -> rupal_form::Result<PhpArray> {
        // TermForm::form().
        let mut relations = arr(&[
            ("#type", Value::str("details")),
            ("#title", t("Relations", &[])),
            ("#open", Value::Bool(self.hierarchy == Hierarchy::Multiple)),
            ("#weight", Value::Int(10)),
        ]);
        let mut options = PhpArray::new();
        for (k, v) in &self.parent_options {
            options.insert(*k, Value::str(v));
        }
        let mut default = PhpArray::new();
        for p in &self.parent_default {
            default.push(Value::Int(*p));
        }
        relations.insert(
            "parent",
            Value::Array(arr(&[
                ("#type", Value::str("select")),
                ("#title", t("Parent terms", &[])),
                ("#options", Value::Array(options)),
                ("#default_value", Value::Array(default)),
                ("#multiple", Value::Bool(true)),
            ])),
        );
        let weight = self
            .term()
            .get_value("weight", "value")
            .and_then(DbValue::as_i64)
            .unwrap_or(0);
        relations.insert(
            "weight",
            Value::Array(arr(&[
                ("#type", Value::str("textfield")),
                ("#title", t("Weight", &[])),
                ("#size", Value::Int(6)),
                ("#default_value", Value::Int(weight)),
                (
                    "#description",
                    t("Terms are displayed in ascending order by weight.", &[]),
                ),
                ("#required", Value::Bool(true)),
            ])),
        );
        set(&mut form, "relations", Value::Array(relations));
        set(
            &mut form,
            "vid",
            Value::Array(arr(&[
                ("#type", Value::str("value")),
                ("#value", Value::str(&self.vocabulary.id())),
            ])),
        );
        set(
            &mut form,
            "tid",
            Value::Array(arr(&[
                ("#type", Value::str("value")),
                ("#value", self.term().id().map_or(Value::Null, Value::Int)),
            ])),
        );
        // ContentEntityForm::form().
        let mut form = self.base.form(
            form,
            RevisionUi::Shown {
                new_revision_default: self.vocabulary.new_revision(),
            },
            &[],
        )?;
        // content_moderation: EntityTypeInfo::formAlter() (the term forms
        // have the `default` operation).
        if let Some(parts) = &self.moderation {
            entity_form::moderation::form_alter(
                &mut form,
                parts,
                entity_form::moderation::RevisionEnforcement::of("taxonomy_term"),
            );
        }
        Ok(form)
    }

    /// `EntityForm::actionsElement()` with `TermForm::actions()`.
    fn actions(&self) -> PhpArray {
        let mut actions = PhpArray::new();
        actions.insert("submit", entity_form::submit_button());
        if let (false, Some(tid)) = (self.term().is_new(), self.term().id()) {
            actions.insert(
                "delete",
                entity_form::delete_link(
                    "entity.taxonomy_term.delete_form",
                    "taxonomy_term",
                    tid,
                    &self.base.default_langcode,
                ),
            );
        }
        if !self.has_destination {
            actions.insert(
                "overview",
                Value::Array(arr(&[
                    ("#type", Value::str("submit")),
                    ("#value", t("Save and go to list", &[])),
                    ("#weight", Value::Int(20)),
                    ("#submit", list(&["::submitForm", "::save", "::overview"])),
                    ("#access", Value::Bool(self.overview_access)),
                ])),
            );
        }
        entity_form::actions_element(actions)
    }

    /// `ContentEntityForm::buildEntity()` + `TermForm::buildEntity()`.
    fn build_entity(&self, state: &FormState) -> ContentEntity {
        let mut term = self.base.copy_form_values(state);
        // Prevent leading and trailing spaces in term names.
        let name = text(&term, "name", "value");
        term.set(
            "name",
            vec![vec![("value".into(), DbValue::Str(name.trim().to_owned()))]],
        );
        // Assign parents with proper delta values starting from 0.
        let parents: Vec<i64> = match state.values.get("parent") {
            Some(Value::Array(a)) => a
                .iter()
                .map(|(_, v)| rupal_typed_data::php::to_int(v))
                .collect(),
            Some(v) if !matches!(v, Value::Null) => vec![rupal_typed_data::php::to_int(v)],
            _ => Vec::new(),
        };
        term.set(
            "parent",
            parents
                .into_iter()
                .map(|p| vec![("target_id".to_owned(), DbValue::Int(p))])
                .collect(),
        );
        if let Some(w) = state.values.get("weight") {
            term.set(
                "weight",
                vec![vec![(
                    "value".into(),
                    DbValue::Int(rupal_typed_data::php::to_int(w)),
                )]],
            );
        }
        // ContentEntityForm::buildEntity(): RevisionLogInterface. The
        // golden: a new term's first revision has no `revision_user` (NULL)
        // but the creation time; a new revision of an existing term has both.
        self.base.set_new_revision(&mut term, state);
        // content_moderation: the `moderation_state` widget's value.
        if self.moderation.is_some()
            && let Some(s) = entity_form::moderation::submitted_state(state)
        {
            term.set_moderation_state(Some(s));
        }
        if let Some(facts) = &self.translation {
            entity_form::translation::entity_build(
                &mut term,
                state,
                facts,
                self.base.services.time.request_time(),
            );
        }
        if term.is_new() {
            term.set(
                "revision_created",
                vec![vec![(
                    "value".into(),
                    DbValue::Int(self.base.services.time.request_time()),
                )]],
            );
        }
        term
    }

    /// `TermForm::save()`.
    async fn save(&self, state: &mut FormState, ctx: &FormContext) -> rupal_form::Result<()> {
        let mut term = self.build_entity(state);
        self.base.update_changed_time(&mut term);
        let insert = term.is_new();
        let tid = self.base.save(&mut term).await?;
        entity_form::save_entity_path_alias(
            &self.base.services,
            state,
            &format!("/taxonomy/term/{tid}"),
            &term.langcode(),
        )
        .await
        .map_err(form_err)?;
        invalidate_term(&self.base.services, tid).await;
        let name = text(&term, "name", "value");
        // `$term->toLink()`: the URL and `hreflang` of the term's language.
        let (canonical, edit) = if insert {
            // The language prefix of the new term's URLs (`/en/...`).
            (
                self.paths
                    .0
                    .replace("/taxonomy/term/0", &format!("/taxonomy/term/{tid}")),
                self.paths.1.replace(
                    "/taxonomy/term/0/edit",
                    &format!("/taxonomy/term/{tid}/edit"),
                ),
            )
        } else {
            self.paths.clone()
        };
        let link = format!(
            "<a href=\"{}\" hreflang=\"{}\">{}</a>",
            rupal_component::html::escape(&canonical),
            term.langcode(),
            rupal_component::html::escape(&name)
        );
        let args = [("%term", rupal_render::markup::markup_value(&link))];
        // `$term->save()` returns SAVED_NEW, SAVED_UPDATED, or FALSE for a
        // non-default revision (a pending revision of content_moderation): then no message, no log entry
        // and no redirect.
        let saved = insert || term.is_default_revision();
        if saved {
            // Boxed: the form submit future is deep.
            Box::pin(
                crate::log::term_saved_at(insert, &name, &edit, &term.langcode())
                    .write(&self.log, &self.base.services.conn),
            )
            .await;
        }
        if insert {
            ctx.messenger
                .add_message(t("Created new term %term.", &args), "status");
        } else if saved {
            ctx.messenger
                .add_message(t("Updated term %term.", &args), "status");
            state.redirect = Some(rupal_routing::Url::from_route(
                "entity.taxonomy_term.canonical",
                arr(&[("taxonomy_term", Value::Int(tid))]),
                arr(&[("language", Value::str(&term.langcode()))]),
            ));
        }
        // TermTranslationHandler::entityFormSave(): a new translation goes
        // to its edit form.
        if self.translation.as_ref().is_some_and(|f| f.new_translation) {
            state.redirect = Some(rupal_routing::Url::from_route(
                "entity.taxonomy_term.edit_form",
                arr(&[("taxonomy_term", Value::Int(tid))]),
                arr(&[("language", Value::str(&term.langcode()))]),
            ));
        }
        state.set_value("tid", Value::Int(tid));
        state.set("tid", Value::Int(tid));
        // content_moderation: EntityTypeInfo::bundleFormRedirect() (after
        // `::save` of the Save button; "Save and go to list" redirects
        // after it).
        if self.moderation.is_some() {
            entity_form::moderation::bundle_form_redirect(
                &self.base.services.conn,
                "taxonomy_term",
                tid,
                state,
            )
            .await?;
        }
        Ok(())
    }
}

#[async_trait]
impl FormInterface for TermForm {
    fn form_id(&self) -> String {
        format!("taxonomy_term_{}_form", self.vocabulary.id())
    }

    fn base_form_id(&self) -> Option<String> {
        Some("taxonomy_term_form".into())
    }

    async fn build_form(
        &self,
        mut form: PhpArray,
        state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<PhpArray> {
        if let Some(tid) = self.term().id() {
            // EntityForm::buildForm(): addCacheableDependency($form, $entity).
            entity_form::add_cache_dependency(&mut form, &format!("taxonomy_term:{tid}"), false);
        }
        // The widget state of unlimited fields ("Add another item", the
        // deltas posted back: `ContentEntityForm::rebuilt()`).
        let rebuilt = self.base.rebuilt(state).map(|base| Self {
            base,
            ..self.clone()
        });
        let this = rebuilt.as_ref().unwrap_or(self);
        let mut form = this.form(form)?;
        set(&mut form, "actions", Value::Array(self.actions()));
        // content_translation: TermTranslationHandler::entityFormAlter()
        // (a form alter: after the actions).
        if let Some(facts) = &self.translation {
            let label = text(self.term(), "name", "value");
            entity_form::translation::form_alter(
                &mut form,
                facts,
                self.term(),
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
        let term = self.build_entity(state);
        let mut violations = Vec::new();
        for v in self.base.violations(&term).await? {
            let field = v.property_path.split('.').next().unwrap_or_default();
            if field == "parent" || field == "weight" {
                state.set_error_by_name(field, Value::str(&v.message))?;
            } else {
                violations.push(v);
            }
        }
        self.base.flag_violations(state, violations)?;
        // TermForm::validateForm(): numeric weight.
        if let Some(w) = state.values.get("weight")
            && php::num(&php::to_str(w)).is_none()
        {
            state.set_error_by_name("weight", t("Weight value must be numeric.", &[]))?;
        }
        if let Some(parts) = &self.moderation {
            entity_form::moderation::validate(
                &self.base.services.conn,
                &self.account,
                &term,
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
            "overview" => {
                state.set_redirect(
                    "entity.taxonomy_vocabulary.overview_form",
                    arr(&[("taxonomy_vocabulary", Value::str(&self.vocabulary.id()))]),
                );
                Ok(())
            }
            other => Err(rupal_form::FormError::UnknownCallback(format!("::{other}"))),
        }
    }
}

/// `Cache::invalidateTags()` of a term save or delete that is not done by
/// the storage (the list tags of the vocabulary).
pub(crate) async fn invalidate_term(services: &RequestServices, tid: i64) {
    crate::invalidate(
        &services.conn,
        &[
            format!("taxonomy_term:{tid}"),
            "taxonomy_term_list".to_owned(),
        ],
    )
    .await;
}

/// `Term::delete()` rows: the term, its path aliases, its `taxonomy_index`
/// rows (`taxonomy_taxonomy_term_delete()`), and the parent rows that point
/// at it are left to the children's delete (`Term::postDelete()` deletes
/// orphans: see [`delete_term`]).
pub(crate) async fn delete_term_rows(services: &RequestServices, tid: i64) -> Result<(), String> {
    let conn = &services.conn;
    entity_form::delete_path_aliases(conn, &format!("/taxonomy/term/{tid}")).await?;
    let mut q = conn.delete("taxonomy_index");
    q.condition("tid", tid, "=");
    conn.execute_delete(&q).await.map_err(|e| e.to_string())?;
    entity_form::delete_entity(conn, "taxonomy_term", tid).await?;
    invalidate_term(services, tid).await;
    Ok(())
}

/// `Term::delete()` with `Term::postDelete()`: children whose only parent
/// was the deleted term are deleted too; other children lose the parent row.
pub(crate) async fn delete_term(services: &RequestServices, tid: i64) -> Result<(), String> {
    let conn = &services.conn;
    let mut pending = vec![tid];
    while let Some(tid) = pending.pop() {
        let children = conn
            .fetch_all(
                "SELECT [entity_id] FROM {taxonomy_term__parent} WHERE [parent_target_id] = :tid",
                &rupal_database::args![":tid" => tid],
            )
            .await
            .map_err(|e| e.to_string())?;
        delete_term_rows(services, tid).await?;
        for row in children {
            let Some(child) = row.get("entity_id").and_then(DbValue::as_i64) else {
                continue;
            };
            let left = conn
                .fetch_field(
                    "SELECT COUNT(*) FROM {taxonomy_term__parent} WHERE [entity_id] = :tid AND [parent_target_id] <> :p",
                    &rupal_database::args![":tid" => child, ":p" => tid],
                )
                .await
                .map_err(|e| e.to_string())?
                .and_then(|v| v.as_i64().or_else(|| v.to_php_string().and_then(|s| s.parse().ok())))
                .unwrap_or(0);
            if left == 0 {
                pending.push(child);
            } else {
                for table in ["taxonomy_term__parent", "taxonomy_term_revision__parent"] {
                    let mut q = conn.delete(table);
                    q.condition("entity_id", child, "=");
                    q.condition("parent_target_id", tid, "=");
                    conn.execute_delete(&q).await.map_err(|e| e.to_string())?;
                }
            }
        }
    }
    Ok(())
}

/// `TermDeleteForm` (`ContentEntityDeleteForm`).
#[derive(Clone)]
pub struct TermDeleteForm {
    term: ContentEntity,
    services: RequestServices,
    log: LogContext,
    /// The configurable languages (a translation's name).
    languages: Vec<(String, String)>,
    /// The current user (the save of a translation's removal).
    uid: i64,
    /// The site default language.
    default_langcode: String,
}

impl std::fmt::Debug for TermDeleteForm {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("TermDeleteForm")
    }
}

#[async_trait]
impl FormInterface for TermDeleteForm {
    fn form_id(&self) -> String {
        format!("taxonomy_term_{}_delete_form", self.term.bundle())
    }

    fn base_form_id(&self) -> Option<String> {
        Some("taxonomy_term_confirm_form".into())
    }

    async fn build_form(
        &self,
        form: PhpArray,
        _state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<PhpArray> {
        let cancel = rupal_routing::Url::from_route(
            "entity.taxonomy_vocabulary.collection",
            PhpArray::new(),
            PhpArray::new(),
        );
        let label = text(&self.term, "name", "value");
        let translation = !self.term.is_default_translation();
        let language =
            entity_form::translation::language_name(&self.languages, &self.term.langcode());
        let question = if translation {
            entity_form::translation::delete_question(&language, "taxonomy term", &label)
        } else {
            t(
                "Are you sure you want to delete the @entity-type %label?",
                &[
                    ("@entity-type", Value::str("taxonomy term")),
                    ("%label", Value::str(&label)),
                ],
            )
        };
        let mut form = entity_form::confirm_form(
            form,
            &format!("taxonomy_term:{}", self.term.id().unwrap_or(0)),
            question,
            &cancel,
        );
        if translation
            && let Some(Value::Array(actions)) = form.get_mut("actions")
            && let Some(Value::Array(submit)) = actions.get_mut("submit")
        {
            submit.insert(
                "#value",
                entity_form::translation::delete_submit_label(&language),
            );
        }
        // TermDeleteForm::getDescription().
        set(
            &mut form,
            "description",
            Value::Array(arr(&[(
                "#markup",
                t(
                    "Deleting a term will delete all its children if there are any. This action cannot be undone.",
                    &[],
                ),
            )])),
        );
        Ok(form)
    }

    async fn submit_form(
        &self,
        _form: &mut PhpArray,
        state: &mut FormState,
        ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        let tid = self.term.id().unwrap_or(0);
        let name = text(&self.term, "name", "value");
        if !self.term.is_default_translation() {
            return self.delete_translation(tid, &name, state, ctx).await;
        }
        delete_term(&self.services, tid).await.map_err(form_err)?;
        ctx.messenger.add_message(
            t("Deleted term %name.", &[("%name", Value::str(&name))]),
            "status",
        );
        crate::log::term_deleted(&name)
            .write(&self.log, &self.services.conn)
            .await;
        state.set_redirect("entity.taxonomy_vocabulary.collection", PhpArray::new());
        Ok(())
    }
}

impl TermDeleteForm {
    /// `ContentEntityDeleteForm::submitForm()` of a translation:
    /// `removeTranslation()` and `save()`, the translation's path aliases
    /// (`PathHooks::entityTranslationDelete()`), `TermDeleteForm`'s message,
    /// the log row of a translation, the redirect to the term in its
    /// original language.
    async fn delete_translation(
        &self,
        tid: i64,
        name: &str,
        state: &mut FormState,
        ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        let langcode = self.term.langcode();
        let mut term = self.term.clone();
        term.remove_translation(&langcode);
        let save_ctx = SaveContext {
            time: self.services.time.as_ref(),
            current_user: self.uid,
            default_langcode: &self.default_langcode,
        };
        let ty = rupal_entity::entity_type::entity_type("taxonomy_term")
            .ok_or_else(|| form_err("no taxonomy_term entity type"))?;
        SqlContentEntityStorage::new(&self.services.conn, ty)
            .await
            .map_err(form_err)?
            .save(&mut term, &save_ctx)
            .await
            .map_err(form_err)?;
        let conn = &self.services.conn;
        let ids = conn
            .fetch_all(
                "SELECT [id] FROM {path_alias} WHERE [path] = :p AND [langcode] = :l",
                &rupal_database::args![":p" => format!("/taxonomy/term/{tid}"), ":l" => langcode.clone()],
            )
            .await
            .map_err(form_err)?;
        for row in ids {
            if let Some(id) = row.get("id").and_then(DbValue::as_i64) {
                entity_form::delete_entity(conn, "path_alias", id)
                    .await
                    .map_err(form_err)?;
            }
        }
        invalidate_term(&self.services, tid).await;
        ctx.messenger.add_message(
            t("Deleted term %name.", &[("%name", Value::str(name))]),
            "status",
        );
        let language = entity_form::translation::language_name(&self.languages, &langcode);
        crate::log::term_translation_deleted(name, &language)
            .write(&self.log, &self.services.conn)
            .await;
        state.redirect = Some(rupal_routing::Url::from_route(
            "entity.taxonomy_term.canonical",
            arr(&[("taxonomy_term", Value::Int(tid))]),
            arr(&[("language", Value::str(&term.default_translation_langcode()))]),
        ));
        Ok(())
    }
}

fn needs_request() -> PageError {
    PageError::NotImplemented("the term forms need the request".into())
}

/// `TermAccessControlHandler` for `update`/`delete`: `administer
/// taxonomy`, or `edit terms in <vid>` / `delete terms in <vid>`.
fn term_access(ctx: &PageContext, vid: &str, op: &str) -> bool {
    let verb = if op == "update" { "edit" } else { "delete" };
    ctx.account.has_permission("administer taxonomy")
        || ctx
            .account
            .has_permission(&format!("{verb} terms in {vid}"))
}

async fn storage(
    conn: &rupal_database::Connection,
) -> Result<SqlContentEntityStorage<'_>, PageError> {
    let t = rupal_entity::entity_type::entity_type("taxonomy_term")
        .ok_or_else(|| setup("no taxonomy_term entity type"))?;
    SqlContentEntityStorage::new(conn, t).await.map_err(setup)
}

async fn load_term(ctx: &PageContext, req: &ControllerRequest) -> Result<ContentEntity, PageError> {
    let tid = ctx
        .request
        .raw_parameter("taxonomy_term")
        .and_then(|n| n.parse::<i64>().ok())
        .ok_or_else(|| setup("no taxonomy_term parameter"))?;
    storage(&req.services.conn)
        .await?
        .load_entity(tid)
        .await
        .map_err(setup)?
        .ok_or_else(|| setup(format!("term {tid} vanished")))
}

fn term_fields(ctx: &PageContext, vid: &str) -> Result<Vec<FieldDefinition>, PageError> {
    let set = FieldConfigSet::from_config(
        ctx.config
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
    field_definitions("taxonomy_term", vid, &set).map_err(setup)
}

async fn term_form(
    ctx: &PageContext,
    req: &ControllerRequest,
    mut term: ContentEntity,
    vocabulary: Vocabulary,
) -> Result<TermForm, PageError> {
    let conn = &req.services.conn;
    let vid = vocabulary.id();
    let mut fields = term_fields(ctx, &vid)?;
    let mut defaults = term_base_field_form_options();
    let workflow =
        entity_form::moderation::add_field(conn, &term, &mut fields, &mut defaults).await?;
    let mut display = collect_form_display(
        |n| ctx.config.get(n),
        "taxonomy_term",
        &vid,
        "default",
        &defaults,
    );
    let moderation = match workflow {
        Some(w) => Some(
            entity_form::moderation::prepare_form(conn, &ctx.account, &mut term, w, &mut display)
                .await?,
        ),
        None => None,
    };
    let data = TreeData::load(conn, &vid).await.map_err(setup)?;
    let mut exclude = Vec::new();
    if let Some(tid) = term.id() {
        exclude.extend(data.tree(tid, None).iter().map(|t| t.tid));
        exclude.push(tid);
    }
    let mut parent_options = vec![(0, "<root>".to_owned())];
    for item in data.tree(0, None) {
        if !exclude.contains(&item.tid) && !parent_options.iter().any(|(k, _)| *k == item.tid) {
            parent_options.push((item.tid, format!("{}{}", "-".repeat(item.depth), item.name)));
        }
    }
    let mut parent_default: Vec<i64> = term
        .get("parent")
        .iter()
        .filter_map(|i| {
            i.iter()
                .find(|(k, _)| k == "target_id")
                .and_then(|(_, v)| v.as_i64())
        })
        .collect();
    if parent_default.is_empty() {
        parent_default = vec![0];
    }
    if let Some(p) = req.query.get("parent") {
        let wanted: Vec<i64> = match p {
            Value::Array(a) => a
                .iter()
                .map(|(_, v)| rupal_typed_data::php::to_int(v))
                .collect(),
            v => vec![rupal_typed_data::php::to_int(v)],
        };
        parent_default = parent_options
            .iter()
            .map(|(k, _)| *k)
            .filter(|k| wanted.contains(k))
            .collect();
    }
    let hierarchy = crate::tree::hierarchy(conn, &vid).await.map_err(setup)?;
    let timezone = ctx
        .config
        .string("system.date", &["timezone", "default"])
        .unwrap_or_else(|| "UTC".into());
    let tid = term.id();
    let env = WidgetEnv {
        entity_bundle: vid.clone(),
        entity_langcode: term.langcode(),
        ckeditor5: ctx.modules.iter().any(|m| m == "ckeditor5"),
        media: ctx.module_exists("media"),
        layout_builder: ctx.module_exists("layout_builder"),
        text_formats: entity_form::text_formats(ctx),
        current_uid: i64::try_from(ctx.account.uid).unwrap_or(0),
        candidates: Vec::new(),
        entity_is_new: term.is_new(),
        entity_type: "taxonomy_term".into(),
        entity_id: tid,
        internal_path: tid.map(|t| format!("taxonomy/term/{t}")),
        labels: Vec::new(),
        timezone,
        hash_salt: ctx.config.hash_salt.clone(),
        has_advanced: true,
        comment_counts: Vec::new(),
        ..WidgetEnv::default()
    };
    let edit_denied = entity_form::edit_denied_fields(conn, &ctx.account, &term, &display).await?;
    let mut translation = entity_form::translation::facts(
        ctx,
        conn,
        &term,
        (
            term_access(ctx, &vid, "update"),
            term_access(ctx, &vid, "delete"),
        ),
        &format!("translate {vid} taxonomy_term"),
        entity_form::translation::Handler::Term,
    )
    .await
    .map_err(setup)?;
    let langcode = term.langcode();
    let paths = tid.map_or_else(
        || {
            (
                ctx.request
                    .language
                    .path_in_language("/taxonomy/term/0", &langcode),
                ctx.request
                    .language
                    .path_in_language("/taxonomy/term/0/edit", &langcode),
            )
        },
        |tid| {
            (
                ctx.request
                    .language
                    .path_in_language(&format!("/taxonomy/term/{tid}"), &langcode),
                ctx.request
                    .language
                    .path_in_language(&format!("/taxonomy/term/{tid}/edit"), &langcode),
            )
        },
    );
    if let Some(facts) = &mut translation {
        facts.moderated = moderation.is_some();
        facts.affected_only |= facts.moderated;
        if let Some(tid) = tid {
            facts.original_edit_url = ctx.request.language.path_in_language(
                &format!("/taxonomy/term/{tid}/edit"),
                &term.default_translation_langcode(),
            );
        }
        let untranslatable = term.untranslatable_fields();
        facts.hidden_fields = display
            .components
            .iter()
            .map(|c| c.name.clone())
            .filter(|n| untranslatable.contains(n))
            .collect();
    }
    Ok(TermForm {
        base: ContentEntityForm {
            entity: term,
            fields,
            display,
            env,
            edit_denied,
            services: req.services.clone(),
            default_langcode: crate::default_langcode(ctx),
        },
        vocabulary,
        hierarchy,
        parent_options,
        parent_default,
        has_destination: req.query.get("destination").is_some(),
        overview_access: ctx.account.has_permission("access taxonomy overview"),
        log: LogContext::of(ctx, req),
        moderation,
        account: ctx.account.clone(),
        translation,
        languages: entity_form::translation::language_names(ctx),
        paths,
    })
}

/// `TaxonomyController::addForm()` (`entity.taxonomy_term.add_form`).
#[plugin(Controller, id = "Drupal\\taxonomy\\Controller\\TaxonomyController.addForm", definition = ControllerDefinition {
    callable: Cow::Borrowed("Drupal\\taxonomy\\Controller\\TaxonomyController.addForm"),
})]
#[derive(Debug)]
pub struct TermAddController;

impl CreatePlugin<Controller> for TermAddController {
    fn create(_args: CreateArgs<'_, Controller>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

impl HtmlController for TermAddController {
    fn main_content(&self, _ctx: &PageContext) -> Result<MainContent, PageError> {
        Err(needs_request())
    }

    fn handle<'a>(
        &'a self,
        ctx: &'a PageContext,
        request: &'a Arc<ControllerRequest>,
    ) -> ControllerFuture<'a> {
        Box::pin(async move {
            let vocabulary = route_vocabulary(ctx)?;
            let langcode = crate::default_langcode(ctx);
            let save_ctx = SaveContext {
                time: request.services.time.as_ref(),
                current_user: i64::try_from(ctx.account.uid).unwrap_or(0),
                default_langcode: &langcode,
            };
            let term = storage(&request.services.conn)
                .await?
                .create(&[("vid".into(), Value::str(&vocabulary.id()))], &save_ctx)
                .await
                .map_err(setup)?;
            let form = term_form(ctx, request, term, vocabulary).await?;
            let fctx = term_form_context(ctx, request);
            let mut response = rupal_page::form::run_form(&form, fctx).await?;
            if let ControllerResponse::Page(c) = &mut response {
                c.title = Some(t("Add term", &[]));
            }
            Ok(response)
        })
    }
}

/// `entity_form.taxonomy_term.default` (`entity.taxonomy_term.edit_form`).
#[plugin(Controller, id = "entity_form.taxonomy_term.default", definition = ControllerDefinition {
    callable: Cow::Borrowed("entity_form.taxonomy_term.default"),
})]
#[derive(Debug)]
pub struct TermEditController;

impl CreatePlugin<Controller> for TermEditController {
    fn create(_args: CreateArgs<'_, Controller>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

impl HtmlController for TermEditController {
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
            // moderated term.
            let mut term = entity_form::moderation::active_revision(
                &request.services.conn,
                load_term(ctx, request).await?,
                &ctx.request.language.content,
            )
            .await?;
            // EntityConverter: getTranslationFromContext().
            term.switch_translation(&ctx.request.language.content);
            let vid = term.bundle();
            let vocabulary = ctx
                .config
                .objects
                .get(&format!("taxonomy.vocabulary.{vid}"))
                .map(|a| Vocabulary { values: a.clone() })
                .ok_or_else(|| setup(format!("vocabulary {vid} vanished")))?;
            // ContentEntityForm::prepareEntity(): hide the revision log.
            term.set("revision_log_message", Vec::new());
            // PathFieldItemList::computeValue(): the stored alias and its
            // `pid` (the save updates that alias instead of adding one).
            if let Some(tid) = term.id() {
                let rows = request
                    .services
                    .conn
                    .fetch_all(
                        "SELECT [id], [alias], [langcode] FROM {path_alias} WHERE [path] = :p AND [status] = 1 ORDER BY [id] DESC",
                        &rupal_database::args![":p" => format!("/taxonomy/term/{tid}")],
                    )
                    .await
                    .map_err(setup)?;
                if let Some(r) = rows.first() {
                    let get = |k: &str| r.get(k).cloned().unwrap_or(DbValue::Null);
                    term.set(
                        "path",
                        vec![vec![
                            ("alias".into(), get("alias")),
                            ("pid".into(), get("id")),
                            ("langcode".into(), get("langcode")),
                        ]],
                    );
                }
            }
            let form = term_form(ctx, request, term, vocabulary).await?;
            let fctx = term_form_context(ctx, request);
            let mut response = rupal_page::form::run_form(&form, fctx).await?;
            if let ControllerResponse::Page(c) = &mut response {
                c.title = Some(t("Edit term", &[]));
            }
            Ok(response)
        })
    }
}

/// `entity_form.taxonomy_term.delete`.
#[plugin(Controller, id = "entity_form.taxonomy_term.delete", definition = ControllerDefinition {
    callable: Cow::Borrowed("entity_form.taxonomy_term.delete"),
})]
#[derive(Debug)]
pub struct TermDeleteController;

impl CreatePlugin<Controller> for TermDeleteController {
    fn create(_args: CreateArgs<'_, Controller>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

impl HtmlController for TermDeleteController {
    fn main_content(&self, _ctx: &PageContext) -> Result<MainContent, PageError> {
        Err(needs_request())
    }

    fn handle<'a>(
        &'a self,
        ctx: &'a PageContext,
        request: &'a Arc<ControllerRequest>,
    ) -> ControllerFuture<'a> {
        Box::pin(async move {
            let mut term = load_term(ctx, request).await?;
            // EntityConverter: getTranslationFromContext().
            term.switch_translation(&ctx.request.language.content);
            let form = TermDeleteForm {
                term,
                services: request.services.clone(),
                log: LogContext::of(ctx, request),
                languages: entity_form::translation::language_names(ctx),
                uid: i64::try_from(ctx.account.uid).unwrap_or(0),
                default_langcode: crate::default_langcode(ctx),
            };
            let fctx = rupal_page::form::form_context(ctx, request);
            rupal_page::form::run_form(&form, fctx).await
        })
    }
}

/// `ContentTranslationController::edit()` for terms: the term form of the translation `langcode` with
/// `content_translation.translation_form` set.
///
/// # Errors
///
/// Database and form errors.
pub async fn translation_edit_page(
    ctx: &PageContext,
    req: &Arc<ControllerRequest>,
    langcode: &str,
) -> Result<ControllerResponse, PageError> {
    let mut term = load_term(ctx, req).await?;
    term.switch_translation(langcode);
    term.set("revision_log_message", Vec::new());
    let vocabulary = term_vocabulary(ctx, &term)?;
    let mut form = term_form(ctx, req, term, vocabulary).await?;
    if let Some(facts) = &mut form.translation {
        facts.translation_form = true;
    }
    rupal_page::form::run_form(&form, term_form_context(ctx, req)).await
}

/// `ContentTranslationController::add()` for terms: `prepareTranslation()` (the values of `source` in a new
/// translation `target`) and the term form, or a redirect to the edit form
/// of an existing translation.
///
/// # Errors
///
/// Database and form errors.
pub async fn translation_add_page(
    ctx: &PageContext,
    req: &Arc<ControllerRequest>,
    source: &str,
    target: &str,
) -> Result<ControllerResponse, PageError> {
    let mut term = load_term(ctx, req).await?;
    let tid = term.id().unwrap_or(0);
    if term.has_translation(target) {
        let languages = entity_form::translation::language_names(ctx);
        let name = entity_form::translation::language_name(&languages, target);
        rupal_page::form::form_context(ctx, req)
            .messenger
            .add_message(
                t(
                    "A translation already exists for @language.",
                    &[("@language", Value::str(&name))],
                ),
                "error",
            );
        let host = if ctx.request.http_host.is_empty() {
            &ctx.request.host
        } else {
            &ctx.request.http_host
        };
        return Ok(ControllerResponse::Redirect {
            status: 302,
            location: format!(
                "http://{host}{}",
                ctx.request
                    .language
                    .path_in_language(&format!("/taxonomy/term/{tid}/edit"), target)
            ),
        });
    }
    term.switch_translation(source);
    term.add_translation(target);
    term.set("revision_translation_affected", Vec::new());
    term.set(
        "content_translation_source",
        vec![vec![("value".to_owned(), DbValue::Str(source.to_owned()))]],
    );
    term.set("revision_log_message", Vec::new());
    let vocabulary = term_vocabulary(ctx, &term)?;
    let form = term_form(ctx, req, term, vocabulary).await?;
    rupal_page::form::run_form(&form, term_form_context(ctx, req)).await
}

fn term_vocabulary(ctx: &PageContext, term: &ContentEntity) -> Result<Vocabulary, PageError> {
    let vid = term.bundle();
    ctx.config
        .objects
        .get(&format!("taxonomy.vocabulary.{vid}"))
        .map(|a| Vocabulary { values: a.clone() })
        .ok_or_else(|| setup(format!("vocabulary {vid} vanished")))
}

/// The form context of the term form: the `path` widget's element validate
/// callback (shared with the node form).
fn term_form_context(ctx: &PageContext, request: &ControllerRequest) -> FormContext {
    let mut fctx = rupal_page::form::form_context(ctx, request);
    let mut callbacks = (*fctx.callbacks).clone();
    entity_form::register_path_widget_validate(&mut callbacks);
    entity_form::translation::register_callbacks(&mut callbacks);
    fctx.callbacks = Arc::new(callbacks);
    fctx
}

/// The "Delete all taxonomy terms" batch of the uninstall page
/// (`PrepareModulesEntityUninstallForm::deleteContentEntities()`): `$term->delete()` with `Term::postDelete()`.
fn delete_registered<'a>(
    _ctx: &'a PageContext,
    request: &'a ControllerRequest,
    tid: i64,
) -> rupal_page::entity_delete::DeleteFuture<'a> {
    Box::pin(delete_term(&request.services, tid))
}

inventory::submit! {
    rupal_page::entity_delete::EntityDelete {
        entity_type: "taxonomy_term",
        delete: delete_registered,
    }
}
