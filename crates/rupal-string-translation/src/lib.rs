//! String translation: the `string_translation`
//! service (`TranslationManager`), the `string_translator` services it asks
//! and the plural formula of the locale module.
//!
//! PHP keeps one `TranslationManager` per request; its default langcode is
//! the interface language (`LanguageRequestSubscriber::setDefaultLangcode()`).
//! Rupal builds a [`TranslationManager`] per request (rupal-http, after the
//! language negotiation) and makes it the *current* one for the request:
//! a task-local on the async side ([`scope`]) and a thread-local on the
//! template threads ([`enter_thread`], rupal-theme). Code that translates
//! asks [`translate`] / [`format_plural`]; without a current manager (CLI,
//! tests, a monolingual site without `locale`) the source string comes back,
//! as PHP's manager does without translators.
//!
//! Translators are synchronous: the locale module loads the strings of the
//! interface language before the request is rendered (`LocaleLookup` reads
//! one string per cache miss in PHP; the result is the same).

use std::borrow::Cow;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::fmt;
use std::sync::Arc;

use rupal_component::datetime::DateTimePlus;

pub mod catalog;
pub mod wording;

/// `PoItem::DELIMITER`: separates the plural variants of a joined string.
pub const DELIMITER: char = '\u{3}';

/// The plural formula of one language as `locale.translation.formulae`
/// stores it (`PluralFormula::setPluralFormula()`): the plural index of
/// each number 0–199 that is not `default`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PluralFormula {
    /// `plurals`: the number of plural forms.
    pub plurals: i64,
    /// `formula`: number → plural index (numbers with the `default` index
    /// are left out).
    pub formula: BTreeMap<i64, i64>,
    /// `formula['default']`.
    pub default: i64,
}

impl PluralFormula {
    /// `TranslationManager::getPluralIndex()` of the locale module:
    /// `$count > 199 ? 100 + ($count % 100) : $count`, then the stored index
    /// or `default`.
    #[must_use]
    pub fn index(&self, count: i64) -> i64 {
        let n = if count > 199 {
            100 + count % 100
        } else {
            count
        };
        self.formula.get(&n).copied().unwrap_or(self.default)
    }
}

/// A `string_translator` service (`TranslatorInterface`).
pub trait StringTranslator: Send + Sync + fmt::Debug {
    /// `getStringTranslation($langcode, $string, $context)`: `None` is PHP's
    /// `FALSE` (no translation).
    fn get_string_translation(&self, langcode: &str, source: &str, context: &str)
    -> Option<String>;

    /// The plural formula of `langcode` (`locale.plural.formula`), when this
    /// translator knows it.
    fn plural_formula(&self, _langcode: &str) -> Option<&PluralFormula> {
        None
    }
}

/// The `string_translation` service of one request.
#[derive(Clone)]
pub struct TranslationManager {
    default_langcode: String,
    translators: Vec<Arc<dyn StringTranslator>>,
    /// The locale module replaces the manager class: plural indexes come
    /// from the formula (`Drupal\locale\TranslationManager`).
    locale: bool,
    /// A site on Rupal's themes: [`wording::rupal_source`] replaces the
    /// source strings of Drupal's product wording.
    rupal_wording: bool,
}

impl fmt::Debug for TranslationManager {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("TranslationManager")
            .field("default_langcode", &self.default_langcode)
            .field("translators", &self.translators.len())
            .field("locale", &self.locale)
            .field("rupal_wording", &self.rupal_wording)
            .finish()
    }
}

impl TranslationManager {
    /// A manager with the default langcode (the interface language) and the
    /// translators in priority order. `locale`: the locale module is
    /// enabled (its `TranslationManager` subclass).
    #[must_use]
    pub fn new(
        default_langcode: impl Into<String>,
        translators: Vec<Arc<dyn StringTranslator>>,
        locale: bool,
    ) -> Self {
        Self {
            default_langcode: default_langcode.into(),
            translators,
            locale,
            rupal_wording: false,
        }
    }

    /// The manager of a site on Rupal's themes (`true`): Rupal's source
    /// strings replace Drupal's product wording before the lookup
    /// ([`wording`]).
    #[must_use]
    pub fn with_rupal_wording(mut self, on: bool) -> Self {
        self.rupal_wording = on;
        self
    }

    /// True when Rupal's product wording is on.
    #[must_use]
    pub fn rupal_wording(&self) -> bool {
        self.rupal_wording
    }

    /// `$this->defaultLangcode`.
    #[must_use]
    pub fn default_langcode(&self) -> &str {
        &self.default_langcode
    }

    /// `getStringTranslation()`: the first translator that has one.
    #[must_use]
    pub fn get_string_translation(
        &self,
        langcode: &str,
        source: &str,
        context: &str,
    ) -> Option<String> {
        self.translators
            .iter()
            .find_map(|t| t.get_string_translation(langcode, source, context))
    }

    /// `doTranslate($string, $options)`: the translation, else the source.
    #[must_use]
    pub fn translate<'a>(
        &self,
        source: &'a str,
        context: &str,
        langcode: Option<&str>,
    ) -> Cow<'a, str> {
        let langcode = langcode.unwrap_or(&self.default_langcode);
        let source = if self.rupal_wording {
            wording::rupal_source(source, context)
        } else {
            source
        };
        match self.get_string_translation(langcode, source, context) {
            Some(t) => Cow::Owned(t),
            None => Cow::Borrowed(source),
        }
    }

    /// `getPluralIndex($count, $langcode)`: the base manager always says 1;
    /// the locale manager evaluates the formula (English without a formula:
    /// `(int) ($count != 1)`, other languages without one: -1).
    #[must_use]
    pub fn plural_index(&self, count: i64, langcode: Option<&str>) -> i64 {
        if !self.locale {
            return 1;
        }
        let langcode = langcode.unwrap_or(&self.default_langcode);
        if let Some(f) = self
            .translators
            .iter()
            .find_map(|t| t.plural_formula(langcode))
        {
            return f.index(count);
        }
        if langcode == "en" {
            i64::from(count != 1)
        } else {
            -1
        }
    }

    /// `selectPluralForm($count, $string, $langcode)`.
    #[must_use]
    pub fn select_plural_form(&self, count: f64, joined: &str, langcode: Option<&str>) -> String {
        select_plural_form(count, joined, |n| self.plural_index(n, langcode))
    }
}

fn select_plural_form(count: f64, joined: &str, index: impl FnOnce(i64) -> i64) -> String {
    let parts: Vec<&str> = joined.split(DELIMITER).collect();
    #[allow(clippy::float_cmp)]
    if count == 1.0 || parts.len() == 1 {
        return parts[0].to_owned();
    }
    // `(int) $count` truncates.
    #[allow(clippy::cast_possible_truncation)]
    let i = index(count as i64);
    usize::try_from(i)
        .ok()
        .and_then(|i| parts.get(i))
        .unwrap_or(&parts[1])
        .to_string()
}

tokio::task_local! {
    static TASK: Arc<TranslationManager>;
}

thread_local! {
    static THREAD: RefCell<Vec<Option<Arc<TranslationManager>>>> = const { RefCell::new(Vec::new()) };
}

/// The manager of the current request: the innermost thread-local one,
/// else the task-local one.
#[must_use]
pub fn current() -> Option<Arc<TranslationManager>> {
    let thread = THREAD.with(|t| t.borrow().last().cloned());
    match thread {
        Some(m) => m,
        None => TASK.try_with(Arc::clone).ok(),
    }
}

/// Runs `f` with `manager` as the current manager (the request task).
pub async fn scope<F: Future>(manager: Arc<TranslationManager>, f: F) -> F::Output {
    TASK.scope(manager, Box::pin(f)).await
}

/// Runs `f` in the scope of the current manager when there is one: for
/// work spawned on another task (BigPipe replacements).
///
/// The future is boxed: a request future is large, and moving it into the
/// task-local future on the stack overflowed a worker's stack (L-NNN).
pub async fn scope_current<F: Future>(manager: Option<Arc<TranslationManager>>, f: F) -> F::Output {
    let f = Box::pin(f);
    match manager {
        Some(m) => TASK.scope(m, f).await,
        None => f.await,
    }
}

/// Makes `manager` current on this thread until the guard is dropped (a
/// template thread runs a template of the request). `None` hides an outer
/// manager.
#[must_use]
pub fn enter_thread(manager: Option<Arc<TranslationManager>>) -> ThreadGuard {
    THREAD.with(|t| t.borrow_mut().push(manager));
    ThreadGuard(())
}

/// See [`enter_thread`].
#[derive(Debug)]
pub struct ThreadGuard(());

impl Drop for ThreadGuard {
    fn drop(&mut self) {
        THREAD.with(|t| {
            t.borrow_mut().pop();
        });
    }
}

/// `t($string, [], ['context' => $context])` without placeholders: the
/// translation in the current language, else the source.
#[must_use]
pub fn translate<'a>(source: &'a str, context: &str) -> Cow<'a, str> {
    translate_in(source, context, None)
}

/// [`translate`] with `$options['langcode']`.
#[must_use]
pub fn translate_in<'a>(source: &'a str, context: &str, langcode: Option<&str>) -> Cow<'a, str> {
    match current() {
        Some(m) => Cow::Owned(m.translate(source, context, langcode).into_owned()),
        None => Cow::Borrowed(source),
    }
}

/// `formatPlural($count, $singular, $plural, ...)` before the placeholders
/// are replaced: the plural form of the translated joined string. Without
/// a current manager: the singular for 1, else the plural.
#[must_use]
pub fn format_plural(
    count: f64,
    singular: &str,
    plural: &str,
    context: &str,
    langcode: Option<&str>,
) -> String {
    let joined = format!("{singular}{DELIMITER}{plural}");
    match current() {
        Some(m) => {
            let translated = m.translate(&joined, context, langcode);
            m.select_plural_form(count, &translated, langcode)
        }
        None => select_plural_form(count, &joined, |_| 1),
    }
}

/// `PluralTranslatableMarkup::createFromTranslatedString($count, $joined)`
/// rendered: the plural form of an already translated joined string (no
/// lookup), `@count` not replaced. Without a current manager: the singular
/// for 1, else the plural.
#[must_use]
pub fn plural_form_of(count: f64, joined: &str, langcode: Option<&str>) -> String {
    match current() {
        Some(m) => m.select_plural_form(count, joined, langcode),
        None => select_plural_form(count, joined, |_| 1),
    }
}

/// `DrupalDateTime::format($format, ['langcode' => $langcode])`: the
/// format characters `A a e D l M T F` give names that are translated
/// (`F` with the context `Long month name`); everything else is
/// `DateTimePlus::format()`.
#[must_use]
pub fn format_date(date: &DateTimePlus, format: &str, langcode: Option<&str>) -> Option<String> {
    let manager = current();
    let Some(manager) = manager else {
        return date.format(format);
    };
    let mut out = String::new();
    let mut plain = String::new();
    let mut chars = format.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\\' {
            plain.push(c);
            if let Some(n) = chars.next() {
                plain.push(n);
            }
            continue;
        }
        if matches!(c, 'A' | 'a' | 'e' | 'D' | 'l' | 'M' | 'T' | 'F') {
            if !plain.is_empty() {
                out.push_str(&date.format(&plain)?);
                plain.clear();
            }
            let name = date.format(&c.to_string())?;
            let context = if c == 'F' { "Long month name" } else { "" };
            out.push_str(&manager.translate(&name, context, langcode));
        } else {
            plain.push(c);
        }
    }
    if !plain.is_empty() {
        out.push_str(&date.format(&plain)?);
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug)]
    struct De(PluralFormula);

    impl StringTranslator for De {
        fn get_string_translation(
            &self,
            langcode: &str,
            source: &str,
            context: &str,
        ) -> Option<String> {
            match (langcode, source, context) {
                ("de", "Log in", "") => Some("Anmelden".into()),
                ("de", "January", "Long month name") => Some("Januar".into()),
                ("de", "1 item\u{3}@count items", "") => {
                    Some("1 Element\u{3}@count Elemente".into())
                }
                _ => None,
            }
        }

        fn plural_formula(&self, langcode: &str) -> Option<&PluralFormula> {
            (langcode == "de").then_some(&self.0)
        }
    }

    fn manager() -> Arc<TranslationManager> {
        let f = PluralFormula {
            plurals: 2,
            formula: BTreeMap::from([(1, 0)]),
            default: 1,
        };
        Arc::new(TranslationManager::new("de", vec![Arc::new(De(f))], true))
    }

    #[test]
    fn without_a_manager_the_source_comes_back() {
        assert_eq!(translate("Log in", ""), "Log in");
        assert_eq!(
            format_plural(1.0, "1 item", "@count items", "", None),
            "1 item"
        );
        assert_eq!(
            format_plural(0.0, "1 item", "@count items", "", None),
            "@count items"
        );
    }

    #[test]
    fn thread_scope_translates() {
        let _g = enter_thread(Some(manager()));
        assert_eq!(translate("Log in", ""), "Anmelden");
        assert_eq!(translate("Log in", "other"), "Log in");
        assert_eq!(translate_in("Log in", "", Some("pl")), "Log in");
        assert_eq!(
            format_plural(1.0, "1 item", "@count items", "", None),
            "1 Element"
        );
        assert_eq!(
            format_plural(5.0, "1 item", "@count items", "", None),
            "@count Elemente"
        );
        {
            let _hide = enter_thread(None);
            assert_eq!(translate("Log in", ""), "Log in");
        }
        assert_eq!(translate("Log in", ""), "Anmelden");
    }

    #[tokio::test]
    async fn task_scope_translates() {
        let out = scope(manager(), async { translate("Log in", "").into_owned() }).await;
        assert_eq!(out, "Anmelden");
        assert_eq!(translate("Log in", ""), "Log in");
    }

    #[test]
    fn rupal_wording_replaces_the_source_before_the_lookup() {
        let m = TranslationManager::new("en", vec![], false);
        assert_eq!(
            m.translate("Powered by Drupal", "", None),
            "Powered by Drupal"
        );
        let m = m.with_rupal_wording(true);
        assert_eq!(
            m.translate("Powered by Drupal", "", None),
            "Powered by Rupal"
        );
        assert_eq!(m.translate("Log in", "", None), "Log in");
        // Translations translate the Rupal source.
        let de =
            TranslationManager::new("de", vec![Arc::new(Rupal)], false).with_rupal_wording(true);
        assert_eq!(
            de.translate("Powered by Drupal", "", None),
            "Betrieben mit Rupal"
        );
    }

    #[derive(Debug)]
    struct Rupal;

    impl StringTranslator for Rupal {
        fn get_string_translation(&self, _: &str, source: &str, _: &str) -> Option<String> {
            (source == "Powered by Rupal").then(|| "Betrieben mit Rupal".into())
        }
    }

    #[test]
    fn plural_indexes_like_php() {
        // Polish: nplurals=3.
        let mut formula = BTreeMap::new();
        for n in 0..200_i64 {
            let i = if n == 1 {
                0
            } else if (2..=4).contains(&(n % 10)) && !(10..20).contains(&(n % 100)) {
                1
            } else {
                2
            };
            if i != 2 {
                formula.insert(n, i);
            }
        }
        let pl = PluralFormula {
            plurals: 3,
            formula,
            default: 2,
        };
        assert_eq!(pl.index(1), 0);
        assert_eq!(pl.index(22), 1);
        assert_eq!(pl.index(12), 2);
        assert_eq!(pl.index(222), 1);
        assert_eq!(pl.index(1012), 2);
        // Base manager (no locale): index 1; a missing index falls back to 1.
        let base = TranslationManager::new("de", vec![], false);
        assert_eq!(base.select_plural_form(3.0, "a\u{3}b\u{3}c", None), "b");
        let loc = TranslationManager::new("xx", vec![], true);
        assert_eq!(loc.plural_index(3, None), -1);
        assert_eq!(loc.select_plural_form(3.0, "a\u{3}b\u{3}c", None), "b");
        assert_eq!(loc.plural_index(3, Some("en")), 1);
    }

    #[test]
    fn date_names_are_translated() {
        let d = DateTimePlus::create_from_timestamp(
            1_767_225_600,
            Some("UTC"),
            &rupal_component::datetime::Settings::default(),
        );
        let Ok(d) = d else {
            unreachable!("valid timestamp")
        };
        assert_eq!(
            format_date(&d, "l, j F Y - H:i", None).as_deref(),
            Some("Thursday, 1 January 2026 - 00:00")
        );
        let _g = enter_thread(Some(manager()));
        assert_eq!(
            format_date(&d, "l, j F Y - H:i", None).as_deref(),
            Some("Thursday, 1 Januar 2026 - 00:00")
        );
        assert_eq!(format_date(&d, "\\F F", None).as_deref(), Some("F Januar"));
    }
}
