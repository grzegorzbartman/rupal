//! The theme settings: `ThemeSettingsForm` (`system.theme_settings`,
//! `/admin/appearance/settings`) and,
//! the settings of one theme (`system.theme_settings_theme`): the page
//! element toggles of the theme's `features`, the logo and the favicon of
//! `system.theme.global` or `<theme>.settings`, saved like
//! `theme_settings_convert_to_config()` (a theme's config in the order of
//! the `theme_settings` schema).
//!
//! The logo and favicon uploads: with the file module the
//! form has the upload fields, the file module's handler
//! [`THEME_SETTINGS_UPLOADS`] saves an upload as a temporary managed file
//! (`rupal_module_file::theme_settings`), and the submit copies it to the
//! default scheme (`FileSystem::copy()`, `FileExists::Rename`) and uses it.
//!
//! Not ported: the theme-specific settings of `default_admin`, `claro` and
//! `olivero` (their `form_system_theme_settings_alter`: 501) and the MIME
//! type guess of a custom favicon beyond the file extension.

use std::sync::Arc;

use async_trait::async_trait;
use rupal_form::php::t;
use rupal_form::{FormContext, FormInterface, FormState};
use rupal_page::admin_list::{self, arr, text};
use rupal_page::controller::{ControllerRequest, ControllerResponse};
use rupal_page::{PageContext, PageError};
use rupal_php_compat::{PhpArray, Value};

const CONFIG: &str = "system.theme.global";

/// The name of the file module's validate handler that saves the logo and
/// favicon uploads (`ManagedFileElementHelper::saveFileUploads()`).
pub const THEME_SETTINGS_UPLOADS: &str = "Drupal\\system\\Form\\ThemeSettingsForm:fileUploads";

/// The key of `FormState::temporary` that holds the URIs of the temporary
/// files the upload handler saved in this request.
///
/// PHP puts the `File` entity into the form value `<kind>_upload`, which a
/// posted string cannot imitate (`$values['logo_upload']->getFileUri()`).
/// A form value here is a string that the browser can post itself
/// (`logo_upload=private://...` or a server path), and the submit would
/// copy that file into the public files: security review 2026-12
/// follow-up, S-11. Only the handler writes this key; users cannot.
const UPLOADED: &str = "theme_settings_uploaded";

/// Records the temporary file that the upload handler saved for `kind`
/// (`logo` or `favicon`).
pub fn set_uploaded(state: &mut FormState, kind: &str, uri: &str) {
    let uploaded = match state.temporary.get_mut(UPLOADED) {
        Some(Value::Array(a)) => a,
        _ => {
            state
                .temporary
                .insert(UPLOADED, Value::Array(PhpArray::new()));
            match state.temporary.get_mut(UPLOADED) {
                Some(Value::Array(a)) => a,
                _ => return,
            }
        }
    };
    uploaded.insert(kind, Value::str(uri));
}

/// The temporary file of `kind` that the upload handler saved in this
/// request: a `temporary://` URI, never a posted value.
fn uploaded_uri(state: &FormState, kind: &str) -> Option<String> {
    let uri = state
        .temporary
        .get(UPLOADED)
        .and_then(Value::as_array)?
        .get(kind)
        .map(rupal_form::php::to_str)?;
    uri.starts_with("temporary://").then_some(uri)
}

/// The services of the theme settings form's upload handler
/// (`FormContext::services`).
#[derive(Debug, Clone)]
pub struct ThemeSettingsEnv {
    /// The request (its uploaded files and services).
    pub request: Arc<ControllerRequest>,
    /// The site's root (stream wrappers of the site's files).
    pub app_root: std::path::PathBuf,
    /// `file.settings` and `system.file` sanitization.
    pub sanitize: rupal_file::upload::SanitizeConfig,
}

/// `ThemeSettingsForm` for the global settings.
#[derive(Debug, Clone)]
pub struct ThemeSettingsForm {
    /// `system.theme.global`.
    pub settings: PhpArray,
    /// The user entity has `user_picture`.
    pub user_picture: bool,
    /// The comment module is enabled.
    pub comment: bool,
    /// The request (stream wrappers for the custom paths).
    pub request: Arc<ControllerRequest>,
    /// The theme of `system.theme_settings_theme` (`None`: the global
    /// settings).
    pub theme: Option<String>,
    /// The theme's `features` (info file; the default list).
    pub features: Vec<String>,
    /// The file module is installed (the upload fields).
    pub file_module: bool,
    /// The site's root (stream wrappers of the site's files).
    pub app_root: std::path::PathBuf,
}

/// `ThemeExtensionList::$defaults['features']`.
pub const DEFAULT_FEATURES: [&str; 5] = [
    "favicon",
    "logo",
    "node_user_picture",
    "comment_user_picture",
    "comment_user_verification",
];

/// The declared Drupal themes whose `form_system_theme_settings_alter`
/// adds settings that Rupal does not port.
const THEMES_WITH_SETTINGS: [&str; 3] = ["default_admin", "claro", "olivero"];

impl ThemeSettingsForm {
    /// `$config_key`.
    fn config_key(&self) -> String {
        match &self.theme {
            Some(theme) => format!("{theme}.settings"),
            None => CONFIG.to_owned(),
        }
    }

    fn has_feature(&self, name: &str) -> bool {
        self.theme.is_none() || self.features.iter().any(|f| f == name)
    }
}

/// The keys of a theme settings config in the order of the `theme_settings`
/// schema (`Config::save()` sorts untrusted data by it).
fn sort_theme_settings(data: &PhpArray) -> PhpArray {
    let order: [(&str, &[&str]); 3] = [
        ("favicon", &["mimetype", "path", "url", "use_default"]),
        (
            "features",
            &[
                "comment_user_picture",
                "comment_user_verification",
                "favicon",
                "logo",
                "name",
                "node_user_picture",
                "slogan",
            ],
        ),
        ("logo", &["path", "url", "use_default"]),
    ];
    let mut out = PhpArray::new();
    for k in ["_core", "langcode"] {
        if let Some(v) = data.get(k) {
            out.insert(k, v.clone());
        }
    }
    for (key, inner) in order {
        if let Some(Value::Array(a)) = data.get(key) {
            let mut sorted = PhpArray::new();
            for k in inner {
                if let Some(v) = a.get(*k) {
                    sorted.insert(*k, v.clone());
                }
            }
            for (k, v) in a.iter() {
                if !sorted.contains_key(k.clone()) {
                    sorted.insert(k.clone(), v.clone());
                }
            }
            out.insert(key, Value::Array(sorted));
        }
    }
    for (k, v) in data.iter() {
        if !out.contains_key(k.clone()) {
            out.insert(k.clone(), v.clone());
        }
    }
    out
}

fn setting(settings: &PhpArray, path: &[&str]) -> Value {
    let mut v = Value::Array(settings.clone());
    for k in path {
        v = v
            .as_array()
            .and_then(|a| a.get(*k))
            .cloned()
            .unwrap_or(Value::Null);
    }
    v
}

/// The MIME type of a favicon by its extension (`MimeTypeGuesser`).
#[must_use]
pub fn favicon_mimetype(path: &str) -> &'static str {
    match path.rsplit('.').next().map(str::to_lowercase).as_deref() {
        Some("ico") => "image/vnd.microsoft.icon",
        Some("png") => "image/png",
        Some("gif") => "image/gif",
        Some("jpg" | "jpeg") => "image/jpeg",
        Some("apng") => "image/apng",
        Some("svg") => "image/svg+xml",
        Some("webp") => "image/webp",
        _ => "application/octet-stream",
    }
}

impl ThemeSettingsForm {
    /// `ThemeSettingsForm::validatePath()`: a stream wrapper URI or a path
    /// below the public files directory of an existing file.
    /// `FileSystem::copy($uri, $default_scheme . '://')`.
    async fn copy_upload(&self, uri: &str) -> Result<String, String> {
        let settings = &self.request.services.settings;
        let scheme = admin_list::config_object(&self.request.services.conn, "system.file")
            .await
            .map_err(|e| e.to_string())?
            .and_then(|c| c.get("default_scheme").map(rupal_form::php::to_str))
            .unwrap_or_else(|| "public".into());
        let wrappers = Arc::new(
            rupal_file::stream_wrapper::StreamWrapperManager::from_settings(
                settings,
                self.app_root.clone(),
            ),
        );
        let fs = rupal_file::file_system::FileSystem::new(wrappers, settings);
        fs.copy(
            uri,
            &format!("{scheme}://"),
            rupal_file::file_system::FileExists::Rename,
        )
        .map_err(|e| e.to_string())
    }

    fn validate_path(&self, path: &str) -> Option<String> {
        let wrappers = rupal_file::stream_wrapper::StreamWrapperManager::from_settings(
            &self.request.services.settings,
            self.app_root.clone(),
        );
        // Absolute local file paths are invalid.
        if path.starts_with('/') {
            return None;
        }
        let uri = if path.contains("://") {
            path.to_owned()
        } else {
            format!("public://{path}")
        };
        wrappers.realpath(&uri).filter(|p| p.is_file()).map(|_| uri)
    }
}

#[async_trait]
impl FormInterface for ThemeSettingsForm {
    fn form_id(&self) -> String {
        "system_theme_settings".into()
    }

    async fn build_form(
        &self,
        mut form: PhpArray,
        _state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<PhpArray> {
        let s = &self.settings;
        form.insert(
            "var",
            Value::Array(arr(&[
                ("#type", Value::str("hidden")),
                (
                    "#value",
                    Value::str(&match &self.theme {
                        Some(theme) => format!("theme_{theme}_settings"),
                        None => "theme_settings".to_owned(),
                    }),
                ),
            ])),
        );
        form.insert(
            "config_key",
            Value::Array(arr(&[
                ("#type", Value::str("hidden")),
                ("#value", Value::str(&self.config_key())),
            ])),
        );
        let mut toggles = arr(&[
            ("#type", Value::str("details")),
            ("#title", t("Page element display", &[])),
            ("#open", Value::Bool(true)),
        ]);
        for (name, title) in [
            ("node_user_picture", "User pictures in posts"),
            ("comment_user_picture", "User pictures in comments"),
            (
                "comment_user_verification",
                "User verification status in comments",
            ),
            ("favicon", "Shortcut icon"),
        ] {
            if !self.has_feature(name) {
                continue;
            }
            let disabled = match name {
                "node_user_picture" => !self.user_picture,
                "comment_user_picture" => !self.user_picture || !self.comment,
                "comment_user_verification" => !self.comment,
                _ => false,
            };
            let mut el = arr(&[
                ("#type", Value::str("checkbox")),
                ("#title", t(title, &[])),
                ("#default_value", setting(s, &["features", name])),
            ]);
            if disabled {
                el.insert("#disabled", Value::Bool(true));
            }
            toggles.insert(format!("toggle_{name}").as_str(), Value::Array(el));
        }
        // No element: hidden, but kept for alters.
        if !toggles
            .iter()
            .any(|(k, _)| !rupal_form::php::key_str(k).starts_with('#'))
        {
            toggles.insert("#access", Value::Bool(false));
        }
        form.insert("theme_settings", Value::Array(toggles));
        for (kind, title, use_title, path_title, description) in [
            (
                "logo",
                "Logo image",
                "Use the logo supplied by the theme",
                "Path to custom logo",
                None,
            ),
            (
                "favicon",
                "Favicon",
                "Use the favicon supplied by the theme",
                "Path to custom icon",
                Some(
                    "Your shortcut icon, or favicon, is displayed in the address bar and bookmarks of most browsers.",
                ),
            ),
        ] {
            if !self.has_feature(kind) {
                continue;
            }
            let mut details = arr(&[
                ("#type", Value::str("details")),
                ("#title", t(title, &[])),
                ("#open", Value::Bool(true)),
            ]);
            if let Some(d) = description {
                details.insert("#description", t(d, &[]));
                details.insert(
                    "#states",
                    Value::Array(arr(&[(
                        "invisible",
                        Value::Array(arr(&[(
                            "input[name=\"toggle_favicon\"]",
                            Value::Array(arr(&[("checked", Value::Bool(false))])),
                        )])),
                    )])),
                );
            }
            details.insert(
                format!("default_{kind}").as_str(),
                Value::Array(arr(&[
                    ("#type", Value::str("checkbox")),
                    ("#title", t(use_title, &[])),
                    ("#default_value", setting(s, &[kind, "use_default"])),
                    ("#tree", Value::Bool(false)),
                ])),
            );
            let mut settings = arr(&[
                ("#type", Value::str("container")),
                (
                    "#states",
                    Value::Array(arr(&[(
                        "invisible",
                        Value::Array(arr(&[(
                            &format!("input[name=\"default_{kind}\"]") as &str,
                            Value::Array(arr(&[("checked", Value::Bool(true))])),
                        )])),
                    )])),
                ),
            ]);
            settings.insert(
                format!("{kind}_path").as_str(),
                Value::Array(arr(&[
                    ("#type", Value::str("textfield")),
                    ("#title", t(path_title, &[])),
                    ("#default_value", setting(s, &[kind, "path"])),
                ])),
            );
            if self.file_module {
                let (upload_title, upload_description, extensions) = if kind == "logo" {
                    (
                        t("Upload logo image", &[]),
                        t(
                            "If you don't have direct file access to the server, use this field to upload your logo.",
                            &[],
                        ),
                        "png gif jpg jpeg apng svg",
                    )
                } else {
                    (
                        t("Upload favicon image", &[]),
                        t(
                            "If you don't have direct file access to the server, use this field to upload your shortcut icon.",
                            &[],
                        ),
                        "ico png gif jpg jpeg apng svg webp",
                    )
                };
                let mut validators = PhpArray::new();
                validators.insert(
                    "FileExtension",
                    Value::Array(arr(&[("extensions", Value::str(extensions))])),
                );
                settings.insert(
                    format!("{kind}_upload").as_str(),
                    Value::Array(arr(&[
                        ("#type", Value::str("file")),
                        ("#title", upload_title),
                        ("#description", upload_description),
                        ("#upload_validators", Value::Array(validators)),
                    ])),
                );
            }
            details.insert("settings", Value::Array(settings));
            form.insert(kind, Value::Array(details));
        }
        let mut actions = arr(&[("#type", Value::str("actions"))]);
        actions.insert(
            "submit",
            Value::Array(arr(&[
                ("#type", Value::str("submit")),
                ("#value", t("Save configuration", &[])),
                ("#button_type", Value::str("primary")),
            ])),
        );
        form.insert("actions", Value::Array(actions));
        form.insert("#theme", Value::str("system_config_form"));
        if let Some(theme) = &self.theme {
            // The route's title callback `theme_handler:getName`.
            let label = rupal_extension::find(theme)
                .map(|e| e.label().to_owned())
                .or_else(|| rupal_template::theme(theme).map(|t| t.label.to_owned()))
                .unwrap_or_else(|| theme.clone());
            form.insert("#title", Value::str(&label));
        }
        if self.file_module {
            // validateForm(): the uploads first (the builder adds
            // `::validateForm` after them).
            let mut validate = PhpArray::new();
            validate.push(Value::str(THEME_SETTINGS_UPLOADS));
            form.insert("#validate", Value::Array(validate));
        }
        Ok(form)
    }

    async fn validate_form(
        &self,
        _form: &mut PhpArray,
        state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        for (kind, message) in [
            ("logo", "The custom logo path is invalid."),
            ("favicon", "The custom favicon path is invalid."),
        ] {
            if admin_list::truthy(state.get_value(&format!("default_{kind}"))) {
                continue;
            }
            let path = text(state.get_value(&format!("{kind}_path")));
            if !path.is_empty() && self.validate_path(&path).is_none() {
                state.set_error_by_name(&format!("{kind}_path"), t(message, &[]))?;
            }
        }
        Ok(())
    }

    async fn submit_form(
        &self,
        _form: &mut PhpArray,
        state: &mut FormState,
        ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        let err = |e: rupal_config::ConfigError| rupal_form::FormError::Database(e.to_string());
        let storage = rupal_config::DatabaseStorage::cached(&self.request.services.conn);
        let factory = rupal_config::ConfigFactory::new(&storage);
        let mut c = factory
            .get_editable(&self.config_key())
            .await
            .map_err(err)?;
        let flag = |v: Option<&Value>| Value::Bool(admin_list::truthy(v));
        // The uploads: copied from temporary:// to the default scheme
        // (copy() errors are ignored like PHP's FileException).
        let mut uploaded: Vec<(&str, String)> = Vec::new();
        for kind in ["logo", "favicon"] {
            let Some(tmp) = uploaded_uri(state, kind) else {
                continue;
            };
            if let Ok(uri) = self.copy_upload(&tmp).await {
                uploaded.push((kind, uri));
            }
        }
        if uploaded.iter().any(|(k, _)| *k == "favicon") {
            state.set_value("toggle_favicon", Value::Int(1));
        }
        // theme_settings_convert_to_config(), in the order of the values.
        for name in [
            "node_user_picture",
            "comment_user_picture",
            "comment_user_verification",
            "favicon",
        ] {
            let key = format!("toggle_{name}");
            if let Some(v) = state.get_value(&key) {
                c.set(&format!("features.{name}"), flag(Some(v)))
                    .map_err(err)?;
            }
        }
        for kind in ["logo", "favicon"] {
            if !self.has_feature(kind) {
                continue;
            }
            let upload = uploaded
                .iter()
                .find(|(k, _)| *k == kind)
                .map(|(_, u)| u.clone());
            let use_default =
                upload.is_none() && admin_list::truthy(state.get_value(&format!("default_{kind}")));
            c.set(&format!("{kind}.use_default"), Value::Bool(use_default))
                .map_err(err)?;
            if !use_default {
                let path = upload.unwrap_or_else(|| text(state.get_value(&format!("{kind}_path"))));
                let path = if path.is_empty() {
                    String::new()
                } else {
                    self.validate_path(&path).unwrap_or(path)
                };
                c.set(&format!("{kind}.path"), Value::str(&path))
                    .map_err(err)?;
                if kind == "favicon" && !path.is_empty() {
                    c.set("favicon.mimetype", Value::str(favicon_mimetype(&path)))
                        .map_err(err)?;
                }
            }
        }
        if self.theme.is_some() {
            let sorted = sort_theme_settings(c.data());
            c.set_data(sorted);
        }
        c.save().await.map_err(err)?;
        ctx.messenger.add_message(
            t("The configuration options have been saved.", &[]),
            "status",
        );
        Ok(())
    }
}

async fn settings_page(
    ctx: &PageContext,
    request: &Arc<ControllerRequest>,
) -> Result<ControllerResponse, PageError> {
    let conn = &request.services.conn;
    let theme = ctx.request.raw_parameter("theme").map(str::to_owned);
    let mut settings = admin_list::config_object(conn, CONFIG)
        .await?
        .unwrap_or_default();
    let mut features: Vec<String> = DEFAULT_FEATURES.iter().map(|f| (*f).to_owned()).collect();
    if let Some(theme) = &theme {
        // ThemeHandler::hasUi(): an installed theme that is not hidden.
        if !ctx.installed_themes.iter().any(|t| t == theme) {
            return Err(PageError::NotFound);
        }
        if let Some(ext) = rupal_extension::find(theme) {
            if ext.info_flag("hidden") {
                return Err(PageError::NotFound);
            }
            if let Some(list) = ext.info_get("features").filter(|v| v.is_array()) {
                features = list.strings().into_iter().map(str::to_owned).collect();
            }
        }
        if THEMES_WITH_SETTINGS.contains(&theme.as_str()) {
            return Err(PageError::NotImplemented(format!(
                "the settings of the theme {theme} (its form_system_theme_settings_alter)"
            )));
        }
        // ThemeSettingsProvider::getSetting(): the global settings, then
        // the theme's own.
        if let Some(own) = admin_list::config_object(conn, &format!("{theme}.settings")).await? {
            settings = rupal_component::nested_array::merge_deep(&[settings, own]);
        }
    }
    let user_picture = admin_list::config_object(conn, "field.field.user.user.user_picture")
        .await?
        .is_some();
    let form = ThemeSettingsForm {
        settings,
        user_picture,
        comment: ctx.module_exists("comment"),
        request: Arc::clone(request),
        theme,
        features,
        file_module: ctx.module_exists("file"),
        app_root: crate::config_import::app_root(ctx),
    };
    let mut fctx = rupal_page::form::form_context(ctx, request);
    fctx.services = Arc::new(ThemeSettingsEnv {
        request: Arc::clone(request),
        app_root: crate::config_import::app_root(ctx),
        sanitize: sanitize_config(ctx),
    });
    rupal_page::form::run_form(&form, fctx).await
}

/// `file.settings:filename_sanitization` and
/// `system.file:allow_insecure_uploads`.
fn sanitize_config(ctx: &PageContext) -> rupal_file::upload::SanitizeConfig {
    let value = |name: &str, path: &[&str]| ctx.config.value(name, path).cloned();
    let flag = |key: &str| {
        value("file.settings", &["filename_sanitization", key])
            .is_some_and(|v| !rupal_render::markup::php_empty(&v))
    };
    rupal_file::upload::SanitizeConfig {
        filename_sanitization: rupal_file::upload::FilenameSanitization {
            transliterate: flag("transliterate"),
            replace_whitespace: flag("replace_whitespace"),
            replace_non_alphanumeric: flag("replace_non_alphanumeric"),
            deduplicate_separators: flag("deduplicate_separators"),
            lowercase: flag("lowercase"),
            replacement_character: value(
                "file.settings",
                &["filename_sanitization", "replacement_character"],
            )
            .map(|v| rupal_form::php::to_str(&v))
            .unwrap_or_else(|| "-".into()),
        },
        allow_insecure_uploads: value("system.file", &["allow_insecure_uploads"])
            .is_some_and(|v| !rupal_render::markup::php_empty(&v)),
    }
}

rupal_page::request_controller!(
    /// `ThemeSettingsForm` (`system.theme_settings`; with a theme: 501).
    ThemeSettingsController,
    "Drupal\\system\\Form\\ThemeSettingsForm",
    |ctx, request| { settings_page(ctx, request).await }
);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn favicon_types() {
        assert_eq!(
            favicon_mimetype("public://x.ICO"),
            "image/vnd.microsoft.icon"
        );
        assert_eq!(favicon_mimetype("a.svg"), "image/svg+xml");
    }
}
