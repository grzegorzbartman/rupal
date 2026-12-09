//! `DblogClearLogConfirmForm` (`dblog_confirm`, route `dblog.confirm`).

use std::borrow::Cow;
use std::sync::Arc;

use async_trait::async_trait;
use rupal_form::php::{self, set, t};
use rupal_form::{FormContext, FormInterface, FormState};
use rupal_page::controller::{
    Controller, ControllerDefinition, ControllerFuture, ControllerRequest, HtmlController,
};
use rupal_page::{MainContent, PageContext, PageError, RequestServices};
use rupal_php_compat::{PhpArray, Value};
use rupal_plugin::{CreateArgs, CreatePlugin, PluginError, plugin};

/// `DblogClearLogConfirmForm`.
#[derive(Clone)]
pub struct DblogClearLogConfirmForm {
    /// The request services (the database and the session on submit).
    pub services: RequestServices,
}

impl std::fmt::Debug for DblogClearLogConfirmForm {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("DblogClearLogConfirmForm")
    }
}

/// `ConfirmFormHelper::buildCancelLink()` with the cancel URL
/// `dblog.overview`.
fn cancel_link() -> Value {
    let mut link = PhpArray::new();
    link.insert("#type", Value::str("link"));
    link.insert("#title", t("Cancel", &[]));
    let mut attrs = PhpArray::new();
    attrs.insert("class", php::list(&["button", "dialog-cancel"]));
    link.insert("#attributes", Value::Array(attrs));
    let url = rupal_routing::Url::from_route("dblog.overview", PhpArray::new(), PhpArray::new());
    link.insert("#url", rupal_theme::values::url_value(&url));
    let mut cache = PhpArray::new();
    cache.insert("contexts", php::list(&["url.query_args:destination"]));
    link.insert("#cache", Value::Array(cache));
    Value::Array(link)
}

#[async_trait]
impl FormInterface for DblogClearLogConfirmForm {
    fn form_id(&self) -> String {
        "dblog_confirm".into()
    }

    async fn build_form(
        &self,
        mut form: PhpArray,
        _state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<PhpArray> {
        // ConfirmFormBase::buildForm().
        set(
            &mut form,
            "#title",
            t("Are you sure you want to delete the recent logs?", &[]),
        );
        let mut attributes = php::arr(&form, "#attributes");
        php::push(&mut attributes, "class", Value::str("confirmation"));
        set(&mut form, "#attributes", Value::Array(attributes));
        let mut description = PhpArray::new();
        description.insert("#markup", t("This action cannot be undone.", &[]));
        set(&mut form, "description", Value::Array(description));
        let mut confirm = PhpArray::new();
        confirm.insert("#type", Value::str("hidden"));
        confirm.insert("#value", Value::Int(1));
        set(&mut form, "confirm", Value::Array(confirm));
        let mut submit = PhpArray::new();
        submit.insert("#type", Value::str("submit"));
        submit.insert("#value", t("Confirm", &[]));
        submit.insert("#button_type", Value::str("primary"));
        let mut actions = PhpArray::new();
        actions.insert("#type", Value::str("actions"));
        actions.insert("submit", Value::Array(submit));
        actions.insert("cancel", cancel_link());
        set(&mut form, "actions", Value::Array(actions));
        if !php::isset(&form, "#theme") {
            set(&mut form, "#theme", Value::str("confirm_form"));
        }
        Ok(form)
    }

    async fn submit_form(
        &self,
        _form: &mut PhpArray,
        state: &mut FormState,
        ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        self.services.session.remove("dblog_overview_filter");
        let conn = &self.services.conn;
        conn.execute_truncate(&conn.truncate("watchdog"))
            .await
            .map_err(|e| rupal_form::FormError::Database(format!("dblog clear: {e}")))?;
        ctx.messenger
            .add_message(t("Database log cleared.", &[]), "status");
        state.set_redirect("dblog.overview", PhpArray::new());
        Ok(())
    }
}

/// The controller of `dblog.confirm` (`_form`).
#[plugin(Controller, id = "Drupal\\dblog\\Form\\DblogClearLogConfirmForm", definition = ControllerDefinition {
    callable: Cow::Borrowed("Drupal\\dblog\\Form\\DblogClearLogConfirmForm"),
})]
#[derive(Debug)]
pub struct ClearLogController;

impl CreatePlugin<Controller> for ClearLogController {
    fn create(_args: CreateArgs<'_, Controller>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

impl HtmlController for ClearLogController {
    fn main_content(&self, _ctx: &PageContext) -> Result<MainContent, PageError> {
        Err(PageError::NotImplemented(
            "the dblog confirm form needs the request".into(),
        ))
    }

    fn handle<'a>(
        &'a self,
        ctx: &'a PageContext,
        request: &'a Arc<ControllerRequest>,
    ) -> ControllerFuture<'a> {
        Box::pin(async move {
            let form = DblogClearLogConfirmForm {
                services: request.services.clone(),
            };
            let fctx = rupal_page::form::form_context(ctx, request);
            rupal_page::form::run_form(&form, fctx).await
        })
    }
}
