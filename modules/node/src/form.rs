//! Node forms: `NodeForm` (`ContentEntityForm` with the
//! node parts), `NodeDeleteForm` (`ContentEntityDeleteForm`), the
//! `_entity_form` controllers (`entity_form.node.default`, `.edit`,
//! `.delete`) and `NodeController::addPage()`, plus the form alters that
//! the node form gets on the reference site: `menu_ui` (`menu` details) and
//! the `default_admin` theme (two-column layout, sidebar, accordion).
//!
//! The generic content entity form steps (form display, widgets, value
//! extraction, revision UI, validation through rupal-entity, save) are
//! written for nodes here first; `docs/guides/form.md` says what moves to a
//! shared crate when a second entity type gets a form.

use std::borrow::Cow;
use std::sync::Arc;

use async_trait::async_trait;
use rupal_database::Value as DbValue;
use rupal_entity::save::{ContentEntity, SaveContext};
use rupal_entity::sql::SqlContentEntityStorage;
use rupal_entity_form::image_widget::{self, FileWidgets, ImageWidgetField};
use rupal_entity_form::{self as entity_form, ContentEntityForm, RevisionUi, arr, db_to_php, text};
use rupal_field::entity_view::FieldDisplayDefault;
use rupal_field::widget::{AutocompleteCandidate, WidgetEnv, collect_form_display};
use rupal_form::php::{self, set, t as tr};
use rupal_form::{FormContext, FormInterface, FormState};
use rupal_page::controller::{Controller, ControllerDefinition, HtmlController};
use rupal_page::{
    ControllerFuture, ControllerRequest, ControllerResponse, MainContent, PageContext, PageError,
    RequestServices,
};
use rupal_php_compat::{PhpArray, Value};
use rupal_plugin::{CreateArgs, CreatePlugin, PluginError, plugin};

use crate::view;

fn list(items: &[&str]) -> Value {
    php::list(items)
}

fn setup(e: impl std::fmt::Display) -> PageError {
    PageError::Setup(e.to_string())
}

fn form_err(e: impl std::fmt::Display) -> rupal_form::FormError {
    rupal_form::FormError::Database(e.to_string())
}

/// The `form` display options of the node base fields
/// (`Node::baseFieldDefinitions()`, `EditorialContentEntityBase`,
/// `RevisionLogEntityTrait`, `path` module's `entity_base_field_info`).
#[must_use]
pub fn node_base_field_form_options() -> Vec<FieldDisplayDefault> {
    let opt = |name: &str, pairs: &[(&str, Value)]| FieldDisplayDefault {
        name: name.to_owned(),
        configurable: true,
        options: arr(pairs),
    };
    let hidden = |name: &str| opt(name, &[("region", Value::str("hidden"))]);
    vec![
        opt(
            "langcode",
            &[
                ("type", Value::str("language_select")),
                ("weight", Value::Int(2)),
            ],
        ),
        opt(
            "revision_log",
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
                ("weight", Value::Int(120)),
            ],
        ),
        opt(
            "title",
            &[
                ("type", Value::str("string_textfield")),
                ("weight", Value::Int(-5)),
            ],
        ),
        opt(
            "uid",
            &[
                ("type", Value::str("entity_reference_autocomplete")),
                ("weight", Value::Int(5)),
                (
                    "settings",
                    Value::Array(arr(&[
                        ("match_operator", Value::str("CONTAINS")),
                        ("size", Value::str("60")),
                        ("placeholder", Value::str("")),
                    ])),
                ),
            ],
        ),
        opt(
            "created",
            &[
                ("type", Value::str("datetime_timestamp")),
                ("weight", Value::Int(10)),
            ],
        ),
        hidden("promote"),
        hidden("sticky"),
        opt(
            "path",
            &[("type", Value::str("path")), ("weight", Value::Int(30))],
        ),
    ]
}

/// The key in `FormState::temporary` of the node that `::save` saved:
/// `nid`, `langcode`, `label`, `default_revision` (for the submit handlers
/// that run after it).
pub const SAVED_NODE: &str = "rupal_saved_node";

/// The form operation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Operation {
    /// `node.add` (`default`).
    Add,
    /// `entity.node.edit_form` (`edit`).
    Edit,
}

/// Everything the node form needs, loaded before the form is built.
#[derive(Clone)]
pub struct NodeForm {
    /// The operation.
    pub op: Operation,
    /// The shared content entity form parts (the node, its fields, form
    /// display, widget facts and field access).
    pub base: ContentEntityForm,
    /// The node type label.
    pub type_label: String,
    /// `node.type.<bundle>:new_revision`.
    pub new_revision_default: bool,
    /// `node.type.<bundle>:preview_mode` (0 disabled, 1 optional, 2 required).
    pub preview_mode: i64,
    /// The author's display name (`meta.author`).
    pub author_name: String,
    /// The `short` date of the `changed` time (`meta.changed`).
    pub changed_text: String,
    /// `administer nodes`.
    pub administer_nodes: bool,
    /// The options of the menu parent select (`main:` => `<Main navigation>`;
    /// empty: the node type has no menu, the alter adds nothing).
    pub menu_parents: Vec<(String, String)>,
    /// The `#default_value` of the menu parent select (`None`: the default
    /// is not among the options).
    pub menu_parent_default: Option<String>,
    /// The node's menu link (`None`: no link).
    pub menu_link: Option<MenuLinkDefaults>,
    /// The theme of the page.
    pub theme: String,
    /// The stored revision log (`ContentEntityForm::prepareEntity()` hides
    /// it in the form; `Node::preSaveRevision()` keeps it for an update
    /// without a new revision and an empty log).
    pub original_revision_log: Vec<rupal_entity::sql::Item>,
    /// The languages of the request (URLs in a translation's language).
    pub language: Option<rupal_page::language::PageLanguage>,
    /// The configurable languages (langcode, name), for the content
    /// translation form alter.
    pub languages: Vec<(String, String)>,
    /// The content translation facts of a node with translations.
    pub translation: Option<crate::translation::TranslationFacts>,
    /// `http://<host>` of the request (the `location` of log entries).
    pub log_host: String,
    /// content_moderation: the workflow and state of a moderated bundle.
    pub moderation: Option<entity_form::moderation::ModerationFormParts>,
    /// The current user (moderation transition permissions).
    pub account: rupal_page::PageAccount,
    /// The `image_image` or `file_generic` widget of a single-value image
    /// or file field and its value (the Upload and Remove buttons on htmx).
    /// Every such field, multi-value fields included.
    pub image: Vec<FileWidgets>,
}

/// `MenuUiUtility::getMenuLinkDefaults()` of a node with a menu link.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MenuLinkDefaults {
    /// The `menu_link_content` entity ID.
    pub entity_id: i64,
    /// The plugin ID (`menu_link_content:<uuid>`).
    pub id: String,
    /// `getTitle()`.
    pub title: String,
    /// `getDescription()` (`''` for NULL).
    pub description: String,
    /// `getMenuName()`.
    pub menu_name: String,
    /// `getParentId()`.
    pub parent: String,
    /// `getWeight()`.
    pub weight: i64,
}

impl std::fmt::Debug for NodeForm {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("NodeForm")
            .field("op", &self.op)
            .finish_non_exhaustive()
    }
}

impl NodeForm {
    /// The node (a new node for `Add`).
    #[must_use]
    pub fn node(&self) -> &ContentEntity {
        &self.base.entity
    }

    fn bundle(&self) -> String {
        self.base.entity.bundle()
    }

    /// `NodeForm::form()` + `ContentEntityForm::form()`.
    fn form(&self, mut form: PhpArray, state: &mut FormState) -> rupal_form::Result<PhpArray> {
        let node = self.node();
        // NodeForm::form().
        let mut cache = php::arr(&form, "#cache");
        cache.insert("max-age", Value::Int(0));
        set(&mut form, "#cache", Value::Array(cache));
        if self.op == Operation::Edit {
            let label = text(node, "title", "value");
            set(
                &mut form,
                "#title",
                tr(
                    "<em>Edit @type</em> @title",
                    &[
                        ("@type", Value::str(&self.type_label)),
                        ("@title", Value::str(&label)),
                    ],
                ),
            );
        }
        let changed = node
            .get_value("changed", "value")
            .map_or(Value::Null, db_to_php);
        set(
            &mut form,
            "changed",
            Value::Array(arr(&[
                ("#type", Value::str("hidden")),
                ("#default_value", changed),
            ])),
        );
        let own: Vec<&str> = self.image.iter().map(FileWidgets::name).collect();
        let mut form = self.base.form(
            form,
            RevisionUi::Shown {
                new_revision_default: self.new_revision_default,
            },
            &own,
        )?;
        for widgets in &self.image {
            set(
                &mut form,
                widgets.name(),
                Value::Array(widgets.element(self.base.may_edit(widgets.name()))),
            );
            widgets.set_upload_errors(state);
        }
        // Back in NodeForm::form().
        php::push(
            php::arr_mut(php::arr_mut(&mut form, "advanced"), "#attributes"),
            "class",
            Value::str("entity-meta"),
        );
        let published = node.get_value("status", "value").and_then(DbValue::as_i64) == Some(1);
        let mut meta = arr(&[
            ("#type", Value::str("details")),
            ("#group", Value::str("advanced")),
            ("#weight", Value::Int(-10)),
            ("#title", tr("Status", &[])),
            (
                "#attributes",
                Value::Array(arr(&[("class", list(&["entity-meta__header"]))])),
            ),
            ("#tree", Value::Bool(true)),
            ("#access", Value::Bool(self.administer_nodes)),
        ]);
        meta.insert(
            "published",
            Value::Array(arr(&[
                ("#type", Value::str("item")),
                (
                    "#markup",
                    if published {
                        tr("Published", &[])
                    } else {
                        tr("Not published", &[])
                    },
                ),
                ("#access", Value::Bool(!node.is_new())),
                (
                    "#wrapper_attributes",
                    Value::Array(arr(&[("class", list(&["entity-meta__title"]))])),
                ),
            ])),
        );
        meta.insert(
            "changed",
            Value::Array(arr(&[
                ("#type", Value::str("item")),
                ("#title", tr("Last saved", &[])),
                (
                    "#markup",
                    if node.is_new() {
                        tr("Not saved yet", &[])
                    } else {
                        Value::str(&self.changed_text)
                    },
                ),
                (
                    "#wrapper_attributes",
                    Value::Array(arr(&[("class", list(&["entity-meta__last-saved"]))])),
                ),
            ])),
        );
        meta.insert(
            "author",
            Value::Array(arr(&[
                ("#type", Value::str("item")),
                ("#title", tr("Author", &[])),
                ("#markup", Value::str(&self.author_name)),
                (
                    "#wrapper_attributes",
                    Value::Array(arr(&[("class", list(&["entity-meta__author"]))])),
                ),
            ])),
        );
        set(&mut form, "meta", Value::Array(meta));
        if let Some(Value::Array(status)) = form.get_mut("status") {
            status.insert("#group", Value::str("footer"));
        }
        // content_moderation: EntityTypeInfo::formAlter().
        if let Some(parts) = &self.moderation {
            entity_form::moderation::form_alter(
                &mut form,
                parts,
                entity_form::moderation::RevisionEnforcement::Node,
            );
        }
        set(
            &mut form,
            "author",
            Value::Array(arr(&[
                ("#type", Value::str("details")),
                ("#title", tr("Authoring information", &[])),
                ("#group", Value::str("advanced")),
                (
                    "#attributes",
                    Value::Array(arr(&[("class", list(&["node-form-author"]))])),
                ),
                ("#weight", Value::Int(90)),
                ("#optional", Value::Bool(true)),
            ])),
        );
        for f in ["uid", "created"] {
            if let Some(Value::Array(el)) = form.get_mut(f) {
                el.insert("#group", Value::str("author"));
            }
        }
        set(
            &mut form,
            "options",
            Value::Array(arr(&[
                ("#type", Value::str("details")),
                ("#title", tr("Promotion options", &[])),
                ("#group", Value::str("advanced")),
                (
                    "#attributes",
                    Value::Array(arr(&[("class", list(&["node-form-options"]))])),
                ),
                ("#weight", Value::Int(95)),
                ("#optional", Value::Bool(true)),
            ])),
        );
        for f in ["promote", "sticky"] {
            if let Some(Value::Array(el)) = form.get_mut(f) {
                el.insert("#group", Value::str("options"));
            }
        }
        php::push(
            php::arr_mut(&mut form, "#attached"),
            "library",
            Value::str("node/drupal.node"),
        );
        Ok(form)
    }

    /// `EntityForm::actionsElement()` with `NodeForm::actions()`.
    fn actions(&self) -> PhpArray {
        let mut actions = PhpArray::new();
        actions.insert("submit", entity_form::submit_button());
        if let (false, Some(nid)) = (self.node().is_new(), self.node().id()) {
            actions.insert(
                "delete",
                entity_form::delete_link(
                    "entity.node.delete_form",
                    "node",
                    nid,
                    &self.base.default_langcode,
                ),
            );
        }
        // NodeForm::actions().
        actions.insert(
            "preview",
            Value::Array(arr(&[
                ("#type", Value::str("submit")),
                ("#access", Value::Bool(self.preview_mode != 0)),
                ("#value", tr("Preview", &[])),
                ("#weight", Value::Int(20)),
                ("#submit", list(&["::submitForm", "::preview"])),
            ])),
        );
        if let Some(Value::Array(d)) = actions.get_mut("delete") {
            d.insert("#weight", Value::Int(100));
        }
        entity_form::actions_element(actions)
    }

    /// `ContentEntityForm::buildEntity()` + `copyFormValuesToEntity()`:
    /// the node with the submitted values.
    fn build_entity(&self, state: &FormState) -> ContentEntity {
        let mut node = self.base.copy_form_values(state);
        for widgets in &self.image {
            if self.base.may_edit(widgets.name()) {
                node.set(widgets.name(), widgets.items(state));
            }
        }
        // ContentEntityForm::buildEntity(): a new revision when asked.
        self.base.set_new_revision(&mut node, state);
        // content_moderation: the `moderation_state` widget's value.
        if self.moderation.is_some()
            && let Some(s) = entity_form::moderation::submitted_state(state)
        {
            node.set_moderation_state(Some(s));
        }
        // Node::preSaveRevision(): an update without a new revision keeps
        // the stored log when the submitted one is empty.
        let empty_log = node.get("revision_log").iter().all(|item| {
            item.iter()
                .all(|(_, v)| v.to_php_string().is_none_or(|t| t.is_empty()))
        });
        if !node.is_new() && !node.is_new_revision() && empty_log {
            node.set("revision_log", self.original_revision_log.clone());
        }
        crate::translation::entity_form_entity_build(&mut node, state);
        node
    }
}

#[async_trait]
impl FormInterface for NodeForm {
    fn as_any(&self) -> Option<&dyn std::any::Any> {
        Some(self)
    }

    fn form_id(&self) -> String {
        match self.op {
            Operation::Add => format!("node_{}_form", self.bundle()),
            Operation::Edit => format!("node_{}_edit_form", self.bundle()),
        }
    }

    fn base_form_id(&self) -> Option<String> {
        Some("node_form".into())
    }

    async fn build_form(
        &self,
        form: PhpArray,
        state: &mut FormState,
        ctx: &FormContext,
    ) -> rupal_form::Result<PhpArray> {
        // The upload's status messages (FileImageDimensions' resize).
        for widgets in &self.image {
            widgets.add_upload_statuses(ctx.messenger.as_ref());
        }
        // A rebuild after a widget button that keeps its items in the field
        // state (the media library).
        let mut form = match self.base.rebuilt(state) {
            Some(base) => {
                let mut rebuilt = self.clone();
                rebuilt.base = base;
                rebuilt.form(form, state)?
            }
            None => self.form(form, state)?,
        };
        set(&mut form, "actions", Value::Array(self.actions()));
        Ok(form)
    }

    async fn validate_form(
        &self,
        _form: &mut PhpArray,
        state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        // ContentEntityForm::validateForm(): build and validate the entity;
        // violations of the edited fields become form errors.
        let node = self.build_entity(state);
        let violations = self.base.violations(&node).await?;
        self.base.flag_violations(state, violations)?;
        if let Some(parts) = &self.moderation {
            entity_form::moderation::validate(
                &self.base.services.conn,
                &self.account,
                &node,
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
            "preview" => Err(rupal_form::FormError::Logic(
                "node preview is not ported".into(),
            )),
            other => Err(rupal_form::FormError::UnknownCallback(format!("::{other}"))),
        }
    }
}

impl NodeForm {
    /// `EntityReferenceItem::preSave()`: entities autocreated by an
    /// `entity_autocomplete` element (`['entity' => ['__autocreate' => TRUE,
    /// 'bundle', 'label']]`) are saved before the host entity, and the item
    /// gets their ID. Only taxonomy terms (the tags field).
    async fn save_autocreated(&self, state: &mut FormState) -> Result<(), String> {
        for c in &self.base.display.components {
            if !self.base.may_edit(&c.name) {
                continue;
            }
            let Some(field) = self.base.field(&c.name) else {
                continue;
            };
            let target = field
                .settings
                .get("target_type")
                .map(php::to_str)
                .unwrap_or_default();
            let Some(Value::Array(widget)) = state.values.get(c.name.as_str()).cloned() else {
                continue;
            };
            // Tags widget: field => ['target_id' => [items]]; others: deltas.
            let (mut items, nested) = match widget.get("target_id") {
                Some(Value::Array(list)) => (list.clone(), true),
                _ => (widget.clone(), false),
            };
            let mut changed = false;
            for (_, item) in items.iter_mut() {
                let Value::Array(item) = item else { continue };
                // The tags widget's items carry `entity`; a single-value
                // autocomplete element's value is `['entity' => ...]` below
                // `target_id` until `massageFormValues()` moves it up.
                let e = match (item.get("entity"), item.get("target_id")) {
                    (Some(Value::Array(e)), _) => e.clone(),
                    (_, Some(Value::Array(t))) => match t.get("entity") {
                        Some(Value::Array(e)) => e.clone(),
                        _ => continue,
                    },
                    _ => continue,
                };
                if !e
                    .get("__autocreate")
                    .is_some_and(|v| !rupal_render::markup::php_empty(v))
                {
                    continue;
                }
                if target != "taxonomy_term" {
                    return Err(format!("autocreate of {target} is not ported"));
                }
                let t = rupal_entity::entity_type::entity_type("taxonomy_term")
                    .ok_or_else(|| "no taxonomy_term entity type".to_owned())?;
                let storage = SqlContentEntityStorage::new(&self.base.services.conn, t)
                    .await
                    .map_err(|e| e.to_string())?;
                let ctx = self.base.save_context();
                let mut term = storage
                    .create(
                        &[
                            (
                                "vid".into(),
                                e.get("bundle").cloned().unwrap_or(Value::Null),
                            ),
                            (
                                "name".into(),
                                e.get("label").cloned().unwrap_or(Value::Null),
                            ),
                        ],
                        &ctx,
                    )
                    .await
                    .map_err(|e| e.to_string())?;
                let tid = storage
                    .save(&mut term, &ctx)
                    .await
                    .map_err(|e| e.to_string())?;
                item.remove("entity");
                item.insert("target_id", Value::Int(tid));
                changed = true;
            }
            if changed {
                let value = if nested {
                    let mut w = widget.clone();
                    w.insert("target_id", Value::Array(items));
                    w
                } else {
                    items
                };
                state.values.insert(c.name.as_str(), Value::Array(value));
            }
        }
        Ok(())
    }

    /// `NodeForm::save()` (with `ContentEntityForm::submitForm()`'s
    /// `updateChangedTime()`).
    async fn save(&self, state: &mut FormState, ctx: &FormContext) -> rupal_form::Result<()> {
        self.save_autocreated(state).await.map_err(form_err)?;
        let mut node = self.build_entity(state);
        self.base.update_changed_time(&mut node);
        let insert = node.is_new();
        let nid = self.base.save(&mut node).await?;
        let services = &self.base.services;
        // The translation's language (the default language on a site
        // without translations).
        let translated = node.translation_langcodes().len() > 1;
        let langcode = &if translated {
            node.langcode()
        } else {
            self.base.default_langcode.clone()
        };
        entity_form::save_entity_path_alias(services, state, &format!("/node/{nid}"), langcode)
            .await
            .map_err(form_err)?;
        invalidate_node_tags(services, nid).await;
        let label = text(&node, "title", "value");
        // `$node->toUrl()`: the alias saved above, in the node's language.
        let path = crate::translation::aliased_path(services, nid, langcode).await;
        let href = if translated {
            self.path_in_language(&path, langcode)
        } else {
            path
        };
        let link = format!(
            "<a href=\"{}\" hreflang=\"{langcode}\">{}</a>",
            href,
            rupal_component::html::escape(&label)
        );
        let message = if insert {
            "@type %title has been created."
        } else {
            "@type %title has been updated."
        };
        ctx.messenger.add_message(
            tr(
                message,
                &[
                    ("@type", Value::str(&self.type_label)),
                    ("%title", rupal_render::markup::markup_value(&link)),
                ],
            ),
            "status",
        );
        crate::translation::log(
            services,
            ctx,
            &self.log_host,
            "content",
            if insert {
                "@type: added %title."
            } else {
                "@type: updated %title."
            },
            &[("@type", self.bundle()), ("%title", label.clone())],
            &format!(
                "<a href=\"{href}\" hreflang=\"{langcode}\">{}</a>",
                rupal_form::php::to_str(&tr("View", &[]))
            ),
        )
        .await;
        // `$form_state->getFormObject()->getEntity()` for the submit
        // handlers that form alters add after `::save` (menu_ui's
        // `formNodeFormSubmit()`): the saved node.
        state.temporary.insert(
            SAVED_NODE,
            Value::Array(arr(&[
                ("nid", Value::Int(nid)),
                ("langcode", Value::str(&node.langcode())),
                ("label", Value::str(&label)),
                ("default_revision", Value::Bool(node.is_default_revision())),
            ])),
        );
        state.set_value("nid", Value::Int(nid));
        state.set("nid", Value::Int(nid));
        if translated {
            state.redirect = Some(rupal_routing::Url::from_route(
                "entity.node.canonical",
                arr(&[("node", Value::Int(nid))]),
                arr(&[("language", Value::str(langcode))]),
            ));
        } else {
            state.set_redirect("entity.node.canonical", arr(&[("node", Value::Int(nid))]));
        }
        // content_moderation: EntityTypeInfo::bundleFormRedirect().
        if self.moderation.is_some()
            && entity_form::moderation::has_pending_revision(&services.conn, &node)
                .await
                .map_err(form_err)?
        {
            state.set_redirect(
                "entity.node.latest_version",
                arr(&[("node", Value::Int(nid))]),
            );
        }
        Ok(())
    }

    fn path_in_language(&self, path: &str, langcode: &str) -> String {
        match &self.language {
            Some(l) => l.path_in_language(path, langcode),
            None => path.to_owned(),
        }
    }
}

/// `Cache::invalidateTags()` for a saved or deleted node: the checksum rows
/// of `cachetags` (`node:<nid>`, `node_list`, `node_list:<bundle>` are
/// bumped by PHP; Rupal bumps `node:<nid>` and `node_list`).
pub(crate) async fn invalidate_node_tags(services: &RequestServices, nid: i64) {
    entity_form::invalidate_tags(services, &[format!("node:{nid}"), "node_list".to_owned()]).await;
}

/// The node delete form (`NodeDeleteForm`, a `ContentEntityDeleteForm`).
#[derive(Clone)]
pub struct NodeDeleteForm {
    /// The node.
    pub node: ContentEntity,
    /// The node type label.
    pub type_label: String,
    /// The services of the request.
    pub services: RequestServices,
    /// The site default language.
    pub default_langcode: String,
    /// The theme.
    pub theme: String,
    /// The configurable languages (langcode, name): the translation delete
    /// form.
    pub languages: Vec<(String, String)>,
    /// The current user.
    pub uid: i64,
    /// `http://<host>` of the request (the `location` of log entries).
    pub log_host: String,
}

impl std::fmt::Debug for NodeDeleteForm {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("NodeDeleteForm")
    }
}

impl NodeDeleteForm {
    fn label(&self) -> String {
        self.node
            .get_value("title", "value")
            .and_then(DbValue::to_php_string)
            .unwrap_or_default()
    }
}

#[async_trait]
impl FormInterface for NodeDeleteForm {
    fn form_id(&self) -> String {
        format!("node_{}_delete_form", self.node.bundle())
    }

    fn base_form_id(&self) -> Option<String> {
        Some("node_confirm_form".into())
    }

    async fn build_form(
        &self,
        form: PhpArray,
        _state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<PhpArray> {
        // EntityForm::buildForm(): `addCacheableDependency($form, $entity)`
        // for an existing entity sets the form's max-age, so FormBuilder does
        // not make the form token uncacheable (the dynamic page cache says
        // "response policy", not "poor cacheability", like PHP).
        // ContentEntityConfirmFormBase::form() + ConfirmFormBase.
        let nid = self.node.id().unwrap_or(0);
        if !self.node.is_default_translation() {
            return Ok(crate::translation::delete_translation_form(self, form));
        }
        // EntityInterface::toUrl(): the entity's language in the options.
        let url = rupal_routing::Url::from_route(
            "entity.node.canonical",
            arr(&[("node", Value::Int(nid))]),
            arr(&[("language", Value::str(&self.default_langcode))]),
        );
        let form = entity_form::confirm_form(
            form,
            &format!("node:{nid}"),
            tr(
                "Are you sure you want to delete the @entity-type %label?",
                &[
                    ("@entity-type", Value::str("content item")),
                    ("%label", Value::str(&self.label())),
                ],
            ),
            &url,
        );
        Ok(form)
    }

    async fn submit_form(
        &self,
        _form: &mut PhpArray,
        state: &mut FormState,
        ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        // ContentEntityDeleteForm::submitForm(): a translation other than the
        // default one is removed and the entity saved.
        if !self.node.is_default_translation() {
            return crate::translation::delete_translation(self, state, ctx).await;
        }
        // Delete, message, redirect.
        let nid = self.node.id().unwrap_or(0);
        delete_node(&self.services, nid).await.map_err(form_err)?;
        ctx.messenger.add_message(
            tr(
                "The @entity-type %label has been deleted.",
                &[
                    ("@entity-type", Value::str(&self.type_label)),
                    ("%label", Value::str(&self.label())),
                ],
            ),
            "status",
        );
        // NodeDeleteForm::logDeletionMessage().
        crate::translation::log(
            &self.services,
            ctx,
            &self.log_host,
            "content",
            "@type: deleted %title.",
            &[("@type", self.node.bundle()), ("%title", self.label())],
            "",
        )
        .await;
        state.set_redirect("<front>", PhpArray::new());
        Ok(())
    }
}

fn delete_registered<'a>(
    _ctx: &'a PageContext,
    request: &'a rupal_page::ControllerRequest,
    nid: i64,
) -> rupal_page::entity_delete::DeleteFuture<'a> {
    Box::pin(delete_node(&request.services, nid))
}

// The "Delete all content items" batch of the uninstall page.
inventory::submit! {
    rupal_page::entity_delete::EntityDelete {
        entity_type: "node",
        delete: delete_registered,
    }
}

/// `$node->delete()`: the node rows, its path aliases (`path_entity_delete`
/// through `PathItem::delete()`), its `taxonomy_index` rows
/// (`taxonomy_node_predelete`), and node access rows.
pub async fn delete_node(services: &RequestServices, nid: i64) -> Result<(), String> {
    let conn = &services.conn;
    entity_form::delete_path_aliases(conn, &format!("/node/{nid}")).await?;
    for (table, column) in [("taxonomy_index", "nid"), ("node_access", "nid")] {
        let mut q = conn.delete(table);
        q.condition(column, nid, "=");
        conn.execute_delete(&q).await.map_err(|e| e.to_string())?;
    }
    entity_form::delete_entity(conn, "node", nid).await?;
    // layout_builder's hook_entity_delete():
    // `InlineBlockUsage::removeByLayoutEntity()` keeps the usage rows of the
    // node's inline blocks without their layout entity (cron deletes the
    // unused blocks).
    if conn
        .table_exists("inline_block_usage")
        .await
        .map_err(|e| e.to_string())?
    {
        let mut q = conn.update("inline_block_usage");
        q.fields([
            ("layout_entity_type", DbValue::Null),
            ("layout_entity_id", DbValue::Null),
        ]);
        q.condition("layout_entity_type", "node", "=");
        q.condition("layout_entity_id", nid.to_string().as_str(), "=");
        conn.execute_update(&q).await.map_err(|e| e.to_string())?;
    }
    invalidate_node_tags(services, nid).await;
    Ok(())
}

/// The widget labels of media items (`media:<mid>`) and the media type IDs
/// in ID order (`media_type:<id>`, the `media_type` entity query of
/// `MediaLibraryWidget::getAllowedMediaTypeIdsSorted()`).
///
/// # Errors
///
/// A database error.
pub async fn media_labels(
    ctx: &PageContext,
    conn: &rupal_database::Connection,
) -> Result<Vec<(String, String)>, rupal_database::Error> {
    let mut labels = Vec::new();
    for row in conn
        .fetch_all(
            "SELECT [mid], [bundle], [name] FROM {media_field_data} WHERE [default_langcode] = 1 ORDER BY [mid]",
            &rupal_database::Args::default(),
        )
        .await?
    {
        let mid = row.get("mid").and_then(DbValue::to_php_string).unwrap_or_default();
        let name = row.get("name").and_then(DbValue::to_php_string).unwrap_or_default();
        let bundle = row
            .get("bundle")
            .and_then(DbValue::to_php_string)
            .unwrap_or_default();
        labels.push((format!("media:{mid}"), name));
        labels.push((format!("media_bundle:{mid}"), bundle));
    }
    let mut types: Vec<String> = ctx
        .config
        .objects
        .keys()
        .filter_map(|n| n.strip_prefix("media.type.").map(str::to_owned))
        .collect();
    types.sort();
    labels.extend(types.into_iter().map(|t| (format!("media_type:{t}"), t)));
    Ok(labels)
}

/// Loads what the node form needs.
async fn load_form_parts(
    ctx: &PageContext,
    req: &ControllerRequest,
    node: ContentEntity,
    op: Operation,
) -> Result<NodeForm, PageError> {
    let conn = &req.services.conn;
    let bundle = node.bundle();
    let mut fields = view::bundle_fields(&ctx.config, &bundle)?;
    let mut defaults = node_base_field_form_options();
    let mut node = node;
    // The bundle's definitions decide translatability: a base field override
    // can make a translatable base field untranslatable (umami's `promote`
    // of recipes), which the storage's definitions do not know.
    let mut untranslatable = node.untranslatable_fields().to_vec();
    for f in &fields {
        if !f.translatable && !untranslatable.contains(&f.name) {
            untranslatable.push(f.name.clone());
        }
    }
    node.set_untranslatable_fields(untranslatable);
    let workflow = entity_form::moderation::workflow(conn, &node).await?;
    if workflow.is_some() {
        fields.push(entity_form::moderation::field_definition());
        defaults.push(entity_form::moderation::form_display_default());
    }
    let mut display =
        collect_form_display(|n| ctx.config.get(n), "node", &bundle, "default", &defaults);
    let moderation = match workflow {
        Some(w) => Some(
            entity_form::moderation::prepare_form(conn, &ctx.account, &mut node, w, &mut display)
                .await?,
        ),
        None => None,
    };
    let type_label = ctx
        .config
        .string(&format!("node.type.{bundle}"), &["name"])
        .unwrap_or_else(|| bundle.clone());
    let new_revision_default = ctx
        .config
        .value(&format!("node.type.{bundle}"), &["new_revision"])
        .is_some_and(|v| !rupal_render::markup::php_empty(v));
    let preview_mode = ctx
        .config
        .value(&format!("node.type.{bundle}"), &["preview_mode"])
        .map_or(1, rupal_typed_data::php::to_int);
    // Labels of referenced users (uid widget, meta author).
    let mut labels = Vec::new();
    let owner = node
        .get_value("uid", "target_id")
        .and_then(DbValue::as_i64)
        .unwrap_or(0);
    let names = conn
        .fetch_all(
            "SELECT [uid], [name], [timezone] FROM {users_field_data} WHERE [default_langcode] = 1",
            &rupal_database::Args::default(),
        )
        .await
        .map_err(setup)?;
    let mut author_name = String::new();
    let mut timezone = String::new();
    let mut users = Vec::new();
    for row in names {
        let uid = row.get("uid").and_then(DbValue::as_i64).unwrap_or(-1);
        let name = row
            .get("name")
            .and_then(DbValue::to_php_string)
            .unwrap_or_default();
        users.push((uid, name.clone()));
        if uid == owner {
            author_name = if uid == 0 {
                "Anonymous".into()
            } else {
                name.clone()
            };
        }
        if u64::try_from(uid).ok() == Some(ctx.account.uid) {
            timezone = row
                .get("timezone")
                .and_then(DbValue::to_php_string)
                .unwrap_or_default();
        }
        labels.push((format!("user:{uid}"), name));
    }
    if timezone.is_empty() {
        timezone = ctx
            .config
            .string("system.date", &["timezone", "default"])
            .unwrap_or_else(|| "UTC".into());
    }
    let changed_text = node
        .get_value("changed", "value")
        .and_then(DbValue::as_i64)
        .map(|ts| view::format_date(&ctx.config, ts, "short", "", &timezone))
        .unwrap_or_default();
    // menu_ui: `MenuUiUtility::getMenuLinkDefaults()` and the options of
    // `menu.parent_form_selector` (the form alter is synchronous).
    let (menu_parents, menu_parent_default, menu_link) = menu_settings(ctx, conn, &node).await?;
    // Labels and label candidates of referenced taxonomy terms. The
    // candidates are what `TermSelection::buildEntityQuery()` may return:
    // published terms unless the user has `administer taxonomy`; each
    // autocomplete element keeps those of its field's target bundles.
    let mut candidates = Vec::new();
    let administer_taxonomy = ctx.account.has_permission("administer taxonomy");
    if let Ok(rows) = conn
        .fetch_all(
            "SELECT [tid], [vid], [name], [status] FROM {taxonomy_term_field_data} WHERE [default_langcode] = 1 ORDER BY [tid]",
            &rupal_database::Args::default(),
        )
        .await
    {
        for row in rows {
            let tid = row.get("tid").and_then(DbValue::to_php_string).unwrap_or_default();
            let name = row.get("name").and_then(DbValue::to_php_string).unwrap_or_default();
            let vid = row.get("vid").and_then(DbValue::to_php_string).unwrap_or_default();
            let published = row.get("status").and_then(DbValue::as_i64).unwrap_or(1) != 0;
            labels.push((format!("taxonomy_term:{tid}"), name.clone()));
            if published || administer_taxonomy {
                candidates.push(AutocompleteCandidate {
                    target_type: "taxonomy_term".to_owned(),
                    bundle: vid,
                    label: name,
                    id: tid,
                });
            }
        }
    }
    // Labels of media items and the media type IDs (`media_library_widget`) when a field references media.
    if fields.iter().any(|f| {
        f.field_type == "entity_reference"
            && f.storage
                .settings
                .get("target_type")
                .is_some_and(|t| php::to_str(t) == "media")
    }) {
        labels.extend(media_labels(ctx, conn).await.map_err(setup)?);
        // The revision ID of the media library opener parameters.
        if let (false, Some(vid)) = (node.is_new(), node.revision_id()) {
            labels.push(("revision_id:node".into(), vid.to_string()));
        }
    }
    // FilterFormatRepository::getFormatsForAccount().
    let text_formats = entity_form::text_formats(ctx);
    let nid = node.id();
    // CommentStatistics::read() (comment_entity_storage_load()): the
    // comment count of the node's comment fields, for the
    // `comment_default` widget.
    let mut comment_counts = Vec::new();
    if let Some(n) = nid
        && fields.iter().any(|f| f.field_type == "comment")
    {
        let mut args = rupal_database::Args::new();
        args.add(":nid", n);
        for r in conn
            .fetch_all(
                "SELECT [field_name], [comment_count] FROM {comment_entity_statistics} WHERE [entity_id] = :nid AND [entity_type] = 'node'",
                &args,
            )
            .await
            .map_err(setup)?
        {
            let name = r
                .get("field_name")
                .and_then(rupal_database::Value::to_php_string)
                .unwrap_or_default();
            let count = r
                .get("comment_count")
                .and_then(rupal_database::Value::as_i64)
                .unwrap_or(0);
            comment_counts.push((name, count));
        }
    }
    // The `image_image`/`file_generic` widget of a single-value image or
    // file field (as in the media form).
    let mut image = Vec::new();
    for c in &display.components {
        let Some(field) = fields.iter().find(|f| f.name == c.name) else {
            continue;
        };
        if !matches!(c.widget.as_str(), "image_image" | "file_generic") {
            continue;
        }
        let wf = if c.widget == "image_image" {
            ImageWidgetField::new(field, c)?
        } else {
            ImageWidgetField::file_generic(field, c)?
        };
        let defaults: Vec<_> = node
            .get(&c.name)
            .iter()
            .filter_map(|i| image_widget::StoredItem::from_item(i))
            .collect();
        let form_id = match op {
            Operation::Add => format!("node_{bundle}_form"),
            Operation::Edit => format!("node_{bundle}_edit_form"),
        };
        image.push(FileWidgets::resolve(ctx, req, wf, defaults, &form_id, &timezone).await?);
    }
    // getSettableOptions() of the options widgets.
    let options = entity_form::options::widget_options(
        conn,
        ctx,
        &display,
        &fields,
        &ctx.request.language.content,
    )
    .await?;
    let env = WidgetEnv {
        options,
        items_count: Vec::new(),
        entity_bundle: node.bundle(),
        entity_langcode: node.langcode(),
        ckeditor5: ctx.modules.iter().any(|m| m == "ckeditor5"),
        media: ctx.module_exists("media"),
        layout_builder: ctx.module_exists("layout_builder"),
        text_formats,
        current_uid: i64::try_from(ctx.account.uid).unwrap_or(0),
        candidates,
        entity_is_new: node.is_new(),
        entity_type: "node".into(),
        entity_id: nid,
        internal_path: nid.map(|n| format!("node/{n}")),
        labels,
        timezone: timezone.clone(),
        hash_salt: ctx.config.hash_salt.clone(),
        has_advanced: true,
        comment_counts,
    };
    let default_langcode = ctx
        .config
        .string("system.site", &["default_langcode"])
        .unwrap_or_else(|| "en".into());
    let edit_denied = entity_form::edit_denied_fields(conn, &ctx.account, &node, &display).await?;
    let mut translation = crate::translation::facts(ctx, &node, &users);
    if let Some(facts) = &mut translation {
        facts.moderated = moderation.is_some();
        facts.affected_only |= facts.moderated;
        facts.hidden_fields = fields
            .iter()
            .map(|f| f.name.clone())
            .filter(|n| !crate::translation::SKIPPED_FIELDS.contains(&n.as_str()))
            .collect();
    }
    Ok(NodeForm {
        op,
        base: ContentEntityForm {
            entity: node,
            fields,
            display,
            env,
            edit_denied,
            services: req.services.clone(),
            default_langcode,
        },
        type_label,
        new_revision_default,
        preview_mode,
        author_name,
        changed_text,
        administer_nodes: ctx.account.has_permission("administer nodes"),
        menu_parents,
        menu_parent_default,
        menu_link,
        theme: ctx.theme.clone(),
        original_revision_log: Vec::new(),
        language: Some(ctx.request.language.clone()),
        languages: crate::translation::language_names(ctx),
        translation,
        log_host: format!("http://{}", rupal_page::form::http_host(ctx)),
        moderation,
        account: ctx.account.clone(),
        image,
    })
}

/// The `menu_ui` third party settings of a node type:
/// `available_menus` (default `['main']`) and `parent` (default `main:`).
fn type_menu_settings(ctx: &PageContext, bundle: &str) -> (Vec<String>, String) {
    let name = format!("node.type.{bundle}");
    let menus = match ctx.config.value(
        &name,
        &["third_party_settings", "menu_ui", "available_menus"],
    ) {
        Some(Value::Array(menus)) => menus.iter().map(|(_, v)| php::to_str(v)).collect(),
        _ => vec!["main".to_owned()],
    };
    let parent = ctx
        .config
        .string(&name, &["third_party_settings", "menu_ui", "parent"])
        .unwrap_or_else(|| "main:".to_owned());
    (menus, parent)
}

/// `MenuUiUtility::getMenuLinkDefaults()` for an existing node: the first
/// link (by ID) to `entity:node/<nid>` or `internal:/node/<nid>/latest` in
/// the type's default menu, else in one of its available menus.
async fn menu_link_defaults(
    conn: &rupal_database::Connection,
    nid: i64,
    default_menu: Option<&str>,
    type_menus: &[String],
) -> Result<Option<MenuLinkDefaults>, PageError> {
    let rows = match conn
        .fetch_all(
            "SELECT [d].[id], [d].[menu_name], [d].[title], [d].[description], [d].[parent], [d].[weight], [b].[uuid] \
             FROM {menu_link_content_data} [d] INNER JOIN {menu_link_content} [b] ON [b].[id] = [d].[id] \
             WHERE ([d].[link__uri] = :canonical OR [d].[link__uri] = :latest) AND [d].[default_langcode] = 1 \
             ORDER BY [d].[id]",
            &rupal_database::args![
                ":canonical" => format!("entity:node/{nid}"),
                ":latest" => format!("internal:/node/{nid}/latest"),
            ],
        )
        .await
    {
        Ok(rows) => rows,
        Err(e) => {
            return if conn
                .missing_table("menu_link_content_data", &e)
                .await
                .map_err(setup)?
            {
                Ok(None)
            } else {
                Err(setup(e))
            };
        }
    };
    let text = |r: &rupal_database::Row, k: &str| {
        r.get(k)
            .and_then(DbValue::to_php_string)
            .unwrap_or_default()
    };
    let in_menu = |r: &rupal_database::Row, menu: &str| text(r, "menu_name") == menu;
    let row = default_menu
        .filter(|m| type_menus.iter().any(|t| t == m))
        .and_then(|m| rows.iter().find(|r| in_menu(r, m)))
        .or_else(|| {
            rows.iter()
                .find(|r| type_menus.iter().any(|m| in_menu(r, m)))
        });
    Ok(row.map(|r| MenuLinkDefaults {
        entity_id: r.get("id").and_then(DbValue::as_i64).unwrap_or(0),
        id: format!("menu_link_content:{}", text(r, "uuid")),
        title: text(r, "title"),
        description: text(r, "description"),
        menu_name: text(r, "menu_name"),
        parent: text(r, "parent"),
        weight: r.get("weight").and_then(DbValue::as_i64).unwrap_or(0),
    }))
}

/// The parts of `MenuUiHooks::formNodeFormAlter()` that need the database:
/// the parent options of the type's available menus
/// (`MenuParentFormSelector::parentSelectElement()` without the node's own
/// link and its subtree), the select's default value and the node's link.
type MenuSettings = (
    Vec<(String, String)>,
    Option<String>,
    Option<MenuLinkDefaults>,
);

async fn menu_settings(
    ctx: &PageContext,
    conn: &rupal_database::Connection,
    node: &ContentEntity,
) -> Result<MenuSettings, PageError> {
    let (type_menus, type_parent) = type_menu_settings(ctx, &node.bundle());
    if type_menus.is_empty() {
        return Ok((Vec::new(), None, None));
    }
    let default_menu = type_parent.split(':').next().filter(|m| !m.is_empty());
    let link = match node.id() {
        Some(nid) if !node.is_new() => {
            menu_link_defaults(conn, nid, default_menu, &type_menus).await?
        }
        _ => None,
    };
    // Menu::loadMultiple($type_menus_ids): the existing menus, in the
    // order of the setting.
    let menus: Vec<(String, String)> = type_menus
        .iter()
        .filter_map(|m| {
            ctx.config
                .string(&format!("system.menu.{m}"), &["label"])
                .map(|label| (m.clone(), label))
        })
        .collect();
    let exclude = link.as_ref().map_or("", |l| l.id.as_str());
    let options = match &ctx.menu {
        Some(m) => {
            let limit = if exclude.is_empty() {
                rupal_menu::links::MAX_DEPTH - 1
            } else {
                rupal_menu::links::MAX_DEPTH.saturating_sub(m.storage.child_depth(exclude))
            };
            rupal_menu::tree::parent_select_options(
                &m.storage,
                m.access.as_ref(),
                &m.link,
                &menus,
                exclude,
                limit,
            )
            .map_err(rupal_page::context::menu_error)?
        }
        None => menus
            .iter()
            .map(|(id, label)| (format!("{id}:"), format!("<{label}>")))
            .collect(),
    };
    let wanted = match &link {
        Some(l) => format!("{}:{}", l.menu_name, l.parent),
        None => type_parent.clone(),
    };
    let has = |k: &str| options.iter().any(|(o, _)| o == k);
    let default = if has(&wanted) {
        Some(wanted)
    } else {
        let top = format!("{}:", wanted.split(':').next().unwrap_or_default());
        has(&top).then_some(top)
    };
    Ok((options, default, link))
}

/// The form page of a node form: builds and processes the form.
async fn node_form_page(
    form: &NodeForm,
    ctx: &PageContext,
    req: &Arc<ControllerRequest>,
) -> Result<ControllerResponse, PageError> {
    // The alters of `node_form` (menu_ui, default_admin) are typed hooks
    // (`crate::FormNodeFormAlter`).
    let mut fctx = rupal_page::form::form_context(ctx, req);
    // The form object for the submit handlers of form alters
    // (`$form_state->getFormObject()`, menu_ui).
    fctx.services = Arc::new(form.clone());
    finish_autocomplete(form, &mut fctx);
    if !form.image.is_empty() {
        let mut callbacks = (*fctx.callbacks).clone();
        for widgets in &form.image {
            widgets.register_callbacks(&mut callbacks);
        }
        fctx.callbacks = Arc::new(callbacks);
        // The Upload and Remove buttons of the file widget.
        let trigger = req
            .post
            .get("_triggering_element_name")
            .map(php::to_str)
            .unwrap_or_default();
        if rupal_form::ajax::is_ajax_form_request(&fctx.request)
            && let Some(widgets) = form.image.iter().find(|w| w.has_button(&trigger))
        {
            return widgets.ajax_response(form, fctx, &trigger).await;
        }
    }
    // The `#ajax` callbacks of widgets (the media library).
    rupal_page::form::run_form_with_ajax(form, fctx, ctx, req).await
}

/// The node form's element callbacks: entity autocomplete selection keys and
/// the `path` widget's element validation (rupal-entity-form).
fn finish_autocomplete(form: &NodeForm, fctx: &mut FormContext) {
    entity_form::register_selection_settings_key(fctx, form.base.env.hash_salt.clone());
    let mut callbacks = (*fctx.callbacks).clone();
    entity_form::register_path_widget_validate(&mut callbacks);
    entity_form::options::register_options_widget_validate(&mut callbacks);
    crate::translation::register_callbacks(&mut callbacks);
    fctx.callbacks = Arc::new(callbacks);
}

pub(crate) use rupal_page::form::run_form;

async fn load_node(req: &ControllerRequest, ctx: &PageContext) -> Result<ContentEntity, PageError> {
    let nid = ctx
        .request
        .raw_parameter("node")
        .and_then(|n| n.parse::<i64>().ok())
        .ok_or_else(|| PageError::Setup("no node parameter".into()))?;
    let t = rupal_entity::entity_type::entity_type("node")
        .ok_or_else(|| PageError::Setup("no node entity type".into()))?;
    let storage = SqlContentEntityStorage::new(&req.services.conn, t)
        .await
        .map_err(setup)?;
    let mut node = storage
        .load_entity(nid)
        .await
        .map_err(setup)?
        .ok_or_else(|| PageError::Setup(format!("node {nid} vanished")))?;
    // ContentModerationRouteSubscriber: the entity form routes of moderated
    // entity types load the latest revision (`load_latest_revision`,
    // `EntityRepository::getActive()`).
    if entity_form::moderation::workflow(&req.services.conn, &node)
        .await?
        .is_some()
    {
        node = storage
            .load_active_entity(nid, Some(&ctx.request.language.content))
            .await
            .map_err(setup)?
            .ok_or_else(|| PageError::Setup(format!("node {nid} vanished")))?;
    }
    // ParamConverter: `getTranslationFromContext()` in the content language.
    node.switch_translation(&ctx.request.language.content);
    Ok(node)
}

/// `ContentTranslationController::edit()` for nodes: the node form (operation `edit`) of the translation
/// `langcode` with `content_translation.translation_form` set (only the
/// translatable widgets).
///
/// # Errors
///
/// Database and form errors.
pub async fn translation_edit_page(
    ctx: &PageContext,
    req: &Arc<ControllerRequest>,
    langcode: &str,
) -> Result<ControllerResponse, PageError> {
    let mut node = load_node(req, ctx).await?;
    node.switch_translation(langcode);
    let object = node_parameter(ctx, &node);
    let original_revision_log = node.get("revision_log").to_vec();
    node.set("revision_log", Vec::new());
    let mut form = load_form_parts(ctx, req, node, Operation::Edit).await?;
    form.original_revision_log = original_revision_log;
    if let Some(facts) = &mut form.translation {
        facts.translation_form = true;
    }
    let mut response = node_form_page(&form, ctx, req).await?;
    if let ControllerResponse::Page(c) = &mut response {
        c.parameters.push(("node".into(), object));
    }
    Ok(response)
}

/// `ContentTranslationController::add()` for nodes: the node form (operation `default`) of a new translation
/// `target` with the values of `source` (`prepareTranslation()`), or a
/// redirect to the translation's edit form when it exists.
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
    let mut node = load_node(req, ctx).await?;
    let object = node_parameter(ctx, &node);
    if node.has_translation(target) {
        let languages = crate::translation::language_names(ctx);
        let name = languages
            .iter()
            .find(|(id, _)| id == target)
            .map_or(target, |(_, n)| n.as_str());
        let messenger = rupal_page::form::form_context(ctx, req).messenger;
        messenger.add_message(
            tr(
                "A translation already exists for @language.",
                &[("@language", Value::str(name))],
            ),
            "error",
        );
        let nid = node.id().unwrap_or(0);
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
                    .path_in_language(&format!("/node/{nid}/edit"), target)
            ),
        });
    }
    // prepareTranslation().
    node.switch_translation(source);
    node.add_translation(target);
    node.set("revision_translation_affected", Vec::new());
    let uid = i64::try_from(ctx.account.uid).unwrap_or(0);
    let now = req.services.time.request_time();
    let one = |p: &str, v: DbValue| vec![vec![(p.to_owned(), v)]];
    node.set("uid", one("target_id", DbValue::Int(uid)));
    node.set("created", one("value", DbValue::Int(now)));
    node.set(
        "content_translation_source",
        one("value", DbValue::Str(source.to_owned())),
    );
    // ContentEntityForm::prepareEntity(): hide the revision log.
    let original_revision_log = node.get("revision_log").to_vec();
    node.set("revision_log", Vec::new());
    let mut form = load_form_parts(ctx, req, node, Operation::Add).await?;
    form.original_revision_log = original_revision_log;
    let mut response = node_form_page(&form, ctx, req).await?;
    if let ControllerResponse::Page(c) = &mut response {
        c.parameters.push(("node".into(), object));
    }
    Ok(response)
}

// The controllers are written out: rustfmt is unstable inside `#[plugin]`
// in `macro_rules!`.

/// `ContentEntityStorageBase::initFieldValues()` for the definitions of a
/// bundle: the `default_value` of base field overrides (umami's `promote`
/// of recipes). The configurable fields (`field_difficulty: medium`) get
/// theirs from `create_in()` with `processDefaultValue()`. Callbacks stay with the storage's defaults.
///
/// # Errors
///
/// A field configuration that does not parse.
pub fn apply_bundle_defaults(
    ctx: &PageContext,
    node: &mut ContentEntity,
    bundle: &str,
) -> Result<(), PageError> {
    for field in view::bundle_fields(&ctx.config, bundle)? {
        if field.default_value.is_empty()
            || field.kind == rupal_field::definitions::FieldDefinitionKind::FieldConfig
            || field
                .default_value_callback
                .as_deref()
                .is_some_and(|c| !c.is_empty())
        {
            continue;
        }
        let main = if field.field_type == "entity_reference" {
            "target_id"
        } else {
            "value"
        };
        node.set(
            &field.name,
            rupal_entity::save::items_from_php(&Value::Array(field.default_value.clone()), main),
        );
    }
    Ok(())
}

/// `entity_form.node.default` (`node.add`).
#[plugin(Controller, id = "entity_form.node.default", definition = ControllerDefinition {
    callable: Cow::Borrowed("entity_form.node.default"),
})]
#[derive(Debug)]
pub struct NodeAddController;

impl CreatePlugin<Controller> for NodeAddController {
    fn create(_args: CreateArgs<'_, Controller>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

/// `entity_form.node.edit` (`entity.node.edit_form`).
#[plugin(Controller, id = "entity_form.node.edit", definition = ControllerDefinition {
    callable: Cow::Borrowed("entity_form.node.edit"),
})]
#[derive(Debug)]
pub struct NodeEditController;

impl CreatePlugin<Controller> for NodeEditController {
    fn create(_args: CreateArgs<'_, Controller>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

/// `entity_form.node.delete` (`entity.node.delete_form`).
#[plugin(Controller, id = "entity_form.node.delete", definition = ControllerDefinition {
    callable: Cow::Borrowed("entity_form.node.delete"),
})]
#[derive(Debug)]
pub struct NodeDeleteController;

impl CreatePlugin<Controller> for NodeDeleteController {
    fn create(_args: CreateArgs<'_, Controller>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

/// `NodeController::addPage()` (`node.add_page`).
#[plugin(Controller, id = "Drupal\\node\\Controller\\NodeController.addPage", definition = ControllerDefinition {
    callable: Cow::Borrowed("Drupal\\node\\Controller\\NodeController::addPage"),
})]
#[derive(Debug)]
pub struct NodeAddPageController;

impl CreatePlugin<Controller> for NodeAddPageController {
    fn create(_args: CreateArgs<'_, Controller>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

fn needs_request() -> PageError {
    PageError::NotImplemented("node forms need the request".into())
}

impl HtmlController for NodeAddController {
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
                .raw_parameter("node_type")
                .ok_or_else(|| PageError::Setup("no node_type parameter".into()))?
                .to_owned();
            let t = rupal_entity::entity_type::entity_type("node")
                .ok_or_else(|| PageError::Setup("no node entity type".into()))?;
            let storage = SqlContentEntityStorage::new(&request.services.conn, t)
                .await
                .map_err(setup)?;
            let langcode = ctx
                .config
                .string("system.site", &["default_langcode"])
                .unwrap_or_else(|| "en".into());
            let save_ctx = SaveContext {
                time: request.services.time.as_ref(),
                current_user: i64::try_from(ctx.account.uid).unwrap_or(0),
                default_langcode: &langcode,
            };
            // date_default_timezone_get(): the user's time zone, else the
            // site's (the date only default values).
            let mut args = rupal_database::Args::default();
            args.add(":uid", i64::try_from(ctx.account.uid).unwrap_or(0));
            let timezone = request
                .services
                .conn
                .fetch_all(
                    "SELECT [timezone] FROM {users_field_data} WHERE [uid] = :uid AND [default_langcode] = 1",
                    &args,
                )
                .await
                .map_err(setup)?
                .first()
                .and_then(|r| r.get("timezone").and_then(DbValue::to_php_string))
                .filter(|t| !t.is_empty())
                .or_else(|| ctx.config.string("system.date", &["timezone", "default"]))
                .unwrap_or_else(|| "UTC".into());
            let mut node = storage
                .create_in(
                    &[("type".into(), Value::str(&bundle))],
                    &save_ctx,
                    &timezone,
                )
                .await
                .map_err(setup)?;
            apply_bundle_defaults(ctx, &mut node, &bundle)?;
            let form = load_form_parts(ctx, request, node, Operation::Add).await?;
            let mut response = node_form_page(&form, ctx, request).await?;
            // NodeController::addPageTitle(): "Create @name".
            if let ControllerResponse::Page(c) = &mut response {
                c.title = Some(tr(
                    "Create @name",
                    &[("@name", Value::str(&form.type_label))],
                ));
            }
            Ok(response)
        })
    }
}

impl HtmlController for NodeEditController {
    fn main_content(&self, _ctx: &PageContext) -> Result<MainContent, PageError> {
        Err(needs_request())
    }

    fn handle<'a>(
        &'a self,
        ctx: &'a PageContext,
        request: &'a Arc<ControllerRequest>,
    ) -> ControllerFuture<'a> {
        Box::pin(async move {
            let mut node = load_node(request, ctx).await?;
            let object = node_parameter(ctx, &node);
            // ContentEntityForm::prepareEntity(): hide the revision log.
            let original_revision_log = node.get("revision_log").to_vec();
            node.set("revision_log", Vec::new());
            let mut form = load_form_parts(ctx, request, node, Operation::Edit).await?;
            form.original_revision_log = original_revision_log;
            let mut response = node_form_page(&form, ctx, request).await?;
            if let ControllerResponse::Page(c) = &mut response {
                c.parameters.push(("node".into(), object));
            }
            Ok(response)
        })
    }
}

impl HtmlController for NodeDeleteController {
    fn main_content(&self, _ctx: &PageContext) -> Result<MainContent, PageError> {
        Err(needs_request())
    }

    fn handle<'a>(
        &'a self,
        ctx: &'a PageContext,
        request: &'a Arc<ControllerRequest>,
    ) -> ControllerFuture<'a> {
        Box::pin(async move {
            let node = load_node(request, ctx).await?;
            let object = node_parameter(ctx, &node);
            let bundle = node.bundle();
            let type_label = ctx
                .config
                .string(&format!("node.type.{bundle}"), &["name"])
                .unwrap_or_else(|| bundle.clone());
            let form = NodeDeleteForm {
                node,
                type_label,
                services: request.services.clone(),
                default_langcode: ctx
                    .config
                    .string("system.site", &["default_langcode"])
                    .unwrap_or_else(|| "en".into()),
                theme: ctx.theme.clone(),
                languages: crate::translation::language_names(ctx),
                uid: i64::try_from(ctx.account.uid).unwrap_or(0),
                log_host: format!("http://{}", rupal_page::form::http_host(ctx)),
            };
            // default_admin's alter of node confirm forms is a theme form
            // alter in rupal-page.
            let fctx = rupal_page::form::form_context(ctx, request);
            let mut response = run_form(&form, fctx).await?;
            if let ControllerResponse::Page(c) = &mut response {
                c.parameters.push(("node".into(), object));
            }
            Ok(response)
        })
    }
}

/// The upcast `{node}` route parameter of a node form page (the
/// `page-node-type-*` body class of `node_preprocess_html()`).
fn node_parameter(ctx: &PageContext, node: &ContentEntity) -> Value {
    view::node_object(
        ctx,
        &view::NodePage {
            node: node.clone(),
            fields: Vec::new(),
            users: Default::default(),
            terms: Default::default(),
            files: Default::default(),
            media: Default::default(),
            nodes: Default::default(),
            editor_files: Default::default(),
        },
    )
}

impl HtmlController for NodeAddPageController {
    fn main_content(&self, _ctx: &PageContext) -> Result<MainContent, PageError> {
        Err(needs_request())
    }

    fn handle<'a>(
        &'a self,
        ctx: &'a PageContext,
        request: &'a Arc<ControllerRequest>,
    ) -> ControllerFuture<'a> {
        Box::pin(async move {
            // NodeController::addPage(): the node types the user can create
            // (NodeAccessControlHandler::createAccess()), sorted like
            // ConfigEntityBase::sort() (no weight: by label); one type →
            // redirect to its add form.
            let account = &ctx.account;
            let can_create = |bundle: &str| {
                account.has_permission("bypass node access")
                    || (account.has_permission("access content")
                        && account.has_permission(&format!("create {bundle} content")))
            };
            let str_of = |t: &PhpArray, k: &str| -> String {
                t.get(k)
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_owned()
            };
            let allowed: Vec<(String, PhpArray)> = crate::node_type::node_types(ctx)
                .into_iter()
                .filter(|(id, _)| can_create(id))
                .collect();
            if allowed.len() != 1 {
                let mut content = PhpArray::new();
                for (id, t) in &allowed {
                    content.insert(
                        id.as_str(),
                        Value::Array(arr(&[
                            ("id", Value::str(id)),
                            ("label", Value::str(&str_of(t, "name"))),
                            ("description", Value::str(&str_of(t, "description"))),
                        ])),
                    );
                }
                let build = arr(&[
                    ("#theme", Value::str("node_add_list")),
                    ("#content", Value::Array(content)),
                    (
                        "#cache",
                        Value::Array(arr(&[
                            ("contexts", list(&["user.permissions"])),
                            ("tags", list(&["config:node_type_list"])),
                        ])),
                    ),
                ]);
                return Ok(ControllerResponse::Page(Box::new(MainContent {
                    element: rupal_render::Element::from_php(&build)?,
                    title: None,
                    parameters: Vec::new(),
                })));
            }
            let types: Vec<String> = allowed.into_iter().map(|(id, _)| id).collect();
            let host = rupal_page::form::http_host(ctx);
            let url = rupal_routing::Url::from_route(
                "node.add",
                arr(&[("node_type", Value::str(&types[0]))]),
                arr(&[("absolute", Value::Bool(true))]),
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
