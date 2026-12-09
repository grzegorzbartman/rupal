//! `LanguageHooks::help()` texts (the
//! hook is `crate::help`): `help.page.language` and the route texts that
//! read no route parameter. PHP's source strings through `t()`; on Rupal's
//! themes the wording table leaves out the drupal.org documentation
//! sentence.

use rupal_page::help::{HelpEnv, el, help_url_if, t, url_value};
use rupal_php_compat::Value;

/// `'#'` or the URL of `path` when `module` is enabled.
fn url_if(env: &dyn HelpEnv, module: &str, path: &str) -> Value {
    if env.module_exists(module) {
        url_value(env, path)
    } else {
        Value::str("#")
    }
}

/// The text of `help.page.language`.
#[must_use]
pub fn page(env: &dyn HelpEnv) -> String {
    let languages = url_value(env, "/admin/config/regional/language");
    let interface = help_url_if(env, "locale");
    let blocks = url_if(env, "block", "/admin/structure/block");
    let mut o = String::new();
    o.push_str(&el("h2", &t("About", &[])));
    o.push_str(&el("p", &t("The Language module allows you to configure the languages used on your site, and provides information for the <a href=\":content\">Content Translation</a>, <a href=\":interface\">Interface Translation</a>, and <a href=\":configuration\">Configuration Translation</a> modules, if they are installed. For more information, see the <a href=\":doc_url\">online documentation for the Language module</a>.", &[(":doc_url", Value::str("https://www.drupal.org/documentation/modules/language")), (":content", help_url_if(env, "content_translation")), (":interface", interface.clone()), (":configuration", help_url_if(env, "config_translation"))])));
    o.push_str(&el("h2", &t("Uses", &[])));
    o.push_str("<dl>");
    o.push_str(&el("dt", &t("Adding languages", &[])));
    o.push_str(&el("dd", &t("You can add languages on the <a href=\":language_list\">Languages</a> page by selecting <em>Add language</em> and choosing a language from the drop-down menu. This language is then displayed in the languages list, where it can be configured further. If the <a href=\":interface\">Interface translation module</a> is installed, and the <em>translation server</em> is set as a translation source, then the interface translation for this language is automatically downloaded as well.", &[(":language_list", languages.clone()), (":interface", interface)])));
    o.push_str(&el("dt", &t("Adding custom languages", &[])));
    o.push_str(&el("dd", &t("You can add a language that is not provided in the drop-down list by choosing <em>Custom language</em> at the end of the list. You then have to configure its language code, name, and direction in the form provided.", &[])));
    o.push_str(&el("dt", &t("Configuring content languages", &[])));
    o.push_str(&el("dd", &t("By default, content is created in the site's default language and no language selector is displayed on content creation pages. On the <a href=\":content_language\">Content language</a> page you can customize the language configuration for any supported content entity on your site (for example for content types or menu links). After choosing an entity, you are provided with a drop-down menu to set the default language and a check-box to display language selectors.", &[(":content_language", url_value(env, "/admin/config/regional/content-language"))])));
    o.push_str(&el("dt", &t("Adding a language switcher block", &[])));
    o.push_str(&el("dd", &t("If the Block module is installed, then you can add a language switcher block on the <a href=\":blocks\">Block layout</a> page to allow users to switch between languages.", &[(":blocks", blocks.clone())])));
    o.push_str(&el("dt", &t("Making a block visible per language", &[])));
    o.push_str(&el("dd", &t("If the Block module is installed, then the Language module allows you to set the visibility of a block based on selected languages on the <a href=\":blocks\">Block layout</a> page.", &[(":blocks", blocks)])));
    o.push_str(&el("dt", &t("Choosing user languages", &[])));
    o.push_str(&el("dd", &t("Users can choose a <em>Site language</em> on their profile page. This language is used for email messages, and can be used by modules to determine a user's language. It can also be used for interface text, if the <em>User</em> method is enabled as a <em>Detection and selection</em> method (see below). Administrative users can choose a separate <em>Administration pages language</em> for the interface text on administration pages. This configuration is only available on the user's profile page if the <em>Account administration pages</em> method is enabled (see below).", &[])));
    o.push_str(&el("dt", &t("Language detection and selection", &[])));
    // PHP leaves this `<dd>` open until after the list.
    o.push_str("<dd>");
    o.push_str(&t("The <a href=\":detection\">Detection and selection</a> page provides several methods for deciding which language is used for displaying interface text. When a method detects and selects an interface language, then the following methods in the list are not applied. You can order them by importance, with your preferred method at the top of the list, followed by one or several fall-back methods.", &[(":detection", url_value(env, "/admin/config/regional/language/detection"))]));
    o.push_str("<ul>");
    o.push_str(&el("li", &t("<em>URL</em> sets the interface language based on a path prefix or domain (for example specifying <em>de</em> for German would result in URLs like <em>example.com/de/contact</em>). The default language does not require a path prefix, but can have one assigned as well. If the language detection is done by domain name, a domain needs to be specified for each language.", &[])));
    o.push_str(&el("li", &t("<em>Session</em> determines the interface language from a request or session parameter (for example <em>example.com?language=de</em> would set the interface language to German based on the use of <em>de</em> as the <em>language</em> parameter).", &[])));
    o.push_str(&el(
        "li",
        &t(
            "<em>User</em> follows the language configuration set on the user's profile page.",
            &[],
        ),
    ));
    o.push_str(&el("li", &t("<em>Browser</em> sets the interface language based on the browser's language settings. Since browsers use different language codes to refer to the same languages, you can add and edit languages codes to map the browser language codes to the <a href=\":language_list\">language codes</a> used on your site.", &[(":language_list", languages)])));
    o.push_str(&el("li", &t("<em>Account administration pages</em> follows the configuration set as <em>Administration pages language</em> on the profile page of an administrative user. This method is similar to the <em>User</em> method, but only sets the interface text language on administration pages, independent of the interface text language on other pages.", &[])));
    o.push_str(&el("li", &t("<em>Selected language</em> allows you to specify the site's default language or a specific language as the fall-back language. This method should be listed last.", &[])));
    o.push_str("</ul></dd>");
    o.push_str("</dl>");
    o
}

/// The text of a language route without route parameters that
/// `crate::help` did not port before revision 5.
#[must_use]
pub fn route(env: &dyn HelpEnv, route_name: &str) -> Option<String> {
    let languages = || url_value(env, "/admin/config/regional/language");
    let text = match route_name {
        "language.negotiation_session" => t(
            "Determine the language from a request/session parameter. Example: \"http://example.com?language=de\" sets language to German based on the use of \"de\" within the \"language\" parameter.",
            &[],
        ),
        "language.negotiation_browser" => t(
            "Browsers use different language codes to refer to the same languages. Internally, a best effort is made to determine the correct language based on the code that the browser sends. You can add and edit additional mappings from browser language codes to <a href=\":configure-languages\">site languages</a>.",
            &[(":configure-languages", languages())],
        ),
        "language.negotiation_selected" => t(
            "Changing the selected language here (and leaving this option as the last among the detection and selection options) is the easiest way to change the fallback language for the website, if you need to change how your site works by default (e.g., when using an empty path prefix or using the default domain). <a href=\":admin-change-language\">Changing the site's default language</a> itself might have other undesired side effects.",
            &[(":admin-change-language", languages())],
        ),
        "language.content_settings_page" => t(
            "Change language settings for <em>content types</em>, <em>taxonomy vocabularies</em>, <em>user profiles</em>, or any other supported element on your site. By default, language settings hide the language selector and the language is the site's default language.",
            &[],
        ),
        _ => return None,
    };
    Some(el("p", &text))
}

/// The text of the `language_block:language_interface` block forms
/// (`entity.block.edit_form`, `block.admin_add`).
#[must_use]
pub fn language_block() -> String {
    el(
        "p",
        &t(
            "With multiple languages configured, registered users can select their preferred language and authors can assign a specific language to content.",
            &[],
        ),
    )
}
