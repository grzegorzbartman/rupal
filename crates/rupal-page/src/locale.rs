//! The `string_translation` service of a request.
//!
//! Modules register `string_translator` services with `inventory::submit!`
//! ([`StringTranslatorProvider`], the locale module's `LocaleTranslation`).
//! rupal-http builds the request's [`TranslationManager`] after the language
//! negotiation (`LanguageRequestSubscriber::setDefaultLangcode()`) and makes
//! it current for the request ([`rupal_string_translation::scope`]). Without
//! an enabled provider module there is no manager: every string is its
//! source, as before.

use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use rupal_string_translation::{StringTranslator, TranslationManager};

/// What a provider gets.
#[derive(Clone, Copy)]
pub struct TranslatorRequest<'a> {
    /// The database.
    pub conn: &'a Arc<rupal_database::Connection>,
    /// The interface language of the request (the default langcode).
    pub langcode: &'a str,
}

impl std::fmt::Debug for TranslatorRequest<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TranslatorRequest")
            .field("langcode", &self.langcode)
            .finish_non_exhaustive()
    }
}

/// The future of [`StringTranslatorProvider::load`]: the translator of the
/// request (`None`: it has nothing for this language).
pub type TranslatorFuture<'a> =
    Pin<Box<dyn Future<Output = Result<Option<Arc<dyn StringTranslator>>, String>> + Send + 'a>>;

/// A `string_translator` service of a module.
#[derive(Debug)]
pub struct StringTranslatorProvider {
    /// The module (enabled modules only).
    pub module: &'static str,
    /// The tag priority (higher first).
    pub priority: i32,
    /// Builds the translator of a request (loads what it needs: the
    /// translators are synchronous).
    pub load: for<'a> fn(TranslatorRequest<'a>) -> TranslatorFuture<'a>,
}

inventory::collect!(StringTranslatorProvider);

/// The request's `string_translation` service: `None` when no enabled
/// module provides a translator and `rupal_wording` is off. A provider
/// error leaves it out (the page is then untranslated, never broken).
/// `rupal_wording`: the site runs on Rupal's themes; the manager replaces
/// Drupal's product wording with Rupal's source strings, also without translators.
pub async fn translation_manager(
    conn: &Arc<rupal_database::Connection>,
    langcode: &str,
    module_enabled: impl Fn(&str) -> bool,
    rupal_wording: bool,
) -> Option<Arc<TranslationManager>> {
    let mut providers: Vec<&'static StringTranslatorProvider> =
        inventory::iter::<StringTranslatorProvider>
            .into_iter()
            .filter(|p| module_enabled(p.module))
            .collect();
    if providers.is_empty() {
        return rupal_wording.then(|| {
            Arc::new(TranslationManager::new(langcode, Vec::new(), false).with_rupal_wording(true))
        });
    }
    providers.sort_by(|a, b| b.priority.cmp(&a.priority).then(a.module.cmp(b.module)));
    let mut translators = Vec::new();
    for p in &providers {
        if let Ok(Some(t)) = (p.load)(TranslatorRequest { conn, langcode }).await {
            translators.push(t);
        }
    }
    // `locale` replaces the manager class (plural formulas).
    let locale = providers.iter().any(|p| p.module == "locale");
    Some(Arc::new(
        TranslationManager::new(langcode, translators, locale).with_rupal_wording(rupal_wording),
    ))
}
