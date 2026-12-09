//! The language admin pages: the overview
//! (`entity.configurable_language.collection`, `LanguageListBuilder`, a
//! `DraggableListBuilder` form `language_admin_overview_form`), the edit form
//! (`LanguageEditForm`) and the delete form (`LanguageDeleteForm`).
//!
//! Ported: the three forms and their submits (the saves are in
//! [`crate::delete`]).

use std::borrow::Cow;
use std::sync::Arc;

use async_trait::async_trait;
use rupal_form::php::{self, list, t};
use rupal_form::{FormContext, FormInterface, FormState};
use rupal_page::controller::{
    Controller, ControllerDefinition, ControllerFuture, ControllerRequest, HtmlController,
};
use rupal_page::{MainContent, PageError, context::PageContext};
use rupal_php_compat::{PhpArray, Value};
use rupal_plugin::{CreateArgs, CreatePlugin, PluginError, plugin};
use rupal_routing::Url;

use crate::language::{Language, LanguageList};

fn arr(pairs: &[(&str, Value)]) -> PhpArray {
    let mut a = PhpArray::new();
    for (k, v) in pairs {
        a.insert(*k, v.clone());
    }
    a
}

fn operation(title: &str, label: &str, route: &str, id: &str, destination: &str) -> Value {
    let mut params = PhpArray::new();
    params.insert("configurable_language", Value::str(id));
    let url = Url::from_route(route, params, PhpArray::new());
    let mut item = arr(&[
        ("title", t(title, &[])),
        ("url", rupal_theme::values::url_value(&url)),
        (
            "query",
            Value::Array(arr(&[("destination", Value::str(destination))])),
        ),
    ]);
    let mut attributes = arr(&[(
        "aria-label",
        t(&format!("{title} @label"), &[("@label", Value::str(label))]),
    )]);
    if title == "Delete" {
        // ConfigEntityListBuilder::getDefaultOperations(): delete in a modal.
        attributes.insert("class", list(&["use-ajax"]));
        attributes.insert("data-dialog-type", Value::str("modal"));
        attributes.insert(
            "data-dialog-options",
            Value::str(&rupal_page::json::encode(&Value::Array(arr(&[(
                "width",
                Value::Int(880),
            )])))),
        );
    }
    item.insert("attributes", Value::Array(attributes));
    item.insert(
        "weight",
        Value::Int(if title == "Delete" { 100 } else { 10 }),
    );
    Value::Array(item)
}

/// `language_admin_overview_form`.
#[derive(Clone)]
pub struct LanguageOverviewForm {
    languages: Vec<Language>,
    default: String,
    destination: String,
    theme: String,
    /// The request services (`None`: build only).
    services: Option<rupal_page::controller::RequestServices>,
}

impl std::fmt::Debug for LanguageOverviewForm {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LanguageOverviewForm")
            .field("languages", &self.languages)
            .field("default", &self.default)
            .finish_non_exhaustive()
    }
}

#[async_trait]
impl FormInterface for LanguageOverviewForm {
    fn form_id(&self) -> String {
        "language_admin_overview_form".into()
    }

    async fn build_form(
        &self,
        mut form: PhpArray,
        _state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<PhpArray> {
        // DraggableListBuilder::buildForm() + LanguageListBuilder.
        let mut header = PhpArray::new();
        header.insert("label", t("Name", &[]));
        header.insert("default", t("Default", &[]));
        header.insert("weight", t("Weight", &[]));
        header.insert("operations", t("Operations", &[]));
        let mut table = arr(&[
            ("#type", Value::str("table")),
            ("#header", Value::Array(header)),
            (
                "#empty",
                t(
                    "There are no @label yet.",
                    &[("@label", Value::str("languages"))],
                ),
            ),
        ]);
        let mut drag = PhpArray::new();
        drag.push(Value::Array(arr(&[
            ("action", Value::str("order")),
            ("relationship", Value::str("sibling")),
            ("group", Value::str("weight")),
        ])));
        table.insert("#tabledrag", Value::Array(drag));
        let delta = if self.languages.len() > 20 {
            i64::try_from(self.languages.len().div_ceil(2)).unwrap_or(10)
        } else {
            10
        };
        for l in &self.languages {
            let mut row = PhpArray::new();
            row.insert(
                "#attributes",
                Value::Array(arr(&[("class", list(&["draggable"]))])),
            );
            row.insert("#weight", Value::Int(l.weight));
            row.insert(
                "label",
                Value::Array(arr(&[("#plain_text", Value::str(&l.name))])),
            );
            let mut radio = arr(&[
                ("#type", Value::str("radio")),
                ("#parents", list(&["site_default_language"])),
                (
                    "#title",
                    t("Set @title as default", &[("@title", Value::str(&l.name))]),
                ),
                ("#title_display", Value::str("invisible")),
                ("#return_value", Value::str(&l.id)),
                (
                    "#id",
                    Value::str(&format!("edit-site-default-language-{}", l.id)),
                ),
            ]);
            if l.id == self.default {
                radio.insert("#default_value", Value::str(&l.id));
            }
            row.insert("default", Value::Array(radio));
            row.insert(
                "weight",
                Value::Array(arr(&[
                    ("#type", Value::str("weight")),
                    (
                        "#title",
                        t("Weight for @title", &[("@title", Value::str(&l.name))]),
                    ),
                    ("#title_display", Value::str("invisible")),
                    ("#default_value", Value::Int(l.weight)),
                    (
                        "#attributes",
                        Value::Array(arr(&[("class", list(&["weight"]))])),
                    ),
                    ("#delta", Value::Int(delta)),
                ])),
            );
            // LanguageAccessControlHandler: the default language and locked
            // languages cannot be deleted.
            let mut ops = PhpArray::new();
            ops.insert(
                "edit",
                operation(
                    "Edit",
                    &l.name,
                    "entity.configurable_language.edit_form",
                    &l.id,
                    &self.destination,
                ),
            );
            if l.id != self.default && !l.locked {
                ops.insert(
                    "delete",
                    operation(
                        "Delete",
                        &l.name,
                        "entity.configurable_language.delete_form",
                        &l.id,
                        &self.destination,
                    ),
                );
            }
            let mut operations = PhpArray::new();
            operations.insert(
                "data",
                Value::Array(rupal_form::admin_elements::operations_element(
                    ops,
                    &self.theme,
                )),
            );
            row.insert("operations", Value::Array(operations));
            table.insert(l.id.as_str(), Value::Array(row));
        }
        form.insert("languages", Value::Array(table));
        let mut actions = arr(&[("#type", Value::str("actions"))]);
        actions.insert(
            "submit",
            Value::Array(arr(&[
                ("#type", Value::str("submit")),
                ("#value", t("Save configuration", &[])),
                ("#button_type", Value::str("primary")),
            ])),
        );
        form.insert("actions", Value::Array(actions));
        Ok(form)
    }

    /// `LanguageListBuilder::submitForm()`: the changed weights, the new
    /// default language, "Configuration saved." and the collection in the
    /// new default language.
    async fn submit_form(
        &self,
        _form: &mut PhpArray,
        state: &mut FormState,
        ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        let Some(services) = &self.services else {
            return Err(rupal_form::FormError::NotImplemented(
                "language_admin_overview_form submit without the request".into(),
            ));
        };
        let mut weights = Vec::new();
        if let Some(Value::Array(rows)) = state.get_value("languages") {
            for (id, row) in rows.iter() {
                if let Value::Array(row) = row {
                    weights.push((
                        php::key_str(id),
                        row.get("weight").map(php::to_str).unwrap_or_default(),
                    ));
                }
            }
        }
        let new_default = state
            .get_value("site_default_language")
            .map(php::to_str)
            .unwrap_or_default();
        // `$this->entities[$new_id]`: a configurable language.
        if !self.languages.iter().any(|l| l.id == new_default) {
            return Err(rupal_form::FormError::Logic(format!(
                "unknown default language {new_default}"
            )));
        }
        crate::delete::save_overview(&services.conn, &weights, &new_default).await?;
        ctx.messenger
            .add_message(t("Configuration saved.", &[]), "status");
        state.redirect = Some(Url::from_route(
            "entity.configurable_language.collection",
            PhpArray::new(),
            arr(&[("language", Value::str(&new_default))]),
        ));
        Ok(())
    }
}

/// `LanguageListBuilder` (`entity_list.configurable_language`).
#[plugin(Controller, id = "entity_list.configurable_language", definition = ControllerDefinition {
    callable: Cow::Borrowed("entity_list.configurable_language"),
})]
#[derive(Debug)]
pub struct LanguageListController;

impl CreatePlugin<Controller> for LanguageListController {
    fn create(_args: CreateArgs<'_, Controller>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

impl HtmlController for LanguageListController {
    fn main_content(&self, _ctx: &PageContext) -> Result<MainContent, PageError> {
        Err(PageError::NotImplemented(
            "the language overview needs the request".into(),
        ))
    }

    fn handle<'a>(
        &'a self,
        ctx: &'a PageContext,
        request: &'a Arc<ControllerRequest>,
    ) -> ControllerFuture<'a> {
        Box::pin(async move {
            let list = LanguageList::from_config(&ctx.config.objects);
            // LanguageListBuilder::load(): `locked = FALSE`, sorted with
            // ConfigEntityBase::sort() (weight, then label).
            let languages: Vec<Language> = list.configurable().cloned().collect();
            let form = LanguageOverviewForm {
                languages,
                default: list.default_id().to_owned(),
                destination: ctx.request.destination.clone(),
                theme: ctx.theme.clone(),
                services: Some(request.services.clone()),
            };
            run_form(&form, ctx, request).await
        })
    }
}

/// `FormBuilder::getForm()` as the controller response.
pub(crate) async fn run_form(
    form: &dyn FormInterface,
    ctx: &PageContext,
    request: &Arc<ControllerRequest>,
) -> Result<rupal_page::ControllerResponse, PageError> {
    let fctx = rupal_page::form::form_context(ctx, request);
    let mut builder = rupal_form::FormBuilder::new(fctx);
    match builder
        .get_form(form, Vec::new())
        .await
        .map_err(|e| match e {
            rupal_form::FormError::NotImplemented(s) => PageError::NotImplemented(s),
            other => PageError::Setup(format!("form: {other}")),
        })? {
        rupal_form::BuildResult::Form(f) => Ok(rupal_page::ControllerResponse::Page(Box::new(
            MainContent {
                element: rupal_render::Element::from_php(&f)?,
                title: php::get(&f, "#title").cloned(),
                parameters: Vec::new(),
            },
        ))),
        rupal_form::BuildResult::Response(r) => Ok(match r.location {
            Some(location) => rupal_page::ControllerResponse::Redirect {
                status: r.status,
                location,
            },
            None => rupal_page::ControllerResponse::Response {
                status: r.status,
                body: r.content,
            },
        }),
    }
}

/// `EntityForm::buildForm()`: `addCacheableDependency($form, $entity)` for
/// an existing entity.
fn entity_cache(id: &str) -> Value {
    Value::Array(arr(&[
        ("tags", list(&[&format!("config:language.entity.{id}")])),
        ("max-age", Value::Int(-1)),
    ]))
}

/// The language of the route (`{configurable_language}`).
fn route_language(ctx: &PageContext) -> Result<Language, PageError> {
    let id = ctx
        .request
        .raw_parameter("configurable_language")
        .ok_or_else(|| PageError::Setup("no configurable_language parameter".into()))?;
    LanguageList::from_config(&ctx.config.objects)
        .get(id)
        .cloned()
        .ok_or_else(|| PageError::Setup(format!("language {id} vanished")))
}

/// `LanguageEditForm` (`language_admin_edit_form`).
#[derive(Clone)]
pub struct LanguageEditForm {
    language: Language,
    /// The request services (`None`: build only).
    services: Option<rupal_page::controller::RequestServices>,
    /// The account of the `watchdog` row.
    uid: u64,
    /// `http_host` + request URI of the `watchdog` row.
    request_uri: String,
    /// The client IP of the `watchdog` row.
    ip: String,
}

impl std::fmt::Debug for LanguageEditForm {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LanguageEditForm")
            .field("language", &self.language)
            .finish_non_exhaustive()
    }
}

#[async_trait]
impl FormInterface for LanguageEditForm {
    fn form_id(&self) -> String {
        "language_admin_edit_form".into()
    }

    fn base_form_id(&self) -> Option<String> {
        Some("configurable_language_form".into())
    }

    async fn build_form(
        &self,
        mut form: PhpArray,
        _state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<PhpArray> {
        // LanguageFormBase::commonForm() for an existing language.
        let l = &self.language;
        form.insert("#cache", entity_cache(&l.id));
        form.insert(
            "langcode_view",
            Value::Array(arr(&[
                ("#type", Value::str("item")),
                ("#title", t("Language code", &[])),
                ("#markup", Value::str(&l.id)),
            ])),
        );
        form.insert(
            "langcode",
            Value::Array(arr(&[
                ("#type", Value::str("value")),
                ("#value", Value::str(&l.id)),
            ])),
        );
        form.insert(
            "label",
            Value::Array(arr(&[
                ("#type", Value::str("textfield")),
                ("#title", t("Language name", &[])),
                ("#maxlength", Value::Int(64)),
                ("#default_value", Value::str(&l.name)),
                ("#required", Value::Bool(true)),
            ])),
        );
        let mut options = PhpArray::new();
        options.insert("ltr", t("Left to right", &[]));
        options.insert("rtl", t("Right to left", &[]));
        form.insert(
            "direction",
            Value::Array(arr(&[
                ("#type", Value::str("radios")),
                ("#title", t("Direction", &[])),
                ("#required", Value::Bool(true)),
                (
                    "#description",
                    t("Direction that text in this language is presented.", &[]),
                ),
                ("#default_value", Value::str(&l.direction)),
                ("#options", Value::Array(options)),
            ])),
        );
        // LanguageEditForm::actions().
        let mut actions = arr(&[("#type", Value::str("actions"))]);
        actions.insert(
            "submit",
            Value::Array(arr(&[
                ("#type", Value::str("submit")),
                ("#value", t("Save language", &[])),
                ("#button_type", Value::str("primary")),
            ])),
        );
        form.insert("actions", Value::Array(actions));
        Ok(form)
    }

    /// `LanguageFormBase::validateCommon()`: no markup in the name.
    async fn validate_form(
        &self,
        _form: &mut PhpArray,
        state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        let label = state
            .get_value("label")
            .map(php::to_str)
            .unwrap_or_default();
        if label != rupal_component::html::escape(&label) {
            state.set_error_by_name(
                "label",
                t(
                    "%field cannot contain any markup.",
                    &[("%field", Value::str("Language name"))],
                ),
            )?;
        }
        Ok(())
    }

    /// `EntityForm::submitForm()` + `LanguageEditForm::save()`: the label and
    /// the direction, `ConfigurableLanguage::postSave()`
    /// (`updateLockedLanguageWeights()`), the `language` log entry, the
    /// message and the redirect to the overview.
    async fn submit_form(
        &self,
        _form: &mut PhpArray,
        state: &mut FormState,
        ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        let Some(services) = &self.services else {
            return Err(rupal_form::FormError::NotImplemented(
                "language_admin_edit_form submit without the request".into(),
            ));
        };
        let value = |k: &str| state.get_value(k).map(php::to_str).unwrap_or_default();
        let label = value("label");
        let direction = value("direction");
        let id = self.language.id.clone();
        let err = |e: rupal_config::ConfigError| rupal_form::FormError::Logic(e.to_string());
        let t_language = rupal_config::entity::core_config_entity_type("configurable_language")
            .ok_or_else(|| rupal_form::FormError::Logic("no configurable_language type".into()))?;
        let storage = rupal_config::DatabaseStorage::cached(&services.conn);
        let factory = rupal_config::ConfigFactory::new(&storage);
        let entities = rupal_config::entity::ConfigEntityStorage::new(t_language, &factory);
        let mut entity = entities
            .load_override_free(&id)
            .await
            .map_err(err)?
            .ok_or_else(|| rupal_form::FormError::Logic(format!("language {id} vanished")))?;
        entity.set("label", Value::str(&label));
        entity.set("direction", Value::str(&direction));
        entities.save(&mut entity).await.map_err(err)?;
        // ConfigurableLanguageManager::updateLockedLanguageWeights(): the
        // locked languages after the highest configurable weight, in order.
        let mut objects = std::collections::BTreeMap::new();
        for name in storage
            .list_all("", "language.entity.")
            .await
            .map_err(err)?
        {
            if let Some(Value::Array(a)) = storage.read("", &name).await.map_err(err)? {
                objects.insert(name, a);
            }
        }
        let list = LanguageList::from_config(&objects);
        // The weight of the last configurable language; the locked ones
        // move only when the first of them is not after it.
        let mut max = list.configurable().last().map_or(0, |l| l.weight);
        let locked: Vec<&Language> = list.all().iter().filter(|l| l.locked).collect();
        let needs_update = locked.first().is_some_and(|l| l.weight <= max);
        for locked in locked.into_iter().filter(|_| needs_update) {
            max += 1;
            let mut config = factory
                .get_editable(&format!("language.entity.{}", locked.id))
                .await
                .map_err(err)?;
            config.set("weight", Value::Int(max)).map_err(err)?;
            config.save().await.map_err(err)?;
        }
        let args = [
            ("%language", Value::str(&label)),
            ("%langcode", Value::str(&id)),
        ];
        let log = rupal_logger::DbLog::new(Arc::clone(&services.conn));
        let vars: Vec<(String, rupal_logger::LogValue)> = vec![
            (
                "%language".into(),
                rupal_logger::LogValue::Str(label.clone()),
            ),
            ("%langcode".into(), rupal_logger::LogValue::Str(id.clone())),
        ];
        let meta = rupal_logger::LogMeta {
            channel: "language".into(),
            link: String::new(),
            uid: i64::try_from(self.uid).unwrap_or(0),
            request_uri: format!("http://{}", self.request_uri),
            referer: String::new(),
            ip: self.ip.clone(),
            timestamp: services.time.request_time(),
        };
        let _ = log
            .log(
                rupal_logger::RfcLogLevel::Notice,
                "The %language (%langcode) language has been updated.",
                &vars,
                &meta,
            )
            .await;
        ctx.messenger.add_message(
            t("The language %language has been updated.", &args),
            "status",
        );
        state.set_redirect("entity.configurable_language.collection", PhpArray::new());
        Ok(())
    }
}

/// `LanguageDeleteForm` (`language_delete_form`).
#[derive(Clone)]
pub struct LanguageDeleteForm {
    language: Language,
    /// The request services (`None`: build only).
    services: Option<rupal_page::controller::RequestServices>,
    /// The enabled modules (the `configurable_language_delete` hooks).
    modules: Vec<String>,
    /// The `watchdog` row of the request.
    log: Option<rupal_page::config_entity::LogContext>,
    /// The site root.
    site_root: std::path::PathBuf,
}

impl std::fmt::Debug for LanguageDeleteForm {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LanguageDeleteForm")
            .field("language", &self.language)
            .finish_non_exhaustive()
    }
}

#[async_trait]
impl FormInterface for LanguageDeleteForm {
    fn form_id(&self) -> String {
        "language_delete_form".into()
    }

    fn base_form_id(&self) -> Option<String> {
        Some("configurable_language_confirm_form".into())
    }

    async fn build_form(
        &self,
        mut form: PhpArray,
        _state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<PhpArray> {
        // ConfirmFormBase::buildForm() with EntityDeleteForm's question.
        form.insert("#cache", entity_cache(&self.language.id));
        php::set(
            &mut form,
            "#title",
            t(
                "Are you sure you want to delete the @entity-type %label?",
                &[
                    ("@entity-type", Value::str("language")),
                    ("%label", Value::str(&self.language.name)),
                ],
            ),
        );
        php::push(
            php::arr_mut(&mut form, "#attributes"),
            "class",
            Value::str("confirmation"),
        );
        // LanguageDeleteForm::getDescription().
        form.insert(
            "description",
            Value::Array(arr(&[(
                "#markup",
                t(
                    "Deleting a language will remove all interface translations associated with it, and content in this language will be set to be language neutral. This action cannot be undone.",
                    &[],
                ),
            )])),
        );
        form.insert(
            "confirm",
            Value::Array(arr(&[
                ("#type", Value::str("hidden")),
                ("#value", Value::Int(1)),
            ])),
        );
        if !php::isset(&form, "#theme") {
            form.insert("#theme", Value::str("confirm_form"));
        }
        let mut actions = PhpArray::new();
        actions.insert(
            "submit",
            Value::Array(arr(&[
                ("#type", Value::str("submit")),
                ("#value", t("Delete", &[])),
                ("#submit", list(&["::submitForm"])),
                ("#button_type", Value::str("primary")),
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
                ("#title", t("Cancel", &[])),
                (
                    "#attributes",
                    Value::Array(arr(&[(
                        "class",
                        list(&["button", "dialog-cancel", "button--secondary"]),
                    )])),
                ),
                (
                    "#url",
                    rupal_theme::values::url_value(&Url::from_route(
                        "entity.configurable_language.collection",
                        PhpArray::new(),
                        PhpArray::new(),
                    )),
                ),
                (
                    "#cache",
                    Value::Array(arr(&[("contexts", list(&["url.query_args:destination"]))])),
                ),
            ])),
        );
        actions.insert("#type", Value::str("actions"));
        form.insert("actions", Value::Array(actions));
        Ok(form)
    }

    /// `EntityDeleteForm::submitForm()`: the delete
    /// ([`crate::delete::delete_language()`]), the redirect to the
    /// collection, `getDeletionMessage()` and `logDeletionMessage()`.
    async fn submit_form(
        &self,
        _form: &mut PhpArray,
        state: &mut FormState,
        ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        let (Some(services), Some(log)) = (&self.services, &self.log) else {
            return Err(rupal_form::FormError::NotImplemented(
                "language_delete_form submit without the request".into(),
            ));
        };
        let l = &self.language;
        crate::delete::delete_language(services, &l.id, &self.modules, &self.site_root).await?;
        state.set_redirect("entity.configurable_language.collection", PhpArray::new());
        ctx.messenger.add_message(
            t(
                "The %language (%langcode) language has been removed.",
                &[
                    ("%language", Value::str(&l.name)),
                    ("%langcode", Value::str(&l.id)),
                ],
            ),
            "status",
        );
        log.log(
            &services.conn,
            rupal_logger::RfcLogLevel::Notice,
            "language",
            "The %language (%langcode) language has been removed.",
            &[("%language", l.name.clone()), ("%langcode", l.id.clone())],
            "",
        )
        .await;
        Ok(())
    }
}

/// The edit form controller (`entity_form.configurable_language.edit`).
#[plugin(Controller, id = "entity_form.configurable_language.edit", definition = ControllerDefinition {
    callable: Cow::Borrowed("entity_form.configurable_language.edit"),
})]
#[derive(Debug)]
pub struct LanguageEditController;

impl CreatePlugin<Controller> for LanguageEditController {
    fn create(_args: CreateArgs<'_, Controller>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

impl HtmlController for LanguageEditController {
    fn main_content(&self, _ctx: &PageContext) -> Result<MainContent, PageError> {
        Err(PageError::NotImplemented(
            "the language edit form needs the request".into(),
        ))
    }

    fn handle<'a>(
        &'a self,
        ctx: &'a PageContext,
        request: &'a Arc<ControllerRequest>,
    ) -> ControllerFuture<'a> {
        Box::pin(async move {
            let form = LanguageEditForm {
                language: route_language(ctx)?,
                services: Some(request.services.clone()),
                uid: ctx.account.uid,
                request_uri: format!(
                    "{}{}",
                    rupal_page::form::http_host(ctx),
                    request.request_uri
                ),
                ip: request.client_ip.clone(),
            };
            run_form(&form, ctx, request).await
        })
    }
}

/// The delete form controller (`entity_form.configurable_language.delete`).
#[plugin(Controller, id = "entity_form.configurable_language.delete", definition = ControllerDefinition {
    callable: Cow::Borrowed("entity_form.configurable_language.delete"),
})]
#[derive(Debug)]
pub struct LanguageDeleteController;

impl CreatePlugin<Controller> for LanguageDeleteController {
    fn create(_args: CreateArgs<'_, Controller>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

impl HtmlController for LanguageDeleteController {
    fn main_content(&self, _ctx: &PageContext) -> Result<MainContent, PageError> {
        Err(PageError::NotImplemented(
            "the language delete form needs the request".into(),
        ))
    }

    fn handle<'a>(
        &'a self,
        ctx: &'a PageContext,
        request: &'a Arc<ControllerRequest>,
    ) -> ControllerFuture<'a> {
        Box::pin(async move {
            let form = LanguageDeleteForm {
                language: route_language(ctx)?,
                services: Some(request.services.clone()),
                modules: ctx.modules.clone(),
                log: Some(rupal_page::config_entity::LogContext::of(ctx, request)),
                site_root: ctx.site_root.clone(),
            };
            run_form(&form, ctx, request).await
        })
    }
}
