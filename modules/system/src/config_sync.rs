//! Configuration synchronization, the overview of the `config` module (the module has no crate of its own): `ConfigSync`
//! (`config.sync`, `/admin/config/development/configuration`) compares the
//! sync directory (`$settings['config_sync_directory']`) with the active
//! configuration (`StorageComparer::createChangelist()` of
//! [`rupal_installer::config_importer`], every collection), each change
//! with its "View differences" link, the warning about changes since the
//! last import (`config_snapshot`) and the site UUID check; "Import all"
//! validates and runs the import in the batch pages of [`crate::batch`].
//! `ConfigHooks::help()` for the config routes.

use std::path::PathBuf;

use async_trait::async_trait;
use rupal_form::php::t;
use rupal_form::{FormContext, FormInterface, FormState};
use rupal_installer::config_importer::{ConfigImporter, Op, StorageComparer, StorageData};
use rupal_page::admin_list::{self, arr};
use rupal_page::controller::{ControllerRequest, ControllerResponse, RequestServices};
use rupal_page::{PageContext, PageError};
use rupal_php_compat::{PhpArray, Value};

/// `ConfigSync`.
#[derive(Clone)]
pub struct ConfigSyncForm {
    services: RequestServices,
    root: PathBuf,
    theme: String,
    /// The request is a GET without input (`!$form_state->getUserInput()`).
    first_view: bool,
}

impl std::fmt::Debug for ConfigSyncForm {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ConfigSyncForm").finish_non_exhaustive()
    }
}

fn form_error(e: rupal_installer::config_importer::ImportError) -> rupal_form::FormError {
    match e {
        rupal_installer::config_importer::ImportError::NotPorted(w) => {
            rupal_form::FormError::NotImplemented(w)
        }
        rupal_installer::config_importer::ImportError::Install(e) => {
            rupal_form::FormError::Logic(e.to_string())
        }
    }
}

impl ConfigSyncForm {
    fn sync_storage(&self) -> Result<StorageData, rupal_form::FormError> {
        let Some(dir) = crate::config_import::sync_directory(&self.services, &self.root) else {
            return Ok(StorageData::default());
        };
        StorageData::files(&rupal_config::FileStorage::new(dir)).map_err(form_error)
    }

    fn header() -> PhpArray {
        let mut h = PhpArray::new();
        h.push(t("Name", &[]));
        h.push(t("Operations", &[]));
        h
    }
}

#[async_trait]
impl FormInterface for ConfigSyncForm {
    fn form_id(&self) -> String {
        "config_admin_import_form".into()
    }

    async fn build_form(
        &self,
        mut form: PhpArray,
        _state: &mut FormState,
        ctx: &FormContext,
    ) -> rupal_form::Result<PhpArray> {
        let mut actions = arr(&[("#type", Value::str("actions"))]);
        actions.insert(
            "submit",
            Value::Array(arr(&[
                ("#type", Value::str("submit")),
                ("#value", t("Import all", &[])),
            ])),
        );
        let sync = self.sync_storage()?;
        let active = StorageData::active(&self.services.conn)
            .await
            .map_err(form_error)?;
        let comparer = StorageComparer::new(&sync, &active);
        form.insert("#cache", Value::Array(arr(&[("max-age", Value::Int(0))])));
        let source_list = sync.list_all("");
        if source_list.is_empty() || !comparer.has_changes() {
            form.insert(
                "no_changes",
                Value::Array(rupal_form::admin_elements::table_element(
                    Self::header(),
                    PhpArray::new(),
                    t(
                        if source_list.is_empty() {
                            "There is no staged configuration."
                        } else {
                            "The staged configuration is identical to the active configuration."
                        },
                        &[],
                    ),
                    PhpArray::new(),
                    &self.theme,
                )),
            );
            actions.insert("#access", Value::Bool(false));
            form.insert("actions", Value::Array(actions));
            return Ok(form);
        }
        if !rupal_installer::config_importer::validate_site_uuid(&sync, &active) {
            ctx.messenger.add_message(
                t(
                    "The staged configuration cannot be imported, because it originates from a different site than this site. You can only synchronize configuration between cloned instances of this site.",
                    &[],
                ),
                "error",
            );
            actions.insert("#access", Value::Bool(false));
            form.insert("actions", Value::Array(actions));
            return Ok(form);
        }
        // Changes since the last import (config_snapshot).
        let snapshot = StorageData::table(&self.services.conn, "config_snapshot")
            .await
            .map_err(form_error)?;
        if snapshot.exists("", "core.extension") && self.first_view {
            let snapshot_comparer = StorageComparer::new(&active, &snapshot);
            if snapshot_comparer.has_changes() {
                let mut names: Vec<String> = Vec::new();
                for c in snapshot_comparer.collection_names() {
                    let l = snapshot_comparer.changelist(&c);
                    for op in [Op::Create, Op::Update, Op::Delete, Op::Rename] {
                        names.extend(l.of(op).iter().cloned());
                    }
                }
                names.sort();
                let items: String = names
                    .iter()
                    .map(|n| format!("<li>{}</li>", rupal_component::html::escape(n)))
                    .collect();
                let text = rupal_form::php::to_str(&t(
                    "The following items in your active configuration have changes since the last import that may be lost on the next import.",
                    &[],
                ));
                ctx.messenger.add_message(
                    rupal_render::markup::markup_value(&format!(
                        "{text}<div class=\"item-list\"><ul>{items}</ul></div>"
                    )),
                    "warning",
                );
            }
        }
        for collection in comparer.collection_names() {
            let mut section = PhpArray::new();
            if !collection.is_empty() {
                section.insert(
                    "collection_heading",
                    Value::Array(arr(&[
                        ("#type", Value::str("html_tag")),
                        ("#tag", Value::str("h2")),
                        (
                            "#value",
                            t(
                                "@collection configuration collection",
                                &[("@collection", Value::str(&collection))],
                            ),
                        ),
                    ])),
                );
            }
            let list = comparer.changelist(&collection);
            for op in [Op::Create, Op::Update, Op::Delete, Op::Rename] {
                let names = list.of(op);
                if names.is_empty() {
                    continue;
                }
                let count = i64::try_from(names.len()).unwrap_or(0);
                let (singular, plural) = match op {
                    Op::Create => ("@count new", "@count new"),
                    Op::Update => ("@count changed", "@count changed"),
                    Op::Delete => ("@count removed", "@count removed"),
                    Op::Rename => ("@count renamed", "@count renamed"),
                };
                let heading = rupal_string_translation::format_plural(
                    count as f64,
                    singular,
                    plural,
                    "",
                    None,
                )
                .replace("@count", &count.to_string());
                let mut rows = PhpArray::new();
                for name in names {
                    let (label, mut params): (Value, Vec<(&str, String)>) =
                        match name.split_once("::") {
                            Some((old, new)) if op == Op::Rename => (
                                t(
                                    "@source_name to @target_name",
                                    &[
                                        ("@source_name", Value::str(old)),
                                        ("@target_name", Value::str(new)),
                                    ],
                                ),
                                vec![
                                    ("source_name", old.to_owned()),
                                    ("target_name", new.to_owned()),
                                ],
                            ),
                            _ => (Value::str(name), vec![("source_name", name.clone())]),
                        };
                    let route = if collection.is_empty() {
                        "config.diff"
                    } else {
                        params.push(("collection", collection.clone()));
                        "config.diff_collection"
                    };
                    let p: Vec<(&str, &str)> =
                        params.iter().map(|(k, v)| (*k, v.as_str())).collect();
                    let url = admin_list::route_url(route, &p, None);
                    let mut row = PhpArray::new();
                    row.insert("name", label);
                    row.insert(
                        "operations",
                        admin_list::operations_cell(
                            vec![(
                                "view_diff",
                                admin_list::operation(t("View differences", &[]), &url),
                            )],
                            &self.theme,
                        ),
                    );
                    rows.push(Value::Array(row));
                }
                let mut block = PhpArray::new();
                block.insert(
                    "heading",
                    Value::Array(arr(&[
                        ("#type", Value::str("html_tag")),
                        ("#tag", Value::str("h3")),
                        ("#value", Value::str(&heading)),
                    ])),
                );
                block.insert(
                    "list",
                    Value::Array(rupal_form::admin_elements::table_element(
                        Self::header(),
                        rows,
                        Value::str(""),
                        PhpArray::new(),
                        &self.theme,
                    )),
                );
                section.insert(op.name(), Value::Array(block));
            }
            let key = if collection.is_empty() {
                "default".to_owned()
            } else {
                collection.clone()
            };
            form.insert(key.as_str(), Value::Array(section));
        }
        form.insert("actions", Value::Array(actions));
        Ok(form)
    }

    async fn submit_form(
        &self,
        _form: &mut PhpArray,
        state: &mut FormState,
        ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        let sync = self.sync_storage()?;
        let mut importer = ConfigImporter::new(&self.services.conn, sync)
            .await
            .map_err(form_error)?;
        let lock = rupal_keyvalue::DatabaseLockBackend::persistent(
            std::sync::Arc::clone(&self.services.conn),
            std::sync::Arc::clone(&self.services.time),
        );
        if !lock
            .lock_may_be_available(rupal_installer::config_importer::LOCK_NAME)
            .await
            .map_err(|e| rupal_form::FormError::Logic(e.to_string()))?
        {
            ctx.messenger.add_message(
                t(
                    "Another request may be synchronizing configuration already.",
                    &[],
                ),
                "status",
            );
            return Ok(());
        }
        let job = crate::batch::ImportJob {
            single: None,
            sync: true,
            redirect: "config.sync".into(),
        };
        match crate::batch::start_import(&self.services, &self.root, &mut importer, job)
            .await
            .map_err(form_error)?
        {
            Some(url) => state.redirect = Some(url),
            None => {
                ctx.messenger.add_message(
                    t(
                        "The configuration cannot be imported because it failed validation for the following reasons:",
                        &[],
                    ),
                    "error",
                );
                for m in importer.errors() {
                    ctx.messenger
                        .add_message(crate::config_import::message(m), "error");
                }
            }
        }
        Ok(())
    }
}

async fn sync_page(
    ctx: &PageContext,
    request: &ControllerRequest,
) -> Result<ControllerResponse, PageError> {
    let form = ConfigSyncForm {
        services: request.services.clone(),
        root: crate::config_import::app_root(ctx),
        theme: ctx.theme.clone(),
        first_view: request.method == "GET" && request.post.is_empty(),
    };
    admin_list::form(&form, ctx, request).await
}

rupal_page::request_controller!(
    /// `ConfigSync` (`config.sync`).
    ConfigSyncController,
    "Drupal\\config\\Form\\ConfigSync",
    |ctx, request| { sync_page(ctx, request).await }
);

/// `ConfigHooks::help()` (`help.page.config`
/// 5, the text is `core_help::config()`).
#[rupal_hook::hook(rupal_page::help::Help, module = "config")]
pub fn config_help(args: &mut rupal_page::help::HelpArgs<'_>) -> rupal_page::help::HelpOutput {
    use rupal_page::help::t;
    let p = |s: String| Some(format!("<p>{s}</p>"));
    Ok(match args.route_name {
        "help.page.config" => Some(crate::core_help::config(&*args)),
        "config.sync" => p(t(
            "Compare the configuration uploaded to your sync directory with the active configuration before completing the import.",
            &[],
        )),
        "config.export_full" => p(t(
            "Export and download the full configuration of this site as a gzipped tar file.",
            &[],
        )),
        "config.import_full" => p(t(
            "Upload a full site configuration archive to the sync directory. It can then be compared and imported on the Synchronize page.",
            &[],
        )),
        "config.export_single" => p(t(
            "Choose a configuration item to display its YAML structure.",
            &[],
        )),
        "config.import_single" => p(t(
            "Import a single configuration item by pasting its YAML structure into the text field.",
            &[],
        )),
        _ => None,
    })
}
