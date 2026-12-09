//! `SettingsForm` of media_library (`media_library.settings`,
//! `/admin/config/media/media-library`, a `ConfigFormBase`): the
//! "Enable advanced UI" checkbox, saved as a boolean by its own submit.

use std::borrow::Cow;
use std::sync::Arc;

use async_trait::async_trait;
use rupal_form::php::t;
use rupal_form::{FormContext, FormInterface, FormState};
use rupal_page::config_form::{self, ConfigFormEnv};
use rupal_page::controller::{
    Controller, ControllerDefinition, ControllerFuture, ControllerRequest, HtmlController,
};
use rupal_page::{MainContent, PageContext, PageError};
use rupal_php_compat::{PhpArray, Value};
use rupal_plugin::{CreateArgs, CreatePlugin, PluginError, plugin};

/// `Drupal\media_library\Form\SettingsForm`.
#[derive(Debug, Clone)]
pub struct MediaLibrarySettingsForm {
    /// The config services.
    pub env: ConfigFormEnv,
}

/// PHP's `(bool)` of a submitted checkbox value (`0`, `""`, `NULL`: false).
fn php_bool(v: Option<&Value>) -> bool {
    match v {
        None | Some(Value::Null | Value::Bool(false)) => false,
        Some(Value::Int(i)) => *i != 0,
        Some(Value::String(s)) => !(s.is_empty() || s.as_slice() == b"0"),
        Some(_) => true,
    }
}

#[async_trait]
impl FormInterface for MediaLibrarySettingsForm {
    fn form_id(&self) -> String {
        "media_library_settings_form".into()
    }

    async fn build_form(
        &self,
        mut form: PhpArray,
        _state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<PhpArray> {
        let settings = self.env.raw("media_library.settings").await?;
        let mut el = PhpArray::new();
        el.insert("#type", Value::str("checkbox"));
        el.insert("#title", t("Enable advanced UI", &[]));
        el.insert(
            "#default_value",
            settings.get("advanced_ui").cloned().unwrap_or(Value::Null),
        );
        el.insert(
            "#description",
            t(
                "If checked, users creating new media items in the media library will see a summary of their selected media items, and they will be able to insert their selection directly into the media field or text editor.",
                &[],
            ),
        );
        form.insert("advanced_ui", Value::Array(el));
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
        let value = php_bool(state.get_value("advanced_ui"));
        config_form::set_and_save(
            &self.env,
            "media_library.settings",
            &[("advanced_ui", Value::Bool(value))],
        )
        .await?;
        config_form::submit(&self.env, form, state, ctx).await
    }
}

#[plugin(Controller, id = "Drupal\\media_library\\Form\\SettingsForm", definition = ControllerDefinition {
    callable: Cow::Borrowed("\\Drupal\\media_library\\Form\\SettingsForm"),
})]
#[derive(Debug)]
pub struct MediaLibrarySettingsController;

impl CreatePlugin<Controller> for MediaLibrarySettingsController {
    fn create(_args: CreateArgs<'_, Controller>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

impl HtmlController for MediaLibrarySettingsController {
    fn main_content(&self, _ctx: &PageContext) -> Result<MainContent, PageError> {
        Err(PageError::NotImplemented(
            "media_library SettingsForm needs the request".into(),
        ))
    }

    fn handle<'a>(
        &'a self,
        ctx: &'a PageContext,
        request: &'a Arc<ControllerRequest>,
    ) -> ControllerFuture<'a> {
        Box::pin(async move {
            let env = ConfigFormEnv::new(ctx, Arc::clone(&request.services.conn))
                .await?
                .with_overrides(request.services.settings.config_overrides.clone());
            let form = MediaLibrarySettingsForm { env };
            let mut fctx = rupal_page::form::form_context(ctx, request);
            fctx.services = Arc::new(form.env.clone());
            rupal_page::form::run_form(&form, fctx).await
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checkbox_values_cast_like_php() {
        assert!(!php_bool(None));
        assert!(!php_bool(Some(&Value::Int(0))));
        assert!(!php_bool(Some(&Value::str("0"))));
        assert!(php_bool(Some(&Value::str("1"))));
        assert!(php_bool(Some(&Value::Int(1))));
    }
}
