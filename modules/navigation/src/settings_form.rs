//! `Drupal\navigation\Form\SettingsForm` (`navigation.settings`, form ID
//! `navigation_settings`) on `ConfigFormBase`: the logo provider and the custom logo path. A logo upload
//! (`files[logo_upload]` with the custom provider: the managed file save,
//! the image resize and the copy to the public files) answers 501.

use std::borrow::Cow;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use async_trait::async_trait;
use rupal_form::php::{self, t};
use rupal_form::{FormContext, FormError, FormInterface, FormState};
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

/// `StreamWrapperManager::getScheme()`: the part before `://`, if any.
fn scheme(uri: &str) -> Option<&str> {
    uri.split_once("://").map(|(s, _)| s)
}

/// `SettingsForm`.
#[derive(Debug, Clone)]
pub struct NavigationSettingsForm {
    /// The config services.
    pub env: ConfigFormEnv,
    /// The site root (PHP: the working directory, the Drupal root).
    pub site_root: PathBuf,
    /// `PublicStream::basePath()`.
    pub public_path: String,
    /// `getActiveTheme()->getPath()`.
    pub theme_path: String,
    /// `Environment::getUploadMaxSize()`.
    pub upload_max_size: u64,
    /// A file in `files[logo_upload]`.
    pub has_upload: bool,
}

impl NavigationSettingsForm {
    /// `is_file()` of a path relative to the site root or a `public://`
    /// URI.
    fn is_file(&self, path: &str) -> bool {
        match scheme(path) {
            Some("public") => {
                let target = path.split_once("://").map_or("", |(_, t)| t);
                self.site_root
                    .join(&self.public_path)
                    .join(target)
                    .is_file()
            }
            Some(_) => false,
            None => self.site_root.join(path).is_file(),
        }
    }

    /// `SettingsForm::validateLogoPath()`.
    fn validate_logo_path(&self, path: &str) -> Option<String> {
        // Absolute local file paths are invalid (`realpath($path) == $path`).
        let p = Path::new(path);
        if p.is_absolute() && p.canonicalize().is_ok_and(|c| c == p) {
            return None;
        }
        if self.is_file(path) {
            return Some(path.to_owned());
        }
        if scheme(path).is_none() {
            let public = format!("public://{path}");
            if self.is_file(&public) {
                return Some(public);
            }
        }
        None
    }
}

#[async_trait]
impl FormInterface for NavigationSettingsForm {
    fn form_id(&self) -> String {
        "navigation_settings".into()
    }

    async fn build_form(
        &self,
        mut form: PhpArray,
        _state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<PhpArray> {
        let config = self.env.raw("navigation.settings").await?;
        let logo = config
            .get("logo")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let max = logo
            .get("max")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let attached = php::arr_mut(&mut form, "#attached");
        php::push(
            attached,
            "library",
            Value::str(rupal_template::library_map::core::DRUPAL_STATES),
        );
        let mut options = PhpArray::new();
        options.insert("default", t("Default logo", &[]));
        options.insert("hide", t("Hide logo", &[]));
        options.insert("custom", t("Custom logo", &[]));
        let mut fieldset = el(&[
            ("#type", Value::str("fieldset")),
            ("#title", t("Logo options", &[])),
        ]);
        fieldset.insert(
            "logo_provider",
            Value::Array(el(&[
                ("#type", Value::str("radios")),
                ("#title", t("Choose logo handling", &[])),
                ("#title_display", Value::str("invisible")),
                ("#options", Value::Array(options)),
                (
                    "#config_target",
                    Value::str("navigation.settings:logo.provider"),
                ),
            ])),
        );
        let mut value = PhpArray::new();
        value.insert("value", Value::str("custom"));
        let mut condition = PhpArray::new();
        condition.insert(":input[name=\"logo_provider\"]", Value::Array(value));
        let mut states = PhpArray::new();
        states.insert("visible", Value::Array(condition));
        let mut custom = el(&[
            ("#type", Value::str("container")),
            ("#states", Value::Array(states)),
        ]);

        let original = logo.get("path").map(php::to_str).unwrap_or_default();
        let default = "logo.png";
        let friendly = (scheme(&original) == Some("public"))
            .then(|| original.split_once("://").map_or("", |(_, t)| t).to_owned());
        let default_path = friendly.clone().unwrap_or_else(|| original.clone());
        let local_file = match &friendly {
            Some(_) if !original.is_empty() && original != "0" => {
                original.replace("public:/", &self.public_path)
            }
            _ => format!("{}/{default}", self.theme_path),
        };
        let explicit = if scheme(&original).is_some() {
            original.clone()
        } else {
            format!("public://{default}")
        };
        let description = t(
            "Examples: <code>@implicit-public-file</code> (for a file in the public filesystem), <code>@explicit-file</code>, or <code>@local-file</code>.",
            &[
                (
                    "@implicit-public-file",
                    Value::str(friendly.as_deref().unwrap_or(default)),
                ),
                ("@explicit-file", Value::str(&explicit)),
                ("@local-file", Value::str(&local_file)),
            ],
        );
        let max_navigation = max
            .get("filesize")
            .map_or(0, |v| php::to_str(v).parse::<u64>().unwrap_or(0));
        let max_allowed = if max_navigation < self.upload_max_size {
            max_navigation
        } else {
            self.upload_max_size
        };
        let mut extension = PhpArray::new();
        extension.insert("extensions", Value::str("png jpg jpeg"));
        let mut limit = PhpArray::new();
        limit.insert(
            "fileLimit",
            Value::Int(i64::try_from(max_allowed).unwrap_or(i64::MAX)),
        );
        let mut validators = PhpArray::new();
        validators.insert("FileExtension", Value::Array(extension));
        validators.insert("FileSizeLimit", Value::Array(limit));
        custom.insert(
            "logo_path",
            Value::Array(el(&[
                ("#type", Value::str("textfield")),
                ("#title", t("Path to custom logo", &[])),
                ("#default_value", Value::str(&default_path)),
                ("#description", description),
                (
                    "#config_target",
                    Value::str("navigation.settings:logo.path"),
                ),
            ])),
        );
        // renderInIsolation() of `file_upload_help`
        // (FileThemeHooks::preprocessFileUploadHelp(), the template joins the
        // descriptions with `<br />`).
        let help = [
            php::to_str(&t(
                "If you don't have direct file access to the server, use this field to upload your logo. Recommended image dimension %width x %height pixels.",
                &[
                    ("%width", max.get("width").cloned().unwrap_or(Value::Null)),
                    ("%height", max.get("height").cloned().unwrap_or(Value::Null)),
                ],
            )),
            php::format(
                &rupal_string_translation::format_plural(
                    1.0,
                    "@count file only.",
                    "Maximum @count files.",
                    "",
                    None,
                ),
                &[("@count", Value::Int(1))],
            ),
            php::to_str(&t(
                "@size limit.",
                &[(
                    "@size",
                    Value::str(&rupal_file::upload::format_size(max_allowed as f64)),
                )],
            )),
            php::to_str(&t(
                "Allowed types: @extensions.",
                &[("@extensions", Value::str("png jpg jpeg"))],
            )),
        ];
        let help = format!("{}\n", help.join("<br />"));
        custom.insert(
            "logo_upload",
            Value::Array(el(&[
                ("#type", Value::str("file")),
                ("#title", t("Upload logo image", &[])),
                ("#description", rupal_render::markup::markup_value(&help)),
                ("#upload_validators", Value::Array(validators)),
            ])),
        );
        fieldset.insert("custom", Value::Array(custom));
        form.insert("logo", Value::Array(fieldset));
        config_form::build(&mut form);
        Ok(form)
    }

    async fn after_alter(
        &self,
        form: &mut PhpArray,
        _state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        config_form::load_default_values(&self.env, form, &["navigation.settings"]).await
    }

    async fn validate_form(
        &self,
        form: &mut PhpArray,
        state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        let path = state
            .get_value("logo_path")
            .map(php::to_str)
            .unwrap_or_default();
        if !path.is_empty() && path != "0" && self.validate_logo_path(&path).is_none() {
            state.set_error_by_name("logo_path", t("The custom logo path is invalid.", &[]))?;
        }
        let provider = state
            .get_value("logo_provider")
            .map(php::to_str)
            .unwrap_or_default();
        if provider != "custom" {
            state.set_value("logo_upload", Value::str(""));
            state.set_value("logo_path", Value::str(""));
        } else {
            if self.has_upload {
                return Err(FormError::NotImplemented(
                    "navigation SettingsForm: logo upload".into(),
                ));
            }
            if state.is_value_empty("logo_path") {
                state.set_error_by_name(
                    "logo_path",
                    Value::str("An image file is required with the current logo handling option."),
                )?;
            }
        }
        config_form::validate(&self.env, form, state).await
    }

    async fn submit_form(
        &self,
        form: &mut PhpArray,
        state: &mut FormState,
        ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        let path = state
            .get_value("logo_path")
            .map(php::to_str)
            .unwrap_or_default();
        if !path.is_empty() && path != "0" {
            let valid = self
                .validate_logo_path(&path)
                .map_or(Value::Null, |p| Value::str(&p));
            state.set_value("logo_path", valid);
        }
        config_form::submit(&self.env, form, state, ctx).await
    }
}

/// The controller of `SettingsForm` (`_form` of `navigation.settings`).
#[plugin(
    Controller,
    id = "Drupal\\navigation\\Form\\SettingsForm",
    definition = ControllerDefinition {
        callable: Cow::Borrowed("Drupal\\navigation\\Form\\SettingsForm")
    }
)]
#[derive(Debug)]
pub struct NavigationSettingsController;

impl CreatePlugin<Controller> for NavigationSettingsController {
    fn create(_args: CreateArgs<'_, Controller>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

impl HtmlController for NavigationSettingsController {
    fn main_content(&self, _ctx: &PageContext) -> Result<MainContent, PageError> {
        Err(PageError::NotImplemented(
            "navigation SettingsForm needs the request".into(),
        ))
    }

    fn handle<'a>(
        &'a self,
        ctx: &'a PageContext,
        request: &'a Arc<ControllerRequest>,
    ) -> ControllerFuture<'a> {
        Box::pin(async move {
            let settings = &request.services.settings;
            let public_path = settings.file_public_path.as_ref().map_or_else(
                || "sites/default/files".to_owned(),
                |p| p.display().to_string(),
            );
            let form = NavigationSettingsForm {
                env: ConfigFormEnv::for_request(ctx, request).await?,
                site_root: ctx.site_root.clone(),
                public_path,
                theme_path: ctx.theme_path.clone(),
                upload_max_size: settings.upload_limits.upload_max_size(),
                has_upload: request.files.get(&["files", "logo_upload"]).is_some(),
            };
            let mut fctx = rupal_page::form::form_context(ctx, request);
            fctx.services = Arc::new(form.env.clone());
            rupal_page::form::run_form(&form, fctx).await
        })
    }
}
