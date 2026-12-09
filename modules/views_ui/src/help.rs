//! `ViewsUiHooks::help()`: PHP's source
//! strings through `t()`; on Rupal's themes the wording table of
//! `rupal_string_translation::wording` leaves out the drupal.org
//! documentation sentences.

use rupal_page::help::{Help, HelpArgs, HelpEnv, HelpOutput, el, help_url, help_url_if, t};
use rupal_php_compat::Value;

/// `ViewsUiHooks::help()`.
#[rupal_hook::hook(Help)]
pub fn help(args: &mut HelpArgs<'_>) -> HelpOutput {
    Ok(match args.route_name {
        "help.page.views_ui" => Some(page(&*args)),
        _ => None,
    })
}

/// The text of `help.page.views_ui`.
#[must_use]
pub fn page(env: &dyn HelpEnv) -> String {
    let mut o = String::new();
    o.push_str(&el("h2", &t("About", &[])));
    o.push_str(&el("p", &t("The Views UI module provides an interface for managing views for the <a href=\":views\">Views module</a>. For more information, see the <a href=\":handbook\">online documentation for the Views UI module</a>.", &[(":views", help_url(env, "views")), (":handbook", Value::str("https://www.drupal.org/documentation/modules/views_ui"))])));
    o.push_str(&el("h2", &t("Uses", &[])));
    o.push_str("<dl>");
    o.push_str(&el("dt", &t("Creating and managing views", &[])));
    o.push_str(&el("dd", &t("Views can be created from the <a href=\":list\">Views list page</a> by using the \"Add view\" action. Existing views can be managed from the <a href=\":list\">Views list page</a> by locating the view in the \"Enabled\" or \"Disabled\" list and selecting the desired operation action, for example \"Edit\".", &[(":list", Value::str(&(env.url("/admin/structure/views") + "?name=views_ui")))])));
    o.push_str(&format!(
        "<dt>{}<dt>",
        t("Enabling and disabling views", &[])
    ));
    o.push_str(&el("dd", &t("Views can be enabled or disabled from the <a href=\":list\">Views list page</a>. To enable a view, find the view within the \"Disabled\" list and select the \"Enable\" operation. To disable a view find the view within the \"Enabled\" list and select the \"Disable\" operation.", &[(":list", Value::str(&(env.url("/admin/structure/views") + "?name=views_ui")))])));
    o.push_str(&el("dt", &t("Exporting and importing views", &[])));
    o.push_str(&el("dd", &t("Views can be exported and imported as configuration files by using the <a href=\":config\">Configuration Manager module</a>.", &[(":config", help_url_if(env, "config"))])));
    o.push_str("</dl>");
    o
}
