//! The translation status report (`locale.translate_status`,
//! `TranslationStatusForm`) and the theme hooks it uses
//! (`locale_translation_last_check`, `locale_translation_update_info`).
//!
//! Ported: the report of a site whose projects have no imported
//! translation file (every language lists its projects as "not found", with
//! the local or remote file path), `LocaleSource::sourceBuild()`'s
//! `locale_file` row for a project and language without one. Not ported:
//! projects with an imported or newer file (`isUpdateAvailable()`, the
//! update checkboxes and the "Update translations" submit), the last check
//! time ("@time ago"), `locale.check_translation`.

use std::borrow::Cow;
use std::sync::Arc;

use async_trait::async_trait;
use rupal_database::{Connection, Value as Db, args};
use rupal_form::php::{list, t};
use rupal_form::{FormContext, FormInterface, FormState};
use rupal_page::controller::{
    Controller, ControllerDefinition, ControllerFuture, ControllerRequest, HtmlController,
};
use rupal_page::hooks::{RenderSetup, RenderSetupArgs};
use rupal_page::{MainContent, PageError, context::PageContext};
use rupal_php_compat::{PhpArray, Value};
use rupal_plugin::{CreateArgs, CreatePlugin, PluginError, plugin};
use rupal_theme::hook_theme::{ExtensionTheme, ThemeHookDef, empty};

rupal_theme::register_extension_theme!(module "locale", registration);

/// What the locale module adds to the theme registry.
pub fn registration() -> ExtensionTheme {
    ExtensionTheme {
        hooks: vec![
            ThemeHookDef::new("locale_translation_last_check")
                .variables([("last", Value::Null)])
                .initial_preprocess(LAST_CHECK_PREPROCESS),
            ThemeHookDef::new("locale_translation_update_info")
                .variables([("updates", empty()), ("not_found", empty())])
                .initial_preprocess(UPDATE_INFO_PREPROCESS),
        ],
        preprocess: Vec::new(),
        registry_alter: None,
    }
}

const LAST_CHECK_PREPROCESS: &str =
    "Drupal\\locale\\Hook\\LocaleThemeHooks:preprocessLocaleTranslationLastCheck";
const UPDATE_INFO_PREPROCESS: &str =
    "Drupal\\locale\\Hook\\LocaleThemeHooks:preprocessLocaleTranslationUpdateInfo";

/// Registers the two preprocess callbacks.
#[rupal_hook::hook(RenderSetup)]
pub fn render_setup(args: &mut RenderSetupArgs<'_>) {
    let ctx: Arc<PageContext> = Arc::clone(args.ctx);
    args.preprocess
        .register(LAST_CHECK_PREPROCESS, move |v, _| {
            let last = v.get("last").cloned().unwrap_or(Value::Null);
            let checked = !matches!(last, Value::Null);
            v.insert("last_checked", Value::Bool(checked));
            // formatTimeDiffSince() is not ported: a check is not ported either.
            v.insert("time", Value::Null);
            let mut query = PhpArray::new();
            query.insert("destination", Value::str(&ctx.request.destination));
            let mut options = PhpArray::new();
            options.insert("query", Value::Array(query));
            let url = rupal_routing::Url::from_route(
                "locale.check_translation",
                PhpArray::new(),
                options,
            );
            let mut link = PhpArray::new();
            link.insert("#type", Value::str("link"));
            link.insert("#title", t("Check manually", &[]));
            link.insert("#url", rupal_theme::values::url_value(&url));
            v.insert("link", Value::Array(link));
        });
    args.preprocess.register(UPDATE_INFO_PREPROCESS, |v, _| {
        let mut modules = PhpArray::new();
        if let Some(Value::Array(updates)) = v.get("updates") {
            for (_, u) in updates.iter() {
                if let Some(name) = u.as_array().and_then(|u| u.get("name")) {
                    modules.push(name.clone());
                }
            }
        }
        if !modules.is_empty() {
            v.insert("modules", Value::Array(modules));
        }
    });
}

fn arr(pairs: &[(&str, Value)]) -> PhpArray {
    let mut a = PhpArray::new();
    for (k, v) in pairs {
        a.insert(*k, v.clone());
    }
    a
}

fn db_err(e: impl std::fmt::Display) -> PageError {
    PageError::Setup(format!("locale: {e}"))
}

/// A `locale.project` entry.
#[derive(Debug, Clone)]
struct Project {
    name: String,
    version: String,
    core: String,
    server_pattern: String,
}

async fn projects(conn: &Connection) -> Result<Vec<Project>, PageError> {
    let rows = conn
        .fetch_all(
            "SELECT [name], [value] FROM {key_value} WHERE [collection] = 'locale.project' ORDER BY [name]",
            &args![],
        )
        .await
        .map_err(db_err)?;
    let mut out = Vec::new();
    for r in &rows {
        let raw = match r.get("value") {
            Some(Db::Bytes(b)) => b.clone(),
            Some(Db::Str(s)) => s.clone().into_bytes(),
            _ => continue,
        };
        let Ok(Value::Array(p)) = rupal_keyvalue::decode_stored_php(&raw) else {
            continue;
        };
        let s = |k: &str| {
            p.get(k)
                .map(rupal_page::context::php_text)
                .unwrap_or_default()
        };
        out.push(Project {
            name: s("name"),
            version: s("version"),
            core: s("core"),
            server_pattern: s("server_pattern"),
        });
    }
    Ok(out)
}

/// `LocaleSource::buildServerPattern()`.
fn server_pattern(p: &Project, langcode: &str, template: &str) -> String {
    template
        .replace("%core", &p.core)
        .replace("%project", &p.name)
        .replace("%version", &p.version)
        .replace("%language", langcode)
}

/// `locale.settings` values.
async fn settings(conn: &Connection) -> (String, String) {
    let storage = rupal_config::DatabaseStorage::new(conn);
    let Ok(Some(Value::Array(s))) = storage.read("", "locale.settings").await else {
        return (String::new(), String::new());
    };
    let tr = s.get("translation").and_then(Value::as_array);
    let get = |k: &str| {
        tr.and_then(|t| t.get(k))
            .map(rupal_page::context::php_text)
            .unwrap_or_default()
    };
    (get("use_source"), get("default_filename"))
}

/// `locale_translation_status_form`.
#[derive(Debug, Clone)]
pub struct TranslationStatusForm {
    /// (langcode, name, not found entries) sorted by name.
    languages: Vec<(String, String, Vec<PhpArray>)>,
    any_language: bool,
    any_source: bool,
    last_checked: Option<i64>,
    languages_url: String,
    check_url: String,
}

#[async_trait]
impl FormInterface for TranslationStatusForm {
    fn form_id(&self) -> String {
        "locale_translation_status_form".into()
    }

    async fn build_form(
        &self,
        mut form: PhpArray,
        _state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<PhpArray> {
        form.insert(
            "last_checked",
            Value::Array(arr(&[
                ("#theme", Value::str("locale_translation_last_check")),
                ("#last", self.last_checked.map_or(Value::Null, Value::Int)),
            ])),
        );
        let mut header = PhpArray::new();
        header.insert(
            "title",
            Value::Array(arr(&[
                ("data", t("Language", &[])),
                ("class", list(&["title"])),
            ])),
        );
        header.insert(
            "status",
            Value::Array(arr(&[
                ("data", t("Status", &[])),
                ("class", list(&["status", "priority-low"])),
            ])),
        );
        let empty_text = if !self.any_language {
            t(
                "No translatable languages available. <a href=\":add_language\">Add a language</a> first.",
                &[(":add_language", Value::str(&self.languages_url))],
            )
        } else if self.any_source {
            t("All translations up to date.", &[])
        } else {
            t(
                "No translation status available. <a href=\":check\">Check manually</a>.",
                &[(":check", Value::str(&self.check_url))],
            )
        };
        // Tableselect::preRenderTableselect() of rows without checkboxes
        // (every language is "not found": `translationLanguageTable()`
        // empties their checkbox): a table with the `select-all` column.
        let mut rows = PhpArray::new();
        for (_, name, not_found) in &self.languages {
            let mut info = arr(&[("#theme", Value::str("locale_translation_update_info"))]);
            if !not_found.is_empty() {
                let mut nf = PhpArray::new();
                for n in not_found {
                    nf.push(Value::Array(n.clone()));
                }
                info.insert("#not_found", Value::Array(nf));
            }
            let mut data = PhpArray::new();
            data.push(Value::str(""));
            data.push(Value::Array(arr(&[(
                "data",
                Value::Array(arr(&[
                    ("#title", Value::str(name)),
                    ("#plain_text", Value::str(name)),
                ])),
            )])));
            data.push(Value::Array(arr(&[
                ("class", list(&["description", "priority-low"])),
                ("data", Value::Array(info)),
            ])));
            rows.push(Value::Array(arr(&[("data", Value::Array(data))])));
        }
        if !rows.is_empty() {
            let mut h = PhpArray::new();
            h.push(Value::Array(arr(&[("class", list(&["select-all"]))])));
            for (k, v) in header.iter() {
                h.insert(k.clone(), v.clone());
            }
            header = h;
        }
        let mut table = arr(&[
            ("#type", Value::str("table")),
            ("#header", Value::Array(header)),
            ("#rows", Value::Array(rows)),
            ("#empty", empty_text),
        ]);
        if !self.languages.is_empty() {
            table.insert(
                "#attached",
                Value::Array(arr(&[(
                    "library",
                    list(&[rupal_template::library_map::core::DRUPAL_TABLESELECT]),
                )])),
            );
        }
        form.insert(
            "projects_update",
            Value::Array(arr(&[
                ("#type", Value::str("value")),
                ("#value", Value::Array(PhpArray::new())),
            ])),
        );
        form.insert("langcodes", Value::Array(table));
        form.insert(
            "#attached",
            Value::Array(arr(&[("library", list(&["locale/drupal.locale.admin"]))])),
        );
        form.insert(
            "actions",
            Value::Array(arr(&[("#type", Value::str("actions"))])),
        );
        Ok(form)
    }

    async fn submit_form(
        &self,
        _form: &mut PhpArray,
        _state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        Err(rupal_form::FormError::NotImplemented(
            "locale_translation_status_form submit (translation updates)".into(),
        ))
    }
}

/// `TranslationStatusForm` (`locale.translate_status`).
#[plugin(Controller, id = "Drupal\\locale\\Form\\TranslationStatusForm", definition = ControllerDefinition {
    callable: Cow::Borrowed("Drupal\\locale\\Form\\TranslationStatusForm"),
})]
#[derive(Debug)]
pub struct TranslationStatusPage;

impl CreatePlugin<Controller> for TranslationStatusPage {
    fn create(_args: CreateArgs<'_, Controller>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

impl HtmlController for TranslationStatusPage {
    fn main_content(&self, _ctx: &PageContext) -> Result<MainContent, PageError> {
        Err(PageError::NotImplemented(
            "the translation status needs the request".into(),
        ))
    }

    fn handle<'a>(
        &'a self,
        ctx: &'a PageContext,
        request: &'a Arc<ControllerRequest>,
    ) -> ControllerFuture<'a> {
        Box::pin(async move {
            let conn = &request.services.conn;
            let translate_english = crate::translate_english(conn).await;
            let list =
                rupal_module_language::language::LanguageList::from_config(&ctx.config.objects);
            let langs: Vec<(String, String)> = list
                .configurable()
                .filter(|l| l.id != "en" || translate_english)
                .map(|l| (l.id.clone(), l.name.clone()))
                .collect();
            let projects = if langs.is_empty() {
                Vec::new()
            } else {
                projects(conn).await?
            };
            let (use_source, default_filename) = settings(conn).await;
            let mut languages = Vec::new();
            for (langcode, name) in &langs {
                let mut not_found = Vec::new();
                for p in &projects {
                    // CurrentImportStorage::get(): the `locale_file` row.
                    let row = conn
                        .fetch_all(
                            "SELECT [timestamp] FROM {locale_file} WHERE [project] = :p AND [langcode] = :l",
                            &args![":p" => p.name.as_str(), ":l" => langcode.as_str()],
                        )
                        .await
                        .map_err(db_err)?;
                    match row.first() {
                        None => {
                            // CurrentImport::createFromSource(): a row
                            // without a file.
                            let mut q = conn.insert("locale_file");
                            q.set([
                                ("project", Db::from(p.name.as_str())),
                                ("langcode", Db::from(langcode.as_str())),
                                ("filename", Db::from("")),
                                ("version", Db::from(p.version.as_str())),
                                ("uri", Db::from("")),
                                ("timestamp", Db::Int(0)),
                                ("hash", Db::from("")),
                                ("last_checked", Db::Int(0)),
                            ]);
                            conn.execute_insert(&q).await.map_err(db_err)?;
                        }
                        Some(r) if r.get_i64("timestamp").unwrap_or(0) > 0 => {
                            return Err(PageError::NotImplemented(
                                "translation status of imported project files".into(),
                            ));
                        }
                        Some(_) => {}
                    }
                    let remote = p.server_pattern.starts_with("http://")
                        || p.server_pattern.starts_with("https://");
                    let (remote_uri, local_uri) = if remote {
                        (
                            Some(server_pattern(p, langcode, &p.server_pattern)),
                            format!(
                                "translations://{}",
                                server_pattern(p, langcode, &default_filename)
                            ),
                        )
                    } else {
                        let pattern = &p.server_pattern;
                        let (dir, file) = pattern.rsplit_once('/').unwrap_or((".", pattern));
                        (
                            None,
                            format!(
                                "{}/{}",
                                server_pattern(p, langcode, dir),
                                server_pattern(p, langcode, file)
                            ),
                        )
                    };
                    let info = match remote_uri {
                        Some(r) if use_source == "remote_and_local" => t(
                            "File not found at %remote_path nor at %local_path",
                            &[
                                ("%remote_path", Value::str(&r)),
                                ("%local_path", Value::str(&local_uri)),
                            ],
                        ),
                        _ => t(
                            "File not found at %local_path",
                            &[("%local_path", Value::str(&local_uri))],
                        ),
                    };
                    if p.name != "drupal" {
                        return Err(PageError::NotImplemented(
                            "translation status of contributed projects".into(),
                        ));
                    }
                    not_found.push(arr(&[
                        ("name", t("Drupal core", &[])),
                        ("version", Value::str(&p.version)),
                        ("info", info),
                    ]));
                }
                languages.push((langcode.clone(), name.clone(), not_found));
            }
            // uasort() with strcasecmp() on the language names.
            languages.sort_by_key(|(_, n, _)| n.to_lowercase());
            let last_checked = conn
                .fetch_field(
                    "SELECT [value] FROM {key_value} WHERE [collection] = 'state' AND [name] = 'locale.translation_last_checked'",
                    &args![],
                )
                .await
                .map_err(db_err)?
                .and_then(|v| match v {
                    Db::Bytes(b) => Some(b),
                    Db::Str(s) => Some(s.into_bytes()),
                    _ => None,
                })
                .and_then(|b| rupal_keyvalue::decode_stored_php(&b).ok())
                .and_then(|v| match v {
                    Value::Int(i) => Some(i),
                    _ => None,
                });
            let form = TranslationStatusForm {
                any_language: !langs.is_empty(),
                any_source: !projects.is_empty(),
                languages,
                last_checked,
                languages_url: ctx
                    .request
                    .language
                    .path_in_language("/admin/config/regional/language", &ctx.request.language.url),
                check_url: ctx.request.language.path_in_language(
                    "/admin/reports/translations/check",
                    &ctx.request.language.url,
                ),
            };
            rupal_page::form::form_page(&form, ctx, request, None).await
        })
    }
}
