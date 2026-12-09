//! `BlockContentTypeForm`: `block_content.type_add` and
//! `entity.block_content_type.edit_form`. Saving goes through
//! `rupal_field::crud` (config entities on the cached config storage).

use std::borrow::Cow;
use std::sync::Arc;

use async_trait::async_trait;
use rupal_field::crud;
use rupal_form::php::{self, set, t as tr};
use rupal_form::{FormContext, FormInterface, FormState};
use rupal_page::controller::{Controller, ControllerDefinition, HtmlController};
use rupal_page::{
    ControllerFuture, ControllerRequest, ControllerResponse, MainContent, PageContext, PageError,
    RequestServices,
};
use rupal_php_compat::{PhpArray, Value};
use rupal_plugin::{CreateArgs, CreatePlugin, PluginError, plugin};

use crate::form::{arr, form_err, list, setup};

/// `BlockContentTypeForm`.
#[derive(Clone)]
pub struct BlockContentTypeForm {
    /// The stored values (edit) or the defaults (add).
    values: PhpArray,
    is_new: bool,
    services: RequestServices,
    langcode: String,
    location: String,
    ip: String,
}

impl std::fmt::Debug for BlockContentTypeForm {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("BlockContentTypeForm")
    }
}

fn str_value(a: &PhpArray, k: &str) -> String {
    a.get(k).map(php::to_str).unwrap_or_default()
}

impl BlockContentTypeForm {
    /// `$entity->isNew()` (the add form; field_ui's "Save and manage
    /// fields").
    #[must_use]
    pub fn is_new(&self) -> bool {
        self.is_new
    }

    fn id(&self) -> String {
        str_value(&self.values, "id")
    }

    fn label(&self) -> String {
        str_value(&self.values, "label")
    }

    fn form(&self, mut form: PhpArray) -> PhpArray {
        let title = if self.is_new {
            tr("Add block type", &[])
        } else {
            tr(
                "Edit %label block type",
                &[("%label", Value::str(&self.label()))],
            )
        };
        set(&mut form, "#title", title);
        set(
            &mut form,
            "label",
            Value::Array(arr(&[
                ("#type", Value::str("textfield")),
                ("#title", tr("Label", &[])),
                ("#maxlength", Value::Int(255)),
                ("#default_value", Value::str(&self.label())),
                (
                    "#description",
                    tr(
                        "The human-readable name for this block type, displayed on the <em>Block types</em> page.",
                        &[],
                    ),
                ),
                ("#required", Value::Bool(true)),
            ])),
        );
        let mut id = arr(&[
            ("#type", Value::str("machine_name")),
            ("#default_value", Value::str(&self.id())),
            (
                "#machine_name",
                Value::Array(arr(&[(
                    "exists",
                    Value::str("\\Drupal\\block_content\\Entity\\BlockContentType::load"),
                )])),
            ),
            (
                "#description",
                tr(
                    "Unique machine-readable name: lowercase letters, numbers, and underscores only.",
                    &[],
                ),
            ),
            ("#maxlength", Value::Int(32)),
        ]);
        // BundleEntityFormBase::protectBundleIdElement().
        if !self.is_new {
            id.insert("#disabled", Value::Bool(true));
        }
        set(&mut form, "id", Value::Array(id));
        set(
            &mut form,
            "description",
            Value::Array(arr(&[
                ("#type", Value::str("textarea")),
                (
                    "#default_value",
                    Value::str(&str_value(&self.values, "description")),
                ),
                (
                    "#description",
                    tr("Displays on the <em>Block types</em> page.", &[]),
                ),
                ("#title", tr("Description", &[])),
            ])),
        );
        let revision = self
            .values
            .get("revision")
            .is_some_and(|v| !rupal_render::markup::php_empty(v));
        set(
            &mut form,
            "revision",
            Value::Array(arr(&[
                ("#type", Value::str("checkbox")),
                ("#title", tr("Create new revision", &[])),
                ("#default_value", Value::Bool(revision)),
                (
                    "#description",
                    tr("Create a new revision by default for this block type.", &[]),
                ),
            ])),
        );
        form
    }

    /// `EntityForm::actionsElement()`.
    fn actions(&self) -> PhpArray {
        let mut actions = arr(&[("#type", Value::str("actions"))]);
        actions.insert(
            "submit",
            Value::Array(arr(&[
                ("#type", Value::str("submit")),
                ("#value", tr("Save", &[])),
                ("#submit", list(&["::submitForm", "::save"])),
                ("#button_type", Value::str("primary")),
                ("#weight", Value::Int(5)),
            ])),
        );
        if !self.is_new {
            let url = rupal_routing::Url::from_route(
                "entity.block_content_type.delete_form",
                arr(&[("block_content_type", Value::str(&self.id()))]),
                PhpArray::new(),
            );
            let options =
                rupal_page::json::encode(&Value::Array(arr(&[("width", Value::Int(880))])));
            actions.insert(
                "delete",
                Value::Array(arr(&[
                    ("#type", Value::str("link")),
                    ("#title", tr("Delete", &[])),
                    ("#access", Value::Bool(true)),
                    (
                        "#attributes",
                        Value::Array(arr(&[
                            (
                                "class",
                                list(&[
                                    "use-ajax",
                                    "action-link",
                                    "action-link--danger",
                                    "action-link--icon-trash",
                                ]),
                            ),
                            ("data-dialog-type", Value::str("modal")),
                            ("data-dialog-options", Value::str(&options)),
                        ])),
                    ),
                    ("#url", rupal_theme::values::url_value(&url)),
                    ("#weight", Value::Int(10)),
                ])),
            );
        }
        actions
    }

    async fn save(&self, state: &mut FormState, ctx: &FormContext) -> rupal_form::Result<()> {
        let value = |k: &str| state.get_value(k).map(php::to_str).unwrap_or_default();
        let id = if self.is_new {
            value("id").trim().to_owned()
        } else {
            self.id()
        };
        let label = value("label").trim().to_owned();
        let description = value("description");
        let mut values = self.values.clone();
        values.insert("id", Value::str(&id));
        values.insert("label", Value::str(&label));
        values.insert(
            "revision",
            Value::Bool(!value("revision").is_empty() && value("revision") != "0"),
        );
        // copyFormValuesToEntity(): an empty description is not set.
        if description.trim().is_empty() {
            if self.is_new {
                values.insert("description", Value::Null);
            }
        } else {
            values.insert("description", Value::str(&description));
        }
        if !values.contains_key("dependencies") {
            values.insert("dependencies", Value::Array(PhpArray::new()));
        }
        crud::save_config_entity(
            &self.services.conn,
            "block_content_type",
            values,
            &self.langcode,
            self.is_new,
        )
        .await
        .map_err(form_err)?;
        let args = [("%label", Value::str(&label))];
        let (message, log) = if self.is_new {
            (
                "Block type %label has been added.",
                "Block type %label has been added.",
            )
        } else {
            (
                "Block type %label has been updated.",
                "Block type %label has been updated.",
            )
        };
        ctx.messenger.add_message(tr(message, &args), "status");
        crate::form::log_block_content(
            &self.services,
            rupal_logger::RfcLogLevel::Notice,
            &self.location,
            &self.ip,
            log,
            &[("%label", label.clone())],
        )
        .await;
        let mut tags = vec!["config:block_content_type_list"];
        if self.is_new {
            tags.extend(["entity_bundles", "entity_field_info"]);
        }
        crud::invalidate(&self.services.conn, &tags)
            .await
            .map_err(form_err)?;
        let save_continue = state
            .triggering_element
            .as_ref()
            .and_then(|t| php::get(t, "#parents"))
            .and_then(|p| match p {
                Value::Array(a) => a.iter().next().map(|(_, v)| php::to_str(v)),
                _ => None,
            })
            .as_deref()
            == Some("save_continue");
        if save_continue {
            state.set_redirect(
                "entity.block_content.field_ui_fields",
                arr(&[("block_content_type", Value::str(&id))]),
            );
        } else {
            state.set_redirect("entity.block_content_type.collection", PhpArray::new());
        }
        Ok(())
    }
}

#[async_trait]
impl FormInterface for BlockContentTypeForm {
    fn as_any(&self) -> Option<&dyn std::any::Any> {
        Some(self)
    }

    fn form_id(&self) -> String {
        if self.is_new {
            "block_content_type_add_form".into()
        } else {
            "block_content_type_edit_form".into()
        }
    }

    fn base_form_id(&self) -> Option<String> {
        Some("block_content_type_form".into())
    }

    async fn build_form(
        &self,
        form: PhpArray,
        _state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<PhpArray> {
        let mut form = self.form(form);
        set(&mut form, "actions", Value::Array(self.actions()));
        Ok(form)
    }

    async fn validate_form(
        &self,
        form: &mut PhpArray,
        state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        if !self.is_new {
            return Ok(());
        }
        let id = state.get_value("id").map(php::to_str).unwrap_or_default();
        let id = id.trim();
        if !id.is_empty()
            && crud::read_config(&self.services.conn, &format!("block_content.type.{id}"))
                .await
                .map_err(form_err)?
                .is_some()
        {
            let el = php::arr(form, "id");
            state.set_error(
                &el,
                tr(
                    "The machine-readable name is already in use. It must be unique.",
                    &[],
                ),
            )?;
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
        name: &str,
        form: &mut PhpArray,
        state: &mut FormState,
        ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        match name {
            "save" => self.save(state, ctx).await,
            "manageFieldFormSubmit" | "submitForm" => Ok(()),
            "validateForm" => self.validate_form(form, state, ctx).await,
            other => Err(rupal_form::FormError::UnknownCallback(other.to_owned())),
        }
    }
}

async fn type_form_page(
    ctx: &PageContext,
    req: &Arc<ControllerRequest>,
    is_new: bool,
) -> Result<ControllerResponse, PageError> {
    let values = if is_new {
        arr(&[("revision", Value::Bool(false))])
    } else {
        let id = ctx
            .request
            .raw_parameter("block_content_type")
            .ok_or_else(|| setup("no block_content_type parameter"))?;
        crud::read_config(&req.services.conn, &format!("block_content.type.{id}"))
            .await
            .map_err(setup)?
            .ok_or_else(|| setup(format!("block type {id} vanished")))?
    };
    let form = BlockContentTypeForm {
        values,
        is_new,
        services: req.services.clone(),
        langcode: ctx
            .config
            .string("system.site", &["default_langcode"])
            .unwrap_or_else(|| "en".into()),
        location: format!(
            "http://{}{}",
            rupal_page::form::http_host(ctx),
            req.request_uri
        ),
        ip: req.client_ip.clone(),
    };
    let mut fctx = rupal_page::form::form_context(ctx, req);
    let existing: Vec<String> = ctx
        .config
        .with_prefix("block_content.type.")
        .map(|(n, _)| n.trim_start_matches("block_content.type.").to_owned())
        .collect();
    let mut callbacks = (*fctx.callbacks).clone();
    callbacks.exists(
        "\\Drupal\\block_content\\Entity\\BlockContentType::load",
        move |v| existing.iter().any(|e| e == v),
    );
    fctx.callbacks = Arc::new(callbacks);
    rupal_page::form::run_form(&form, fctx).await
}

fn needs_request() -> PageError {
    PageError::NotImplemented("block type forms need the request".into())
}

/// `entity_form.block_content_type.add` (`block_content.type_add`).
#[plugin(Controller, id = "entity_form.block_content_type.add", definition = ControllerDefinition {
    callable: Cow::Borrowed("entity_form.block_content_type.add"),
})]
#[derive(Debug)]
pub struct BlockContentTypeAddController;

impl CreatePlugin<Controller> for BlockContentTypeAddController {
    fn create(_args: CreateArgs<'_, Controller>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

impl HtmlController for BlockContentTypeAddController {
    fn main_content(&self, _ctx: &PageContext) -> Result<MainContent, PageError> {
        Err(needs_request())
    }

    fn handle<'a>(
        &'a self,
        ctx: &'a PageContext,
        request: &'a Arc<ControllerRequest>,
    ) -> ControllerFuture<'a> {
        Box::pin(async move { type_form_page(ctx, request, true).await })
    }
}

/// `entity_form.block_content_type.edit` (`entity.block_content_type.edit_form`).
#[plugin(Controller, id = "entity_form.block_content_type.edit", definition = ControllerDefinition {
    callable: Cow::Borrowed("entity_form.block_content_type.edit"),
})]
#[derive(Debug)]
pub struct BlockContentTypeEditController;

impl CreatePlugin<Controller> for BlockContentTypeEditController {
    fn create(_args: CreateArgs<'_, Controller>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

impl HtmlController for BlockContentTypeEditController {
    fn main_content(&self, _ctx: &PageContext) -> Result<MainContent, PageError> {
        Err(needs_request())
    }

    fn handle<'a>(
        &'a self,
        ctx: &'a PageContext,
        request: &'a Arc<ControllerRequest>,
    ) -> ControllerFuture<'a> {
        Box::pin(async move { type_form_page(ctx, request, false).await })
    }
}
