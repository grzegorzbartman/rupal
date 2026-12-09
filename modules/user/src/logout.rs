//! `UserLogoutConfirm` (`user_logout_confirm`, a `ConfirmFormBase`) and
//! `LogoutFinalizer::finalizeLogout()`.

use async_trait::async_trait;
use rupal_form::php::{self, set, t};
use rupal_form::{FormContext, FormInterface, FormState};
use rupal_page::RequestServices;
use rupal_php_compat::{PhpArray, Value};

use crate::log::LogRequest;

/// `LogoutFinalizer::finalizeLogout()`: the "Session closed" log entry, then
/// `session_manager->destroy()` (the row and all session data, flash
/// messages included, are deleted; the cookie is removed when the session
/// layer saves). `hook_user_logout()` is not ported.
pub async fn finalize_logout(services: &RequestServices, log: &LogRequest) {
    let uid = services.session.uid();
    if uid > 0 {
        let name = crate::mail::load_token_user(&services.conn, uid)
            .await
            .ok()
            .flatten()
            .map(|u| u.name)
            .unwrap_or_default();
        crate::log::info(
            services,
            log,
            uid,
            "Session closed for %name.",
            &[("%name", name)],
        )
        .await;
    }
    services
        .sessions
        .destroy(&services.session, &services.request_info)
        .await;
}

/// `UserLogoutConfirm`.
#[derive(Clone)]
pub struct UserLogoutConfirm {
    /// The services of the request (the session to end on submit).
    pub services: RequestServices,
    /// The log data of the request.
    pub log: LogRequest,
}

impl std::fmt::Debug for UserLogoutConfirm {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("UserLogoutConfirm")
    }
}

/// `ConfirmFormHelper::buildCancelLink()` with the form's cancel URL
/// (`<front>`; a `destination` query is not used yet).
fn cancel_link() -> Value {
    let mut link = PhpArray::new();
    link.insert("#type", Value::str("link"));
    link.insert("#title", t("Cancel", &[]));
    let mut attrs = PhpArray::new();
    attrs.insert("class", php::list(&["button", "dialog-cancel"]));
    link.insert("#attributes", Value::Array(attrs));
    let url = rupal_routing::Url::from_route("<front>", PhpArray::new(), PhpArray::new());
    link.insert("#url", rupal_theme::values::url_value(&url));
    let mut cache = PhpArray::new();
    cache.insert("contexts", php::list(&["url.query_args:destination"]));
    link.insert("#cache", Value::Array(cache));
    Value::Array(link)
}

#[async_trait]
impl FormInterface for UserLogoutConfirm {
    fn form_id(&self) -> String {
        "user_logout_confirm".into()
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
            t("Are you sure you want to log out?", &[]),
        );
        let mut attributes = php::arr(&form, "#attributes");
        php::push(&mut attributes, "class", Value::str("confirmation"));
        set(&mut form, "#attributes", Value::Array(attributes));
        let mut description = PhpArray::new();
        description.insert("#markup", t("", &[]));
        set(&mut form, "description", Value::Array(description));
        let mut confirm = PhpArray::new();
        confirm.insert("#type", Value::str("hidden"));
        confirm.insert("#value", Value::Int(1));
        set(&mut form, "confirm", Value::Array(confirm));
        let mut submit = PhpArray::new();
        submit.insert("#type", Value::str("submit"));
        submit.insert("#value", t("Log out", &[]));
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
        _ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        finalize_logout(&self.services, &self.log).await;
        state.set_redirect("<front>", PhpArray::new());
        Ok(())
    }
}
