//! `MigrateHooks::help()`: PHP's source
//! strings through `t()`; on Rupal's themes the wording table of
//! `rupal_string_translation::wording` leaves out the drupal.org
//! documentation sentences.

use rupal_page::help::{Help, HelpArgs, HelpOutput, el, t};
use rupal_php_compat::Value;

/// `MigrateHooks::help()`.
#[rupal_hook::hook(Help)]
pub fn help(args: &mut HelpArgs<'_>) -> HelpOutput {
    Ok(match args.route_name {
        "help.page.migrate" => Some(page()),
        _ => None,
    })
}

/// The text of `help.page.migrate`.
#[must_use]
pub fn page() -> String {
    let mut o = String::new();
    o.push_str(&el("h2", &t("About", &[])));
    o.push_str("<p>");
    o.push_str(&t("The Migrate module provides a framework for migrating data, usually from an external source into your site. It does not provide a user interface. For more information, see the <a href=\":migrate\">online documentation for the Migrate module</a>.", &[(":migrate", Value::str("https://www.drupal.org/documentation/modules/migrate"))]));
    o.push_str("</p>");
    o
}
