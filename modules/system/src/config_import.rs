//! Configuration import of the `config` module (the module
//! has no crate of its own): `ConfigSingleImportForm`
//! (`config.import_single`: paste YAML, validation, the confirm step),
//! `ConfigImportForm` (`config.import_full`: a `.tar.gz` archive extracted
//! into the sync directory) and the "Import all" of `ConfigSync`
//! (`config_sync.rs`). The importer is
//! [`rupal_installer::config_importer`]; its sync steps run in the no-JS
//! batch pages of [`crate::batch`].

use std::path::PathBuf;
use std::sync::Arc;

use async_trait::async_trait;
use rupal_form::php::t;
use rupal_form::{FormContext, FormInterface, FormState};
use rupal_installer::config_importer::{ConfigImporter, ImportError, Msg, StorageData};
use rupal_page::admin_list::{self, arr, list, text};
use rupal_page::controller::{ControllerRequest, ControllerResponse, RequestServices};
use rupal_page::{PageContext, PageError};
use rupal_php_compat::{ArrayKey, PhpArray, Value};

/// An importer message, translated and formatted (`t()` /
/// `formatPlural()`), as markup.
#[must_use]
pub fn message(m: &Msg) -> Value {
    let args: Vec<(&str, Value)> = m.args.iter().map(|(k, v)| (*k, Value::str(v))).collect();
    match m.plural {
        None => t(m.text, &args),
        Some(plural) => {
            let count = i64::try_from(m.count).unwrap_or(0);
            let template =
                rupal_string_translation::format_plural(count as f64, m.text, plural, "", None);
            let mut args = args;
            args.push(("@count", Value::Int(count)));
            rupal_render::markup::markup_value(&rupal_form::php::format(&template, &args))
        }
    }
}

/// The site's root: the folder that relative site paths start from
/// (`$settings['config_sync_directory']`, the public files of the stream
/// wrappers). Site data, not Drupal files.
#[must_use]
pub fn app_root(ctx: &PageContext) -> PathBuf {
    ctx.site_root.clone()
}

/// `$settings['config_sync_directory']` (relative to the site's root).
#[must_use]
pub fn sync_directory(services: &RequestServices, root: &std::path::Path) -> Option<PathBuf> {
    let dir = services.settings.config_sync_directory.clone()?;
    Some(if dir.is_relative() {
        root.join(dir)
    } else {
        dir
    })
}

fn import_error(e: ImportError) -> rupal_form::FormError {
    match e {
        ImportError::NotPorted(what) => rupal_form::FormError::NotImplemented(what),
        ImportError::Install(e) => rupal_form::FormError::Logic(e.to_string()),
    }
}

/// The config entity types of the enabled extensions (ID, label, config
/// prefix), by label.
fn entity_types(modules: &[String]) -> Vec<(String, String, String)> {
    let mut out: Vec<(String, String, String)> = rupal_config::entity::core_config_entity_types()
        .into_iter()
        .filter(|t| t.provider() == "core" || modules.iter().any(|m| m == t.provider()))
        .filter_map(|t| {
            let prefix = t.config_prefix().ok()?;
            Some((t.id().to_string(), t.label().to_owned(), prefix))
        })
        .collect();
    out.sort_by(|a, b| admin_list::natural_case_cmp(&a.1, &b.1));
    out
}

/// `ConfigSingleImportForm`.
#[derive(Clone)]
pub struct ConfigSingleImportForm {
    services: RequestServices,
    root: PathBuf,
    modules: Vec<String>,
}

impl std::fmt::Debug for ConfigSingleImportForm {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ConfigSingleImportForm")
            .finish_non_exhaustive()
    }
}

/// The importer of one object (`StorageReplaceDataWrapper` on the active
/// configuration).
async fn single_importer(
    services: &RequestServices,
    name: &str,
    data: Value,
) -> Result<ConfigImporter, ImportError> {
    let mut source = StorageData::active(&services.conn).await?;
    source.replace(name, data);
    ConfigImporter::new(&services.conn, source).await
}

impl ConfigSingleImportForm {
    /// The confirm step's question (`getQuestion()`).
    fn question(&self, storage: &PhpArray) -> Value {
        let config_type = text(storage.get("config_type"));
        let (name, kind) = if config_type == "system.simple" {
            (
                text(storage.get("config_name")),
                rupal_form::php::to_str(&t("simple configuration", &[])),
            )
        } else {
            let t_def = rupal_config::entity::core_config_entity_type(&config_type);
            let id_key = t_def
                .as_ref()
                .and_then(|d| d.key("id").map(str::to_owned))
                .unwrap_or_else(|| "id".into());
            let name = storage
                .get("import")
                .and_then(|i| i.get(id_key.as_str()))
                .map(rupal_form::php::to_str)
                .unwrap_or_default();
            (
                name,
                t_def.map(|d| d.label().to_owned()).unwrap_or_default(),
            )
        };
        let args = [
            ("%name", Value::str(&name)),
            ("@type", Value::str(&kind.to_lowercase())),
        ];
        if storage
            .get("exists")
            .is_none_or(rupal_render::markup::php_empty)
        {
            t("Are you sure you want to create a new %name @type?", &args)
        } else {
            t("Are you sure you want to update the %name @type?", &args)
        }
    }
}

#[async_trait]
impl FormInterface for ConfigSingleImportForm {
    fn form_id(&self) -> String {
        "config_single_import_form".into()
    }

    async fn build_form(
        &self,
        mut form: PhpArray,
        state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<PhpArray> {
        if let Some(Value::Array(data)) = state.storage.get("data").cloned() {
            // ConfirmFormBase::buildForm().
            form.insert("#title", self.question(&data));
            let mut attributes = PhpArray::new();
            attributes.insert("class", list(&["confirmation"]));
            form.insert("#attributes", Value::Array(attributes));
            form.insert(
                "description",
                Value::Array(arr(&[("#markup", t("This action cannot be undone.", &[]))])),
            );
            form.insert(
                "confirm",
                Value::Array(arr(&[
                    ("#type", Value::str("hidden")),
                    ("#value", Value::Int(1)),
                ])),
            );
            let cancel = rupal_routing::Url::from_route(
                "config.import_single",
                PhpArray::new(),
                PhpArray::new(),
            );
            let mut actions = arr(&[("#type", Value::str("actions"))]);
            actions.insert(
                "submit",
                Value::Array(arr(&[
                    ("#type", Value::str("submit")),
                    ("#value", t("Confirm", &[])),
                    ("#button_type", Value::str("primary")),
                ])),
            );
            actions.insert(
                "cancel",
                Value::Array(arr(&[
                    ("#type", Value::str("link")),
                    ("#title", t("Cancel", &[])),
                    (
                        "#attributes",
                        Value::Array(arr(&[("class", list(&["button", "dialog-cancel"]))])),
                    ),
                    ("#url", rupal_theme::values::url_value(&cancel)),
                ])),
            );
            form.insert("actions", Value::Array(actions));
            form.insert("#theme", Value::str("confirm_form"));
            return Ok(form);
        }
        let mut types = PhpArray::new();
        types.insert("system.simple", t("Simple configuration", &[]));
        for (id, label, _) in entity_types(&self.modules) {
            types.insert(id.as_str(), Value::str(&label));
        }
        form.insert(
            "config_type",
            Value::Array(arr(&[
                ("#title", t("Configuration type", &[])),
                ("#type", Value::str("select")),
                ("#options", Value::Array(types)),
                ("#required", Value::Bool(true)),
            ])),
        );
        let simple = || {
            let mut cond = PhpArray::new();
            cond.insert(
                ":input[name=\"config_type\"]",
                Value::Array(arr(&[("value", Value::str("system.simple"))])),
            );
            Value::Array(cond)
        };
        form.insert(
            "config_name",
            Value::Array(arr(&[
                ("#title", t("Configuration name", &[])),
                (
                    "#description",
                    t(
                        "Enter the name of the configuration file without the <em>.yml</em> extension. (e.g. <em>system.site</em>)",
                        &[],
                    ),
                ),
                ("#type", Value::str("textfield")),
                (
                    "#states",
                    Value::Array(arr(&[("required", simple()), ("visible", simple())])),
                ),
            ])),
        );
        form.insert(
            "import",
            Value::Array(arr(&[
                ("#title", t("Paste your configuration here", &[])),
                ("#type", Value::str("textarea")),
                ("#rows", Value::Int(24)),
                ("#required", Value::Bool(true)),
            ])),
        );
        let mut advanced = arr(&[
            ("#type", Value::str("details")),
            ("#title", t("Advanced", &[])),
        ]);
        advanced.insert(
            "custom_entity_id",
            Value::Array(arr(&[
                ("#title", t("Custom Entity ID", &[])),
                ("#type", Value::str("textfield")),
                (
                    "#description",
                    t(
                        "Specify a custom entity ID. This will override the entity ID in the configuration above.",
                        &[],
                    ),
                ),
            ])),
        );
        form.insert("advanced", Value::Array(advanced));
        let mut actions = arr(&[("#type", Value::str("actions"))]);
        actions.insert(
            "submit",
            Value::Array(arr(&[
                ("#type", Value::str("submit")),
                ("#value", t("Import", &[])),
                ("#button_type", Value::str("primary")),
            ])),
        );
        form.insert("actions", Value::Array(actions));
        Ok(form)
    }

    async fn validate_form(
        &self,
        _form: &mut PhpArray,
        state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        if state.storage.contains_key("data") {
            return Ok(());
        }
        let raw = text(state.get_value("import"));
        let mut data = match rupal_yaml::decode(raw.as_bytes()) {
            Ok(v) => v,
            Err(e) => {
                state.set_error_by_name(
                    "import",
                    t(
                        "The import failed with the following message: %message",
                        &[("%message", Value::str(&e.symfony_message()))],
                    ),
                )?;
                Value::Null
            }
        };
        let config_type = text(state.get_value("config_type"));
        let conn = &self.services.conn;
        let active = rupal_config::DatabaseStorage::cached(conn);
        let err = |e: rupal_config::ConfigError| rupal_form::FormError::Logic(e.to_string());
        let config_name;
        let mut exists = false;
        if !config_type.is_empty() && config_type != "system.simple" {
            let Some(def) = rupal_config::entity::core_config_entity_type(&config_type) else {
                return Err(rupal_form::FormError::Logic(format!(
                    "unknown config entity type {config_type}"
                )));
            };
            let id_key = def.key("id").unwrap_or("id").to_owned();
            let custom = text(state.get_value("custom_entity_id"));
            if !custom.is_empty() {
                if !matches!(data, Value::Array(_)) {
                    data = Value::Array(PhpArray::new());
                }
                if let Value::Array(a) = &mut data {
                    a.insert(ArrayKey::php(id_key.as_bytes()), Value::str(&custom));
                }
            }
            let id = data
                .get(id_key.as_str())
                .filter(|v| !matches!(v, Value::Null))
                .map(rupal_form::php::to_str);
            let Some(id) = id else {
                state.set_error_by_name(
                    "import",
                    t(
                        "Missing ID key \"@id_key\" for this @entity_type import.",
                        &[
                            ("@id_key", Value::str(&id_key)),
                            ("@entity_type", Value::str(def.label())),
                        ],
                    ),
                )?;
                return Ok(());
            };
            let prefix = def.config_prefix().map_err(err)?;
            config_name = format!("{prefix}.{id}");
            let uuid = data.get("uuid").map(rupal_form::php::to_str);
            if let Some(existing) = active.read("", &config_name).await.map_err(err)? {
                exists = true;
                let Some(uuid) = uuid else {
                    state.set_error_by_name(
                        "import",
                        t(
                            "An entity with this machine name already exists but the import did not specify a UUID.",
                            &[],
                        ),
                    )?;
                    return Ok(());
                };
                if existing.get("uuid").map(rupal_form::php::to_str) != Some(uuid) {
                    state.set_error_by_name(
                        "import",
                        t(
                            "An entity with this machine name already exists but the UUID does not match.",
                            &[],
                        ),
                    )?;
                    return Ok(());
                }
            } else if let Some(uuid) = uuid {
                let names = active
                    .list_all("", &format!("{prefix}."))
                    .await
                    .map_err(err)?;
                let others = active.read_multiple("", &names).await.map_err(err)?;
                if others.iter().any(|(_, d)| {
                    d.get("uuid").map(rupal_form::php::to_str).as_ref() == Some(&uuid)
                }) {
                    state.set_error_by_name(
                        "import",
                        t(
                            "An entity with this UUID already exists but the machine name does not match.",
                            &[],
                        ),
                    )?;
                }
            }
        } else {
            config_name = text(state.get_value("config_name"));
            exists = !config_name.is_empty()
                && active.read("", &config_name).await.map_err(err)?.is_some();
        }
        if !state.any_errors {
            let importer = single_importer(&self.services, &config_name, data.clone())
                .await
                .map_err(import_error)?;
            if importer.comparer().has_changes() {
                let mut importer = importer;
                let valid = importer
                    .validate(&self.services.conn, false)
                    .await
                    .map_err(import_error)?;
                if !valid {
                    let items: String = importer
                        .errors()
                        .iter()
                        .map(|m| format!("<li>{}</li>", rupal_form::php::to_str(&message(m))))
                        .collect();
                    let title = rupal_form::php::to_str(&t(
                        "The configuration cannot be imported because it failed validation for the following reasons:",
                        &[],
                    ));
                    state.set_error_by_name(
                        "import",
                        rupal_render::markup::markup_value(&format!(
                            "<div class=\"item-list\"><h3>{title}</h3><ul>{items}</ul></div>"
                        )),
                    )?;
                }
            } else {
                state.set_error_by_name("import", t("There are no changes to import.", &[]))?;
            }
        }
        state.set_value("import", data);
        state
            .storage
            .insert("config_name_resolved", Value::str(&config_name));
        state.storage.insert("exists", Value::Bool(exists));
        Ok(())
    }

    async fn submit_form(
        &self,
        _form: &mut PhpArray,
        state: &mut FormState,
        ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        let Some(Value::Array(data)) = state.storage.get("data").cloned() else {
            // Not confirmed yet: keep the values and show the confirm step.
            let mut values = state.values.clone();
            values.insert(
                "config_name_resolved",
                state
                    .storage
                    .get("config_name_resolved")
                    .cloned()
                    .unwrap_or(Value::Null),
            );
            values.insert(
                "exists",
                state.storage.get("exists").cloned().unwrap_or(Value::Null),
            );
            state.storage.insert("data", Value::Array(values));
            state.rebuild = true;
            return Ok(());
        };
        let name = text(data.get("config_name_resolved"));
        let import = data.get("import").cloned().unwrap_or(Value::Null);
        let mut importer = single_importer(&self.services, &name, import.clone())
            .await
            .map_err(import_error)?;
        let job = crate::batch::ImportJob {
            single: Some((name, import)),
            sync: false,
            redirect: "config.import_single".into(),
        };
        let lock = rupal_keyvalue::DatabaseLockBackend::persistent(
            Arc::clone(&self.services.conn),
            Arc::clone(&self.services.time),
        );
        let lock_free = lock
            .lock_may_be_available(rupal_installer::config_importer::LOCK_NAME)
            .await
            .map_err(|e| rupal_form::FormError::Logic(e.to_string()))?;
        if !lock_free {
            ctx.messenger.add_message(
                t(
                    "Another request may be importing configuration already.",
                    &[],
                ),
                "error",
            );
            return Ok(());
        }
        match crate::batch::start_import(&self.services, &self.root, &mut importer, job).await {
            Ok(Some(url)) => {
                state.redirect = Some(url);
            }
            Ok(None) => {
                ctx.messenger.add_message(
                    t(
                        "The configuration import failed for the following reasons:",
                        &[],
                    ),
                    "error",
                );
                for m in importer.errors() {
                    ctx.messenger.add_message(message(m), "error");
                }
            }
            Err(e) => return Err(import_error(e)),
        }
        Ok(())
    }
}

async fn installed_modules(services: &RequestServices) -> Result<Vec<String>, PageError> {
    let storage = rupal_config::DatabaseStorage::cached(&services.conn);
    let ext = storage
        .read("", "core.extension")
        .await
        .map_err(|e| PageError::Setup(e.to_string()))?
        .unwrap_or(Value::Null);
    Ok(ext
        .get("module")
        .and_then(Value::as_array)
        .map(|a| a.iter().map(|(k, _)| rupal_form::php::key_str(k)).collect())
        .unwrap_or_default())
}

async fn single_import(
    ctx: &PageContext,
    request: &ControllerRequest,
) -> Result<ControllerResponse, PageError> {
    let form = ConfigSingleImportForm {
        services: request.services.clone(),
        root: app_root(ctx),
        modules: installed_modules(&request.services).await?,
    };
    // The confirm step is a rebuild of a POST form: the form state is
    // cached (`FormBuilder::rebuildForm()`).
    let mut fctx = rupal_page::form::form_context(ctx, request);
    fctx.cache = Some(rupal_page::form::form_cache(&request.services));
    rupal_page::form::run_form(&form, fctx).await
}

rupal_page::request_controller!(
    /// `ConfigSingleImportForm` (`config.import_single`).
    ConfigSingleImportController,
    "Drupal\\config\\Form\\ConfigSingleImportForm",
    |ctx, request| { single_import(ctx, request).await }
);

/// `ConfigImportForm`: the archive upload into the sync directory.
#[derive(Clone)]
pub struct ConfigImportForm {
    directory: Option<PathBuf>,
    upload: Option<rupal_file::uploaded::UploadedFile>,
}

impl std::fmt::Debug for ConfigImportForm {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ConfigImportForm").finish_non_exhaustive()
    }
}

fn writable(dir: &std::path::Path) -> bool {
    std::fs::metadata(dir).is_ok_and(|m| m.is_dir() && !m.permissions().readonly())
}

#[async_trait]
impl FormInterface for ConfigImportForm {
    fn form_id(&self) -> String {
        "config_import_form".into()
    }

    async fn build_form(
        &self,
        mut form: PhpArray,
        _state: &mut FormState,
        ctx: &FormContext,
    ) -> rupal_form::Result<PhpArray> {
        let ok = self.directory.as_deref().is_some_and(writable);
        if !ok {
            let shown = self
                .directory
                .as_ref()
                .map(|d| d.display().to_string())
                .unwrap_or_default();
            ctx.messenger.add_message(
                t(
                    "The directory %directory is not writable.",
                    &[("%directory", Value::str(&shown))],
                ),
                "error",
            );
        }
        form.insert(
            "import_tarball",
            Value::Array(arr(&[
                ("#type", Value::str("file")),
                ("#title", t("Configuration archive", &[])),
                (
                    "#description",
                    t(
                        "Allowed types: @extensions.",
                        &[("@extensions", Value::str("tar.gz tgz tar.bz2"))],
                    ),
                ),
            ])),
        );
        form.insert(
            "submit",
            Value::Array(arr(&[
                ("#type", Value::str("submit")),
                ("#value", t("Upload", &[])),
                ("#disabled", Value::Bool(!ok)),
            ])),
        );
        Ok(form)
    }

    async fn validate_form(
        &self,
        _form: &mut PhpArray,
        state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        if let Some(upload) = &self.upload
            && upload.is_valid()
            && let Some(path) = &upload.tmp_path
        {
            state.set_value("import_tarball", Value::str(&path.display().to_string()));
            return Ok(());
        }
        state.set_error_by_name("import_tarball", t("The file could not be uploaded.", &[]))?;
        Ok(())
    }

    async fn submit_form(
        &self,
        _form: &mut PhpArray,
        state: &mut FormState,
        ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        let path = text(state.get_value("import_tarball"));
        let Some(directory) = &self.directory else {
            return Ok(());
        };
        if path.is_empty() {
            return Ok(());
        }
        // $this->configStorage->deleteAll(): the default collection.
        let files = rupal_config::FileStorage::new(directory.clone());
        for name in files.list_all("", "").unwrap_or_default() {
            let _ = files.delete("", &name);
        }
        let result = std::fs::File::open(&path)
            .map_err(|e| e.to_string())
            .and_then(|f| {
                rupal_config::archive::extract_yml(std::io::BufReader::new(f), directory)
                    .map_err(|e| e.to_string())
            });
        match result {
            Ok(_) => {
                ctx.messenger.add_message(
                    t(
                        "Your configuration files were successfully uploaded and are ready for import.",
                        &[],
                    ),
                    "status",
                );
                state.set_redirect("config.sync", PhpArray::new());
            }
            Err(e) => {
                ctx.messenger.add_message(
                    t(
                        "Could not extract the contents of the tar file. The error message is <em>@message</em>",
                        &[("@message", Value::str(&e))],
                    ),
                    "error",
                );
            }
        }
        let _ = std::fs::remove_file(&path);
        Ok(())
    }
}

async fn full_import(
    ctx: &PageContext,
    request: &ControllerRequest,
) -> Result<ControllerResponse, PageError> {
    let form = ConfigImportForm {
        directory: sync_directory(&request.services, &app_root(ctx)),
        upload: request.files.get(&["files", "import_tarball"]).cloned(),
    };
    admin_list::form(&form, ctx, request).await
}

rupal_page::request_controller!(
    /// `ConfigImportForm` (`config.import_full`).
    ConfigImportController,
    "Drupal\\config\\Form\\ConfigImportForm",
    |ctx, request| { full_import(ctx, request).await }
);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plural_messages_take_the_count() {
        let m = Msg {
            text: "Configuration %name depends on the %module module that will not be installed after import.",
            plural: Some(
                "Configuration %name depends on modules (%module) that will not be installed after import.",
            ),
            count: 2,
            args: vec![("%name", "a.b".into()), ("%module", "x, y".into())],
        };
        assert_eq!(
            rupal_form::php::to_str(&message(&m)),
            "Configuration <em class=\"placeholder\">a.b</em> depends on modules (<em class=\"placeholder\">x, y</em>) that will not be installed after import."
        );
    }
}
