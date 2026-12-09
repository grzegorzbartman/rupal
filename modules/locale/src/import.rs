//! `.po` import: what `drush locale:import <langcode> <file>` does
//! (`LocaleImportBatch`: `batchImport()` = `Gettext::fileToDatabase()` with
//! `PoDatabaseWriter`, `batchSave()`, `batchRefresh()`, `batchFinished()`).
//!
//! The configuration part of the refresh
//! (`LocaleConfigManager::updateConfigTranslations()` for the config objects
//! that use an imported string) and drush's second batch
//! ([`config_batch`], `locale_config_batch_update_components()`) run when
//! the caller passes a [`LocaleConfigManager`].
//! Not ported: the `locale_file` row of files named
//! `<project>-<version>.<langcode>.po`, the JavaScript translation files.

use rupal_component::gettext::{PoStreamReader, PoValue};
use rupal_database::{Connection, Value, args};
use rupal_logger::{DbLog, LogMeta, LogValue, RfcLogLevel};
use rupal_php_compat::{ArrayKey, PhpArray, Value as Php};

use crate::config::{LocaleConfigManager, string_names};
use crate::{Error, storage, xss};

/// `LocaleDefaultOptions::NOT_CUSTOMIZED`.
pub const NOT_CUSTOMIZED: i64 = 0;
/// `LocaleDefaultOptions::CUSTOMIZED`.
pub const CUSTOMIZED: i64 = 1;

/// The options of an import (`LocaleDefaultOptions::updateOptions()` plus
/// drush's `--type` and `--override`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportOptions {
    /// The language of the file.
    pub langcode: String,
    /// `customized` of the imported translations.
    pub customized: i64,
    /// `overwrite_options['not_customized']`.
    pub overwrite_not_customized: bool,
    /// `overwrite_options['customized']`.
    pub overwrite_customized: bool,
}

impl ImportOptions {
    /// The defaults of `locale.settings` (`translation.overwrite_*`).
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn defaults(conn: &Connection, langcode: &str) -> Result<Self, Error> {
        let storage = rupal_config::DatabaseStorage::new(conn);
        let settings = storage
            .read("", "locale.settings")
            .await
            .map_err(|e| Error::Other(e.to_string()))?;
        let flag = |key: &str| -> bool {
            let Some(Php::Array(s)) = &settings else {
                return false;
            };
            matches!(
                s.get("translation")
                    .and_then(Php::as_array)
                    .and_then(|t| t.get(key)),
                Some(Php::Bool(true) | Php::Int(1))
            )
        };
        Ok(Self {
            langcode: langcode.to_owned(),
            customized: NOT_CUSTOMIZED,
            overwrite_not_customized: flag("overwrite_not_customized"),
            overwrite_customized: flag("overwrite_customized"),
        })
    }

    /// drush `--override=none|customized|not-customized|all`.
    pub fn set_override(&mut self, value: &str) -> bool {
        let (n, c) = match value {
            "none" => (false, false),
            "customized" => (false, true),
            "not-customized" => (true, false),
            "all" => (true, true),
            _ => return false,
        };
        self.overwrite_not_customized = n;
        self.overwrite_customized = c;
        true
    }

    fn overwrite(&self, customized: i64) -> bool {
        if customized != 0 {
            self.overwrite_customized
        } else {
            self.overwrite_not_customized
        }
    }
}

/// `PoDatabaseWriter::getReport()`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Report {
    pub additions: i64,
    pub updates: i64,
    pub deletes: i64,
    pub skips: i64,
    /// The `lid`s of the strings that were added, updated, deleted or kept.
    pub strings: Vec<i64>,
}

/// Where the watchdog rows of an import come from.
#[derive(Debug, Clone, Default)]
pub struct LogSource {
    /// `request_uri` (drush: the `--uri` with a `/`).
    pub location: String,
    /// The client IP (drush: `127.0.0.1`).
    pub ip: String,
    /// The request time.
    pub timestamp: i64,
    /// The user (drush: 0).
    pub uid: u64,
}

async fn log(
    conn: &std::sync::Arc<Connection>,
    source: &LogSource,
    level: RfcLogLevel,
    message: &str,
    vars: Vec<(String, LogValue)>,
) -> Result<(), Error> {
    let meta = LogMeta {
        channel: "locale".into(),
        link: String::new(),
        uid: i64::try_from(source.uid).unwrap_or(0),
        request_uri: source.location.clone(),
        referer: String::new(),
        ip: source.ip.clone(),
        timestamp: source.timestamp,
    };
    DbLog::new(std::sync::Arc::clone(conn))
        .log(level, message, &vars, &meta)
        .await
        .map_err(|e| Error::Other(e.to_string()))?;
    Ok(())
}

/// A state value (`key_value`, collection `state`), unserialized.
async fn state_get(conn: &Connection, name: &str) -> Result<Option<Php>, Error> {
    let raw = conn
        .fetch_field(
            "SELECT [value] FROM {key_value} WHERE [collection] = 'state' AND [name] = :name",
            &args![":name" => name],
        )
        .await?;
    Ok(raw
        .and_then(|v| match v {
            Value::Bytes(b) => Some(b),
            Value::Str(s) => Some(s.into_bytes()),
            _ => None,
        })
        // PHP format, or JSON after an import.
        .and_then(|b| rupal_keyvalue::decode_stored_php(&b).ok()))
}

/// `State::set()`: a PHP-serialized `key_value` row.
async fn state_set(conn: &Connection, name: &str, value: &Php) -> Result<(), Error> {
    let bytes = rupal_php_compat::serialize(value);
    let exists = conn
        .fetch_field(
            "SELECT COUNT(*) FROM {key_value} WHERE [collection] = 'state' AND [name] = :name",
            &args![":name" => name],
        )
        .await?
        .and_then(|v| v.as_i64())
        .unwrap_or(0)
        > 0;
    if exists {
        conn.query(
            "UPDATE {key_value} SET [value] = :value WHERE [collection] = 'state' AND [name] = :name",
            &args![":value" => Value::Bytes(bytes), ":name" => name],
        )
        .await?;
    } else {
        let mut q = conn.insert("key_value");
        q.set([
            ("collection", Value::from("state")),
            ("name", Value::from(name)),
            ("value", Value::Bytes(bytes)),
        ]);
        conn.execute_insert(&q).await?;
    }
    Ok(())
}

/// `PluralFormula::setPluralFormula($langcode, $nplurals, $formula)`.
async fn set_plural_formula(
    conn: &Connection,
    langcode: &str,
    forms: &rupal_component::gettext::PluralForms,
) -> Result<(), Error> {
    let mut all = match state_get(conn, "locale.translation.formulae").await? {
        Some(Php::Array(a)) => a,
        _ => PhpArray::new(),
    };
    let mut formula = PhpArray::new();
    for (n, i) in &forms.plurals {
        formula.insert(ArrayKey::Int(i64::from(*n)), Php::Int(*i));
    }
    formula.insert("default", Php::Int(forms.default));
    let mut entry = PhpArray::new();
    entry.insert("plurals", Php::str(&forms.nplurals));
    entry.insert("formula", Php::Array(formula));
    all.insert(langcode, Php::Array(entry));
    state_set(conn, "locale.translation.formulae", &Php::Array(all)).await
}

/// `PoDatabaseWriter::importString()`.
async fn import_string(
    conn: &std::sync::Arc<Connection>,
    options: &ImportOptions,
    source_log: &LogSource,
    source: &str,
    context: &str,
    translation: &str,
    report: &mut Report,
) -> Result<(), Error> {
    let langcode = options.langcode.as_str();
    let existing = storage::find(conn, langcode, source, context).await?;
    // PHP `!empty($translation)`.
    if !translation.is_empty() && translation != "0" {
        if !xss::string_is_safe(translation) {
            log(
                conn,
                source_log,
                RfcLogLevel::Error,
                "Import of string \"%string\" was skipped because of disallowed or malformed HTML.",
                vec![("%string".into(), LogValue::Str(translation.to_owned()))],
            )
            .await?;
            report.skips += 1;
            return Ok(());
        }
        match existing {
            Some(s) if s.translation.is_none() => {
                storage::insert_translation(conn, s.lid, langcode, translation, options.customized)
                    .await?;
                report.additions += 1;
                report.strings.push(s.lid);
            }
            Some(s) => {
                if options.overwrite(s.customized) {
                    storage::update_translation(
                        conn,
                        s.lid,
                        langcode,
                        translation,
                        options.customized,
                    )
                    .await?;
                    report.updates += 1;
                }
                report.strings.push(s.lid);
            }
            None => {
                let lid = storage::insert_source(conn, source, context).await?;
                storage::insert_translation(conn, lid, langcode, translation, options.customized)
                    .await?;
                report.additions += 1;
                report.strings.push(lid);
            }
        }
    } else if let Some(s) = existing
        && s.translation.is_some()
        && options.overwrite(s.customized)
    {
        storage::delete_translation(conn, s.lid, langcode).await?;
        report.deletes += 1;
        report.strings.push(s.lid);
    }
    Ok(())
}

/// `drush locale:import <langcode> <file>`: imports `data` (the `.po` file
/// at `uri`, named in log messages) into the language of `options`.
///
/// # Errors
///
/// A malformed file (`Missing or malformed header.`, a reader error) or a
/// database error.
pub async fn import_po(
    conn: &std::sync::Arc<Connection>,
    uri: &str,
    data: Vec<u8>,
    options: &ImportOptions,
    log_source: &LogSource,
    config: Option<&mut LocaleConfigManager<'_>>,
) -> Result<Report, Error> {
    import_po_counted(conn, uri, data, options, log_source, config)
        .await
        .map(|(report, _)| report)
}

/// [`import_po`] with `stats['config']` of the refresh step (`None`: no
/// string was imported, or no configuration step).
///
/// # Errors
///
/// As [`import_po`].
pub async fn import_po_counted(
    conn: &std::sync::Arc<Connection>,
    uri: &str,
    data: Vec<u8>,
    options: &ImportOptions,
    log_source: &LogSource,
    config: Option<&mut LocaleConfigManager<'_>>,
) -> Result<(Report, Option<i64>), Error> {
    let mut reader = PoStreamReader::open(data, Some(options.langcode.clone()))
        .map_err(|e| Error::Other(e.to_string()))?;
    let Some(header) = reader.header().cloned() else {
        return Err(Error::Other("Missing or malformed header.".into()));
    };
    // PoDatabaseWriter::setHeader(): `locale.translation.plurals` is never
    // set in Drupal 12, so the formula of the header is always stored.
    if let Some(forms) = header
        .parse_plural_forms()
        .map_err(|e| Error::Other(e.to_string()))?
    {
        set_plural_formula(conn, &options.langcode, &forms).await?;
    }
    let mut report = Report::default();
    let tx = conn.start_transaction(None).await?;
    while let Some(item) = reader
        .read_item()
        .map_err(|e| Error::Other(e.to_string()))?
    {
        let source = item
            .source
            .as_ref()
            .map(PoValue::joined)
            .unwrap_or_default();
        let translation = item
            .translation
            .as_ref()
            .map(PoValue::joined)
            .unwrap_or_default();
        import_string(
            conn,
            options,
            log_source,
            &source,
            &item.context,
            &translation,
            &mut report,
        )
        .await?;
    }
    tx.commit(conn).await?;
    let config_count = refresh(conn, &options.langcode, &report, config).await?;
    finished(conn, uri, &report, log_source, config_count).await?;
    Ok((report, config_count))
}

/// `formatPlural($count, $singular, $plural, $args)` as safe markup.
fn plural(count: i64, singular: &str, plural: &str, args: &[(&str, Php)]) -> Php {
    let template =
        rupal_string_translation::format_plural(count as f64, singular, plural, "", None);
    let mut all = vec![("@count", Php::Int(count))];
    all.extend(args.iter().cloned());
    rupal_render::markup::markup_value(&rupal_form::php::format(&template, &all))
}

/// The messages of `LocaleImportBatch::batchFinished()` for one imported
/// file (`dblog_url`: the "See the log" link when dblog is enabled and the
/// user may access site reports) and of `LocaleConfigBatch::batchFinished()`
/// when the refresh step ran (`config_count`).
pub fn import_messages(
    messenger: &dyn rupal_form::Messenger,
    report: &Report,
    config_count: Option<i64>,
    dblog_url: Option<&str>,
) {
    messenger.add_message(
        plural(
            1,
            "@count translation file imported. %number translations were added, %update translations were updated and %delete translations were removed.",
            "@count translation files imported. %number translations were added, %update translations were updated and %delete translations were removed.",
            &[
                ("%number", Php::Int(report.additions)),
                ("%update", Php::Int(report.updates)),
                ("%delete", Php::Int(report.deletes)),
            ],
        ),
        "status",
    );
    if report.skips > 0 {
        let message = match dblog_url {
            Some(url) => plural(
                report.skips,
                "@count translation string was skipped because of disallowed or malformed HTML. <a href=\":url\">See the log</a> for details.",
                "@count translation strings were skipped because of disallowed or malformed HTML. <a href=\":url\">See the log</a> for details.",
                &[(":url", Php::str(url))],
            ),
            None => plural(
                report.skips,
                "@count translation string was skipped because of disallowed or malformed HTML. See the log for details.",
                "@count translation strings were skipped because of disallowed or malformed HTML. See the log for details.",
                &[],
            ),
        };
        messenger.add_message(message, "warning");
    }
    if let Some(count) = config_count {
        config_finished_message(messenger, count);
    }
}

/// The message of `LocaleConfigBatch::batchFinished()`.
pub fn config_finished_message(messenger: &dyn rupal_form::Messenger, count: i64) {
    use rupal_form::php::t;
    if count > 0 {
        messenger.add_message(
            t(
                "The configuration was successfully updated. There are %number configuration objects updated.",
                &[("%number", Php::Int(count))],
            ),
            "status",
        );
    } else {
        messenger.add_message(
            t("No configuration objects have been updated.", &[]),
            "status",
        );
    }
}

/// `batchImport()` of a file that does not import (its exception branch)
/// and `batchFinished()` with `failed_files`: the log row and the error.
///
/// # Errors
///
/// A database error.
pub async fn failed_file(
    conn: &std::sync::Arc<Connection>,
    uri: &str,
    source: &LogSource,
    messenger: &dyn rupal_form::Messenger,
    dblog_url: Option<&str>,
) -> Result<(), Error> {
    log(
        conn,
        source,
        RfcLogLevel::Notice,
        "Unable to import translations file: @file",
        vec![("@file".into(), LogValue::Str(uri.to_owned()))],
    )
    .await?;
    let message = match dblog_url {
        Some(url) => plural(
            1,
            "@count translation file could not be imported. <a href=\":url\">See the log</a> for details.",
            "@count translation files could not be imported. <a href=\":url\">See the log</a> for details.",
            &[(":url", Php::str(url))],
        ),
        None => plural(
            1,
            "@count translation file could not be imported. See the log for details.",
            "@count translation files could not be imported. See the log for details.",
            &[],
        ),
    };
    messenger.add_message(message, "error");
    Ok(())
}

/// `LocaleImportBatch::batchRefresh()`: JavaScript translations of the
/// language are rebuilt on the next page when an imported string is a
/// JavaScript string; the caches with the tags `rendered`, `locale`,
/// `library_info` are invalidated (`LocaleTranslationCacheTag`); the config
/// objects with a `configuration` location of an imported string get their
/// translations updated (with `config`). Returns `stats['config']` (`None`:
/// no string was imported, or no configuration step).
async fn refresh(
    conn: &Connection,
    langcode: &str,
    report: &Report,
    config: Option<&mut LocaleConfigManager<'_>>,
) -> Result<Option<i64>, Error> {
    let mut lids = report.strings.clone();
    lids.sort_unstable();
    lids.dedup();
    if lids.is_empty() {
        return Ok(None);
    }
    let mut config_count = None;
    if let Some(manager) = config {
        // `array_unique()` keeps the first occurrence: import order.
        let mut seen = std::collections::HashSet::new();
        let ordered: Vec<i64> = report
            .strings
            .iter()
            .copied()
            .filter(|l| seen.insert(*l))
            .collect();
        let mut count = 0;
        for chunk in ordered.chunks(100) {
            for name in string_names(conn, chunk).await? {
                count += manager
                    .update_config_translations(&[name], &[langcode.to_owned()])
                    .await?;
            }
        }
        config_count = Some(count);
    }
    let mut js = false;
    for chunk in lids.chunks(100) {
        js |= storage::any_location(conn, chunk, "javascript").await?;
    }
    if js {
        let mut parsed = match state_get(conn, "system.javascript_parsed").await? {
            Some(Php::Array(a)) => a,
            _ => PhpArray::new(),
        };
        parsed.insert(format!("refresh:{langcode}").as_str(), Php::str("waiting"));
        state_set(conn, "system.javascript_parsed", &Php::Array(parsed)).await?;
    }
    rupal_cache::invalidate_tags_now(
        conn,
        &["rendered".into(), "locale".into(), "library_info".into()],
    )
    .await
    .map_err(|e| Error::Other(e.to_string()))?;
    Ok(config_count)
}

/// `LocaleImportBatch::batchFinished()`.
async fn finished(
    conn: &std::sync::Arc<Connection>,
    uri: &str,
    report: &Report,
    source: &LogSource,
    config_count: Option<i64>,
) -> Result<(), Error> {
    log(
        conn,
        source,
        RfcLogLevel::Notice,
        "Translations imported: %number added, %update updated, %delete removed.",
        vec![
            ("%number".into(), LogValue::Int(report.additions)),
            ("%update".into(), LogValue::Int(report.updates)),
            ("%delete".into(), LogValue::Int(report.deletes)),
        ],
    )
    .await?;
    if report.skips > 0 {
        log(
            conn,
            source,
            RfcLogLevel::Warning,
            "@count disallowed HTML string(s) in files: @files.",
            vec![
                ("@count".into(), LogValue::Int(report.skips)),
                ("@files".into(), LogValue::Str(uri.to_owned())),
            ],
        )
        .await?;
    }
    // `LocaleConfigBatch::batchFinished()`: how many config objects the
    // refresh updated.
    if let Some(count) = config_count {
        config_finished(conn, source, count).await?;
    }
    Ok(())
}

/// `LocaleConfigBatch::batchFinished()`.
async fn config_finished(
    conn: &std::sync::Arc<Connection>,
    source: &LogSource,
    count: i64,
) -> Result<(), Error> {
    if count > 0 {
        log(
            conn,
            source,
            RfcLogLevel::Notice,
            "The configuration was successfully updated. %number configuration objects updated.",
            vec![("%number".into(), LogValue::Int(count))],
        )
        .await
    } else {
        log(
            conn,
            source,
            RfcLogLevel::Notice,
            "No configuration objects have been updated.",
            Vec::new(),
        )
        .await
    }
}

/// drush's second batch after an import
/// (`locale_config_batch_update_components($options, [$langcode])`,
/// `LocaleConfigBatch::buildBatch()`): every shipped config object, 20 per
/// operation, then `batchFinished()`. Returns the number of config objects
/// updated.
///
/// # Errors
///
/// A database error or a shipped file that does not parse.
pub async fn config_batch(
    conn: &std::sync::Arc<Connection>,
    manager: &mut LocaleConfigManager<'_>,
    langcodes: &[String],
    source: &LogSource,
) -> Result<i64, Error> {
    let names = manager.component_names();
    if langcodes.is_empty() || names.is_empty() {
        return Ok(0);
    }
    let mut count = 0;
    for chunk in names.chunks(20) {
        count += manager.update_config_translations(chunk, langcodes).await?;
    }
    config_finished(conn, source, count).await?;
    Ok(count)
}
