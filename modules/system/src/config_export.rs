//! Configuration export of the `config` module (the module
//! has no crate of its own): `ConfigExportForm` (`config.export_full`, the
//! "Export" button), `ConfigController::downloadExport()`
//! (`config.export_download`: the active configuration as `config.tar.gz`,
//! the archive of `rupal config:export --archive`, with the file name of
//! `ConfigHooks::fileDownload()`) and `ConfigSingleExportForm`
//! (`config.export_single`: the YAML of one configuration item).
//!
//! The single export updates its selects through htmx in PHP; a Rupal
//! theme posts the form (a "Show" button without JS) and redirects to the
//! route with the chosen type and name.

use std::sync::Arc;

use async_trait::async_trait;
use rupal_form::php::t;
use rupal_form::{FormContext, FormInterface, FormState};
use rupal_page::admin_list::{self, arr, text};
use rupal_page::controller::{ControllerRequest, ControllerResponse};
use rupal_page::{PageContext, PageError};
use rupal_php_compat::{PhpArray, Value};

/// `ConfigExportForm`.
#[derive(Debug, Clone)]
pub struct ConfigExportForm;

#[async_trait]
impl FormInterface for ConfigExportForm {
    fn form_id(&self) -> String {
        "config_admin_export_form".into()
    }

    async fn build_form(
        &self,
        mut form: PhpArray,
        _state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<PhpArray> {
        form.insert(
            "submit",
            Value::Array(arr(&[
                ("#type", Value::str("submit")),
                ("#value", t("Export", &[])),
            ])),
        );
        Ok(form)
    }

    async fn submit_form(
        &self,
        _form: &mut PhpArray,
        state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        state.set_redirect("config.export_download", PhpArray::new());
        Ok(())
    }
}

rupal_page::request_controller!(
    /// `ConfigExportForm` (`config.export_full`).
    ConfigExportController,
    "Drupal\\config\\Form\\ConfigExportForm",
    |ctx, request| { admin_list::form(&ConfigExportForm, ctx, request).await }
);

/// `ConfigHooks::fileDownload()`: `config-<host with - for .>-<Y-m-d-H-i>.tar.gz`.
#[must_use]
pub fn archive_file_name(host: &str, request_time: i64) -> String {
    let date = rupal_component::datetime::DateTimePlus::create_from_timestamp(
        request_time,
        Some("UTC"),
        &rupal_component::datetime::Settings::default(),
    )
    .ok()
    .and_then(|d| d.format("Y-m-d-H-i"))
    .unwrap_or_default();
    format!("config-{}-{date}.tar.gz", host.replace('.', "-"))
}

async fn download(
    ctx: &PageContext,
    request: &ControllerRequest,
) -> Result<ControllerResponse, PageError> {
    let storage = rupal_config::DatabaseStorage::cached(&request.services.conn);
    let mut body = Vec::new();
    rupal_config::archive::export_archive(&storage, &mut body)
        .await
        .map_err(|e| PageError::Setup(e.to_string()))?;
    let name = archive_file_name(
        rupal_page::form::http_host(ctx),
        request.services.time.request_time(),
    );
    Ok(ControllerResponse::Binary {
        status: 200,
        headers: vec![
            (
                "content-disposition".into(),
                format!("attachment; filename=\"{name}\""),
            ),
            ("cache-control".into(), "private".into()),
            ("content-type".into(), "application/gzip".into()),
            ("content-length".into(), body.len().to_string()),
            ("accept-ranges".into(), "bytes".into()),
        ],
        body,
    })
}

rupal_page::request_controller!(
    /// `ConfigController::downloadExport` (`config.export_download`).
    ConfigDownloadController,
    "Drupal\\config\\Controller\\ConfigController.downloadExport",
    |ctx, request| { download(ctx, request).await }
);

/// The config entity types of the enabled extensions: (ID, label, config
/// prefix), by label (`strnatcasecmp`).
fn config_entity_types(ctx: &PageContext) -> Vec<(String, String, String)> {
    let mut out: Vec<(String, String, String)> = rupal_config::entity::core_config_entity_types()
        .into_iter()
        .filter(|t| t.provider() == "core" || ctx.module_exists(t.provider()))
        .filter_map(|t| {
            let prefix = t.config_prefix().ok()?;
            Some((t.id().to_string(), t.label().to_owned(), prefix))
        })
        .collect();
    out.sort_by(|a, b| admin_list::natural_case_cmp(&a.1, &b.1));
    out
}

/// `ConfigSingleExportForm`.
#[derive(Debug, Clone)]
pub struct ConfigSingleExportForm {
    /// The config types (ID, label, prefix).
    pub types: Vec<(String, String, String)>,
    /// The route's `config_type`.
    pub config_type: String,
    /// The route's `config_name`.
    pub config_name: String,
    /// The names of the type: (value, label).
    pub names: Vec<(String, String)>,
    /// The YAML of the item and its config name, when it exists.
    pub export: Option<(String, String)>,
}

#[async_trait]
impl FormInterface for ConfigSingleExportForm {
    fn form_id(&self) -> String {
        "config_single_export_form".into()
    }

    async fn build_form(
        &self,
        mut form: PhpArray,
        _state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<PhpArray> {
        let mut types = PhpArray::new();
        types.insert("system.simple", t("Simple configuration", &[]));
        for (id, label, _) in &self.types {
            types.insert(id.as_str(), Value::str(label));
        }
        form.insert(
            "config_type",
            Value::Array(arr(&[
                ("#title", t("Configuration type", &[])),
                ("#type", Value::str("select")),
                ("#options", Value::Array(types)),
                ("#default_value", Value::str(&self.config_type)),
            ])),
        );
        let mut names = PhpArray::new();
        for (value, label) in &self.names {
            names.insert(value.as_str(), Value::str(label));
        }
        form.insert(
            "config_name",
            Value::Array(arr(&[
                ("#title", t("Configuration name", &[])),
                ("#type", Value::str("select")),
                ("#options", Value::Array(names)),
                ("#empty_option", t("- Select -", &[])),
                ("#default_value", Value::str(&self.config_name)),
            ])),
        );
        let mut export = arr(&[
            ("#title", t("Here is your configuration:", &[])),
            ("#type", Value::str("textarea")),
            ("#rows", Value::Int(24)),
        ]);
        if let Some((yaml, name)) = &self.export {
            export.insert("#value", Value::str(yaml));
            export.insert(
                "#description",
                t(
                    "Filename: %name",
                    &[("%name", Value::str(&format!("{name}.yml")))],
                ),
            );
        }
        form.insert("export", Value::Array(export));
        // Without JS: a button that shows the chosen item (PHP updates the
        // selects through htmx).
        let mut actions = arr(&[("#type", Value::str("actions"))]);
        actions.insert(
            "show",
            Value::Array(arr(&[
                ("#type", Value::str("submit")),
                ("#value", t("Show", &[])),
            ])),
        );
        form.insert("actions", Value::Array(actions));
        Ok(form)
    }

    async fn submit_form(
        &self,
        _form: &mut PhpArray,
        state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        let config_type = text(state.get_value("config_type"));
        // A changed type starts without a name.
        let config_name = if config_type == self.config_type {
            text(state.get_value("config_name"))
        } else {
            String::new()
        };
        let mut p = PhpArray::new();
        p.insert("config_type", Value::str(&config_type));
        p.insert("config_name", Value::str(&config_name));
        state.set_redirect("config.export_single", p);
        Ok(())
    }
}

async fn single_export(
    ctx: &PageContext,
    request: &Arc<ControllerRequest>,
) -> Result<ControllerResponse, PageError> {
    let err = |e: rupal_config::ConfigError| PageError::Setup(e.to_string());
    let conn = &request.services.conn;
    let config_type = ctx
        .request
        .raw_parameter("config_type")
        .unwrap_or_default()
        .to_owned();
    let config_name = ctx
        .request
        .raw_parameter("config_name")
        .unwrap_or_default()
        .to_owned();
    let types = config_entity_types(ctx);
    let storage = rupal_config::DatabaseStorage::cached(conn);
    // findConfiguration().
    let mut names: Vec<(String, String)> = Vec::new();
    let entity_type = types.iter().find(|(id, _, _)| *id == config_type);
    if let Some((id, _, prefix)) = entity_type {
        let t = rupal_config::entity::core_config_entity_type(id)
            .ok_or_else(|| PageError::Setup(format!("no config entity type {id}")))?;
        let label_key = t.key("label").unwrap_or("label").to_owned();
        let id_key = t.key("id").unwrap_or("id").to_owned();
        let full = storage
            .list_all("", &format!("{prefix}."))
            .await
            .map_err(err)?;
        for (_, data) in storage.read_multiple("", &full).await.map_err(err)? {
            let Value::Array(data) = data else { continue };
            let eid = text(data.get(id_key.as_str()));
            let label = text(data.get(label_key.as_str()));
            let shown = if label.is_empty() {
                eid.clone()
            } else {
                rupal_form::php::to_str(&t_args("@id (@label)", &eid, &label))
            };
            names.push((eid, shown));
        }
    } else if config_type.is_empty() || config_type == "system.simple" {
        let prefixes: Vec<String> = types.iter().map(|(_, _, p)| format!("{p}.")).collect();
        for name in storage.list_all("", "").await.map_err(err)? {
            if !prefixes.iter().any(|p| name.starts_with(p.as_str())) {
                names.push((name.clone(), name));
            }
        }
    } else {
        return Err(PageError::NotFound);
    }
    // updateExport().
    let mut export = None;
    if !config_type.is_empty() && !config_name.is_empty() {
        let name = match entity_type {
            Some((_, _, prefix)) => format!("{prefix}.{config_name}"),
            None => config_name.clone(),
        };
        if let Some(data) = storage.read("", &name).await.map_err(err)? {
            let yaml = rupal_yaml::encode(&data).map_err(|e| PageError::Setup(e.to_string()))?;
            export = Some((yaml, name));
        }
    }
    let form = ConfigSingleExportForm {
        types,
        config_type,
        config_name,
        names,
        export,
    };
    admin_list::form(&form, ctx, request).await
}

fn t_args(template: &str, id: &str, label: &str) -> Value {
    t(
        template,
        &[("@label", Value::str(label)), ("@id", Value::str(id))],
    )
}

rupal_page::request_controller!(
    /// `ConfigSingleExportForm` (`config.export_single`).
    ConfigSingleExportController,
    "Drupal\\config\\Form\\ConfigSingleExportForm",
    |ctx, request| { single_export(ctx, request).await }
);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_archive_is_named_after_the_host_and_minute() {
        // 2026-12-04 05:06:07 UTC.
        assert_eq!(
            archive_file_name("rupal-ref.ddev.site", 1_796_360_767),
            "config-rupal-ref-ddev-site-2026-12-04-05-06.tar.gz"
        );
    }
}
