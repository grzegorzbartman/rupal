//! More settings forms of system on `ConfigFormBase`:
//!
//! - `CronForm` (`system.cron_settings`; "Run cron" runs
//!   `rupal_cron::Cron::run()`);
//! - `ImageToolkitForm` (`system.image_toolkit_settings`, the `gd` toolkit
//!   only);
//! - `FileSystemForm` (`system.file_system_settings`).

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
use rupal_php_compat::{ArrayKey, PhpArray, Value};
use rupal_plugin::{CreateArgs, CreatePlugin, PluginError, plugin};

use crate::config_forms::{config_form_controller, el, env, form_error};

rupal_form::declare_form_alter! {
    /// `hook_form_system_cron_settings_alter()` (automated_cron's interval).
    pub struct FormSystemCronSettingsAlter: "form_system_cron_settings_alter";
}

rupal_form::declare_form_alter! {
    /// `hook_form_system_file_system_settings_alter()` (file's filename
    /// sanitization settings). The form object is [`FileSystemForm`].
    pub struct FormSystemFileSystemSettingsAlter: "form_system_file_system_settings_alter";
}

/// The state value `key` (PHP or Rupal format).
async fn php_state(
    conn: &rupal_database::Connection,
    key: &str,
) -> rupal_form::Result<Option<Value>> {
    rupal_update::bookkeeping::PhpKeyValue::new(conn, "state")
        .get(key)
        .await
        .map_err(|e| form_error(&e))
}

fn markup(s: &str) -> Value {
    Value::Array(el(&[("#markup", rupal_render::markup::markup_value(s))]))
}

/// `CronForm`.
#[derive(Debug, Clone)]
pub struct CronForm {
    /// The config services.
    pub env: ConfigFormEnv,
    /// `REQUEST_TIME` (`datetime.time`).
    pub request_time: i64,
    /// The default time zone (`system.date:timezone.default`).
    pub timezone: String,
    /// The absolute URL of `system.cron` without the key (`http://host/cron/`).
    pub cron_base: String,
    /// Whether `automated_cron` is installed.
    pub automated_cron: bool,
    /// The cron services of the request (`::runCron`).
    pub cron: rupal_cron::CronContext,
}

#[async_trait]
impl FormInterface for CronForm {
    fn form_id(&self) -> String {
        "system_cron_settings".into()
    }

    async fn build_form(
        &self,
        mut form: PhpArray,
        _state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<PhpArray> {
        let text = |v: Value| php::to_str(&v);
        form.insert(
            "description",
            markup(&format!(
                "<p>{}</p>",
                text(t(
                    "Cron takes care of running periodic tasks like checking for updates and indexing content for search.",
                    &[]
                ))
            )),
        );
        let mut run = PhpArray::new();
        run.insert("#type", Value::str("submit"));
        run.insert("#value", t("Run cron", &[]));
        run.insert("#submit", php::list(&["::runCron"]));
        form.insert("run", Value::Array(run));
        let last = php_state(&self.env.conn, "system.cron_last")
            .await?
            .map(|v| php::to_str(&v))
            .and_then(|s| s.parse::<i64>().ok())
            .filter(|t| *t != 0);
        let status = match last {
            Some(time_ago) => {
                let diff = rupal_token::date::format_diff_in(
                    &self.timezone,
                    time_ago,
                    self.request_time,
                    2,
                )
                .unwrap_or_else(|| "0 seconds".into());
                format!(
                    "<p>{}</p>",
                    text(t("Last run: %time ago.", &[("%time", Value::str(&diff))]))
                )
            }
            None => format!("<p>{}</p>", text(t("Last run: never", &[]))),
        };
        form.insert("status", markup(&status));
        let key = php_state(&self.env.conn, "system.cron_key")
            .await?
            .map(|v| php::to_str(&v))
            .unwrap_or_default();
        let cron_url = format!(
            "{}{}",
            self.cron_base,
            rupal_component::url_helper::encode_path(&key)
        );
        form.insert(
            "cron_url",
            markup(&format!(
                "<p>{}</p>",
                text(t(
                    "To run cron from outside the site, go to <a href=\":cron\" class=\"system-cron-settings__link\">@cron</a>",
                    &[(":cron", Value::str(&cron_url)), ("@cron", Value::str(&cron_url))],
                ))
            )),
        );
        if !self.automated_cron {
            form.insert(
                "automated_cron",
                Value::Array(el(&[(
                    "#markup",
                    t(
                        "Install the <em>Automated Cron</em> module to allow cron execution at the end of a server response.",
                        &[],
                    ),
                )])),
            );
        }
        let mut cron = el(&[
            ("#title", t("Cron settings", &[])),
            ("#type", Value::str("details")),
            ("#open", Value::Bool(true)),
        ]);
        cron.insert(
            "logging",
            Value::Array(el(&[
                ("#type", Value::str("checkbox")),
                ("#title", t("Detailed cron logging", &[])),
                ("#config_target", Value::str("system.cron:logging")),
                (
                    "#description",
                    t(
                        "Run times of individual cron jobs will be written to watchdog",
                        &[],
                    ),
                ),
            ])),
        );
        form.insert("cron", Value::Array(cron));
        config_form::build(&mut form);
        Ok(form)
    }

    async fn after_alter(
        &self,
        form: &mut PhpArray,
        _state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        config_form::load_default_values(&self.env, form, &["system.cron"]).await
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
            // CronForm::runCron().
            "runCron" => {
                let ran = rupal_cron::Cron::run(&self.cron)
                    .await
                    .map_err(|e| rupal_form::FormError::Database(format!("cron: {e}")))?;
                if ran {
                    ctx.messenger
                        .add_message(t("Cron ran successfully.", &[]), "status");
                } else {
                    ctx.messenger
                        .add_message(t("Cron run failed.", &[]), "error");
                }
                Ok(())
            }
            other => Err(rupal_form::FormError::UnknownCallback(format!("::{other}"))),
        }
    }
}

/// `ImageToolkitForm` with the one toolkit of core (`gd`,
/// `GDToolkit::buildConfigurationForm()`).
#[derive(Debug, Clone)]
pub struct ImageToolkitForm {
    /// The config services.
    pub env: ConfigFormEnv,
}

#[async_trait]
impl FormInterface for ImageToolkitForm {
    fn form_id(&self) -> String {
        "system_image_toolkit_settings".into()
    }

    async fn build_form(
        &self,
        mut form: PhpArray,
        _state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<PhpArray> {
        let title = t("GD2 image manipulation toolkit", &[]);
        let mut options = PhpArray::new();
        options.insert("gd", title.clone());
        form.insert(
            "image_toolkit",
            Value::Array(el(&[
                ("#type", Value::str("radios")),
                ("#title", t("Select an image processing toolkit", &[])),
                ("#config_target", Value::str("system.image:toolkit")),
                ("#options", Value::Array(options)),
            ])),
        );
        let mut value = PhpArray::new();
        value.insert("value", Value::str("gd"));
        let mut radio = PhpArray::new();
        radio.insert(":radio[name=\"image_toolkit\"]", Value::Array(value));
        let mut states = PhpArray::new();
        states.insert("visible", Value::Array(radio));
        let gd_config = self.env.raw("system.image.gd").await?;
        let mut gd = el(&[
            ("#type", Value::str("details")),
            (
                "#title",
                t("@toolkit settings", &[("@toolkit", title.clone())]),
            ),
            ("#open", Value::Bool(true)),
            ("#tree", Value::Bool(true)),
            ("#states", Value::Array(states)),
        ]);
        gd.insert(
            "image_jpeg_quality",
            Value::Array(el(&[
                ("#type", Value::str("number")),
                ("#title", t("JPEG quality", &[])),
                (
                    "#description",
                    t(
                        "Define the image quality for JPEG manipulations. Ranges from 0 to 100. Higher values mean better image quality but bigger files.",
                        &[],
                    ),
                ),
                ("#min", Value::Int(0)),
                ("#max", Value::Int(100)),
                (
                    "#default_value",
                    gd_config.get("jpeg_quality").cloned().unwrap_or(Value::Null),
                ),
                ("#field_suffix", t("%", &[])),
            ])),
        );
        php::arr_mut(&mut form, "image_toolkit_settings").insert("gd", Value::Array(gd));
        config_form::build(&mut form);
        Ok(form)
    }

    async fn after_alter(
        &self,
        form: &mut PhpArray,
        _state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        config_form::load_default_values(&self.env, form, &["system.image"]).await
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
        // GDToolkit::submitConfigurationForm(), then parent::submitForm().
        let quality = state
            .get_value_at(&[ArrayKey::from("gd"), ArrayKey::from("image_jpeg_quality")])
            .cloned()
            .unwrap_or(Value::Null);
        config_form::set_and_save(&self.env, "system.image.gd", &[("jpeg_quality", quality)])
            .await?;
        config_form::submit(&self.env, form, state, ctx).await
    }
}

/// `FileSystemForm`.
#[derive(Debug, Clone)]
pub struct FileSystemForm {
    /// The config services.
    pub env: ConfigFormEnv,
    /// `PublicStream::basePath()`.
    pub public_path: String,
    /// `PublicStream::baseUrl()`.
    pub public_base_url: String,
    /// `AssetsStream::basePath()`.
    pub assets_path: String,
    /// `PrivateStream::basePath()` (empty: not set).
    pub private_path: String,
    /// `FileSystem::getTempDirectory()`.
    pub temp_path: String,
    /// `file.settings` with overrides (file's alter reads it).
    pub file_settings: PhpArray,
}

fn item(title: &str, markup: Value, description: &str) -> Value {
    Value::Array(el(&[
        ("#type", Value::str("item")),
        ("#title", t(title, &[])),
        ("#markup", markup),
        ("#description", t(description, &[])),
    ]))
}

#[async_trait]
impl FormInterface for FileSystemForm {
    fn form_id(&self) -> String {
        "system_file_system_settings".into()
    }

    fn as_any(&self) -> Option<&dyn std::any::Any> {
        Some(self)
    }

    async fn build_form(
        &self,
        mut form: PhpArray,
        _state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<PhpArray> {
        form.insert(
            "file_public_path",
            item(
                "Public file system path",
                Value::str(&self.public_path),
                "A local file system path where public files will be stored. This directory must exist and be writable by Drupal. This directory must be relative to the Drupal installation directory and be accessible over the web. This must be changed in settings.php",
            ),
        );
        form.insert(
            "file_public_base_url",
            item(
                "Public file base URL",
                Value::str(&self.public_base_url),
                "The base URL that will be used for public file URLs. This can be changed in settings.php",
            ),
        );
        form.insert(
            "file_assets_path",
            item(
                "Optimized assets file system path",
                Value::str(&self.assets_path),
                "A local file system path where optimized assets files will be stored. This directory must exist and be writable by Drupal. This directory must be relative to the Drupal installation directory and be accessible over the web. This must be changed in settings.php",
            ),
        );
        let private = if self.private_path.is_empty() {
            t("Not set", &[])
        } else {
            Value::str(&self.private_path)
        };
        form.insert(
            "file_private_path",
            item(
                "Private file system path",
                private,
                "An existing local file system path for storing private files. It should be writable by Drupal and not accessible over the web. This must be changed in settings.php",
            ),
        );
        form.insert(
            "file_temporary_path",
            item(
                "Temporary directory",
                Value::str(&self.temp_path),
                "A local file system path where temporary files will be stored. This directory should not be accessible over the web. This must be changed in settings.php.",
            ),
        );
        // StreamWrapperManager::getDescriptions(WRITE_VISIBLE).
        let mut options = PhpArray::new();
        options.insert(
            "public",
            t("Public local files served by the webserver.", &[]),
        );
        if !self.private_path.is_empty() {
            options.insert("private", t("Private local files served by Drupal.", &[]));
        }
        form.insert(
            "file_default_scheme",
            Value::Array(el(&[
                ("#type", Value::str("radios")),
                ("#title", t("Default download method", &[])),
                ("#config_target", Value::str("system.file:default_scheme")),
                ("#options", Value::Array(options)),
                (
                    "#description",
                    t(
                        "This setting is used as the preferred download method. The use of public files is more efficient, but does not provide any access control.",
                        &[],
                    ),
                ),
            ])),
        );
        let mut period = PhpArray::new();
        for interval in [0_i64, 21600, 43200, 86400, 604_800, 2_419_200, 7_776_000] {
            period.insert(
                interval,
                Value::str(&rupal_token::date::format_interval(interval, 2)),
            );
        }
        period.insert(0, t("Never", &[]));
        form.insert(
            "temporary_maximum_age",
            Value::Array(el(&[
                ("#type", Value::str("select")),
                ("#title", t("Delete temporary files after", &[])),
                (
                    "#config_target",
                    Value::str("system.file:temporary_maximum_age"),
                ),
                ("#options", Value::Array(period)),
                (
                    "#description",
                    t(
                        "Temporary files are not referenced, but are in the file system and therefore may show up in administrative lists. <strong>Warning:</strong> If enabled, temporary files will be permanently deleted and may not be recoverable.",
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

fn cron_form(ctx: &PageContext, request: &ControllerRequest, env: ConfigFormEnv) -> CronForm {
    let host = rupal_page::form::http_host(ctx);
    CronForm {
        env,
        request_time: request.services.time.request_time(),
        timezone: ctx
            .config
            .string("system.date", &["timezone", "default"])
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "UTC".into()),
        cron_base: format!("http://{host}/cron/"),
        automated_cron: ctx.module_exists("automated_cron"),
        cron: crate::cron::cron_context(ctx, request),
    }
}

async fn file_system_form(
    ctx: &PageContext,
    request: &ControllerRequest,
    env: ConfigFormEnv,
) -> Result<FileSystemForm, PageError> {
    let settings = &request.services.settings;
    let host = rupal_page::form::http_host(ctx);
    let wrappers =
        rupal_file::stream_wrapper::StreamWrapperManager::from_settings(settings, &ctx.site_root);
    let url_ctx = rupal_file::stream_wrapper::UrlContext::new(&format!("http://{host}"));
    let public_path = settings.public_files().to_string_lossy().into_owned();
    Ok(FileSystemForm {
        public_base_url: wrappers.public_base_url(&url_ctx),
        assets_path: settings
            .file_assets_path
            .as_ref()
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_else(|| public_path.clone()),
        private_path: settings
            .file_private_path
            .as_ref()
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_default(),
        temp_path: rupal_file::stream_wrapper::temp_directory(settings),
        // `configFactory->get('file.settings')` (no override in core).
        file_settings: env
            .raw("file.settings")
            .await
            .map_err(|e| PageError::Setup(e.to_string()))?,
        env,
        public_path,
    })
}

config_form_controller!(
    CronController,
    "Drupal\\system\\Form\\CronForm",
    |ctx, request| cron_form(ctx, request, env(ctx, request).await?)
);

config_form_controller!(
    ImageToolkitController,
    "Drupal\\system\\Form\\ImageToolkitForm",
    |ctx, request| ImageToolkitForm {
        env: env(ctx, request).await?
    }
);

config_form_controller!(
    FileSystemController,
    "Drupal\\system\\Form\\FileSystemForm",
    |ctx, request| file_system_form(ctx, request, env(ctx, request).await?).await?
);
