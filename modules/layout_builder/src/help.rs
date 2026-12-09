//! `LayoutBuilderHooks::help()`: PHP's source
//! strings through `t()`; on Rupal's themes the wording table of
//! `rupal_string_translation::wording` leaves out the drupal.org
//! documentation sentences.

use rupal_page::help::{Help, HelpArgs, HelpEnv, HelpOutput, el, help_url, t, url_value};
use rupal_php_compat::Value;

/// `LayoutBuilderHooks::help()`.
#[rupal_hook::hook(Help)]
pub fn help(args: &mut HelpArgs<'_>) -> HelpOutput {
    Ok(match args.route_name {
        "help.page.layout_builder" => Some(page(&*args)),
        _ => None,
    })
}

/// The text of `help.page.layout_builder`.
#[must_use]
pub fn page(env: &dyn HelpEnv) -> String {
    let mut o = String::new();
    o.push_str(&el("h2", &t("About", &[])));
    o.push_str(&el("p", &t("Layout Builder allows you to use layouts to customize how content, content blocks, and other <a href=\":field_help\" title=\"Field module help, with background on content entities\">content entities</a> are displayed.", &[(":field_help", help_url(env, "field"))])));
    // The drupal.org documentation, on the legacy path only.
    if !env.rupal_theme() {
        o.push_str(&el("p", &t("For more information, see the <a href=\":layout-builder-documentation\">online documentation for the Layout Builder module</a>.", &[(":layout-builder-documentation", Value::str("https://www.drupal.org/docs/8/core/modules/layout-builder"))])));
    }
    o.push_str(&el("h2", &t("Uses", &[])));
    o.push_str("<dl>");
    o.push_str(&el("dt", &t("Default layouts", &[])));
    o.push_str(&el("dd", &t("Layout Builder can be selectively enabled on the \"Manage Display\" page in the <a href=\":field_ui\">Field UI</a>. This allows you to control the output of each type of display individually. For example, a \"Basic page\" might have view modes such as Full and Teaser, with each view mode having different layouts selected.", &[(":field_ui", help_url(env, "field_ui"))])));
    o.push_str(&el("dt", &t("Overridden layouts", &[])));
    o.push_str(&el("dd", &t("If enabled, each individual content item can have a custom layout. Once the layout for an individual content item is overridden, changes to the Default layout will no longer affect it. Overridden layouts may be reverted to return to matching and being synchronized to their Default layout.", &[])));
    o.push_str(&el("dt", &t("User permissions", &[])));
    o.push_str(&el("dd", &t("The Layout Builder module makes a number of permissions available, which can be set by role on the <a href=\":permissions\">permissions page</a>. For more information, see the <a href=\":layout-builder-permissions\">Configuring Layout Builder permissions</a> online documentation.", &[(":permissions", url_value(env, "/admin/people/permissions/module/layout_builder")), (":layout-builder-permissions", Value::str("https://www.drupal.org/docs/8/core/modules/layout-builder/configuring-layout-builder-permissions"))])));
    o.push_str("</dl>");
    o
}
