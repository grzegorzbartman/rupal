//! `WorkflowsHooks::help()`: PHP's source
//! strings through `t()`; on Rupal's themes the wording table of
//! `rupal_string_translation::wording` leaves out the drupal.org
//! documentation sentences.

use rupal_page::help::{Help, HelpArgs, HelpEnv, HelpOutput, el, t, url_value};
use rupal_php_compat::Value;

/// `WorkflowsHooks::help()`.
#[rupal_hook::hook(Help)]
pub fn help(args: &mut HelpArgs<'_>) -> HelpOutput {
    Ok(match args.route_name {
        "help.page.workflows" => Some(page(&*args)),
        _ => None,
    })
}

/// The text of `help.page.workflows`.
#[must_use]
pub fn page(env: &dyn HelpEnv) -> String {
    let mut o = String::new();
    let content_moderation_url = env
        .module_exists("content_moderation")
        .then(|| env.url("/admin/help/content_moderation"));
    o.push_str(&el("h2", &t("About", &[])));
    match &content_moderation_url {
        Some(url) => o.push_str(&el("p", &t(
            "The Workflows module provides an API and an interface to create workflows with transitions between different states (for example publication or user status). These have to be provided by other modules such as the <a href=\":moderation\">Content Moderation module</a>. For more information, see the <a href=\":workflow\">online documentation for the Workflows module</a>.",
            &[(":moderation", Value::str(url)), (":workflow", Value::str("https://www.drupal.org/documentation/modules/workflows"))],
        ))),
        None => o.push_str(&el("p", &t(
            "The Workflows module provides an API and an interface to create workflows with transitions between different states (for example publication or user status). These have to be provided by other modules such as the Content Moderation module. For more information, see the <a href=\":workflow\">online documentation for the Workflows module</a>.",
            &[(":workflow", Value::str("https://www.drupal.org/documentation/modules/workflows"))],
        ))),
    }
    o.push_str(&el("h3", &t("Uses", &[])));
    o.push_str("<dl>");
    o.push_str(&el("dt", &t("Adding workflows", &[])));
    match &content_moderation_url {
        Some(url) => o.push_str(&el("dd", &t(
            "You can <em>only</em> add workflows on the <a href=\":workflows\">Workflows page</a>, after you have installed a module that leverages the API such as the <a href=\":moderation\">Content Moderation module</a>.",
            &[(":moderation", Value::str(url)), (":workflows", url_value(env, "/admin/config/workflow/workflows"))],
        ))),
        // PHP passes `:workflow`: the link keeps its placeholder.
        None => o.push_str(&el("dd", &t(
            "You can <em>only</em> add workflows on the <a href=\":workflows\">Workflows page</a>, after you have installed a module that leverages the API such as the Content Moderation module.",
            &[(":workflow", Value::str("https://www.drupal.org/documentation/modules/workflows"))],
        ))),
    }
    o.push_str(&format!("<dt>{}<dt>", t("Adding states", &[])));
    o.push_str(&el("dd", &t("A workflow requires at least two states. States can be added when you add or edit a workflow on the <a href=\":workflows\">Workflows page</a>.", &[(":workflows", url_value(env, "/admin/config/workflow/workflows"))])));
    o.push_str(&el("dt", &t("Adding transitions", &[])));
    o.push_str(&el("dd", &t("A transition defines in which state an item can be save as next. It has one destination state, but can have several states <em>from</em> which the transition can be applied. Transitions can be added when you add or edit a workflow on the <a href=\":workflows\">Workflows page</a>.", &[(":workflows", url_value(env, "/admin/config/workflow/workflows"))])));
    o.push_str(&el("dt", &t("Configuring workflows further", &[])));
    o.push_str(&el("dd", &t("Depending on the installed workflow type, additional configuration can be available in the edit form of a workflow.", &[])));
    o.push_str("<dl>");
    o
}
