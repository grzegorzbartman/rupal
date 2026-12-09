//! `LocaleSettingsForm` (`locale.settings`,
//! `/admin/config/regional/translate/settings`, form ID
//! `locale_translate_settings`, a `ConfigFormBase`): the update
//! interval, the translation source and the import behavior.
//!
//! The import behavior is one radio for two config keys (PHP's
//! `ConfigTarget` with two property paths): its default and its save are
//! done here, the other two radios through `#config_target`. A changed
//! translation source clears the `locale.translation_status` collection
//! (`LocaleSource::clearSources()`).

use std::borrow::Cow;
use std::sync::Arc;

use async_trait::async_trait;
use rupal_form::php::{self, t};
use rupal_form::{FormContext, FormInterface, FormState};
use rupal_keyvalue::KeyValueStore;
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

/// The `Overwrite` radio of two booleans (`fromConfig`).
#[must_use]
pub fn overwrite_option(customized: bool, not_customized: bool) -> &'static str {
    if !not_customized {
        "none"
    } else if customized {
        "all"
    } else {
        "non_customized"
    }
}

/// The two booleans of an `Overwrite` radio (`toConfig`); `None` for an
/// unknown value.
#[must_use]
pub fn overwrite_config(option: &str) -> Option<(bool, bool)> {
    match option {
        "all" => Some((true, true)),
        "non_customized" => Some((false, true)),
        "none" => Some((false, false)),
        _ => None,
    }
}

/// `LocaleSettingsForm`.
#[derive(Debug, Clone)]
pub struct LocaleSettingsForm {
    /// The config services.
    pub env: ConfigFormEnv,
    /// `TranslationsStream::basePath()`.
    pub directory: String,
    /// The URL of `locale.check_translation`.
    pub check_url: String,
}

#[async_trait]
impl FormInterface for LocaleSettingsForm {
    fn form_id(&self) -> String {
        "locale_translate_settings".into()
    }

    async fn build_form(
        &self,
        mut form: PhpArray,
        _state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<PhpArray> {
        let options = |pairs: &[(&str, &str)]| {
            let mut a = PhpArray::new();
            for (k, label) in pairs {
                a.insert(*k, t(label, &[]));
            }
            Value::Array(a)
        };
        form.insert(
            "update_interval_days",
            el(&[
                ("#type", Value::str("radios")),
                ("#title", t("Check for updates", &[])),
                (
                    "#config_target",
                    Value::str("locale.settings:translation.update_interval_days"),
                ),
                (
                    "#options",
                    options(&[
                        ("0", "Never (manually)"),
                        ("7", "Weekly"),
                        ("30", "Monthly"),
                    ]),
                ),
                (
                    "#description",
                    t(
                        "Select how frequently you want to check for new interface translations for your currently installed modules and themes. <a href=\":url\">Check updates now</a>.",
                        &[(":url", Value::str(&self.check_url))],
                    ),
                ),
            ]),
        );
        let description = t(
            "Translation files are stored locally in the %path directory. You can change this directory with the locale_translation_path setting in settings.php.",
            &[("%path", Value::str(&self.directory))],
        );
        form.insert("#translation_directory", Value::str(&self.directory));
        form.insert(
            "use_source",
            el(&[
                ("#type", Value::str("radios")),
                ("#title", t("Translation source", &[])),
                (
                    "#config_target",
                    Value::str("locale.settings:translation.use_source"),
                ),
                (
                    "#options",
                    options(&[
                        ("local", "Local files only"),
                        (
                            "remote_and_local",
                            "Drupal translation server and local files",
                        ),
                    ]),
                ),
                (
                    "#description",
                    Value::str(&format!(
                        "{} {}",
                        php::to_str(&t(
                            "The source of translation files for automatic interface translation.",
                            &[]
                        )),
                        php::to_str(&description)
                    )),
                ),
            ]),
        );
        let settings = self.env.raw("locale.settings").await?;
        let flag = |key: &str| {
            settings
                .get("translation")
                .and_then(Value::as_array)
                .is_some_and(|t| php::truthy(t, key))
        };
        form.insert(
            "overwrite",
            el(&[
                ("#type", Value::str("radios")),
                ("#title", t("Import behavior", &[])),
                (
                    "#options",
                    options(&[
                        ("all", "Overwrite existing translations."),
                        (
                            "non_customized",
                            "Only overwrite imported translations, customized translations are kept.",
                        ),
                        ("none", "Don't overwrite existing translations."),
                    ]),
                ),
                (
                    "#description",
                    t(
                        "How to treat existing translations when automatically updating the interface translations.",
                        &[],
                    ),
                ),
                (
                    "#default_value",
                    Value::str(overwrite_option(
                        flag("overwrite_customized"),
                        flag("overwrite_not_customized"),
                    )),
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
        config_form::load_default_values(&self.env, form, &["locale.settings"]).await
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
        let old = form
            .get("use_source")
            .and_then(Value::as_array)
            .and_then(|e| e.get("#default_value"))
            .map(php::to_str)
            .unwrap_or_default();
        let new = state
            .get_value("use_source")
            .map(php::to_str)
            .unwrap_or_default();
        if old != new {
            rupal_keyvalue::DatabaseStorage::new(
                Arc::clone(&self.env.conn),
                "locale.translation_status",
            )
            .delete_all()
            .await
            .map_err(|e| rupal_form::FormError::Database(e.to_string()))?;
        }
        let option = state
            .get_value("overwrite")
            .map(php::to_str)
            .unwrap_or_default();
        if let Some((customized, not_customized)) = overwrite_config(&option) {
            config_form::set_and_save(
                &self.env,
                "locale.settings",
                &[
                    ("translation.overwrite_customized", Value::Bool(customized)),
                    (
                        "translation.overwrite_not_customized",
                        Value::Bool(not_customized),
                    ),
                ],
            )
            .await?;
        }
        config_form::submit(&self.env, form, state, ctx).await
    }
}

#[plugin(Controller, id = "Drupal\\locale\\Form\\LocaleSettingsForm", definition = ControllerDefinition {
    callable: Cow::Borrowed("\\Drupal\\locale\\Form\\LocaleSettingsForm"),
})]
#[derive(Debug)]
pub struct LocaleSettingsController;

impl CreatePlugin<Controller> for LocaleSettingsController {
    fn create(_args: CreateArgs<'_, Controller>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

impl HtmlController for LocaleSettingsController {
    fn main_content(&self, _ctx: &PageContext) -> Result<MainContent, PageError> {
        Err(PageError::NotImplemented(
            "LocaleSettingsForm needs the request".into(),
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
            // TranslationsStream::basePath(): the deprecated config path, else
            // the real path of `public://translations` (the URI when it does
            // not exist).
            let configured = env
                .raw("locale.settings")
                .await
                .ok()
                .and_then(|s| {
                    s.get("translation")
                        .and_then(Value::as_array)
                        .and_then(|t| t.get("path"))
                        .map(php::to_str)
                })
                .filter(|p| !p.is_empty());
            let directory = configured.unwrap_or_else(|| {
                std::fs::canonicalize(
                    request
                        .services
                        .settings
                        .public_files()
                        .join("translations"),
                )
                .map_or_else(
                    |_| "public://translations".to_owned(),
                    |p| p.to_string_lossy().into_owned(),
                )
            });
            let check_url =
                config_form::route_path(ctx, &request.services.routes, "locale.check_translation")?;
            let form = LocaleSettingsForm {
                env,
                directory,
                check_url,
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
    fn overwrite_radio_round_trips_like_php() {
        assert_eq!(overwrite_option(true, true), "all");
        assert_eq!(overwrite_option(false, true), "non_customized");
        assert_eq!(overwrite_option(true, false), "none");
        assert_eq!(overwrite_option(false, false), "none");
        for o in ["all", "non_customized", "none"] {
            let (c, n) = overwrite_config(o).unwrap();
            assert_eq!(overwrite_option(c, n), o);
        }
        assert_eq!(overwrite_config("x"), None);
    }
}
