//! `WorkspacesHooks::help()`: PHP's source
//! strings through `t()`; on Rupal's themes the wording table of
//! `rupal_string_translation::wording` leaves out the drupal.org
//! documentation sentences.

use rupal_page::help::{Help, HelpArgs, HelpOutput, el, t};
use rupal_php_compat::Value;

/// `WorkspacesHooks::help()`.
#[rupal_hook::hook(Help)]
pub fn help(args: &mut HelpArgs<'_>) -> HelpOutput {
    Ok(match args.route_name {
        "help.page.workspaces" => Some(page()),
        _ => None,
    })
}

/// The text of `help.page.workspaces`.
#[must_use]
pub fn page() -> String {
    let mut o = String::new();
    o.push_str(&el("h2", &t("About", &[])));
    o.push_str(&el("p", &t("The Workspaces module allows workspaces to be defined and switched between. Content is then assigned to the active workspace when created. For more information, see the <a href=\":workspaces\">online documentation for the Workspaces module</a>.", &[(":workspaces", Value::str("https://www.drupal.org/docs/8/core/modules/workspace/overview"))])));
    o
}
