//! `UpdateSettingsForm` (`update.settings`, a `ConfigFormBase`).
//!
//! Not ported: `formatMultipleViolationsMessage()` (several invalid
//! addresses get the generic "Entry @human_index" message).

use std::borrow::Cow;
use std::sync::Arc;

use async_trait::async_trait;
use rupal_form::php::t;
use rupal_form::{FormContext, FormInterface, FormState};
use rupal_page::config_form::{
    self, ConfigFormEnv, ConfigTargetCallback, ConfigTargetFn, ToConfig, config_target,
};
use rupal_page::controller::{
    Controller, ControllerDefinition, ControllerFuture, ControllerRequest, HtmlController,
};
use rupal_page::{MainContent, PageContext, PageError};
use rupal_php_compat::{PhpArray, Value};
use rupal_plugin::{CreateArgs, CreatePlugin, PluginError, plugin};

use crate::{s, text};

const INTVAL: &str = "Drupal\\update\\UpdateSettingsForm::intval";
const TO_STRING: &str = "Drupal\\update\\UpdateSettingsForm::arrayToMultiLineString";
const TO_ARRAY: &str = "Drupal\\update\\UpdateSettingsForm::multiLineStringToArray";

fn intval(v: &Value) -> ToConfig {
    ToConfig::Value(Value::Int(crate::version::php_number(&text(v))))
}

/// `arrayToMultiLineString()`.
fn array_to_multi_line_string(v: &Value) -> Value {
    let lines: Vec<String> = v
        .as_array()
        .map(|a| a.iter().map(|(_, x)| text(x)).collect())
        .unwrap_or_default();
    s(&lines.join("\n"))
}

/// `multiLineStringToArray()`.
fn multi_line_string_to_array(v: &Value) -> ToConfig {
    let value = text(v);
    let mut out = PhpArray::new();
    // `trim($value) ?`: '0' is falsy too.
    let trimmed = value.trim_matches([' ', '\t', '\n', '\r', '\0', '\x0b']);
    if !trimmed.is_empty() && trimmed != "0" {
        for line in value.split('\n') {
            out.push(s(line.trim_matches([' ', '\t', '\n', '\r', '\0', '\x0b'])));
        }
    }
    ToConfig::Value(Value::Array(out))
}

inventory::submit! {
    ConfigTargetCallback { name: INTVAL, callback: ConfigTargetFn::ToConfig(intval) }
}
inventory::submit! {
    ConfigTargetCallback {
        name: TO_STRING,
        callback: ConfigTargetFn::FromConfig(array_to_multi_line_string),
    }
}
inventory::submit! {
    ConfigTargetCallback {
        name: TO_ARRAY,
        callback: ConfigTargetFn::ToConfig(multi_line_string_to_array),
    }
}

fn el(pairs: &[(&str, Value)]) -> Value {
    let mut a = PhpArray::new();
    for (k, v) in pairs {
        a.insert(*k, v.clone());
    }
    Value::Array(a)
}

/// `UpdateSettingsForm`.
#[derive(Debug, Clone)]
pub struct UpdateSettingsForm {
    /// The config services.
    pub env: ConfigFormEnv,
    /// `system.status` and `user.admin_permissions` URLs.
    pub status_url: String,
    /// The permissions page URL (`#module-update`).
    pub permissions_url: String,
}

#[async_trait]
impl FormInterface for UpdateSettingsForm {
    fn form_id(&self) -> String {
        "update_settings".into()
    }

    async fn build_form(
        &self,
        mut form: PhpArray,
        _state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<PhpArray> {
        let mut frequency = PhpArray::new();
        frequency.insert(1, t("Daily", &[]));
        frequency.insert(7, t("Weekly", &[]));
        form.insert(
            "update_check_frequency",
            el(&[
                ("#type", s("radios")),
                ("#title", t("Check for updates", &[])),
                (
                    "#config_target",
                    config_target("update.settings", "check.interval_days", None, Some(INTVAL)),
                ),
                ("#options", Value::Array(frequency)),
                (
                    "#description",
                    t("Select how frequently you want to automatically check for new releases of your currently installed modules and themes.", &[]),
                ),
            ]),
        );
        form.insert(
            "update_check_disabled",
            el(&[
                ("#type", s("checkbox")),
                (
                    "#title",
                    t("Check for updates of uninstalled modules and themes", &[]),
                ),
                (
                    "#config_target",
                    s("update.settings:check.disabled_extensions"),
                ),
            ]),
        );
        form.insert(
            "update_notify_emails",
            el(&[
                ("#type", s("textarea")),
                ("#title", t("Email addresses to notify when updates are available", &[])),
                ("#rows", Value::Int(4)),
                (
                    "#config_target",
                    config_target(
                        "update.settings",
                        "notification.emails",
                        Some(TO_STRING),
                        Some(TO_ARRAY),
                    ),
                ),
                (
                    "#description",
                    t("Whenever your site checks for available updates and finds new releases, it can notify a list of users via email. Put each address on a separate line. If blank, no emails will be sent.", &[]),
                ),
            ]),
        );
        let mut threshold = PhpArray::new();
        threshold.insert("all", t("All newer versions", &[]));
        threshold.insert("security", t("Only security updates", &[]));
        form.insert(
            "update_notification_threshold",
            el(&[
                ("#type", s("radios")),
                ("#title", t("Email notification threshold", &[])),
                ("#config_target", s("update.settings:notification.threshold")),
                ("#options", Value::Array(threshold)),
                (
                    "#description",
                    t(
                        "You can choose to send email only if a security update is available, or to be notified about all newer versions. If there are updates available of Drupal core or any of your installed modules and themes, your site will always print a message on the <a href=\":status_report\">status report</a> page. If there is a security update, an error message will be printed on administration pages for users with <a href=\":update_permissions\">permission to view update notifications</a>.",
                        &[
                            (":status_report", s(&self.status_url)),
                            (":update_permissions", s(&self.permissions_url)),
                        ],
                    ),
                ),
            ]),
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
        config_form::load_default_values(&self.env, form, &["update.settings"]).await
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
        // PHP compares the submitted `update_check_disabled` with the
        // editable config, which `ConfigFormBase::validateForm()` has
        // already set to the submitted values: the two are always equal and
        // `UpdateManager::reset()` never runs. Rupal keeps that.
        config_form::submit(&self.env, form, state, ctx).await
    }
}

/// The controller of `UpdateSettingsForm` (`_form`).
#[plugin(Controller, id = "Drupal\\update\\UpdateSettingsForm", definition = ControllerDefinition {
    callable: Cow::Borrowed("\\Drupal\\update\\UpdateSettingsForm"),
})]
#[derive(Debug)]
pub struct UpdateSettingsController;

impl CreatePlugin<Controller> for UpdateSettingsController {
    fn create(_args: CreateArgs<'_, Controller>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

impl HtmlController for UpdateSettingsController {
    fn main_content(&self, _ctx: &PageContext) -> Result<MainContent, PageError> {
        Err(PageError::NotImplemented(
            "UpdateSettingsForm needs the request".into(),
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
            let url = |p: &str| {
                ctx.request
                    .language
                    .path_in_language(p, &ctx.request.language.url)
            };
            let form = UpdateSettingsForm {
                env,
                status_url: url("/admin/reports/status"),
                permissions_url: format!("{}#module-update", url("/admin/people/permissions")),
            };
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
    fn multi_line_values() {
        let ToConfig::Value(Value::Array(a)) = multi_line_string_to_array(&s(" a@x.org \nb@y.org"))
        else {
            panic!("array");
        };
        assert_eq!(a.len(), 2);
        assert_eq!(
            text(&array_to_multi_line_string(&Value::Array(a))),
            "a@x.org\nb@y.org"
        );
        let ToConfig::Value(Value::Array(e)) = multi_line_string_to_array(&s("  ")) else {
            panic!("array");
        };
        assert!(e.is_empty());
    }
}
