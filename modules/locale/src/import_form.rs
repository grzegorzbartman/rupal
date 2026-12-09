//! `ImportForm` (`locale.translate_import`,
//! `/admin/config/regional/translate/import`, form ID
//! `locale_translate_import_form`): a `.po` upload into a language.
//!
//! `validateForm()` saves the upload as a temporary managed file in
//! `translations://` (`ManagedFileElementHelper::saveFileUploads()`, the
//! validators `FileExtension` `po`, `FileSizeLimit`, `FileEncoding` UTF-8);
//! `submitForm()` starts the import batch (`LocaleImportBatch::buildBatch()`)
//! and the configuration batch (`LocaleConfigBatch::buildBatch()`) and
//! redirects to the translate page when they end. Rupal runs both batches
//! in the first `op=do_nojs` request of its batch page
//! ([`rupal_module_system::batch::BatchKind`]): [`crate::import::import_po`]
//! with the refresh step, then [`crate::import::config_batch`], and adds
//! the messages of both finish callbacks.
//!
//! Not ported (501): a language that is not added yet
//! (`ConfigurableLanguage::createFromLangcode()`), a file named
//! `<project>-<version>.<langcode>.po` (`batchSave()` writes its
//! `locale_file` row).

use std::borrow::Cow;
use std::sync::Arc;

use async_trait::async_trait;
use rupal_form::php::{self, t};
use rupal_form::{FormContext, FormInterface, FormState};
use rupal_page::controller::{
    Controller, ControllerDefinition, ControllerFuture, ControllerRequest, HtmlController,
};
use rupal_page::{MainContent, PageContext, PageError};
use rupal_php_compat::{PhpArray, Value};
use rupal_plugin::{CreateArgs, CreatePlugin, PluginError, plugin};
use serde_json::{Value as Json, json};

use crate::import::{CUSTOMIZED, ImportOptions, LogSource, NOT_CUSTOMIZED};

/// The batch kind of an import (`rupal.batch` rows).
pub const BATCH_KIND: &str = "locale_import";

/// The state key of the saved upload (never a form value).
const UPLOADED: &str = "locale_import_file";

fn el(pairs: &[(&str, Value)]) -> Value {
    let mut a = PhpArray::new();
    for (k, v) in pairs {
        a.insert(*k, v.clone());
    }
    Value::Array(a)
}

/// `TranslationsStream::basePath()`: `locale.settings:translation.path`,
/// else `<public files>/translations`.
#[must_use]
pub fn translations_directory(ctx: &PageContext, public: &std::path::Path) -> String {
    ctx.config
        .string("locale.settings", &["translation", "path"])
        .filter(|p| !p.is_empty())
        .unwrap_or_else(|| public.join("translations").to_string_lossy().into_owned())
}

/// The file system of the request with the `translations` stream wrapper
/// of the locale module.
fn file_system(
    ctx: &PageContext,
    request: &ControllerRequest,
) -> rupal_file::file_system::FileSystem {
    let settings = &request.services.settings;
    let mut wrappers = rupal_file::stream_wrapper::StreamWrapperManager::from_settings(
        settings,
        ctx.site_root.clone(),
    );
    wrappers.register(
        "translations",
        rupal_file::stream_wrapper::StreamWrapperKind::Temporary,
        translations_directory(ctx, &settings.public_files()),
    );
    rupal_file::file_system::FileSystem::new(Arc::new(wrappers), settings)
}

/// `ImportForm`.
#[derive(Clone)]
pub struct ImportForm {
    /// The translatable languages (ID, name).
    pub existing: Vec<(String, String)>,
    /// `getStandardLanguageListWithoutConfigured()`.
    pub standard: Vec<(String, String)>,
    /// `Environment::getUploadMaxSize()`.
    pub upload_max_size: u64,
    /// The page.
    pub ctx: PageContext,
    /// The request.
    pub request: Arc<ControllerRequest>,
}

impl std::fmt::Debug for ImportForm {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ImportForm")
            .field("existing", &self.existing)
            .finish_non_exhaustive()
    }
}

impl ImportForm {
    fn validators(&self) -> PhpArray {
        let mut v = PhpArray::new();
        v.insert("FileExtension", el(&[("extensions", Value::str("po"))]));
        v.insert(
            "FileSizeLimit",
            el(&[(
                "fileLimit",
                Value::Int(i64::try_from(self.upload_max_size).unwrap_or(i64::MAX)),
            )]),
        );
        let mut encodings = PhpArray::new();
        encodings.push(Value::str("UTF-8"));
        v.insert(
            "FileEncoding",
            el(&[("encodings", Value::Array(encodings))]),
        );
        v
    }

    /// `file_upload_help`: the description, the size limit and the
    /// extensions joined with `<br />`.
    fn upload_help(&self) -> Value {
        let mut lines = vec![php::to_str(&t("A Gettext Portable Object file.", &[]))];
        if self.upload_max_size > 0 {
            lines.push(php::to_str(&t(
                "@size limit.",
                &[(
                    "@size",
                    Value::str(&rupal_file::upload::format_size(
                        self.upload_max_size as f64,
                    )),
                )],
            )));
        }
        lines.push(php::to_str(&t(
            "Allowed types: @extensions.",
            &[("@extensions", Value::str("po"))],
        )));
        rupal_render::markup::markup_value(&format!("{}\n", lines.join("<br />")))
    }
}

#[async_trait]
impl FormInterface for ImportForm {
    fn form_id(&self) -> String {
        "locale_translate_import_form".into()
    }

    async fn build_form(
        &self,
        mut form: PhpArray,
        _state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<PhpArray> {
        let mut standard = PhpArray::new();
        for (code, name) in &self.standard {
            standard.insert(code.as_str(), Value::str(name));
        }
        let (options, default) = if self.existing.is_empty() {
            let default = self.standard.first().map(|(c, _)| c.clone());
            (standard, default)
        } else {
            let mut existing = PhpArray::new();
            for (code, name) in &self.existing {
                existing.insert(code.as_str(), Value::str(name));
            }
            let mut options = PhpArray::new();
            options.insert(
                php::to_str(&t("Existing languages", &[])).as_str(),
                Value::Array(existing),
            );
            options.insert(
                php::to_str(&t("Languages not yet added", &[])).as_str(),
                Value::Array(standard),
            );
            (options, self.existing.first().map(|(c, _)| c.clone()))
        };
        form.insert(
            "file",
            el(&[
                ("#type", Value::str("file")),
                ("#title", t("Translation file", &[])),
                ("#description", self.upload_help()),
                ("#size", Value::Int(50)),
                ("#upload_validators", Value::Array(self.validators())),
                ("#upload_location", Value::str("translations://")),
                (
                    "#attributes",
                    el(&[(
                        "class",
                        Value::Array({
                            let mut c = PhpArray::new();
                            c.push(Value::str("file-import-input"));
                            c
                        }),
                    )]),
                ),
            ]),
        );
        form.insert(
            "langcode",
            el(&[
                ("#type", Value::str("select")),
                ("#title", t("Language", &[])),
                ("#options", Value::Array(options)),
                (
                    "#default_value",
                    default.map_or(Value::Null, |d| Value::str(&d)),
                ),
                (
                    "#attributes",
                    el(&[(
                        "class",
                        Value::Array({
                            let mut c = PhpArray::new();
                            c.push(Value::str("langcode-input"));
                            c
                        }),
                    )]),
                ),
            ]),
        );
        form.insert(
            "customized",
            el(&[
                (
                    "#title",
                    t("Treat imported strings as custom translations", &[]),
                ),
                ("#type", Value::str("checkbox")),
            ]),
        );
        let mut checked = PhpArray::new();
        checked.insert(
            ":input[name=\"customized\"]",
            el(&[("checked", Value::Bool(true))]),
        );
        let mut overwrite = PhpArray::new();
        overwrite.insert("#type", Value::str("container"));
        overwrite.insert("#tree", Value::Bool(true));
        overwrite.insert(
            "not_customized",
            el(&[
                ("#title", t("Overwrite non-customized translations", &[])),
                ("#type", Value::str("checkbox")),
                ("#states", el(&[("checked", Value::Array(checked))])),
            ]),
        );
        overwrite.insert(
            "customized",
            el(&[
                (
                    "#title",
                    t("Overwrite existing customized translations", &[]),
                ),
                ("#type", Value::str("checkbox")),
            ]),
        );
        form.insert("overwrite_options", Value::Array(overwrite));
        let mut actions = PhpArray::new();
        actions.insert("#type", Value::str("actions"));
        actions.insert(
            "submit",
            el(&[
                ("#type", Value::str("submit")),
                ("#value", t("Import", &[])),
            ]),
        );
        form.insert("actions", Value::Array(actions));
        Ok(form)
    }

    async fn validate_form(
        &self,
        _form: &mut PhpArray,
        state: &mut FormState,
        ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        let db = |e: String| rupal_form::FormError::Database(e);
        if let Some(upload) = self.request.files.get(&["files", "file"]) {
            let sanitize = rupal_module_file::sanitize_config(&self.ctx);
            if sanitize.filename_sanitization.transliterate {
                return Err(rupal_form::FormError::NotImplemented(
                    "file.settings filename_sanitization.transliterate".into(),
                ));
            }
            // FileEncodingConstraint: mb_check_encoding($data, 'UTF-8').
            let encoding_error = upload
                .tmp_path
                .as_ref()
                .filter(|_| upload.is_valid())
                .and_then(|p| std::fs::read(p).ok())
                .filter(|b| std::str::from_utf8(b).is_err())
                .map(|_| {
                    php::to_str(&t(
                        "The file is encoded with %detected. It must be encoded with %encoding",
                        &[
                            ("%detected", Value::str("")),
                            ("%encoding", Value::str("UTF-8")),
                        ],
                    ))
                });
            let fs = file_system(&self.ctx, &self.request);
            let services = &self.request.services;
            let upload_ctx = rupal_module_file::UploadContext {
                conn: &services.conn,
                fs: &fs,
                time: services.time.as_ref(),
                uid: i64::try_from(ctx.uid).unwrap_or(0),
            };
            let target = rupal_module_file::UploadTarget {
                destination: "translations://".into(),
                extensions: "po".into(),
                max_filesize: self.upload_max_size,
                is_image: false,
                sanitize,
            };
            let result = match encoding_error {
                Some(e) => Err(vec![e]),
                None => rupal_module_file::save_upload(&upload_ctx, &target, upload)
                    .await
                    .map_err(|e| db(e.to_string()))?,
            };
            match result {
                Ok(file) => {
                    state.set(
                        UPLOADED,
                        el(&[
                            ("uri", Value::str(&file.uri)),
                            ("filename", Value::str(&file.filename)),
                        ]),
                    );
                    return Ok(());
                }
                Err(errors) => {
                    let items: String = errors.iter().map(|e| format!("<li>{e}</li>")).collect();
                    let message = format!(
                        "{}<div class=\"item-list\"><ul>{items}</ul></div>",
                        php::to_str(&t(
                            "The specified file %name could not be uploaded.",
                            &[("%name", Value::str(&upload.original_name))],
                        )),
                    );
                    state
                        .set_error_by_name("file", rupal_render::markup::markup_value(&message))?;
                    return Ok(());
                }
            }
        }
        state.set_error_by_name("file", t("File to import not found.", &[]))?;
        Ok(())
    }

    async fn submit_form(
        &self,
        _form: &mut PhpArray,
        state: &mut FormState,
        ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        let langcode = state
            .get_value("langcode")
            .map(php::to_str)
            .unwrap_or_default();
        if !self.existing.iter().any(|(c, _)| *c == langcode) {
            // ConfigurableLanguage::createFromLangcode()->save().
            return Err(rupal_form::FormError::NotImplemented(
                "an interface translation import into a language that is not added yet".into(),
            ));
        }
        let uploaded = state.get(UPLOADED).and_then(Value::as_array).cloned();
        let Some(uploaded) = uploaded else {
            return Err(rupal_form::FormError::Logic(
                "ImportForm: no saved upload".into(),
            ));
        };
        let filename = uploaded
            .get("filename")
            .map(php::to_str)
            .unwrap_or_default();
        if is_project_file(&filename) {
            return Err(rupal_form::FormError::NotImplemented(
                "the locale_file row of a <project>-<version>.<langcode>.po import".into(),
            ));
        }
        let overwrite = state
            .get_value("overwrite_options")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let customized = state
            .get_value("customized")
            .is_some_and(|v| !rupal_render::markup::php_empty(v));
        let data = json!({
            "uri": uploaded.get("uri").map(php::to_str).unwrap_or_default(),
            "filename": filename,
            "langcode": langcode,
            "customized": if customized { CUSTOMIZED } else { NOT_CUSTOMIZED },
            "overwrite_not_customized": php::truthy(&overwrite, "not_customized"),
            "overwrite_customized": php::truthy(&overwrite, "customized"),
        });
        let mut url = rupal_module_system::batch::start(
            &self.request.services,
            rupal_module_system::batch::BatchJob {
                kind: BATCH_KIND,
                title: php::to_str(&t("Importing interface translations", &[])),
                init_message: php::to_str(&t("Initializing.", &[])),
                data,
                redirect: "locale.translate_page".into(),
                redirect_parameters: Vec::new(),
            },
        )
        .await
        .map_err(|e| rupal_form::FormError::Database(e.to_string()))?;
        // batch_process(): a `RedirectResponse` (302) to the batch page.
        url.options.insert("absolute", Value::Bool(true));
        let location = ctx.url.as_ref().and_then(|f| f(&url)).unwrap_or_default();
        state.response = Some(rupal_form::FormResponse::redirect(302, location));
        Ok(())
    }
}

/// `LocaleFile::createFromPath()`: `{project}-{version}.{langcode}.po`
/// names a project and version.
fn is_project_file(filename: &str) -> bool {
    // PHP's pattern is anchored at the end only; the project-and-version
    // branch matches wherever this does.
    regex::Regex::new(r"[a-z_]+-[0-9a-z.\-+]+\.[^./]+\.po$")
        .map(|re| re.is_match(filename))
        .unwrap_or(false)
}

/// The batch operations: `LocaleImportBatch::batchImport()`,
/// `batchSave()`, `batchRefresh()` and `batchFinished()`, then the
/// configuration batch (`LocaleConfigBatch`) with its finish callback.
fn batch_process<'a>(
    ctx: &'a PageContext,
    request: &'a ControllerRequest,
    data: &'a Json,
) -> rupal_module_system::batch::BatchFuture<'a> {
    Box::pin(async move {
        let setup = |e: String| PageError::Setup(e);
        let messenger = rupal_page::form::form_context(ctx, request).messenger;
        let uri = data["uri"].as_str().unwrap_or_default().to_owned();
        let langcode = data["langcode"].as_str().unwrap_or_default().to_owned();
        let conn = Arc::clone(&request.services.conn);
        let options = ImportOptions {
            langcode: langcode.clone(),
            customized: data["customized"].as_i64().unwrap_or(NOT_CUSTOMIZED),
            overwrite_not_customized: data["overwrite_not_customized"].as_bool() == Some(true),
            overwrite_customized: data["overwrite_customized"].as_bool() == Some(true),
        };
        let log = LogSource {
            location: format!(
                "http://{}{}",
                rupal_page::form::http_host(ctx),
                request.request_uri
            ),
            ip: request.client_ip.clone(),
            timestamp: request.services.time.request_time(),
            uid: ctx.account.uid,
        };
        let fs = file_system(ctx, request);
        let bytes = fs.local_path(&uri).and_then(|p| std::fs::read(p).ok());
        let mut manager = crate::config::LocaleConfigManager::load(&conn)
            .await
            .map_err(|e| setup(e.to_string()))?;
        // The "See the log" link of the finish messages.
        let dblog_url = (ctx.module_exists("dblog")
            && ctx.account.has_permission("access site reports"))
        .then(|| {
            ctx.request
                .language
                .path_in_language("/admin/reports/dblog", &ctx.request.language.url)
        });
        let result = match bytes {
            Some(bytes) => {
                crate::import::import_po_counted(
                    &conn,
                    &uri,
                    bytes,
                    &options,
                    &log,
                    Some(&mut manager),
                )
                .await
            }
            None => Err(crate::Error::Other(format!("{uri} cannot be read"))),
        };
        match result {
            Ok((report, config_count)) => crate::import::import_messages(
                messenger.as_ref(),
                &report,
                config_count,
                dblog_url.as_deref(),
            ),
            Err(crate::Error::Database(e)) => return Err(setup(e.to_string())),
            // batchImport(): the exception of a file that does not import.
            Err(_) => crate::import::failed_file(
                &conn,
                &uri,
                &log,
                messenger.as_ref(),
                dblog_url.as_deref(),
            )
            .await
            .map_err(|e| setup(e.to_string()))?,
        }
        // locale_config_batch_update_components([...], [$langcode]).
        let count = crate::import::config_batch(&conn, &mut manager, &[langcode], &log)
            .await
            .map_err(|e| setup(e.to_string()))?;
        crate::import::config_finished_message(messenger.as_ref(), count);
        Ok(())
    })
}

inventory::submit! {
    rupal_module_system::batch::BatchKind {
        kind: BATCH_KIND,
        process: batch_process,
        finished: None,
    }
}

#[plugin(Controller, id = "Drupal\\locale\\Form\\ImportForm", definition = ControllerDefinition {
    callable: Cow::Borrowed("\\Drupal\\locale\\Form\\ImportForm"),
})]
#[derive(Debug)]
pub struct ImportController;

impl CreatePlugin<Controller> for ImportController {
    fn create(_args: CreateArgs<'_, Controller>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

impl HtmlController for ImportController {
    fn main_content(&self, _ctx: &PageContext) -> Result<MainContent, PageError> {
        Err(PageError::NotImplemented(
            "ImportForm needs the request".into(),
        ))
    }

    fn handle<'a>(
        &'a self,
        ctx: &'a PageContext,
        request: &'a Arc<ControllerRequest>,
    ) -> ControllerFuture<'a> {
        Box::pin(async move {
            let conn = Arc::clone(&request.services.conn);
            let translate_english = crate::translate_english(&conn).await;
            let list =
                rupal_module_language::language::LanguageList::from_config(&ctx.config.objects);
            let configurable: Vec<_> = list.configurable().cloned().collect();
            let form = ImportForm {
                existing: crate::translatable_languages(&list, translate_english),
                standard:
                    rupal_module_language::negotiation_url_browser::standard_languages_without_configured(
                        &configurable,
                    ),
                upload_max_size: request.services.settings.upload_limits.upload_max_size(),
                ctx: ctx.clone(),
                request: Arc::clone(request),
            };
            let fctx = rupal_page::form::form_context(ctx, request);
            rupal_page::form::run_form(&form, fctx).await
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn project_file_names_like_locale_file() {
        assert!(is_project_file("drupal-12.0.0.es.po"));
        assert!(is_project_file("ctools-8.x-3.0.de.po"));
        assert!(!is_project_file("es.po"));
        assert!(!is_project_file("custom.es.po"));
    }
}
