//! Port of the Drupal core module `locale` (`docs/guides/modules/locale.md`).
//!
//! - [`LocaleTranslation`]: the `string_translator.locale.lookup` service
//!   (`LocaleTranslation` + `LocaleLookup`): the translations of one
//!   language from `locales_source`/`locales_target`, with the plural
//!   formula of the language (`locale.translation.formulae`). Registered as
//!   a [`rupal_page::locale::StringTranslatorProvider`].
//! - [`import`]: the `.po` import (`Gettext::fileToDatabase()`,
//!   `PoDatabaseWriter`, the import batch of `drush locale:import`).
//! - [`xss`]: the port of `LocaleXss::stringIsSafe()`.
//! - [`storage`]: the `locales_*` rows of `StringDatabaseStorage`.
//! - [`import_form`], [`export`]: the import and export forms.
//! - [`translate`]: the user interface translation page
//!   (`locale.translate_page`).
//! - [`status`]: the translation status report (`locale.translate_status`)
//!   and the theme hooks of locale.
//! - [`help`]: the port of `LocaleHooks::help()`.
//!
//! PHP's `LocaleLookup` reads one string per cache miss and keeps the
//! strings of a request in the `cache_default` item
//! `locale:<langcode>:<context>:<roles>`; it also writes a `locales_source`
//! row (with a `path` location) for every string it does not know. Rupal
//! loads every translation of the interface language once per process and
//! reloads it when the `locale` cache tag changes; it writes no cache item
//! and no source row on a miss.

rupal_hook::module!("locale");

pub mod config;
pub mod export;
pub mod import;
pub mod import_form;
pub mod language_add;
pub mod language_delete;
pub mod settings_form;
pub mod status;
pub mod storage;
pub mod translate;
pub mod xss;

use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex};

use rupal_database::{Connection, args};
use rupal_php_compat::{ArrayKey, Value as Php};
use rupal_string_translation::{DELIMITER, PluralFormula, StringTranslator};

/// The translations of one language.
#[derive(Debug, Default)]
pub struct LocaleTranslation {
    langcode: String,
    /// (context, source) → translation (non-empty).
    strings: HashMap<(String, String), String>,
    formula: Option<PluralFormula>,
}

impl LocaleTranslation {
    /// The translations of `langcode` from rows of (source, context,
    /// translation) and the plural formula.
    #[must_use]
    pub fn new(
        langcode: &str,
        rows: impl IntoIterator<Item = (String, String, String)>,
        formula: Option<PluralFormula>,
    ) -> Self {
        let count = regex::Regex::new(r"@count\[\d+\]").ok();
        let strings = rows
            .into_iter()
            // `!empty($translation->translation)`: '' and '0' are no
            // translation.
            .filter(|(_, _, t)| !t.is_empty() && t != "0")
            .map(|(source, context, mut t)| {
                // Community translations may hold `@count[2]`.
                if t.contains(DELIMITER)
                    && let Some(re) = &count
                {
                    t = re.replace_all(&t, "@count").into_owned();
                }
                ((context, source), t)
            })
            .collect();
        Self {
            langcode: langcode.to_owned(),
            strings,
            formula,
        }
    }

    /// The number of translated strings.
    #[must_use]
    pub fn len(&self) -> usize {
        self.strings.len()
    }

    /// No translated string.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.strings.is_empty()
    }
}

impl StringTranslator for LocaleTranslation {
    fn get_string_translation(
        &self,
        langcode: &str,
        source: &str,
        context: &str,
    ) -> Option<String> {
        // Strings of other languages than the request's are not loaded
        // (a gap for `$options['langcode']`).
        if langcode != self.langcode {
            return None;
        }
        self.strings
            .get(&(context.to_owned(), source.to_owned()))
            .cloned()
    }

    fn plural_formula(&self, langcode: &str) -> Option<&PluralFormula> {
        if langcode == self.langcode {
            self.formula.as_ref()
        } else {
            None
        }
    }
}

/// An error of the locale module.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("database: {0}")]
    Database(#[from] rupal_database::Error),
    #[error("{0}")]
    Other(String),
}

/// `locale.translation.formulae` of the state: langcode → formula.
///
/// # Errors
///
/// A database error.
pub async fn plural_formulae(conn: &Connection) -> Result<BTreeMap<String, PluralFormula>, Error> {
    let raw = conn
        .fetch_field(
            "SELECT [value] FROM {key_value} WHERE [collection] = 'state' AND [name] = 'locale.translation.formulae'",
            &args![],
        )
        .await?;
    let mut out = BTreeMap::new();
    let Some(raw) = raw.and_then(|v| match v {
        rupal_database::Value::Bytes(b) => Some(b),
        rupal_database::Value::Str(s) => Some(s.into_bytes()),
        _ => None,
    }) else {
        return Ok(out);
    };
    // PHP format, or JSON after an import.
    let Ok(Php::Array(all)) = rupal_keyvalue::decode_stored_php(&raw) else {
        return Ok(out);
    };
    for (k, v) in all.iter() {
        let Php::Array(entry) = v else { continue };
        let plurals = entry.get("plurals").map_or(2, php_int);
        let mut formula = BTreeMap::new();
        let mut default = 0;
        if let Some(Php::Array(f)) = entry.get("formula") {
            for (n, i) in f.iter() {
                match n {
                    ArrayKey::Int(n) => {
                        formula.insert(*n, php_int(i));
                    }
                    ArrayKey::Str(s) if s.as_slice() == b"default" => default = php_int(i),
                    ArrayKey::Str(_) => {}
                }
            }
        }
        out.insert(
            String::from_utf8_lossy(&k.to_php_string()).into_owned(),
            PluralFormula {
                plurals,
                formula,
                default,
            },
        );
    }
    Ok(out)
}

fn php_int(v: &Php) -> i64 {
    match v {
        Php::Int(i) => *i,
        Php::String(s) => String::from_utf8_lossy(s).trim().parse().unwrap_or(0),
        Php::Bool(b) => i64::from(*b),
        _ => 0,
    }
}

/// `locale.settings:translate_english`.
/// `LocaleLanguages::isTranslatable()` of the configurable languages
/// (not English unless `translate_english`): (ID, name) in `getLanguages()`
/// order.
#[must_use]
pub fn translatable_languages(
    list: &rupal_module_language::language::LanguageList,
    translate_english: bool,
) -> Vec<(String, String)> {
    list.configurable()
        .filter(|l| l.id != "en" || translate_english)
        .map(|l| (l.id.clone(), l.name.clone()))
        .collect()
}

pub(crate) async fn translate_english(conn: &Connection) -> bool {
    let storage = rupal_config::DatabaseStorage::new(conn);
    match storage.read("", "locale.settings").await {
        Ok(Some(Php::Array(a))) => matches!(
            a.get("translate_english"),
            Some(Php::Bool(true) | Php::Int(1))
        ),
        _ => false,
    }
}

/// The `locale` cache tag counter: imports and translation saves
/// invalidate it (`LocaleTranslationCacheTag`).
async fn locale_tag(conn: &Connection) -> Result<i64, Error> {
    Ok(conn
        .fetch_field(
            "SELECT [invalidations] FROM {cachetags} WHERE [tag] = 'locale'",
            &args![],
        )
        .await?
        .and_then(|v| v.as_i64())
        .unwrap_or(0))
}

type Loaded = (i64, Arc<LocaleTranslation>);

/// Loaded languages: (database, langcode) → (tag counter, translations).
static LOADED: Mutex<Option<HashMap<(String, String), Loaded>>> = Mutex::new(None);

/// The translations of `langcode` (`None` for English unless
/// `translate_english`, and for `system`).
///
/// # Errors
///
/// A database error.
pub async fn load_translation(
    conn: &Connection,
    langcode: &str,
) -> Result<Option<Arc<LocaleTranslation>>, Error> {
    if langcode == "system" || (langcode == "en" && !translate_english(conn).await) {
        return Ok(None);
    }
    let tag = locale_tag(conn).await?;
    let key = (conn.database().to_owned(), langcode.to_owned());
    if let Some((t, loaded)) = LOADED
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .as_ref()
        .and_then(|m| m.get(&key))
        && *t == tag
    {
        return Ok(Some(Arc::clone(loaded)));
    }
    let rows = conn
        .fetch_all(
            "SELECT s.[source], s.[context], t.[translation] FROM {locales_source} s \
             INNER JOIN {locales_target} t ON t.[lid] = s.[lid] WHERE t.[language] = :langcode",
            &args![":langcode" => langcode],
        )
        .await?;
    let text = |r: &rupal_database::Row, c: &str| {
        r.get(c)
            .and_then(rupal_database::Value::to_php_string)
            .unwrap_or_default()
    };
    let rows: Vec<(String, String, String)> = rows
        .iter()
        .map(|r| {
            (
                text(r, "source"),
                text(r, "context"),
                text(r, "translation"),
            )
        })
        .collect();
    let formula = plural_formulae(conn).await?.remove(langcode);
    let loaded = Arc::new(LocaleTranslation::new(langcode, rows, formula));
    LOADED
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .get_or_insert_with(HashMap::new)
        .insert(key, (tag, Arc::clone(&loaded)));
    Ok(Some(loaded))
}

fn load(
    req: rupal_page::locale::TranslatorRequest<'_>,
) -> rupal_page::locale::TranslatorFuture<'_> {
    Box::pin(async move {
        let t = load_translation(req.conn, req.langcode)
            .await
            .map_err(|e| e.to_string())?;
        Ok(t.map(|t| t as Arc<dyn StringTranslator>))
    })
}

inventory::submit! {
    rupal_page::locale::StringTranslatorProvider {
        module: "locale",
        priority: 30,
        load,
    }
}

/// `LocaleHooks::help()`.
#[rupal_hook::hook(rupal_page::help::Help)]
pub fn help(args: &mut rupal_page::help::HelpArgs<'_>) -> rupal_page::help::HelpOutput {
    let export = args.url("/admin/config/regional/translate/export");
    Ok(match args.route_name {
        "entity.configurable_language.collection" => Some(format!(
            "<p>{}</p>",
            rupal_page::help::t(
                "Interface translations are automatically imported when a language is added, or when new modules or themes are installed. The report <a href=\":update\">Available translation updates</a> shows the status. Interface text can be customized in the <a href=\":translate\">user interface translation</a> page.",
                &[
                    (
                        ":update",
                        rupal_php_compat::Value::str(&args.url("/admin/reports/translations"))
                    ),
                    (
                        ":translate",
                        rupal_php_compat::Value::str(&args.url("/admin/config/regional/translate"))
                    ),
                ],
            )
        )),
        "locale.translate_page" => Some(format!(
            "<p>{}</p>",
            rupal_page::help::t(
                "This page allows a translator to search for specific translated and untranslated strings, and is used when creating or editing translations. (Note: Because translation tasks involve many strings, it may be more convenient to <a title=\"User interface translation export\" href=\":export\">export</a> strings for offline editing in a desktop Gettext translation editor.) Searches may be limited to strings in a specific language.",
                &[(":export", rupal_php_compat::Value::str(&export))],
            )
        )),
        "locale.translate_export" => Some(format!(
            "<p>{}</p>",
            rupal_page::help::t(
                "This page exports the translated strings used by your site. An export file may be in Gettext Portable Object (<em>.po</em>) form, which includes both the original string and the translation (used to share translations with others), or in Gettext Portable Object Template (<em>.pot</em>) form, which includes the original strings only (used to create new translations with a Gettext translation editor).",
                &[],
            )
        )),
        _ => None,
    })
}

// Config schema and default config of the module.
mod config_schema;
rupal_config::default_config!("locale", include_str!("../default_config/locale.yml"));

// Update registrations of the module.
mod updates;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lookup_by_context_and_language() {
        let t = LocaleTranslation::new(
            "de",
            [
                ("Log in".into(), String::new(), "Anmelden".into()),
                ("January".into(), "Long month name".into(), "Januar".into()),
                ("Empty".into(), String::new(), String::new()),
                (
                    "1 item\u{3}@count items".into(),
                    String::new(),
                    "1 Element\u{3}@count[2] Elemente".into(),
                ),
            ],
            None,
        );
        assert_eq!(t.len(), 3);
        assert_eq!(
            t.get_string_translation("de", "Log in", "").as_deref(),
            Some("Anmelden")
        );
        assert_eq!(t.get_string_translation("pl", "Log in", ""), None);
        assert_eq!(t.get_string_translation("de", "January", ""), None);
        assert_eq!(t.get_string_translation("de", "Empty", ""), None);
        assert_eq!(
            t.get_string_translation("de", "1 item\u{3}@count items", "")
                .as_deref(),
            Some("1 Element\u{3}@count Elemente")
        );
    }
}
