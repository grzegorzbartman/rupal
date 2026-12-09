//! `ContextualHooks::help()`: PHP's source
//! strings through `t()`; on Rupal's themes the wording table of
//! `rupal_string_translation::wording` leaves out the drupal.org
//! documentation sentences.

use rupal_page::help::{Help, HelpArgs, HelpEnv, HelpOutput, el, t};
use rupal_php_compat::Value;

/// `ContextualHooks::help()`.
#[rupal_hook::hook(Help)]
pub fn help(args: &mut HelpArgs<'_>) -> HelpOutput {
    Ok(match args.route_name {
        "help.page.contextual" => Some(page(&*args)),
        _ => None,
    })
}

/// The text of `help.page.contextual`.
#[must_use]
pub fn page(env: &dyn HelpEnv) -> String {
    let mut o = String::new();
    o.push_str(&el("h2", &t("About", &[])));
    o.push_str(&el("p", &t("The Contextual links module gives users with the <em>Use contextual links</em> permission quick access to tasks associated with certain areas of pages on your site. For example, a menu displayed as a block has links to edit the menu and configure the block. For more information, see the <a href=\":contextual\">online documentation for the Contextual Links module</a>.", &[(":contextual", Value::str("https://www.drupal.org/docs/8/core/modules/contextual"))])));
    o.push_str(&el("h2", &t("Uses", &[])));
    o.push_str("<dl>");
    o.push_str(&el("dt", &t("Displaying contextual links", &[])));
    // `#theme image` of `core/misc/icons/bebebe/pencil.svg`, on the legacy
    // path only: a page in a Rupal theme loads no `/core/` file and its wording has no `@picture`.
    let sample_picture = if env.rupal_theme() {
        String::new()
    } else {
        format!(
            "<img src=\"/core/misc/icons/bebebe/pencil.svg\" alt=\"{}\" />\n",
            rupal_component::html::escape(&t("contextual links button", &[]))
        )
    };
    o.push_str(&el("dd", &t("Contextual links for an area on a page are displayed using a contextual links button. Hovering over the area of interest will temporarily make the contextual links button visible (which looks like a pencil in most themes, and is normally displayed in the upper right corner of the area). The icon typically looks like this: @picture Once the contextual links button for the area of interest is visible, click the button to display the links.", &[("@picture", rupal_render::markup::markup_value(&sample_picture))])));
    o.push_str("</dl>");
    o
}
