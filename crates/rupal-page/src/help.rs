//! `hook_help()` as a typed hook.
//!
//! Module crates implement [`Help`] for their own module:
//!
//! ```ignore
//! #[rupal_hook::hook(rupal_page::help::Help)]
//! fn help(args: &mut HelpArgs<'_>) -> HelpOutput {
//!     Ok(match args.route_name {
//!         "help.page.my_module" => Some("<h2>About</h2>...".into()),
//!         _ => None,
//!     })
//! }
//! ```
//!
//! The help module (`modules/help`) calls the implementations: the help block
//! (`HelpBlock::build()`, `invokeAllWith('help')`) and the module help pages
//! (`HelpController::helpPage()`, `invoke($name, 'help', ["help.page.$name"])`).

use crate::{PageContext, PageError};

/// What a `hook_help()` implementation gets: `$route_name` and the route
/// match (the page facts: raw parameters, config, account).
#[derive(Debug)]
pub struct HelpArgs<'a> {
    /// `$route_name` (`help.page.<module>` on the module help page).
    pub route_name: &'a str,
    /// The page of the request.
    pub ctx: &'a PageContext,
}

impl HelpArgs<'_> {
    /// `Url::fromRoute($route)->toString()` for a route without parameters:
    /// the route path in the URL language.
    #[must_use]
    pub fn url(&self, path: &str) -> String {
        self.ctx
            .request
            .language
            .path_in_language(path, &self.ctx.request.language.url)
    }

    /// `\Drupal::moduleHandler()->moduleExists($module)`.
    #[must_use]
    pub fn module_exists(&self, module: &str) -> bool {
        self.ctx.modules.iter().any(|m| m == module)
    }

    /// True when the page renders in one of Rupal's themes: the text is
    /// Rupal's own. A Drupal theme (the legacy path)
    /// gets PHP's text.
    #[must_use]
    pub fn rupal_theme(&self) -> bool {
        rupal_template::is_rupal_theme(&self.ctx.theme)
    }

    /// PHP's sentence "For more information, see the online documentation
    /// for the ... module." with its drupal.org link, on the legacy path
    /// only: a page in a Rupal theme does not send its users to drupal.org
    /// for the documentation of the running software. `sentence` is PHP's whole sentence, with a leading space when
    /// it follows another sentence.
    #[must_use]
    pub fn drupal_docs<'s>(&self, sentence: &'s str) -> &'s str {
        if self.rupal_theme() { "" } else { sentence }
    }

    /// A raw route parameter (`$route_match->getRawParameter()`).
    #[must_use]
    pub fn raw(&self, name: &str) -> &str {
        self.ctx.request.raw_parameter(name).unwrap_or("")
    }
}

/// The facts a module's help text reads:
/// [`HelpArgs`] on a page, a fixed set in the golden tests.
pub trait HelpEnv {
    /// `Url::fromRoute(...)->toString()` of an internal path.
    fn url(&self, path: &str) -> String;
    /// `\Drupal::moduleHandler()->moduleExists($module)`.
    fn module_exists(&self, module: &str) -> bool;
    /// The page renders in one of Rupal's themes.
    fn rupal_theme(&self) -> bool;
    /// `\Drupal::currentUser()->hasPermission($permission)`.
    fn has_permission(&self, permission: &str) -> bool;
}

impl HelpEnv for HelpArgs<'_> {
    fn url(&self, path: &str) -> String {
        HelpArgs::url(self, path)
    }
    fn module_exists(&self, module: &str) -> bool {
        HelpArgs::module_exists(self, module)
    }
    fn rupal_theme(&self) -> bool {
        HelpArgs::rupal_theme(self)
    }
    fn has_permission(&self, permission: &str) -> bool {
        self.ctx.account.has_permission(permission)
    }
}

/// `'#'` or the help page URL of `module` (`moduleExists($module) ?
/// Url::fromRoute('help.page', ['name' => $module])->toString() : '#'`).
#[must_use]
pub fn help_url_if(env: &dyn HelpEnv, module: &str) -> rupal_php_compat::Value {
    rupal_php_compat::Value::str(&if env.module_exists(module) {
        env.url(&format!("/admin/help/{module}"))
    } else {
        "#".to_owned()
    })
}

/// The help page URL of `module`.
#[must_use]
pub fn help_url(env: &dyn HelpEnv, module: &str) -> rupal_php_compat::Value {
    rupal_php_compat::Value::str(&env.url(&format!("/admin/help/{module}")))
}

/// A URL value of an internal path.
#[must_use]
pub fn url_value(env: &dyn HelpEnv, path: &str) -> rupal_php_compat::Value {
    rupal_php_compat::Value::str(&env.url(path))
}

/// `$this->t($source, $args)` of a help text, as HTML: the translated
/// source with its placeholders (`FormattableMarkup` rules). Help texts call
/// it with PHP's source string as a literal, so that the string catalog
/// lists it and a site's `.po` import translates it.
#[must_use]
pub fn t(source: &str, args: &[(&str, rupal_php_compat::Value)]) -> String {
    crate::context::php_text(&rupal_form::php::t(source, args))
}

/// `'<tag>' . $text . '</tag>'`.
#[must_use]
pub fn el(tag: &str, text: &str) -> String {
    format!("<{tag}>{text}</{tag}>")
}

/// The text of one implementation: `Ok(None)` (or an empty string) when it
/// has no help for the route; an error when the text depends on a part that
/// Rupal does not have (the page answers 501).
pub type HelpOutput = Result<Option<String>, PageError>;

rupal_hook::declare_hook! {
    /// `hook_help($route_name, RouteMatchInterface $route_match)`.
    pub struct Help: "help" {
        context<'a> = HelpArgs<'a>;
        output = HelpOutput;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rupal_php_compat::Value;
    use rupal_string_translation::{StringTranslator, TranslationManager, enter_thread};
    use std::sync::Arc;

    #[derive(Debug)]
    struct De;

    impl StringTranslator for De {
        fn get_string_translation(&self, _: &str, source: &str, _: &str) -> Option<String> {
            match source {
                "About" => Some("Über".into()),
                "The Database Logging module logs system events in the site database." => {
                    Some("Das Modul protokolliert Ereignisse in der Datenbank der Website.".into())
                }
                _ => None,
            }
        }
    }

    /// Help texts go through the request's translation manager: a `.po`
    /// translation applies, and on Rupal's themes the wording table first
    /// replaces Drupal's source.
    #[test]
    fn help_texts_are_translated() {
        let dblog = "The Database Logging module logs system events in the Drupal database. For more information, see the <a href=\":dblog\">online documentation for the Database Logging module</a>.";
        let docs = [(
            ":dblog",
            Value::str("https://www.drupal.org/documentation/modules/dblog?a=1&b=2"),
        )];
        // No manager (and the legacy path): PHP's text, placeholders like
        // `FormattableMarkup`.
        assert_eq!(
            t(dblog, &docs),
            "The Database Logging module logs system events in the Drupal database. For more information, see the <a href=\"https://www.drupal.org/documentation/modules/dblog?a=1&amp;b=2\">online documentation for the Database Logging module</a>."
        );
        let de = TranslationManager::new("de", vec![Arc::new(De)], true);
        {
            let _g = enter_thread(Some(Arc::new(de.clone())));
            assert_eq!(t("About", &[]), "Über");
            // Without the wording the Drupal source has no translation.
            assert!(t(dblog, &docs).contains("Drupal database"));
        }
        let _g = enter_thread(Some(Arc::new(de.with_rupal_wording(true))));
        assert_eq!(
            t(dblog, &docs),
            "Das Modul protokolliert Ereignisse in der Datenbank der Website."
        );
    }
}
