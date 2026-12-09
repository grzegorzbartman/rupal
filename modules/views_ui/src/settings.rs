//! The Views UI settings forms on `ConfigFormBase`:
//!
//! - `BasicSettingsForm` (`/admin/structure/views/settings`, form ID
//!   `views_ui_admin_settings_basic`): `#config_target` elements only;
//! - `AdvancedSettingsForm` (`/admin/structure/views/settings/advanced`,
//!   `views_ui_admin_settings_advanced`): the SQL signature and display
//!   extenders (none in core outside tests, so the element is never
//!   built), "Clear Views' cache" (`::cacheSubmit`: the `views_data` tag;
//!   no core module implements `hook_views_invalidate_cache()`).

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

fn el(pairs: &[(&str, Value)]) -> PhpArray {
    let mut a = PhpArray::new();
    for (k, v) in pairs {
        a.insert(*k, v.clone());
    }
    a
}

fn checkbox(title: &str, target: &str) -> PhpArray {
    el(&[
        ("#type", Value::str("checkbox")),
        ("#title", t(title, &[])),
        ("#config_target", Value::str(target)),
    ])
}

fn visible_if_checked(name: &str) -> Value {
    let mut checked = PhpArray::new();
    checked.insert("checked", Value::Bool(true));
    let mut condition = PhpArray::new();
    condition.insert(
        format!(":input[name=\"{name}\"]").as_str(),
        Value::Array(checked),
    );
    let mut states = PhpArray::new();
    states.insert("visible", Value::Array(condition));
    Value::Array(states)
}

/// `BasicSettingsForm`.
#[derive(Debug, Clone)]
pub struct BasicSettingsForm {
    /// The config services.
    pub env: ConfigFormEnv,
}

#[async_trait]
impl FormInterface for BasicSettingsForm {
    fn form_id(&self) -> String {
        "views_ui_admin_settings_basic".into()
    }

    async fn build_form(
        &self,
        mut form: PhpArray,
        _state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<PhpArray> {
        config_form::build(&mut form);
        let mut basic = PhpArray::new();
        basic.insert(
            "ui_show_default_display",
            Value::Array(checkbox(
                "Always show the default display",
                "views.settings:ui.show.default_display",
            )),
        );
        let mut embed = checkbox(
            "Allow embedded displays",
            "views.settings:ui.show.display_embed",
        );
        embed.insert(
            "#description",
            t(
                "Embedded displays can be used in code via '#type' => 'view' render elements.",
                &[],
            ),
        );
        basic.insert("ui_show_display_embed", Value::Array(embed));
        let mut any = PhpArray::new();
        any.insert("old_any", Value::str("<Any>"));
        any.insert("new_any", t("- Any -", &[]));
        basic.insert(
            "ui_exposed_filter_any_label",
            Value::Array(el(&[
                ("#type", Value::str("select")),
                (
                    "#title",
                    t(
                        "Label for \"Any\" value on non-required single-select exposed filters",
                        &[],
                    ),
                ),
                ("#options", Value::Array(any)),
                (
                    "#config_target",
                    Value::str("views.settings:ui.exposed_filter_any_label"),
                ),
            ])),
        );
        form.insert("basic", Value::Array(basic));

        let mut live = el(&[
            ("#type", Value::str("details")),
            ("#title", t("Live preview settings", &[])),
            ("#open", Value::Bool(true)),
        ]);
        live.insert(
            "ui_always_live_preview",
            Value::Array(checkbox(
                "Automatically update preview on changes",
                "views.settings:ui.always_live_preview",
            )),
        );
        live.insert(
            "ui_show_preview_information",
            Value::Array(checkbox(
                "Show information and statistics about the view during live preview",
                "views.settings:ui.show.preview_information",
            )),
        );
        let mut options = el(&[
            ("#type", Value::str("container")),
            ("#states", visible_if_checked("ui_show_preview_information")),
        ]);
        options.insert(
            "ui_show_sql_query_enabled",
            Value::Array(checkbox(
                "Show the SQL query",
                "views.settings:ui.show.sql_query.enabled",
            )),
        );
        let mut where_options = PhpArray::new();
        where_options.insert("above", t("Above the preview", &[]));
        where_options.insert("below", t("Below the preview", &[]));
        options.insert(
            "ui_show_sql_query_where",
            Value::Array(el(&[
                ("#type", Value::str("radios")),
                ("#states", visible_if_checked("ui_show_sql_query_enabled")),
                ("#title", t("Show SQL query", &[])),
                ("#options", Value::Array(where_options)),
                (
                    "#config_target",
                    Value::str("views.settings:ui.show.sql_query.where"),
                ),
            ])),
        );
        options.insert(
            "ui_show_performance_statistics",
            Value::Array(checkbox(
                "Show performance statistics",
                "views.settings:ui.show.performance_statistics",
            )),
        );
        let mut queries = checkbox(
            "Show other queries run during render during live preview",
            "views.settings:ui.show.additional_queries",
        );
        queries.insert(
            "#description",
            t(
                "Drupal has the potential to run many queries while a view is being rendered. Checking this box will display every query run during view render as part of the live preview.",
                &[],
            ),
        );
        options.insert("ui_show_additional_queries", Value::Array(queries));
        live.insert("options", Value::Array(options));
        form.insert("live_preview", Value::Array(live));
        Ok(form)
    }

    async fn after_alter(
        &self,
        form: &mut PhpArray,
        _state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<()> {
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

/// `AdvancedSettingsForm`.
#[derive(Debug, Clone)]
pub struct AdvancedSettingsForm {
    /// The config services.
    pub env: ConfigFormEnv,
}

#[async_trait]
impl FormInterface for AdvancedSettingsForm {
    fn form_id(&self) -> String {
        "views_ui_admin_settings_advanced".into()
    }

    async fn build_form(
        &self,
        mut form: PhpArray,
        _state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<PhpArray> {
        config_form::build(&mut form);
        let config = self.env.raw("views.settings").await?;
        let mut cache = el(&[
            ("#type", Value::str("details")),
            ("#title", t("Caching", &[])),
            ("#open", Value::Bool(true)),
        ]);
        cache.insert(
            "clear_cache",
            Value::Array(el(&[
                ("#type", Value::str("submit")),
                ("#value", t("Clear Views' cache", &[])),
                ("#submit", php::list(&["::cacheSubmit"])),
            ])),
        );
        form.insert("cache", Value::Array(cache));
        let mut debug = el(&[
            ("#type", Value::str("details")),
            ("#title", t("Debugging", &[])),
            ("#open", Value::Bool(true)),
        ]);
        debug.insert(
            "sql_signature",
            Value::Array(el(&[
                ("#type", Value::str("checkbox")),
                ("#title", t("Add Views signature to all SQL queries", &[])),
                (
                    "#description",
                    t(
                        "All Views-generated queries will include the name of the views and display 'view-name:display-name' as a string at the end of the SELECT clause. This makes identifying Views queries in database server logs simpler, but should only be used when troubleshooting.",
                        &[],
                    ),
                ),
                (
                    "#default_value",
                    config.get("sql_signature").cloned().unwrap_or(Value::Null),
                ),
            ])),
        );
        form.insert("debug", Value::Array(debug));
        // Views::fetchPluginNames('display_extender'): core has no display
        // extender outside its tests, so the "Display extenders" details are
        // never built.
        Ok(form)
    }

    async fn after_alter(
        &self,
        form: &mut PhpArray,
        _state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        config_form::load_default_values(&self.env, form, &["views.settings"]).await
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
        let signature = state
            .get_value("sql_signature")
            .cloned()
            .unwrap_or(Value::Null);
        let extenders = state
            .get_value("display_extenders")
            .cloned()
            .unwrap_or(Value::Array(PhpArray::new()));
        config_form::set_and_save(
            &self.env,
            "views.settings",
            &[
                ("sql_signature", signature),
                ("display_extenders", extenders),
            ],
        )
        .await?;
        config_form::submit(&self.env, form, state, ctx).await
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
            "submitForm" => self.submit_form(form, state, ctx).await,
            "cacheSubmit" => {
                rupal_field::crud::invalidate(&self.env.conn, &["views_data"])
                    .await
                    .map_err(|e| rupal_form::FormError::Database(e.to_string()))?;
                ctx.messenger
                    .add_message(t("The cache has been cleared.", &[]), "status");
                Ok(())
            }
            other => Err(rupal_form::FormError::UnknownCallback(format!("::{other}"))),
        }
    }
}

macro_rules! settings_controller {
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
                        env: ConfigFormEnv::for_request(ctx, request).await?,
                    };
                    let mut fctx = rupal_page::form::form_context(ctx, request);
                    fctx.services = Arc::new(form.env.clone());
                    rupal_page::form::run_form(&form, fctx).await
                })
            }
        }
    };
}

settings_controller!(
    BasicSettingsController,
    "Drupal\\views_ui\\Form\\BasicSettingsForm",
    BasicSettingsForm
);

settings_controller!(
    AdvancedSettingsController,
    "Drupal\\views_ui\\Form\\AdvancedSettingsForm",
    AdvancedSettingsForm
);
