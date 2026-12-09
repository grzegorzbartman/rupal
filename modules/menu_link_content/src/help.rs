//! `MenuLinkContentHooks::help()`: PHP's source
//! strings through `t()`; on Rupal's themes the wording table of
//! `rupal_string_translation::wording` leaves out the drupal.org
//! documentation sentences.

use rupal_page::help::{Help, HelpArgs, HelpEnv, HelpOutput, el, help_url, t};
use rupal_php_compat::Value;

/// `MenuLinkContentHooks::help()`.
#[rupal_hook::hook(Help)]
pub fn help(args: &mut HelpArgs<'_>) -> HelpOutput {
    Ok(match args.route_name {
        "help.page.menu_link_content" => Some(page(&*args)),
        _ => None,
    })
}

/// The text of `help.page.menu_link_content`.
#[must_use]
pub fn page(env: &dyn HelpEnv) -> String {
    let mut o = String::new();
    o.push_str(&el("h2", &t("About", &[])));
    o.push_str(&format!("<p>{}", t("The Custom Menu Links module allows users to create menu links. These links can be translated if multiple languages are used for the site.", &[])));
    if env.module_exists("menu_ui") {
        o.push(' ');
        o.push_str(&t(
            "It is required by the Menu UI module, which provides an interface for managing menus and menu links. For more information, see the <a href=\":menu-help\">Menu UI module help page</a> and the <a href=\":drupal-org-help\">online documentation for the Custom Menu Links module</a>.",
            &[(":menu-help", help_url(env, "menu_ui")), (":drupal-org-help", Value::str("https://www.drupal.org/documentation/modules/menu_link"))],
        ));
    } else {
        o.push(' ');
        o.push_str(&t(
            "For more information, see the <a href=\":drupal-org-help\">online documentation for the Custom Menu Links module</a>. If you install the Menu UI module, it provides an interface for managing menus and menu links.",
            &[(":drupal-org-help", Value::str("https://www.drupal.org/documentation/modules/menu_link"))],
        ));
    }
    o.push_str("</p>");
    o
}
