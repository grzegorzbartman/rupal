//! The operations of the views list: `ViewsUIController::ajaxOperation()`
//! (`entity.view.enable`, `entity.view.disable`), the delete form
//! (`EntityDeleteForm`, `entity.view.delete_form`), `ViewDuplicateForm`
//! (`entity.view.duplicate_form`) and `BreakLockForm`
//! (`entity.view.break_lock_form`).

use std::borrow::Cow;
use std::sync::Arc;

use async_trait::async_trait;
use rupal_form::php::{self, list, set, t};
use rupal_form::{FormContext, FormInterface, FormState};
use rupal_page::controller::{Controller, ControllerDefinition, HtmlController};
use rupal_page::{
    ControllerFuture, ControllerRequest, ControllerResponse, MainContent, PageContext, PageError,
    RequestServices,
};
use rupal_php_compat::{PhpArray, Value};
use rupal_plugin::{CreateArgs, CreatePlugin, PluginError, plugin};

use crate::{arr, form_err, load_view, needs_request, route_url, setup, view_param};

fn host(ctx: &PageContext) -> &str {
    if ctx.request.http_host.is_empty() {
        &ctx.request.host
    } else {
        &ctx.request.http_host
    }
}

/// `ViewsUIController::ajaxOperation()` (`op`: `enable` or `disable`). The
/// CSRF token and the entity access are checked by the route requirements.
#[plugin(Controller, id = "Drupal\\views_ui\\Controller\\ViewsUIController.ajaxOperation", definition = ControllerDefinition {
    callable: Cow::Borrowed("Drupal\\views_ui\\Controller\\ViewsUIController::ajaxOperation"),
})]
#[derive(Debug)]
pub struct AjaxOperationController;

impl CreatePlugin<Controller> for AjaxOperationController {
    fn create(_args: CreateArgs<'_, Controller>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

impl HtmlController for AjaxOperationController {
    fn main_content(&self, _ctx: &PageContext) -> Result<MainContent, PageError> {
        Err(needs_request())
    }

    fn handle<'a>(
        &'a self,
        ctx: &'a PageContext,
        request: &'a Arc<ControllerRequest>,
    ) -> ControllerFuture<'a> {
        Box::pin(async move {
            let id = view_param(ctx)?;
            let op = ctx
                .request
                .route_defaults
                .iter()
                .find(|(k, _)| k == "op")
                .map(|(_, v)| v.clone())
                .unwrap_or_default();
            let status = match op.as_str() {
                "enable" => true,
                "disable" => false,
                other => return Err(setup(format!("unknown views operation {other}"))),
            };
            // The `use-ajax` link of a browser with JavaScript: PHP answers
            // an AjaxResponse (ReplaceCommand of `#views-entity-list`), not
            // ported. Refuse before saving.
            if request.query.contains_key("_wrapper_format") || request.post.contains_key("js") {
                return Err(PageError::NotImplemented(
                    "views_ui ajaxOperation AJAX response".into(),
                ));
            }
            let mut view = load_view(&request.services.conn, &id)
                .await?
                .ok_or_else(|| setup(format!("no view {id}")))?;
            // $view->enable()/disable()->save(): the stored values with the
            // new status, through the same save as the UI.
            view.insert("status", Value::Bool(status));
            crate::save::init_display_extenders(&mut view);
            let schema = crate::save::site_schema(ctx).map_err(setup)?;
            crate::save::save_view(&request.services.conn, &schema, view, "en", false)
                .await
                .map_err(setup)?;
            // The AJAX variant (`js` in the request: a ReplaceCommand of
            // `#views-entity-list`) is not ported; without JavaScript PHP
            // redirects to the list.
            Ok(ControllerResponse::Redirect {
                status: 302,
                location: format!("http://{}/admin/structure/views", host(ctx)),
            })
        })
    }
}

fn confirm_actions(submit: &str, cancel: &rupal_routing::Url) -> Value {
    let mut actions = arr(&[("#type", Value::str("actions"))]);
    actions.insert(
        "submit",
        Value::Array(arr(&[
            ("#type", Value::str("submit")),
            ("#value", t(submit, &[])),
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
            ("#title", t("Cancel", &[])),
            (
                "#attributes",
                Value::Array(arr(&[(
                    "class",
                    list(&["button", "dialog-cancel", "button--secondary"]),
                )])),
            ),
            ("#url", rupal_theme::values::url_value(cancel)),
            (
                "#cache",
                Value::Array(arr(&[("contexts", list(&["url.query_args:destination"]))])),
            ),
            ("#weight", Value::Int(10)),
        ])),
    );
    Value::Array(actions)
}

/// `EntityDeleteForm` of a view (`view_delete_form`).
#[derive(Clone)]
pub struct ViewDeleteForm {
    id: String,
    label: String,
    services: RequestServices,
}

impl std::fmt::Debug for ViewDeleteForm {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ViewDeleteForm")
    }
}

#[async_trait]
impl FormInterface for ViewDeleteForm {
    fn form_id(&self) -> String {
        "view_delete_form".into()
    }

    fn base_form_id(&self) -> Option<String> {
        Some("view_confirm_form".into())
    }

    async fn build_form(
        &self,
        mut form: PhpArray,
        _state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<PhpArray> {
        set(
            &mut form,
            "#title",
            t(
                "Are you sure you want to delete the @entity-type %label?",
                &[
                    ("@entity-type", Value::str("view")),
                    ("%label", Value::str(&self.label)),
                ],
            ),
        );
        php::push(
            php::arr_mut(&mut form, "#attributes"),
            "class",
            Value::str("confirmation"),
        );
        set(
            &mut form,
            "description",
            Value::Array(arr(&[("#markup", t("This action cannot be undone.", &[]))])),
        );
        set(
            &mut form,
            "confirm",
            Value::Array(arr(&[
                ("#type", Value::str("hidden")),
                ("#value", Value::Int(1)),
            ])),
        );
        set(&mut form, "#theme", Value::str("confirm_form"));
        set(
            &mut form,
            "actions",
            confirm_actions("Delete", &route_url("entity.view.collection", &[], &[])),
        );
        Ok(form)
    }

    async fn submit_form(
        &self,
        _form: &mut PhpArray,
        state: &mut FormState,
        ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        crate::save::delete_view(&self.services.conn, &self.id)
            .await
            .map_err(form_err)?;
        ctx.messenger.add_message(
            t(
                "The @entity-type %label has been deleted.",
                &[
                    ("@entity-type", Value::str("view")),
                    ("%label", Value::str(&self.label)),
                ],
            ),
            "status",
        );
        state.set_redirect("entity.view.collection", PhpArray::new());
        Ok(())
    }
}

/// `entity_form.view.delete` (`entity.view.delete_form`).
#[plugin(Controller, id = "entity_form.view.delete", definition = ControllerDefinition {
    callable: Cow::Borrowed("entity_form.view.delete"),
})]
#[derive(Debug)]
pub struct ViewDeleteController;

impl CreatePlugin<Controller> for ViewDeleteController {
    fn create(_args: CreateArgs<'_, Controller>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

impl HtmlController for ViewDeleteController {
    fn main_content(&self, _ctx: &PageContext) -> Result<MainContent, PageError> {
        Err(needs_request())
    }

    fn handle<'a>(
        &'a self,
        ctx: &'a PageContext,
        request: &'a Arc<ControllerRequest>,
    ) -> ControllerFuture<'a> {
        Box::pin(async move {
            let id = view_param(ctx)?;
            let view = load_view(&request.services.conn, &id)
                .await?
                .ok_or_else(|| setup(format!("no view {id}")))?;
            let form = ViewDeleteForm {
                label: php::str_of(&view, "label"),
                id,
                services: request.services.clone(),
            };
            let fctx = crate::form_context(ctx, request).await?;
            rupal_page::form::run_form(&form, fctx).await
        })
    }
}

/// `ViewDuplicateForm` (`view_duplicate_form`): a copy of the view with a
/// new label, ID and UUID (`createDuplicate()`), then the edit form.
#[derive(Clone)]
pub struct ViewDuplicateForm {
    view: PhpArray,
    services: RequestServices,
    schema: Arc<rupal_config::schema::SchemaRegistry>,
}

impl std::fmt::Debug for ViewDuplicateForm {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ViewDuplicateForm")
    }
}

#[async_trait]
impl FormInterface for ViewDuplicateForm {
    fn form_id(&self) -> String {
        "view_duplicate_form".into()
    }

    fn base_form_id(&self) -> Option<String> {
        Some("view_form".into())
    }

    async fn build_form(
        &self,
        mut form: PhpArray,
        _state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<PhpArray> {
        let label = php::str_of(&self.view, "label");
        set(
            &mut form,
            "#title",
            t("Duplicate of @label", &[("@label", Value::str(&label))]),
        );
        set(
            &mut form,
            "label",
            Value::Array(arr(&[
                ("#type", Value::str("textfield")),
                ("#title", t("View name", &[])),
                ("#required", Value::Bool(true)),
                ("#size", Value::Int(32)),
                ("#maxlength", Value::Int(255)),
                (
                    "#default_value",
                    t("Duplicate of @label", &[("@label", Value::str(&label))]),
                ),
            ])),
        );
        set(
            &mut form,
            "id",
            Value::Array(arr(&[
                ("#type", Value::str("machine_name")),
                ("#maxlength", Value::Int(128)),
                (
                    "#machine_name",
                    Value::Array(arr(&[
                        ("exists", Value::str("\\Drupal\\views\\Views::getView")),
                        ("source", list(&["label"])),
                    ])),
                ),
                ("#default_value", Value::str("")),
                (
                    "#description",
                    t(
                        "A unique machine-readable name for this View. It must only contain lowercase letters, numbers, and underscores.",
                        &[],
                    ),
                ),
            ])),
        );
        set(
            &mut form,
            "actions",
            Value::Array(arr(&[
                ("#type", Value::str("actions")),
                (
                    "submit",
                    Value::Array(arr(&[
                        ("#type", Value::str("submit")),
                        ("#value", t("Duplicate", &[])),
                        ("#button_type", Value::str("primary")),
                    ])),
                ),
            ])),
        );
        Ok(form)
    }

    async fn validate_form(
        &self,
        _form: &mut PhpArray,
        state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        let id = php::str_of(&state.values, "id");
        if crate::load_view(&self.services.conn, &id)
            .await
            .map_err(form_err)?
            .is_some()
        {
            state.set_error_by_name(
                "id",
                t(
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
        state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        let id = php::str_of(&state.values, "id");
        let mut copy = self.view.clone();
        copy.remove("uuid");
        copy.insert("id", Value::str(&id));
        copy.insert("label", Value::str(&php::str_of(&state.values, "label")));
        crate::save::init_display_extenders(&mut copy);
        let langcode = php::str_of(&self.view, "langcode");
        crate::save::save_view(&self.services.conn, &self.schema, copy, &langcode, true)
            .await
            .map_err(form_err)?;
        state.set_redirect("entity.view.edit_form", arr(&[("view", Value::str(&id))]));
        Ok(())
    }
}

/// `entity_form.view.duplicate` (`entity.view.duplicate_form`).
#[plugin(Controller, id = "entity_form.view.duplicate", definition = ControllerDefinition {
    callable: Cow::Borrowed("entity_form.view.duplicate"),
})]
#[derive(Debug)]
pub struct ViewDuplicateController;

impl CreatePlugin<Controller> for ViewDuplicateController {
    fn create(_args: CreateArgs<'_, Controller>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

impl HtmlController for ViewDuplicateController {
    fn main_content(&self, _ctx: &PageContext) -> Result<MainContent, PageError> {
        Err(needs_request())
    }

    fn handle<'a>(
        &'a self,
        ctx: &'a PageContext,
        request: &'a Arc<ControllerRequest>,
    ) -> ControllerFuture<'a> {
        Box::pin(async move {
            let id = view_param(ctx)?;
            let view = load_view(&request.services.conn, &id)
                .await?
                .ok_or_else(|| setup(format!("no view {id}")))?;
            let form = ViewDuplicateForm {
                view,
                services: request.services.clone(),
                schema: crate::save::site_schema(ctx).map_err(setup)?,
            };
            let fctx = crate::form_context(ctx, request).await?;
            rupal_page::form::run_form(&form, fctx).await
        })
    }
}

/// `BreakLockForm` (`views_ui_break_lock_confirm`): deletes the view's
/// shared tempstore entry (the lock and the unsaved changes of its owner).
#[derive(Clone)]
pub struct BreakLockForm {
    id: String,
    /// The owner's user ID and name, `None` when the view has no lock.
    owner: Option<(u64, String)>,
    services: RequestServices,
}

impl std::fmt::Debug for BreakLockForm {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("BreakLockForm")
    }
}

#[async_trait]
impl FormInterface for BreakLockForm {
    fn form_id(&self) -> String {
        "views_ui_break_lock_confirm".into()
    }

    async fn build_form(
        &self,
        mut form: PhpArray,
        _state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<PhpArray> {
        let name = Value::str(&self.id);
        let Some((uid, user)) = &self.owner else {
            set(
                &mut form,
                "message",
                Value::Array(arr(&[(
                    "#markup",
                    t(
                        "There is no lock on view %name to break.",
                        &[("%name", name)],
                    ),
                )])),
            );
            return Ok(form);
        };
        set(
            &mut form,
            "#title",
            t(
                "Do you want to break the lock on view %name?",
                &[("%name", name)],
            ),
        );
        php::push(
            php::arr_mut(&mut form, "#attributes"),
            "class",
            Value::str("confirmation"),
        );
        // getDescription(): the owner rendered by the `username` theme
        // hook (a link to the account).
        let user_link = format!(
            "<a href=\"/user/{uid}\">{}</a>",
            rupal_component::html::escape(user)
        );
        set(
            &mut form,
            "description",
            Value::Array(arr(&[(
                "#markup",
                t(
                    "By breaking this lock, any unsaved changes made by @user will be lost.",
                    &[("@user", rupal_render::markup::markup_value(&user_link))],
                ),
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
        set(&mut form, "#theme", Value::str("confirm_form"));
        set(
            &mut form,
            "actions",
            confirm_actions(
                "Break lock",
                &route_url("entity.view.edit_form", &[("view", &self.id)], &[]),
            ),
        );
        Ok(form)
    }

    async fn submit_form(
        &self,
        _form: &mut PhpArray,
        state: &mut FormState,
        ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        // The confirm form has no submit button without a lock.
        if self.owner.is_none() {
            return Ok(());
        }
        crate::ui::ViewsTempStore::for_request(&self.services, ctx.uid)
            .delete(&self.id)
            .await
            .map_err(form_err)?;
        state.set_redirect(
            "entity.view.edit_form",
            arr(&[("view", Value::str(&self.id))]),
        );
        ctx.messenger.add_message(
            t(
                "The lock has been broken and you may now edit this view.",
                &[],
            ),
            "status",
        );
        Ok(())
    }
}

/// `entity_form.view.break_lock` (`entity.view.break_lock_form`).
#[plugin(Controller, id = "entity_form.view.break_lock", definition = ControllerDefinition {
    callable: Cow::Borrowed("entity_form.view.break_lock"),
})]
#[derive(Debug)]
pub struct BreakLockController;

impl CreatePlugin<Controller> for BreakLockController {
    fn create(_args: CreateArgs<'_, Controller>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

impl HtmlController for BreakLockController {
    fn main_content(&self, _ctx: &PageContext) -> Result<MainContent, PageError> {
        Err(needs_request())
    }

    fn handle<'a>(
        &'a self,
        ctx: &'a PageContext,
        request: &'a Arc<ControllerRequest>,
    ) -> ControllerFuture<'a> {
        Box::pin(async move {
            let id = view_param(ctx)?;
            if load_view(&request.services.conn, &id).await?.is_none() {
                return Err(PageError::NotFound);
            }
            let store = crate::ui::ViewsTempStore::for_request(&request.services, ctx.account.uid);
            let owner = match store.get(&id).await.map_err(setup)? {
                Some(stored) => {
                    let uid = stored.lock.owner_uid();
                    let name = request
                        .services
                        .conn
                        .fetch_field(
                            "SELECT [name] FROM {users_field_data} WHERE [uid] = :uid AND [default_langcode] = 1",
                            &rupal_database::args![":uid" => i64::try_from(uid).unwrap_or(0)],
                        )
                        .await
                        .map_err(setup)?
                        .and_then(|v| v.to_php_string())
                        .unwrap_or_default();
                    Some((uid, name))
                }
                None => None,
            };
            let form = BreakLockForm {
                id,
                owner,
                services: request.services.clone(),
            };
            let fctx = crate::form_context(ctx, request).await?;
            rupal_page::form::run_form(&form, fctx).await
        })
    }
}
