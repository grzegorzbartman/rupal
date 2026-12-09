//! The user interface translation page (`locale.translate_page`,
//! `LocaleController::translatePage()`): the filter form
//! (`TranslateFilterForm`, `locale_translate_filter_form`) and the edit form
//! (`TranslateEditForm`, `locale_translate_edit_form`) with the strings of
//! `TranslateFormBase::translateFilterLoadStrings()`.
//!
//! Ported: both forms, the filter values from the query and the session
//! (`locale_translate_filter`), the edit form's validation and submit
//! (translations saved as customized, deleted when emptied, the caches with
//! the tag `locale` invalidated), the filter submit and reset (session).
//! The edit submit updates the configuration translations of the config
//! objects that use a changed string (`LocaleConfigManager`).
//! Not ported: the JavaScript translation refresh.

use std::borrow::Cow;
use std::sync::Arc;

use async_trait::async_trait;
use rupal_database::{Args, Connection, Value as Db};
use rupal_form::php::{self, list, t};
use rupal_form::{FormContext, FormInterface, FormState};
use rupal_page::controller::{
    Controller, ControllerDefinition, ControllerFuture, ControllerRequest, HtmlController,
};
use rupal_page::{ControllerResponse, MainContent, PageError, context::PageContext};
use rupal_php_compat::{ArrayKey, PhpArray, Value};
use rupal_plugin::{CreateArgs, CreatePlugin, PluginError, plugin};
use rupal_string_translation::DELIMITER;

use crate::{storage, xss};

fn arr(pairs: &[(&str, Value)]) -> PhpArray {
    let mut a = PhpArray::new();
    for (k, v) in pairs {
        a.insert(*k, v.clone());
    }
    a
}

/// `TranslateFormBase::translateFilterValues()`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FilterValues {
    pub string: String,
    pub langcode: Option<String>,
    pub translation: String,
    pub customized: String,
}

/// The options of the translatable languages (`LocaleLanguages::
/// isTranslatable()`: configurable, not English unless
/// `translate_english`), in `getLanguages()` order.
fn language_options(ctx: &PageContext, translate_english: bool) -> Vec<(String, String)> {
    let list = rupal_module_language::language::LanguageList::from_config(&ctx.config.objects);
    list.configurable()
        .filter(|l| l.id != "en" || translate_english)
        .map(|l| (l.id.clone(), l.name.clone()))
        .collect()
}

fn filter_values(
    ctx: &PageContext,
    request: &ControllerRequest,
    languages: &[(String, String)],
) -> FilterValues {
    let interface = ctx.request.language.interface.as_str();
    let default_langcode = if languages.iter().any(|(id, _)| id == interface) {
        Some(interface.to_owned())
    } else {
        languages.first().map(|(id, _)| id.clone())
    };
    let session = request.services.session.get("locale_translate_filter");
    let pick = |key: &str, default: Option<String>, allowed: Option<&dyn Fn(&str) -> bool>| {
        let check = |v: &str| allowed.is_none_or(|f| f(v));
        if let Some(v) = php::get(&request.query, key) {
            let v = php::to_str(v);
            return if check(&v) { Some(v) } else { default };
        }
        if let Some(v) = session.as_ref().and_then(|s| s.get(key)) {
            let v = match v {
                serde_json::Value::String(s) => s.clone(),
                other => other.to_string(),
            };
            if check(&v) {
                return Some(v);
            }
        }
        default
    };
    let lang_ok = |v: &str| languages.iter().any(|(id, _)| id == v);
    let translation_ok = |v: &str| matches!(v, "all" | "translated" | "untranslated");
    let customized_ok = |v: &str| matches!(v, "all" | "0" | "1");
    FilterValues {
        string: pick("string", Some(String::new()), None).unwrap_or_default(),
        langcode: pick("langcode", default_langcode, Some(&lang_ok)),
        translation: pick("translation", Some("all".into()), Some(&translation_ok))
            .unwrap_or_else(|| "all".into()),
        customized: pick("customized", Some("all".into()), Some(&customized_ok))
            .unwrap_or_else(|| "all".into()),
    }
}

/// A row of `getTranslations()`.
#[derive(Debug, Clone)]
struct Row {
    lid: i64,
    source: String,
    context: String,
    translation: Option<String>,
}

fn db_err(e: rupal_database::Error) -> PageError {
    PageError::Setup(format!("locale: {e}"))
}

/// `translateFilterLoadStrings()`: `getTranslations()` with a pager of 30
/// (no ORDER BY, as PHP: the database's row order).
async fn load_strings(
    conn: &Connection,
    ctx: &PageContext,
    filter: &FilterValues,
    langcode: &str,
) -> Result<Vec<Row>, PageError> {
    let mut args = Args::new();
    args.add(":langcode", langcode);
    let join = if filter.translation == "translated" {
        "INNER JOIN"
    } else {
        "LEFT OUTER JOIN"
    };
    let mut wheres: Vec<String> = Vec::new();
    match filter.translation.as_str() {
        "translated" if filter.customized != "all" => {
            wheres.push("[t].[customized] IN (:customized)".into());
            args.add(":customized", filter.customized.as_str());
        }
        "untranslated" => wheres.push("[t].[translation] IS NULL".into()),
        _ => {}
    }
    if !filter.string.is_empty() {
        let like = format!("%{}%", rupal_database::escape_like(&filter.string));
        wheres.push("([s].[source] LIKE :db_condition_placeholder_0 ESCAPE '\\\\' OR [t].[translation] LIKE :db_condition_placeholder_1 ESCAPE '\\\\')".into());
        args.add(":db_condition_placeholder_0", like.as_str());
        args.add(":db_condition_placeholder_1", like.as_str());
    }
    let from = format!(
        "FROM {{locales_source}} [s] {join} {{locales_target}} [t] ON t.lid = s.lid AND t.language = :langcode{}",
        if wheres.is_empty() {
            String::new()
        } else {
            format!(" WHERE {}", wheres.join(" AND "))
        }
    );
    let total = conn
        .fetch_field(
            &format!(
                "SELECT COUNT(*) AS [expression] FROM (SELECT 1 AS [expression] {from}) [subquery]"
            ),
            &args,
        )
        .await
        .map_err(db_err)?
        .and_then(|v| v.as_i64())
        .unwrap_or(0);
    let pager = ctx
        .pager
        .create_pager(u64::try_from(total).unwrap_or(0), 30, 0);
    let rows = conn
        .fetch_all(
            &format!(
                "SELECT [s].*, [t].[language] AS [language], [t].[translation] AS [translation], [t].[customized] AS [customized] {from} LIMIT 30 OFFSET {}",
                pager.current_page * 30
            ),
            &args,
        )
        .await
        .map_err(db_err)?;
    let text = |r: &rupal_database::Row, c: &str| r.get(c).and_then(Db::to_php_string);
    Ok(rows
        .iter()
        .map(|r| Row {
            lid: r.get_i64("lid").unwrap_or(0),
            source: text(r, "source").unwrap_or_default(),
            context: text(r, "context").unwrap_or_default(),
            translation: text(r, "translation"),
        })
        .collect())
}

/// PHP `str_word_count($s)` (C locale): runs of letters, `'` and `-`
/// that do not start with `-` or `'` (a trailing `-` is not part of a word).
fn str_word_count(s: &str) -> usize {
    let b = s.as_bytes();
    let mut count = 0;
    let mut i = 0;
    while i < b.len() {
        if b[i].is_ascii_alphabetic() {
            count += 1;
            while i < b.len() && (b[i].is_ascii_alphabetic() || b[i] == b'\'' || b[i] == b'-') {
                i += 1;
            }
        } else {
            i += 1;
        }
    }
    count
}

/// `locale_translate_filter_form`.
#[derive(Debug, Clone)]
pub struct TranslateFilterForm {
    session: Arc<rupal_session::Session>,
    languages: Vec<(String, String)>,
    values: FilterValues,
    has_session_filter: bool,
}

#[async_trait]
impl FormInterface for TranslateFilterForm {
    fn form_id(&self) -> String {
        "locale_translate_filter_form".into()
    }

    async fn build_form(
        &self,
        mut form: PhpArray,
        _state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<PhpArray> {
        form.insert(
            "#attached",
            Value::Array(arr(&[("library", list(&["locale/drupal.locale.admin"]))])),
        );
        let mut status = PhpArray::new();
        status.insert(
            "string",
            Value::Array(arr(&[
                ("#type", Value::str("search")),
                ("#title", t("String contains", &[])),
                (
                    "#description",
                    t(
                        "Leave blank to show all strings. The search is case sensitive.",
                        &[],
                    ),
                ),
                ("#default_value", Value::str(&self.values.string)),
            ])),
        );
        let mut langs = PhpArray::new();
        for (id, name) in &self.languages {
            langs.insert(id.as_str(), Value::str(name));
        }
        let lang_default = self.languages.first().map(|(id, _)| id.clone());
        let interface_default = self.values.langcode.clone();
        let selects: [(&str, Value, PhpArray, Option<String>, String); 3] = [
            (
                "langcode",
                t("Translation language", &[]),
                langs,
                lang_default,
                interface_default.unwrap_or_default(),
            ),
            (
                "translation",
                t("Search in", &[]),
                arr(&[
                    ("all", t("Both translated and untranslated strings", &[])),
                    ("translated", t("Only translated strings", &[])),
                    ("untranslated", t("Only untranslated strings", &[])),
                ]),
                Some("all".into()),
                self.values.translation.clone(),
            ),
            (
                "customized",
                t("Translation type", &[]),
                {
                    let mut o = arr(&[("all", t("All", &[]))]);
                    o.insert(ArrayKey::Int(0), t("Non-customized translation", &[]));
                    o.insert(ArrayKey::Int(1), t("Customized translation", &[]));
                    o
                },
                Some("all".into()),
                self.values.customized.clone(),
            ),
        ];
        for (key, title, options, default, value) in selects {
            // `$filter['default']` of `langcode` is the request's language
            // (or the first translatable one).
            let filter_default = if key == "langcode" {
                self.values.langcode.clone().or(default).unwrap_or_default()
            } else {
                default.unwrap_or_default()
            };
            let empty_option = options
                .get(filter_default.as_str())
                .cloned()
                .unwrap_or_else(|| Value::str("- None -"));
            let mut el = arr(&[
                ("#title", title),
                ("#type", Value::str("select")),
                ("#empty_value", Value::str(&filter_default)),
                ("#empty_option", empty_option),
                ("#size", Value::Int(0)),
                ("#options", Value::Array(options)),
                ("#default_value", Value::str(&value)),
            ]);
            if key == "customized" {
                let mut cond = PhpArray::new();
                cond.insert("value", Value::str("translated"));
                let mut visible = PhpArray::new();
                visible.insert(":input[name=translation]", Value::Array(cond));
                el.insert(
                    "#states",
                    Value::Array(arr(&[("visible", Value::Array(visible))])),
                );
            }
            status.insert(key, Value::Array(el));
        }
        let mut actions = arr(&[
            ("#type", Value::str("actions")),
            (
                "#attributes",
                Value::Array(arr(&[("class", list(&["container-inline"]))])),
            ),
        ]);
        actions.insert(
            "submit",
            Value::Array(arr(&[
                ("#type", Value::str("submit")),
                ("#value", t("Filter", &[])),
            ])),
        );
        if self.has_session_filter {
            actions.insert(
                "reset",
                Value::Array(arr(&[
                    ("#type", Value::str("submit")),
                    ("#value", t("Reset", &[])),
                    ("#submit", list(&["::resetForm"])),
                ])),
            );
        }
        let mut filters = arr(&[
            ("#type", Value::str("details")),
            ("#title", t("Filter translatable strings", &[])),
            ("#open", Value::Bool(true)),
            (
                "#attributes",
                Value::Array(arr(&[("class", list(&["clearfix"]))])),
            ),
        ]);
        filters.insert("status", Value::Array(status));
        filters.insert("actions", Value::Array(actions));
        form.insert("filters", Value::Array(filters));
        Ok(form)
    }

    /// `TranslateFilterForm::submitForm()`: the filters go to the session.
    async fn submit_form(
        &self,
        _form: &mut PhpArray,
        state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        let mut filters = match self.session.get("locale_translate_filter") {
            Some(serde_json::Value::Object(m)) => m,
            _ => serde_json::Map::new(),
        };
        for key in ["string", "langcode", "translation", "customized"] {
            if let Some(v) = state.get_value(key) {
                let v = php::to_str(v);
                filters.insert(
                    key.to_owned(),
                    serde_json::Value::String(
                        v.trim_matches([' ', '\t', '\n', '\r', '\0', '\x0b'])
                            .to_owned(),
                    ),
                );
            }
        }
        self.session.set(
            "locale_translate_filter",
            serde_json::Value::Object(filters),
        );
        state.set_redirect("locale.translate_page", PhpArray::new());
        Ok(())
    }

    async fn call_method(
        &self,
        method: &str,
        form: &mut PhpArray,
        state: &mut FormState,
        ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        match method {
            // `resetForm()`.
            "resetForm" => {
                self.session.remove("locale_translate_filter");
                state.set_redirect("locale.translate_page", PhpArray::new());
                Ok(())
            }
            "submitForm" => self.submit_form(form, state, ctx).await,
            "validateForm" => self.validate_form(form, state, ctx).await,
            other => Err(rupal_form::FormError::UnknownCallback(format!("::{other}"))),
        }
    }
}

/// `locale_translate_edit_form`.
#[derive(Debug, Clone)]
pub struct TranslateEditForm {
    conn: Arc<Connection>,
    langcode: Option<String>,
    language_name: String,
    plurals: i64,
    strings: Vec<Row>,
    page: Option<String>,
}

#[async_trait]
impl FormInterface for TranslateEditForm {
    fn form_id(&self) -> String {
        "locale_translate_edit_form".into()
    }

    async fn build_form(
        &self,
        mut form: PhpArray,
        _state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<PhpArray> {
        let name = &self.language_name;
        form.insert(
            "#attached",
            Value::Array(arr(&[("library", list(&["locale/drupal.locale.admin"]))])),
        );
        form.insert(
            "langcode",
            Value::Array(arr(&[
                ("#type", Value::str("value")),
                (
                    "#value",
                    self.langcode.as_deref().map_or(Value::Null, Value::str),
                ),
            ])),
        );
        let mut header = PhpArray::new();
        header.push(t("Source string", &[]));
        header.push(t(
            "Translation for @language",
            &[("@language", Value::str(name))],
        ));
        let mut table = arr(&[
            ("#type", Value::str("table")),
            ("#tree", Value::Bool(true)),
            ("#language", Value::str(name)),
            ("#header", Value::Array(header)),
            ("#empty", t("No strings available.", &[])),
            (
                "#attributes",
                Value::Array(arr(&[("class", list(&["locale-translate-edit-table"]))])),
            ),
        ]);
        let built_in = || t("Built-in English", &[]);
        if let Some(langcode) = &self.langcode {
            for s in &self.strings {
                let source: Vec<&str> = s.source.split(DELIMITER).collect();
                let translation_text = s.translation.clone().unwrap_or_default();
                let translations: Vec<&str> = translation_text.split(DELIMITER).collect();
                let plural = source.len() > 1;
                let mut row = PhpArray::new();
                let mut original = if plural {
                    let prefix = format!(
                        "<span class=\"visually-hidden\">{}</span><span lang=\"en\">",
                        php::to_str(&t(
                            "Source string (@language)",
                            &[("@language", built_in())]
                        ))
                    );
                    let mut o = PhpArray::new();
                    o.push(Value::Array(arr(&[
                        ("#type", Value::str("item")),
                        ("#title", t("Singular form", &[])),
                        ("#plain_text", Value::str(source[0])),
                        ("#prefix", Value::str(&prefix)),
                        ("#suffix", Value::str("</span>")),
                    ])));
                    o.push(Value::Array(arr(&[("#markup", Value::str("<br>"))])));
                    o.push(Value::Array(arr(&[
                        ("#type", Value::str("item")),
                        ("#title", t("Plural form", &[])),
                        ("#plain_text", Value::str(source[1])),
                        ("#prefix", Value::str("<span lang=\"en\">")),
                        ("#suffix", Value::str("</span>")),
                    ])));
                    o
                } else {
                    arr(&[
                        ("#type", Value::str("item")),
                        (
                            "#title",
                            t("Source string (@language)", &[("@language", built_in())]),
                        ),
                        ("#title_display", Value::str("invisible")),
                        ("#plain_text", Value::str(source[0])),
                        ("#prefix", Value::str("<span lang=\"en\">")),
                        ("#suffix", Value::str("</span>")),
                    ])
                };
                if !s.context.is_empty() && s.context != "0" {
                    let mut context = PhpArray::new();
                    context.insert("context_title", t("In Context", &[]));
                    context.insert("context", Value::str(&s.context));
                    original.push(Value::Array(arr(&[
                        ("#type", Value::str("inline_template")),
                        (
                            "#template",
                            Value::str("<br><small>{{ context_title }}: <span lang=\"en\">{{ context }}</span></small>"),
                        ),
                        ("#context", Value::Array(context)),
                    ])));
                }
                row.insert("original", Value::Array(original));
                let words = i64::try_from(str_word_count(source[0])).unwrap_or(0);
                let rows = ((words + 11) / 12).min(10);
                let mut tr = PhpArray::new();
                let lang_attr = Value::Array(arr(&[("lang", Value::str(langcode))]));
                if plural {
                    for i in 0..self.plurals {
                        let title = if i == 0 {
                            t("Singular form", &[])
                        } else if self.plurals == 2 {
                            t("Plural form", &[])
                        } else {
                            #[allow(clippy::cast_precision_loss)]
                            let form = rupal_string_translation::format_plural(
                                i as f64,
                                "First plural form",
                                "@count. plural form",
                                "",
                                None,
                            );
                            php::t(&form, &[("@count", Value::Int(i))])
                        };
                        let prefix = if i == 0 {
                            format!(
                                "<span class=\"visually-hidden\">{}</span>",
                                php::to_str(&t(
                                    "Translated string (@language)",
                                    &[("@language", Value::str(name))]
                                ))
                            )
                        } else {
                            String::new()
                        };
                        let default = usize::try_from(i)
                            .ok()
                            .and_then(|i| translations.get(i))
                            .copied()
                            .unwrap_or_default();
                        tr.insert(
                            ArrayKey::Int(i),
                            Value::Array(arr(&[
                                ("#type", Value::str("textarea")),
                                ("#title", title),
                                ("#rows", Value::Int(rows)),
                                ("#default_value", Value::str(default)),
                                ("#attributes", lang_attr.clone()),
                                ("#prefix", Value::str(&prefix)),
                            ])),
                        );
                    }
                } else {
                    tr.insert(
                        ArrayKey::Int(0),
                        Value::Array(arr(&[
                            ("#type", Value::str("textarea")),
                            (
                                "#title",
                                t(
                                    "Translated string (@language)",
                                    &[("@language", Value::str(name))],
                                ),
                            ),
                            ("#title_display", Value::str("invisible")),
                            ("#rows", Value::Int(rows)),
                            ("#default_value", Value::str(translations[0])),
                            ("#attributes", lang_attr.clone()),
                        ])),
                    );
                }
                row.insert("translations", Value::Array(tr));
                table.insert(ArrayKey::Int(s.lid), Value::Array(row));
            }
        }
        let any = !self.strings.is_empty() && self.langcode.is_some();
        form.insert("strings", Value::Array(table));
        if any {
            let mut actions = arr(&[("#type", Value::str("actions"))]);
            actions.insert(
                "submit",
                Value::Array(arr(&[
                    ("#type", Value::str("submit")),
                    ("#value", t("Save translations", &[])),
                ])),
            );
            form.insert("actions", Value::Array(actions));
        }
        form.insert(
            "pager",
            Value::Array(arr(&[("#type", Value::str("pager"))])),
        );
        Ok(form)
    }

    async fn validate_form(
        &self,
        _form: &mut PhpArray,
        state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        let langcode = self.langcode.clone().unwrap_or_default();
        let Some(Value::Array(strings)) = state.get_value("strings").cloned() else {
            return Ok(());
        };
        for (lid, v) in strings.iter() {
            let Some(Value::Array(tr)) = v.as_array().and_then(|r| r.get("translations")).cloned()
            else {
                continue;
            };
            for (key, value) in tr.iter() {
                let value = php::to_str(value);
                if !xss::string_is_safe(&value) {
                    let lid = String::from_utf8_lossy(&lid.to_php_string()).into_owned();
                    let key = String::from_utf8_lossy(&key.to_php_string()).into_owned();
                    let message = t(
                        "The submitted string contains disallowed HTML: %string",
                        &[("%string", Value::str(&value))],
                    );
                    state.set_error_by_name(
                        &format!("strings][{lid}][translations][{key}"),
                        message.clone(),
                    )?;
                    state
                        .set_error_by_name(&format!("translations][{langcode}][{key}"), message)?;
                }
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
        let Some(langcode) = self.langcode.clone() else {
            return Ok(());
        };
        let Some(Value::Array(strings)) = state.get_value("strings").cloned() else {
            return Ok(());
        };
        let conn = &self.conn;
        let err = |e: crate::Error| rupal_form::FormError::Database(e.to_string());
        let mut updated: Vec<i64> = Vec::new();
        for (lid, v) in strings.iter() {
            let ArrayKey::Int(lid) = lid else { continue };
            let parts: Vec<String> = match v.as_array().and_then(|r| r.get("translations")) {
                Some(Value::Array(tr)) => tr.iter().map(|(_, x)| php::to_str(x)).collect(),
                _ => continue,
            };
            let delimited = parts.join(&DELIMITER.to_string());
            let joined = parts.concat();
            let existing = existing_translation(conn, *lid, &langcode)
                .await
                .map_err(err)?;
            let empty = joined.is_empty() || joined == "0";
            let changed = match &existing {
                Some(t) => *t != delimited,
                None => !empty,
            };
            if changed {
                if existing.is_some() {
                    storage::update_translation(conn, *lid, &langcode, &delimited, 1)
                        .await
                        .map_err(err)?;
                } else {
                    storage::insert_translation(conn, *lid, &langcode, &delimited, 1)
                        .await
                        .map_err(err)?;
                }
                updated.push(*lid);
            }
            if empty && existing.is_some() {
                storage::delete_translation(conn, *lid, &langcode)
                    .await
                    .map_err(err)?;
                updated.push(*lid);
            }
        }
        ctx.messenger
            .add_message(t("The strings have been saved.", &[]), "status");
        if let Some(page) = &self.page {
            let mut query = PhpArray::new();
            query.insert("page", Value::str(page));
            state.redirect = Some(rupal_routing::Url::from_route(
                "locale.translate_page",
                PhpArray::new(),
                arr(&[("query", Value::Array(query))]),
            ));
        }
        if !updated.is_empty() {
            rupal_cache::invalidate_tags_now(
                conn,
                &["rendered".into(), "locale".into(), "library_info".into()],
            )
            .await
            .map_err(|e| rupal_form::FormError::Database(e.to_string()))?;
            let names = crate::config::string_names(conn, &updated)
                .await
                .map_err(err)?;
            if !names.is_empty() {
                let mut manager = crate::config::LocaleConfigManager::load(conn)
                    .await
                    .map_err(err)?;
                manager
                    .update_config_translations(&names, std::slice::from_ref(&langcode))
                    .await
                    .map_err(err)?;
            }
        }
        Ok(())
    }
}

/// The translation of `lid` in `langcode` (`translated => TRUE`).
async fn existing_translation(
    conn: &Connection,
    lid: i64,
    langcode: &str,
) -> Result<Option<String>, crate::Error> {
    Ok(conn
        .fetch_field(
            "SELECT [translation] FROM {locales_target} WHERE [lid] = :lid AND [language] = :langcode",
            &rupal_database::args![":lid" => lid, ":langcode" => langcode],
        )
        .await?
        .and_then(|v| v.to_php_string()))
}

/// `LocaleController::translatePage()`.
#[plugin(Controller, id = "Drupal\\locale\\Controller\\LocaleController.translatePage", definition = ControllerDefinition {
    callable: Cow::Borrowed("\\Drupal\\locale\\Controller\\LocaleController::translatePage"),
})]
#[derive(Debug)]
pub struct TranslatePage;

impl CreatePlugin<Controller> for TranslatePage {
    fn create(_args: CreateArgs<'_, Controller>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

impl HtmlController for TranslatePage {
    fn main_content(&self, _ctx: &PageContext) -> Result<MainContent, PageError> {
        Err(PageError::NotImplemented(
            "the translate page needs the request".into(),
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
            let languages = language_options(ctx, translate_english);
            let values = filter_values(ctx, request, &languages);
            let language_name = values
                .langcode
                .as_ref()
                .and_then(|l| {
                    rupal_module_language::language::LanguageList::from_config(&ctx.config.objects)
                        .get(l)
                        .map(|l| l.name.clone())
                })
                .unwrap_or_else(|| "- None -".into());
            let plurals = match &values.langcode {
                Some(l) => crate::plural_formulae(&conn)
                    .await
                    .map_err(|e| PageError::Setup(e.to_string()))?
                    .get(l)
                    .map_or(2, |f| f.plurals),
                None => 2,
            };
            let strings = match &values.langcode {
                Some(l) => load_strings(&conn, ctx, &values, l).await?,
                None => Vec::new(),
            };
            let filter = TranslateFilterForm {
                session: Arc::clone(&request.services.session),
                languages,
                values: values.clone(),
                has_session_filter: request.services.session.has("locale_translate_filter"),
            };
            let edit = TranslateEditForm {
                conn: Arc::clone(&conn),
                langcode: values.langcode.clone(),
                language_name,
                plurals,
                strings,
                page: php::get(&request.query, "page").map(php::to_str),
            };
            // One `form_builder` for both forms: `Html::getUniqueId()` is
            // shared (the edit form's actions are `edit-actions--2`).
            let mut builder =
                rupal_form::FormBuilder::new(rupal_page::form::form_context(ctx, request));
            let mut build = PhpArray::new();
            for (key, form) in [
                ("filter", &filter as &dyn FormInterface),
                ("form", &edit as &dyn FormInterface),
            ] {
                match builder
                    .get_form(form, Vec::new())
                    .await
                    .map_err(|e| PageError::Setup(format!("form: {e}")))?
                {
                    rupal_form::BuildResult::Form(f) => {
                        build.insert(key, Value::Array(f));
                    }
                    rupal_form::BuildResult::Response(r) => {
                        return Ok(match r.location {
                            Some(location) => ControllerResponse::Redirect {
                                status: r.status,
                                location,
                            },
                            None => ControllerResponse::Response {
                                status: r.status,
                                body: r.content,
                            },
                        });
                    }
                }
            }
            Ok(ControllerResponse::Page(Box::new(MainContent {
                element: rupal_render::Element::from_php(&build)?,
                title: None,
                parameters: Vec::new(),
            })))
        })
    }
}
