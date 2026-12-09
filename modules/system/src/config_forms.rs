//! The simple settings forms of system on `ConfigFormBase`
//! ([`rupal_page::config_form`]):
//!
//! - `LoggingForm` (`system.logging_settings`, form ID
//!   `system_logging_settings`; dblog adds `dblog_row_limit`);
//! - `MenuLinksetSettingsForm` (`system.linkset_settings`);
//! - `SiteMaintenanceModeForm` (`system.site_maintenance_mode`; the mode
//!   is the state value `system.maintenance_mode`).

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

rupal_form::declare_form_alter! {
    /// `hook_form_system_logging_settings_alter()`: alters of
    /// [`LoggingForm`] (dblog's `dblog_row_limit`).
    pub struct FormSystemLoggingSettingsAlter: "form_system_logging_settings_alter";
}

pub(crate) fn el(pairs: &[(&str, Value)]) -> PhpArray {
    let mut a = PhpArray::new();
    for (k, v) in pairs {
        a.insert(*k, v.clone());
    }
    a
}

pub(crate) fn form_error(e: &dyn std::fmt::Display) -> rupal_form::FormError {
    rupal_form::FormError::Database(e.to_string())
}

/// `LoggingForm`.
#[derive(Debug, Clone)]
pub struct LoggingForm {
    /// The config services.
    pub env: ConfigFormEnv,
}

#[async_trait]
impl FormInterface for LoggingForm {
    fn form_id(&self) -> String {
        "system_logging_settings".into()
    }

    async fn build_form(
        &self,
        mut form: PhpArray,
        _state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<PhpArray> {
        let mut options = PhpArray::new();
        options.insert("hide", t("None", &[]));
        options.insert("some", t("Errors and warnings", &[]));
        options.insert("all", t("All messages", &[]));
        options.insert(
            "verbose",
            t("All messages, with backtrace information", &[]),
        );
        form.insert(
            "error_level",
            Value::Array(el(&[
                ("#type", Value::str("radios")),
                ("#title", t("Error messages to display", &[])),
                ("#config_target", Value::str("system.logging:error_level")),
                ("#options", Value::Array(options)),
                (
                    "#description",
                    t(
                        "It is recommended that sites running on production environments do not display any errors.",
                        &[],
                    ),
                ),
            ])),
        );
        config_form::build(&mut form);
        Ok(form)
    }

    async fn after_alter(
        &self,
        form: &mut PhpArray,
        _state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        // RedundantEditableConfigNamesTrait: the targets only.
        config_form::load_default_values(&self.env, form, &[]).await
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
        config_form::submit(&self.env, form, state, ctx).await
    }
}

/// `MenuLinksetSettingsForm`.
#[derive(Debug, Clone)]
pub struct MenuLinksetSettingsForm {
    /// The config services.
    pub env: ConfigFormEnv,
}

#[async_trait]
impl FormInterface for MenuLinksetSettingsForm {
    fn form_id(&self) -> String {
        "menu_linkset_settings".into()
    }

    async fn build_form(
        &self,
        mut form: PhpArray,
        _state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<PhpArray> {
        let flags = self.env.raw("system.feature_flags").await?;
        let linkset = php::arr_mut(&mut form, "linkset");
        linkset.insert(
            "enable_endpoint",
            Value::Array(el(&[
                ("#type", Value::str("checkbox")),
                ("#title", t("Enable the menu linkset endpoint", &[])),
                (
                    "#description",
                    t(
                        "See the <a href=\"@docs-link\">decoupled menus documentation</a> for more information.",
                        &[(
                            "@docs-link",
                            Value::str(
                                "https://www.drupal.org/docs/develop/decoupled-drupal/decoupled-menus",
                            ),
                        )],
                    ),
                ),
                (
                    "#default_value",
                    flags.get("linkset_endpoint").cloned().unwrap_or(Value::Null),
                ),
            ])),
        );
        config_form::build(&mut form);
        Ok(form)
    }

    async fn after_alter(
        &self,
        form: &mut PhpArray,
        _state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        config_form::load_default_values(&self.env, form, &["system.feature_flags"]).await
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
            .get_value("enable_endpoint")
            .cloned()
            .unwrap_or(Value::Null);
        config_form::set_and_save(
            &self.env,
            "system.feature_flags",
            &[("linkset_endpoint", value)],
        )
        .await?;
        config_form::submit(&self.env, form, state, ctx).await
    }
}

/// `SiteMaintenanceModeForm`.
#[derive(Debug, Clone)]
pub struct SiteMaintenanceModeForm {
    /// The config services.
    pub env: ConfigFormEnv,
    /// The database (the state value `system.maintenance_mode`, PHP format:
    /// PHP reads it at boot, docs/guides/data-formats.md).
    pub conn: Arc<rupal_database::Connection>,
    /// `Url::fromRoute('user.admin_permissions')->toString()`.
    pub permissions_url: String,
    /// `Url::fromRoute('user.login')->toString()`.
    pub login_url: String,
}

#[async_trait]
impl FormInterface for SiteMaintenanceModeForm {
    fn form_id(&self) -> String {
        "system_site_maintenance_mode".into()
    }

    async fn build_form(
        &self,
        mut form: PhpArray,
        _state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<PhpArray> {
        let mode = rupal_update::bookkeeping::PhpKeyValue::new(&self.conn, "state")
            .get("system.maintenance_mode")
            .await
            .map_err(|e| form_error(&e))?
            .unwrap_or(Value::Null);
        form.insert(
            "maintenance_mode",
            Value::Array(el(&[
                ("#type", Value::str("checkbox")),
                ("#title", t("Put site into maintenance mode", &[])),
                ("#default_value", mode),
                (
                    "#description",
                    t(
                        "Visitors will only see the maintenance mode message. Only users with the \"@permission-label\" <a href=\":permissions-url\">permission</a> will be able to access the site. Authorized users can log in directly via the <a href=\":user-login\">user login</a> page.",
                        &[
                            ("@permission-label", t("Use the site in maintenance mode", &[])),
                            (":permissions-url", Value::str(&self.permissions_url)),
                            (":user-login", Value::str(&self.login_url)),
                        ],
                    ),
                ),
            ])),
        );
        form.insert(
            "maintenance_mode_message",
            Value::Array(el(&[
                ("#type", Value::str("textarea")),
                (
                    "#title",
                    t("Message to display when in maintenance mode", &[]),
                ),
                ("#config_target", Value::str("system.maintenance:message")),
            ])),
        );
        config_form::build(&mut form);
        Ok(form)
    }

    async fn after_alter(
        &self,
        form: &mut PhpArray,
        _state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        config_form::load_default_values(&self.env, form, &["system.maintenance"]).await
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
        let mode = state
            .get_value("maintenance_mode")
            .cloned()
            .unwrap_or(Value::Null);
        rupal_update::bookkeeping::PhpKeyValue::new(&self.conn, "state")
            .set("system.maintenance_mode", &mode)
            .await
            .map_err(|e| form_error(&e))?;
        // State is a cache collector (`cache.bootstrap`, cid `state`): PHP
        // must not keep serving the old value from its cache item. A bin
        // without a table yet holds no item (PHP's `catchException()`).
        if self
            .conn
            .table_exists("cache_bootstrap")
            .await
            .map_err(|e| form_error(&e))?
        {
            self.conn
                .query(
                    "DELETE FROM {cache_bootstrap} WHERE [cid] = :cid",
                    &rupal_database::args![":cid" => "state"],
                )
                .await
                .map_err(|e| form_error(&e))?;
        }
        config_form::submit(&self.env, form, state, ctx).await
    }
}

pub(crate) async fn env(
    ctx: &PageContext,
    request: &ControllerRequest,
) -> Result<ConfigFormEnv, PageError> {
    Ok(ConfigFormEnv::new(ctx, Arc::clone(&request.services.conn))
        .await?
        .with_overrides(request.services.settings.config_overrides.clone()))
}

/// Declares the `_form` controller of a config form.
macro_rules! config_form_controller {
    ($name:ident, $id:literal, |$ctx:ident, $request:ident| $make:expr) => {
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
                $ctx: &'a PageContext,
                $request: &'a Arc<ControllerRequest>,
            ) -> ControllerFuture<'a> {
                Box::pin(async move {
                    let form = $make;
                    let mut fctx = rupal_page::form::form_context($ctx, $request);
                    // The config services of module handlers on this form
                    // (FileFormHooks:settingsSubmit).
                    fctx.services = Arc::new(form.env.clone());
                    rupal_page::form::run_form(&form, fctx).await
                })
            }
        }
    };
}

pub(crate) use config_form_controller;

config_form_controller!(
    LoggingController,
    "Drupal\\system\\Form\\LoggingForm",
    |ctx, request| LoggingForm {
        env: env(ctx, request).await?
    }
);

config_form_controller!(
    LinksetSettingsController,
    "Drupal\\system\\Form\\MenuLinksetSettingsForm",
    |ctx, request| MenuLinksetSettingsForm {
        env: env(ctx, request).await?
    }
);

config_form_controller!(
    SiteMaintenanceModeController,
    "Drupal\\system\\Form\\SiteMaintenanceModeForm",
    |ctx, request| SiteMaintenanceModeForm {
        env: env(ctx, request).await?,
        conn: Arc::clone(&request.services.conn),
        permissions_url: config_form::route_path(
            ctx,
            &request.services.routes,
            "user.admin_permissions"
        )?,
        login_url: config_form::route_path(ctx, &request.services.routes, "user.login")?,
    }
);
