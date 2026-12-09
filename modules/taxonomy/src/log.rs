//! The `taxonomy` channel rows of the term and vocabulary forms (dblog's
//! `watchdog`):
//!
//! - `TermForm::save()`: info "Created new term %term." / "Updated term
//!   %term." with `%term` the name and the term's edit link;
//! - `TermDeleteForm` (`ContentEntityDeleteForm::logDeletionMessage()`):
//!   info "The @entity-type %label has been deleted." with the singular label
//!   "taxonomy term" (a `TranslatableMarkup`);
//! - `VocabularyForm::save()`: notice "Created new vocabulary %name." /
//!   "Updated vocabulary %name." with the vocabulary's edit link;
//! - `VocabularyDeleteForm` (`EntityDeleteFormTrait::logDeletionMessage()`):
//!   info "The @entity-type %label has been deleted." with "vocabulary";
//! - `VocabularyResetForm::submitForm()`: notice "Reset vocabulary %name to
//!   alphabetical order.".
//!
//! The `link` context key is the `link` column, not a variable
//! (`LogMessageParser` keeps only `@`, `%` and `:` keys).

use std::sync::Arc;

use rupal_logger::{LogValue, RfcLogLevel};
use rupal_page::config_entity::LogContext;

/// The logger channel (`$this->logger('taxonomy')`, and the provider of
/// both entity types for the delete forms).
pub const CHANNEL: &str = "taxonomy";

/// One `watchdog` row of a taxonomy form.
#[derive(Debug, Clone, PartialEq)]
pub struct LogEntry {
    /// The severity.
    pub level: RfcLogLevel,
    /// The message with its placeholders.
    pub message: &'static str,
    /// The placeholder values.
    pub variables: Vec<(String, LogValue)>,
    /// The `link` column (HTML).
    pub link: String,
}

impl LogEntry {
    /// Writes the row (nothing without dblog).
    pub async fn write(&self, log: &LogContext, conn: &Arc<rupal_database::Connection>) {
        log.log_values(
            conn,
            self.level,
            CHANNEL,
            self.message,
            &self.variables,
            &self.link,
        )
        .await;
    }
}

/// `$entity->toLink($this->t('Edit'), 'edit-form')->toString()`. A content
/// entity's link has its language as `hreflang` (`EntityBase::toUrl()` sets
/// the `language` option for every relation but the collection and add
/// forms); a config entity's has none (`ConfigEntityBase::toUrl()` sets the
/// option to `NULL`).
fn edit_link(href: &str, langcode: Option<&str>) -> String {
    let hreflang = langcode.map_or_else(String::new, |l| {
        format!(" hreflang=\"{}\"", rupal_component::html::escape(l))
    });
    format!(
        "<a href=\"{}\"{hreflang}>{}</a>",
        rupal_component::html::escape(href),
        rupal_component::html::escape(&rupal_form::php::to_str(&rupal_form::php::t("Edit", &[])))
    )
}

/// `TermForm::save()`.
#[must_use]
pub fn term_saved(insert: bool, name: &str, tid: i64, langcode: &str) -> LogEntry {
    LogEntry {
        level: RfcLogLevel::Info,
        message: if insert {
            "Created new term %term."
        } else {
            "Updated term %term."
        },
        variables: vec![("%term".into(), LogValue::Str(name.to_owned()))],
        link: edit_link(&format!("/taxonomy/term/{tid}/edit"), Some(langcode)),
    }
}

/// [`term_saved`] with the edit form path of the term's language
/// (`/es/taxonomy/term/{tid}/edit` for a Spanish translation).
#[must_use]
pub fn term_saved_at(insert: bool, name: &str, edit_path: &str, langcode: &str) -> LogEntry {
    LogEntry {
        level: RfcLogLevel::Info,
        message: if insert {
            "Created new term %term."
        } else {
            "Updated term %term."
        },
        variables: vec![("%term".into(), LogValue::Str(name.to_owned()))],
        link: edit_link(edit_path, Some(langcode)),
    }
}

/// `ContentEntityDeleteForm::logDeletionMessage()` of a translation.
#[must_use]
pub fn term_translation_deleted(name: &str, language: &str) -> LogEntry {
    LogEntry {
        level: RfcLogLevel::Info,
        message: "The @entity-type %label @language translation has been deleted.",
        variables: vec![
            (
                "@entity-type".into(),
                LogValue::Translatable("taxonomy term".to_owned()),
            ),
            ("%label".into(), LogValue::Str(name.to_owned())),
            ("@language".into(), LogValue::Str(language.to_owned())),
        ],
        link: String::new(),
    }
}

/// `ContentEntityDeleteForm::logDeletionMessage()` of a term (the default
/// translation).
#[must_use]
pub fn term_deleted(name: &str) -> LogEntry {
    deleted("taxonomy term", name)
}

/// `VocabularyForm::save()`.
#[must_use]
pub fn vocabulary_saved(insert: bool, name: &str, vid: &str) -> LogEntry {
    LogEntry {
        level: RfcLogLevel::Notice,
        message: if insert {
            "Created new vocabulary %name."
        } else {
            "Updated vocabulary %name."
        },
        variables: vec![("%name".into(), LogValue::Str(name.to_owned()))],
        link: edit_link(&format!("/admin/structure/taxonomy/manage/{vid}"), None),
    }
}

/// `EntityDeleteFormTrait::logDeletionMessage()` of a vocabulary.
#[must_use]
pub fn vocabulary_deleted(name: &str) -> LogEntry {
    deleted("vocabulary", name)
}

/// `VocabularyResetForm::submitForm()`.
#[must_use]
pub fn vocabulary_reset(name: &str) -> LogEntry {
    LogEntry {
        level: RfcLogLevel::Notice,
        message: "Reset vocabulary %name to alphabetical order.",
        variables: vec![("%name".into(), LogValue::Str(name.to_owned()))],
        link: String::new(),
    }
}

fn deleted(singular_label: &str, label: &str) -> LogEntry {
    LogEntry {
        level: RfcLogLevel::Info,
        message: "The @entity-type %label has been deleted.",
        variables: vec![
            (
                "@entity-type".into(),
                LogValue::Translatable(singular_label.to_owned()),
            ),
            ("%label".into(), LogValue::Str(label.to_owned())),
        ],
        link: String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rupal_logger::serialize_variables;

    /// The rows PHP wrote on the reference site in the taxonomy journey
    /// (`parity/journeys/taxonomy`, 2026-12-06, label `php`, terms 26 and
    /// 27): type `taxonomy`, severity, message, `variables` and `link`.
    #[test]
    fn term_rows_are_phps() {
        let created = term_saved(true, "cmt2-tax-php-parent", 26, "en");
        assert_eq!(created.level as u8, 6);
        assert_eq!(created.message, "Created new term %term.");
        assert_eq!(
            serialize_variables(&created.variables),
            b"a:1:{s:5:\"%term\";s:19:\"cmt2-tax-php-parent\";}"
        );
        assert_eq!(
            created.link,
            "<a href=\"/taxonomy/term/26/edit\" hreflang=\"en\">Edit</a>"
        );
        let updated = term_saved(false, "cmt2-tax-php-child-edited", 27, "en");
        assert_eq!(updated.level as u8, 6);
        assert_eq!(updated.message, "Updated term %term.");
        assert_eq!(
            serialize_variables(&updated.variables),
            b"a:1:{s:5:\"%term\";s:25:\"cmt2-tax-php-child-edited\";}"
        );
        assert_eq!(
            updated.link,
            "<a href=\"/taxonomy/term/27/edit\" hreflang=\"en\">Edit</a>"
        );
        let deleted = term_deleted("cmt2-tax-php-parent");
        assert_eq!(deleted.level as u8, 6);
        assert_eq!(deleted.message, "The @entity-type %label has been deleted.");
        assert_eq!(
            serialize_variables(&deleted.variables),
            b"a:2:{s:12:\"@entity-type\";O:48:\"Drupal\\Core\\StringTranslation\\TranslatableMarkup\":3:{s:9:\"\0*\0string\";s:13:\"taxonomy term\";s:12:\"\0*\0arguments\";a:0:{}s:10:\"\0*\0options\";a:0:{}}s:6:\"%label\";s:19:\"cmt2-tax-php-parent\";}"
        );
        assert!(deleted.link.is_empty());
    }

    /// `VocabularyForm::save()` and the vocabulary delete and reset forms
    /// (from the PHP source; no live run): notices, and a config entity's
    /// edit link without `hreflang`.
    #[test]
    fn vocabulary_rows_are_phps() {
        let created = vocabulary_saved(true, "Colors", "colors");
        assert_eq!(created.level as u8, 5);
        assert_eq!(created.message, "Created new vocabulary %name.");
        assert_eq!(
            serialize_variables(&created.variables),
            b"a:1:{s:5:\"%name\";s:6:\"Colors\";}"
        );
        assert_eq!(
            created.link,
            "<a href=\"/admin/structure/taxonomy/manage/colors\">Edit</a>"
        );
        assert_eq!(
            vocabulary_saved(false, "Colors", "colors").message,
            "Updated vocabulary %name."
        );
        let deleted = vocabulary_deleted("Colors");
        assert_eq!(deleted.level as u8, 6);
        let needle: &[u8] = b"s:10:\"vocabulary\";s:12:";
        assert!(
            serialize_variables(&deleted.variables)
                .windows(needle.len())
                .any(|w| w == needle)
        );
        let reset = vocabulary_reset("Colors");
        assert_eq!(reset.level as u8, 5);
        assert_eq!(
            reset.message,
            "Reset vocabulary %name to alphabetical order."
        );
        assert!(reset.link.is_empty());
    }
}
