//! `WorkspacesUiHooks::help()`: PHP's source
//! strings through `t()`; on Rupal's themes the wording table of
//! `rupal_string_translation::wording` leaves out the drupal.org
//! documentation sentences.

use rupal_page::help::{Help, HelpArgs, HelpEnv, HelpOutput, el, help_url, t};
use rupal_php_compat::Value;

/// `WorkspacesUiHooks::help()`.
#[rupal_hook::hook(Help)]
pub fn help(args: &mut HelpArgs<'_>) -> HelpOutput {
    Ok(match args.route_name {
        "help.page.workspaces_ui" => Some(page(&*args)),
        _ => None,
    })
}

/// The text of `help.page.workspaces_ui`.
#[must_use]
pub fn page(env: &dyn HelpEnv) -> String {
    let mut o = String::new();
    o.push_str(&el("h2", &t("About", &[])));
    o.push_str(&el("p", &t("The Workspaces UI module provides an interface for managing workspaces for the <a href=\":workspaces_module\">Workspaces module</a>. For more information, see the <a href=\":workspaces\">online documentation for the Workspaces UI module</a>.", &[(":workspaces_module", help_url(env, "workspaces")), (":workspaces", Value::str("https://www.drupal.org/docs/8/core/modules/workspace/overview"))])));
    o
}
