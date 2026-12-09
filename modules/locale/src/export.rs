//! `ExportForm` (`locale.translate_export`,
//! `/admin/config/regional/translate/export`, form ID
//! `locale_translate_export_form`): a `.po` file of one language (or the
//! `drupal.pot` template of the source strings) as a download from the
//! form submit (`$form_state->setResponse(new BinaryFileResponse(...))`,
//! [`rupal_form::FormResponse::attachment`]).
//!
//! The file is `PoStreamWriter` with the header of `PoDatabaseReader`
//! (`PoHeader`: the project name is `system.site:name`, the language name
//! the language's) and the items of [`read_items`] (`PoDatabaseReader`).
//! PHP writes the file to `temporary://po_*` first; Rupal builds the bytes
//! in memory.

use std::borrow::Cow;
use std::sync::Arc;

use async_trait::async_trait;
use rupal_component::gettext::{PoHeader, PoItem, PoItemValues, write_po};
use rupal_database::{Connection, Value as Db, args};
use rupal_form::php::{self, t};
use rupal_form::{FormContext, FormInterface, FormResponse, FormState};
use rupal_page::controller::{
    Controller, ControllerDefinition, ControllerFuture, ControllerRequest, HtmlController,
};
use rupal_page::{MainContent, PageContext, PageError};
use rupal_php_compat::{PhpArray, Value};
use rupal_plugin::{CreateArgs, CreatePlugin, PluginError, plugin};

use crate::Error;

/// `LanguageInterface::LANGCODE_SYSTEM`.
pub const LANGCODE_SYSTEM: &str = "system";

/// The content options of an export (`PoDatabaseReader::setOptions()`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ExportOptions {
    /// Include customized translations.
    pub customized: bool,
    /// Include non-customized translations.
    pub not_customized: bool,
    /// Include strings without a translation.
    pub not_translated: bool,
}

impl ExportOptions {
    /// Every option (the form's defaults).
    #[must_use]
    pub fn all() -> Self {
        Self {
            customized: true,
            not_customized: true,
            not_translated: true,
        }
    }
}

fn text(v: Option<&Db>) -> Option<String> {
    v.and_then(Db::to_php_string)
}

/// `PoDatabaseReader::loadStrings()` + `readItem()`: the items of
/// `langcode` with `options` (`StringDatabaseStorage::getTranslations()`
/// with the conditions the options make), or the source strings only
/// (`getStrings()`) without a language or when no option is set. PHP's
/// query has no `ORDER BY`; the rows come in `lid` order here.
///
/// # Errors
///
/// A database error.
pub async fn read_items(
    conn: &Connection,
    langcode: Option<&str>,
    options: ExportOptions,
) -> Result<Vec<PoItem>, Error> {
    // array_sum($options) == 0: a template.
    let template = !(options.customized || options.not_customized || options.not_translated);
    let langcode = langcode.filter(|_| !template);
    let rows = match langcode {
        None => {
            conn.fetch_all(
                "SELECT s.[lid], s.[source], s.[context] FROM {locales_source} s ORDER BY s.[lid]",
                &args![],
            )
            .await?
        }
        Some(langcode) => {
            // dbStringSelect(): `translated` picks the join; a `customized`
            // condition on an outer join also matches NULL.
            let mut customized: Option<i64> = None;
            let mut translated: Option<bool> = None;
            if options.customized {
                if !options.not_customized {
                    customized = Some(crate::import::CUSTOMIZED);
                }
            } else if options.not_customized {
                customized = Some(crate::import::NOT_CUSTOMIZED);
            } else {
                translated = Some(false);
            }
            if !options.not_translated {
                translated = Some(true);
            }
            let join = if translated == Some(true) {
                "INNER JOIN"
            } else {
                "LEFT JOIN"
            };
            let mut conditions = Vec::new();
            if translated == Some(false) {
                conditions.push("t.[translation] IS NULL".to_owned());
            }
            if let Some(c) = customized {
                conditions.push(if join == "LEFT JOIN" {
                    format!("(t.[customized] IN ({c}) OR t.[customized] IS NULL)")
                } else {
                    format!("t.[customized] IN ({c})")
                });
            }
            let filter = if conditions.is_empty() {
                String::new()
            } else {
                format!(" WHERE {}", conditions.join(" AND "))
            };
            let sql = format!(
                "SELECT s.[lid], s.[source], s.[context], t.[translation] FROM {{locales_source}} s \
                 {join} {{locales_target}} t ON t.[lid] = s.[lid] AND t.[language] = :langcode\
                 {filter} ORDER BY s.[lid]"
            );
            conn.fetch_all(&sql, &args![":langcode" => langcode])
                .await?
        }
    };
    Ok(rows
        .iter()
        .map(|r| {
            let mut item = PoItem::default();
            item.set_from_array(PoItemValues {
                context: text(r.get("context")),
                source: text(r.get("source")),
                translation: text(r.get("translation")),
                comment: None,
            });
            item
        })
        .collect())
}

/// `ExportForm::submitForm()`: the `.po` text, or `None` when there is no
/// item ("Nothing to export.").
///
/// # Errors
///
/// A database error, or an item PHP cannot format.
pub async fn export_po(
    conn: &Connection,
    langcode: Option<&str>,
    language_name: &str,
    project_name: &str,
    options: ExportOptions,
    po_date: &str,
) -> Result<Option<String>, Error> {
    let items = read_items(conn, langcode, options).await?;
    if items.is_empty() {
        return Ok(None);
    }
    let mut header = PoHeader::new(langcode.map(str::to_owned), po_date);
    header.project_name = Some(project_name.to_owned());
    header.language_name = Some(language_name.to_owned());
    write_po(&header, &items)
        .map(Some)
        .map_err(|e| Error::Other(e.to_string()))
}

fn el(pairs: &[(&str, Value)]) -> Value {
    let mut a = PhpArray::new();
    for (k, v) in pairs {
        a.insert(*k, v.clone());
    }
    Value::Array(a)
}

/// `ExportForm`.
#[derive(Debug, Clone)]
pub struct ExportForm {
    /// The translatable languages (ID, name) in `getLanguages()` order.
    pub languages: Vec<(String, String)>,
    /// The default language's ID.
    pub default_langcode: String,
    /// `system.site:name`.
    pub site_name: String,
    /// The database.
    pub conn: Arc<Connection>,
    /// The request time (the header's date and `Last-Modified`).
    pub request_time: i64,
    /// PHP's default time zone of the request (`date()`).
    pub timezone: String,
}

#[async_trait]
impl FormInterface for ExportForm {
    fn form_id(&self) -> String {
        "locale_translate_export_form".into()
    }

    async fn build_form(
        &self,
        mut form: PhpArray,
        _state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<PhpArray> {
        if self.languages.is_empty() {
            form.insert(
                "langcode",
                el(&[
                    ("#type", Value::str("value")),
                    ("#value", Value::str(LANGCODE_SYSTEM)),
                ]),
            );
            form.insert(
                "langcode_text",
                el(&[
                    ("#type", Value::str("item")),
                    ("#title", t("Language", &[])),
                    (
                        "#markup",
                        t(
                            "No language available. The export will only contain source strings.",
                            &[],
                        ),
                    ),
                ]),
            );
        } else {
            let mut options = PhpArray::new();
            for (id, name) in &self.languages {
                options.insert(id.as_str(), Value::str(name));
            }
            form.insert(
                "langcode",
                el(&[
                    ("#type", Value::str("select")),
                    ("#title", t("Language", &[])),
                    ("#options", Value::Array(options)),
                    ("#default_value", Value::str(&self.default_langcode)),
                    ("#empty_option", t("Source text only, no translations", &[])),
                    ("#empty_value", Value::str(LANGCODE_SYSTEM)),
                ]),
            );
            let mut invisible = PhpArray::new();
            invisible.insert(
                ":input[name=\"langcode\"]",
                el(&[("value", Value::str(LANGCODE_SYSTEM))]),
            );
            let mut details = PhpArray::new();
            details.insert("#type", Value::str("details"));
            details.insert("#title", t("Export options", &[]));
            details.insert("#tree", Value::Bool(true));
            details.insert("#states", el(&[("invisible", Value::Array(invisible))]));
            for (key, title) in [
                ("not_customized", "Include non-customized translations"),
                ("customized", "Include customized translations"),
                ("not_translated", "Include untranslated text"),
            ] {
                details.insert(
                    key,
                    el(&[
                        ("#type", Value::str("checkbox")),
                        ("#title", t(title, &[])),
                        ("#default_value", Value::Bool(true)),
                    ]),
                );
            }
            form.insert("content_options", Value::Array(details));
        }
        let mut actions = PhpArray::new();
        actions.insert("#type", Value::str("actions"));
        actions.insert(
            "submit",
            el(&[
                ("#type", Value::str("submit")),
                ("#value", t("Export", &[])),
            ]),
        );
        form.insert("actions", Value::Array(actions));
        Ok(form)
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
        let language = if langcode == LANGCODE_SYSTEM {
            None
        } else {
            self.languages.iter().find(|(id, _)| *id == langcode)
        };
        // getValue('content_options', []): unchecked boxes are 0.
        let options = match state.get_value("content_options").and_then(Value::as_array) {
            Some(o) => ExportOptions {
                customized: php::truthy(o, "customized"),
                not_customized: php::truthy(o, "not_customized"),
                not_translated: php::truthy(o, "not_translated"),
            },
            None => ExportOptions::default(),
        };
        let (reader_langcode, language_name, filename) = match language {
            Some((id, name)) => (Some(id.as_str()), name.clone(), format!("{id}.po")),
            // Without a language the reader keeps its default options (all
            // off): a template.
            None => (None, String::new(), "drupal.pot".to_owned()),
        };
        let options = if language.is_some() {
            options
        } else {
            ExportOptions::default()
        };
        let po_date = rupal_component::datetime::DateTimePlus::create_from_timestamp(
            self.request_time,
            Some(&self.timezone),
            &rupal_component::datetime::Settings::default(),
        )
        .ok()
        .and_then(|d| d.format("Y-m-d H:iO"))
        .unwrap_or_default();
        let po = export_po(
            &self.conn,
            reader_langcode,
            &language_name,
            &self.site_name,
            options,
            &po_date,
        )
        .await
        .map_err(|e| rupal_form::FormError::Database(e.to_string()))?;
        match po {
            Some(po) => {
                state.response = Some(FormResponse::attachment(
                    "application/octet-stream",
                    &filename,
                    &rupal_page_cache::page_cache::format_http_date(self.request_time),
                    po.into_bytes(),
                ));
            }
            None => ctx
                .messenger
                .add_message(t("Nothing to export.", &[]), "status"),
        }
        Ok(())
    }
}

#[plugin(Controller, id = "Drupal\\locale\\Form\\ExportForm", definition = ControllerDefinition {
    callable: Cow::Borrowed("\\Drupal\\locale\\Form\\ExportForm"),
})]
#[derive(Debug)]
pub struct ExportController;

impl CreatePlugin<Controller> for ExportController {
    fn create(_args: CreateArgs<'_, Controller>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

impl HtmlController for ExportController {
    fn main_content(&self, _ctx: &PageContext) -> Result<MainContent, PageError> {
        Err(PageError::NotImplemented(
            "ExportForm needs the request".into(),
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
            let form = ExportForm {
                languages: crate::translatable_languages(&list, translate_english),
                default_langcode: list.default_id().to_owned(),
                site_name: ctx
                    .config
                    .string("system.site", &["name"])
                    .unwrap_or_default(),
                conn,
                request_time: request.services.time.request_time(),
                timezone: ctx
                    .config
                    .string("system.date", &["timezone", "default"])
                    .unwrap_or_else(|| "UTC".into()),
            };
            let fctx = rupal_page::form::form_context(ctx, request);
            rupal_page::form::run_form(&form, fctx).await
        })
    }
}
