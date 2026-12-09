//! `ContentTranslationHooks::help()`: PHP's source
//! strings through `t()`; on Rupal's themes the wording table of
//! `rupal_string_translation::wording` leaves out the drupal.org
//! documentation sentences.

use rupal_page::help::{
    Help, HelpArgs, HelpEnv, HelpOutput, el, help_url, help_url_if, t, url_value,
};
use rupal_php_compat::Value;

/// `ContentTranslationHooks::help()`.
#[rupal_hook::hook(Help)]
pub fn help(args: &mut HelpArgs<'_>) -> HelpOutput {
    Ok(match args.route_name {
        "help.page.content_translation" => Some(page(&*args)),
        "language.content_settings_page" => {
            Some(language_content_settings_page(&*args, preloaded(args)))
        }
        _ => None,
    })
}

/// The text of `help.page.content_translation`.
#[must_use]
pub fn page(env: &dyn HelpEnv) -> String {
    let mut o = String::new();
    o.push_str(&el("h2", &t("About", &[])));
    o.push_str(&el("p", &t("The Content Translation module allows you to translate content, comments, content blocks, taxonomy terms, users and other <a href=\":field_help\" title=\"Field module help, with background on content entities\">content entities</a>. Together with the modules <a href=\":language\">Language</a>, <a href=\":config-trans\">Configuration Translation</a>, and <a href=\":locale\">Interface Translation</a>, it allows you to build multilingual websites. For more information, see the <a href=\":translation-entity\">online documentation for the Content Translation module</a>.", &[(":locale", help_url_if(env, "locale")), (":config-trans", help_url_if(env, "config_translation")), (":language", help_url(env, "language")), (":translation-entity", Value::str("https://www.drupal.org/docs/8/core/modules/content-translation")), (":field_help", help_url(env, "field"))])));
    o.push_str(&el("h2", &t("Uses", &[])));
    o.push_str("<dl>");
    o.push_str(&el("dt", &t("Enabling translation", &[])));
    o.push_str(&el("dd", &t("In order to translate content, the website must have at least two <a href=\":url\">languages</a>. When that is the case, you can enable translation for the desired content entities on the <a href=\":translation-entity\">Content language</a> page. When enabling translation you can choose the default language for content and decide whether to show the language selection field on the content editing forms.", &[(":url", url_value(env, "/admin/config/regional/language")), (":translation-entity", url_value(env, "/admin/config/regional/content-language")), (":language-help", help_url(env, "language"))])));
    o.push_str(&el("dt", &t("Enabling field translation", &[])));
    o.push_str(&el("dd", &t("You can define which fields of a content entity can be translated. For example, you might want to translate the title and body field while leaving the image field untranslated. If you exclude a field from being translated, it will still show up in the content editing form, but any changes made to that field will be applied to <em>all</em> translations of that content.", &[])));
    o.push_str(&el("dt", &t("Translating content", &[])));
    o.push_str(&el("dd", &t("If translation is enabled you can translate a content entity via the Translate tab (or Translate link). The Translations page of a content entity gives an overview of the translation status for the current content and lets you add, edit, and delete its translations. This process is similar for every translatable content entity on your site.", &[])));
    o.push_str(&el(
        "dt",
        &t("Changing the source language for a translation", &[]),
    ));
    o.push_str(&el("dd", &t("When you add a new translation, the original text you are translating is displayed in the edit form as the <em>source</em>. If at least one translation of the original content already exists when you add a new translation, you can choose either the original content (default) or one of the other translations as the source, using the select list in the Source language section. After saving the translation, the chosen source language is then listed on the Translate tab of the content.", &[])));
    o.push_str(&el("dt", &t("Setting status of translations", &[])));
    o.push_str(&el("dd", &t("If you edit a translation in one language you may want to set the status of the other translations as <em>out-of-date</em>. You can set this status by selecting the <em>Flag other translations as outdated</em> checkbox in the Translation section of the content editing form. The status will be visible on the Translations page.", &[])));
    o.push_str("</dl>");
    o
}

/// The text of `language.content_settings_page`; `multilingual`:
/// `LanguageManager::isMultilingual()`.
#[must_use]
pub fn language_content_settings_page(env: &dyn HelpEnv, multilingual: bool) -> String {
    let mut o = String::new();
    if !multilingual {
        o.push_str(&el("p", &t(
            "Before you can translate content, there must be at least two languages added on the <a href=\":url\">languages administration</a> page.",
            &[(":url", url_value(env, "/admin/config/regional/language"))],
        )));
    }
    o
}

/// The [`rupal_page::PagePreload`] key of `isMultilingual()` (more than one configurable language) on the content language page.
pub const PRELOAD: &str = "content_translation.help_multilingual";

fn preload<'a>(
    ctx: &'a rupal_page::PageContext,
    request: &'a std::sync::Arc<rupal_page::ControllerRequest>,
) -> rupal_page::PreloadFuture<'a> {
    Box::pin(async move {
        if !(ctx.request.route == "language.content_settings_page") {
            return Ok(None);
        }
        let storage = rupal_config::DatabaseStorage::cached(&request.services.conn);
        let names = storage
            .list_all("", "language.entity.")
            .await
            .map_err(|e| rupal_page::PageError::Setup(e.to_string()))?;
        // The locked languages `und` and `zxx` are not configurable.
        let configurable = names
            .iter()
            .filter(|n| !matches!(n.as_str(), "language.entity.und" | "language.entity.zxx"))
            .count();
        Ok(Some(Value::Bool(configurable > 1)))
    })
}

inventory::submit! {
    rupal_page::PagePreload { name: PRELOAD, run: preload }
}

/// The preloaded value of [`PRELOAD`].
fn preloaded(args: &HelpArgs<'_>) -> bool {
    args.ctx
        .request
        .preloaded
        .iter()
        .any(|(k, v)| k == PRELOAD && matches!(v, Value::Bool(true)))
}
