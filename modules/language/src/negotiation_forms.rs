//! The settings forms of two language negotiation methods on
//! `ConfigFormBase`: `NegotiationSessionForm`
//! (`language.negotiation_session`: the request/session parameter) and
//! `NegotiationSelectedForm` (`language.negotiation_selected`: the
//! fallback language). Both save one key of `language.negotiation`.

use std::borrow::Cow;
use std::sync::Arc;

use async_trait::async_trait;
use rupal_form::php::{self, t};
use rupal_form::{FormContext, FormInterface, FormState};
use rupal_page::config_form::{self, ConfigFormEnv};
use rupal_page::controller::{
    Controller, ControllerDefinition, ControllerFuture, ControllerRequest, HtmlController,
};
use rupal_page::{MainContent, PageContext, PageError};
use rupal_php_compat::{PhpArray, Value};
use rupal_plugin::{CreateArgs, CreatePlugin, PluginError, plugin};

fn el(pairs: &[(&str, Value)]) -> Value {
    let mut a = PhpArray::new();
    for (k, v) in pairs {
        a.insert(*k, v.clone());
    }
    Value::Array(a)
}

/// `$config->get($path)` of `language.negotiation` (a dotted path).
async fn negotiation_value(env: &ConfigFormEnv, path: &[&str]) -> rupal_form::Result<Value> {
    let data = env.raw("language.negotiation").await?;
    let mut value = Value::Array(data);
    for key in path {
        value = match value.as_array().and_then(|a| a.get(*key)) {
            Some(v) => v.clone(),
            None => return Ok(Value::Null),
        };
    }
    Ok(value)
}

/// `NegotiationSessionForm`.
#[derive(Debug, Clone)]
pub struct NegotiationSessionForm {
    /// The config services.
    pub env: ConfigFormEnv,
}

#[async_trait]
impl FormInterface for NegotiationSessionForm {
    fn form_id(&self) -> String {
        "language_negotiation_configure_session_form".into()
    }

    async fn build_form(
        &self,
        mut form: PhpArray,
        _state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<PhpArray> {
        let value = negotiation_value(&self.env, &["session", "parameter"]).await?;
        form.insert(
            "language_negotiation_session_param",
            el(&[
                ("#title", t("Request/session parameter", &[])),
                ("#type", Value::str("textfield")),
                ("#default_value", value),
                (
                    "#description",
                    t(
                        "Name of the request/session parameter used to determine the desired language.",
                        &[],
                    ),
                ),
            ]),
        );
        config_form::build(&mut form);
        Ok(form)
    }

    async fn validate_form(
        &self,
        form: &mut PhpArray,
        state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        config_form::validate(&self.env, form, state).await
    }

    async fn submit_form(
        &self,
        form: &mut PhpArray,
        state: &mut FormState,
        ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        let value = state
            .get_value("language_negotiation_session_param")
            .cloned()
            .unwrap_or(Value::Null);
        config_form::set_and_save(
            &self.env,
            "language.negotiation",
            &[("session.parameter", value)],
        )
        .await?;
        // PHP's buildForm() sets a redirect to `language.negotiation`, but a
        // submit of PHP 12.0.0-rc1 lands on the form itself again (303 to
        // the form's URL, measured): Rupal keeps that.
        config_form::submit(&self.env, form, state, ctx).await
    }
}

/// `NegotiationSelectedForm`.
#[derive(Debug, Clone)]
pub struct NegotiationSelectedForm {
    /// The config services.
    pub env: ConfigFormEnv,
}

#[async_trait]
impl FormInterface for NegotiationSelectedForm {
    fn form_id(&self) -> String {
        "language_negotiation_configure_selected_form".into()
    }

    async fn build_form(
        &self,
        mut form: PhpArray,
        _state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<PhpArray> {
        let value = negotiation_value(&self.env, &["selected_langcode"]).await?;
        form.insert(
            "selected_langcode",
            el(&[
                ("#type", Value::str("language_select")),
                ("#title", t("Language", &[])),
                // STATE_CONFIGURABLE | STATE_SITE_DEFAULT.
                ("#languages", Value::Int(5)),
                ("#default_value", value),
            ]),
        );
        config_form::build(&mut form);
        Ok(form)
    }

    async fn validate_form(
        &self,
        form: &mut PhpArray,
        state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        config_form::validate(&self.env, form, state).await
    }

    async fn submit_form(
        &self,
        form: &mut PhpArray,
        state: &mut FormState,
        ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        let value = state
            .get_value("selected_langcode")
            .map(php::to_str)
            .map_or(Value::Null, |v| Value::str(&v));
        config_form::set_and_save(
            &self.env,
            "language.negotiation",
            &[("selected_langcode", value)],
        )
        .await?;
        config_form::submit(&self.env, form, state, ctx).await
    }
}

async fn env(ctx: &PageContext, request: &ControllerRequest) -> Result<ConfigFormEnv, PageError> {
    Ok(ConfigFormEnv::new(ctx, Arc::clone(&request.services.conn))
        .await?
        .with_overrides(request.services.settings.config_overrides.clone()))
}

macro_rules! negotiation_controller {
    ($name:ident, $id:literal, $form:ident) => {
        #[doc = concat!("The controller of `", $id, "` (`_form`).")]
        #[plugin(Controller, id = $id, definition = ControllerDefinition { callable: Cow::Borrowed($id) })]
        #[derive(Debug)]
        pub struct $name;

        impl CreatePlugin<Controller> for $name {
            fn create(_args: CreateArgs<'_, Controller>) -> Result<Self, PluginError> {
                Ok(Self)
            }
        }

        impl HtmlController for $name {
            fn main_content(&self, _ctx: &PageContext) -> Result<MainContent, PageError> {
                Err(PageError::NotImplemented(
                    concat!($id, " needs the request").into(),
                ))
            }

            fn handle<'a>(
                &'a self,
                ctx: &'a PageContext,
                request: &'a Arc<ControllerRequest>,
            ) -> ControllerFuture<'a> {
                Box::pin(async move {
                    let form = $form {
                        env: env(ctx, request).await?,
                    };
                    let mut fctx = rupal_page::form::form_context(ctx, request);
                    fctx.services = Arc::new(form.env.clone());
                    rupal_page::form::run_form(&form, fctx).await
                })
            }
        }
    };
}

negotiation_controller!(
    NegotiationSessionController,
    "Drupal\\language\\Form\\NegotiationSessionForm",
    NegotiationSessionForm
);

negotiation_controller!(
    NegotiationSelectedController,
    "Drupal\\language\\Form\\NegotiationSelectedForm",
    NegotiationSelectedForm
);
