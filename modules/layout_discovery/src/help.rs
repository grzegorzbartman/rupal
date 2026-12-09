//! `LayoutDiscoveryHooks::help()`: PHP's source
//! strings through `t()`; on Rupal's themes the wording table of
//! `rupal_string_translation::wording` leaves out the drupal.org
//! documentation sentences.

use rupal_page::help::{Help, HelpArgs, HelpEnv, HelpOutput, el, t};
use rupal_php_compat::Value;

/// `LayoutDiscoveryHooks::help()`.
#[rupal_hook::hook(Help)]
pub fn help(args: &mut HelpArgs<'_>) -> HelpOutput {
    Ok(match args.route_name {
        "help.page.layout_discovery" => Some(page(&*args)),
        _ => None,
    })
}

/// The text of `help.page.layout_discovery`.
#[must_use]
pub fn page(env: &dyn HelpEnv) -> String {
    let mut o = String::new();
    o.push_str(&el("h2", &t("About", &[])));
    o.push_str(&el("p", &t("Layout Discovery allows modules or themes to register layouts, and for other modules to list the available layouts and render them.", &[])));
    // The drupal.org documentation, on the legacy path only.
    if !env.rupal_theme() {
        o.push_str(&el("p", &t("For more information, see the <a href=\":layout-discovery-documentation\">online documentation for the Layout Discovery module</a>.", &[(":layout-discovery-documentation", Value::str("https://www.drupal.org/docs/8/api/layout-api"))])));
    }
    o
}
