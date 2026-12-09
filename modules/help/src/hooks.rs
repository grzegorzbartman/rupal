//! `HelpHooks::help()`: Rupal's own text on Rupal's themes, PHP's text on a Drupal theme ([`crate::legacy`]).

use rupal_page::help::{Help, HelpArgs, HelpOutput};
use rupal_php_compat::Value;

/// `t()` with placeholders, as a string.
fn t(source: &str, args: &[(&str, Value)]) -> String {
    rupal_page::context::php_text(&rupal_form::php::t(source, args))
}

/// `HelpHooks::help()`: `help.main`, `help.page.help` and, in a Rupal theme,
/// `help.help_topic` (a Drupal theme's topic page is not ported).
#[rupal_hook::hook(Help)]
pub fn help(args: &mut HelpArgs<'_>) -> HelpOutput {
    let rupal = args.rupal_theme();
    Ok(match args.route_name {
        "help.main" if rupal => Some(main(args)),
        #[cfg(feature = "drupal-themes")]
        "help.main" => Some(crate::legacy::main(args)),
        "help.page.help" if rupal => Some(page(args)),
        #[cfg(feature = "drupal-themes")]
        "help.page.help" => Some(crate::legacy::page(args)),
        "help.help_topic" if rupal => Some(format!(
            "<p>{}</p>",
            t(
                "See the <a href=\":help_page\">Help page</a> for more topics.",
                &[(":help_page", Value::str(&args.url("/admin/help")))],
            )
        )),
        _ => None,
    })
}

/// Rupal's `help.main` text: the first steps on a new site.
fn main(args: &HelpArgs<'_>) -> String {
    let mut o = format!("<h2>{}</h2>", t("Getting started", &[]));
    o.push_str(&format!(
        "<p>{}</p>",
        t("Follow these steps to set up your site:", &[])
    ));
    o.push_str("<ol>");
    o.push_str(&format!(
        "<li>{}</li>",
        t(
            "<strong>Configure your site</strong>: the <a href=\":admin\">Administration</a> pages hold all settings; start with the <a href=\":config\">Configuration</a> section.",
            &[
                (":admin", Value::str(&args.url("/admin"))),
                (":config", Value::str(&args.url("/admin/config"))),
            ],
        )
    ));
    o.push_str(&format!(
        "<li>{}</li>",
        t(
            "<strong>Install more features</strong>: the <a href=\":modules\">Extend</a> page lists the modules that Rupal provides.",
            &[(":modules", Value::str(&args.url("/admin/modules")))],
        )
    ));
    o.push_str(&format!(
        "<li>{}</li>",
        t(
            "<strong>Choose the look of your site</strong>: the <a href=\":appearance\">Appearance</a> page sets the theme of the public pages and of the administration pages.",
            &[(":appearance", Value::str(&args.url("/admin/appearance")))],
        )
    ));
    if args.module_exists("node") {
        o.push_str(&format!(
            "<li>{}</li>",
            t(
                "<strong>Add content</strong>: <a href=\":add\">create the first content items</a> of your site.",
                &[(":add", Value::str(&args.url("/node/add")))],
            )
        ));
    }
    o.push_str("</ol>");
    o.push_str(&format!(
        "<p>{}</p>",
        t(
            "The topics below explain the parts of Rupal; the module overviews describe each installed module.",
            &[],
        )
    ));
    o
}

/// Rupal's `help.page.help` text.
fn page(args: &HelpArgs<'_>) -> String {
    let help_home = Value::str(&args.url("/admin/help"));
    let mut o = format!("<h2>{}</h2>", t("About", &[]));
    o.push_str(&format!(
        "<p>{}</p>",
        t(
            "The Help module shows the <a href=\":help\">Help page</a> with Rupal's help topics and an overview of each installed module, and provides a Help block with help for the current page.",
            &[(":help", help_home.clone())],
        )
    ));
    o.push_str(&format!("<h2>{}</h2>", t("Uses", &[])));
    o.push_str("<dl>");
    o.push_str(&format!("<dt>{}</dt>", t("Reading help topics", &[])));
    o.push_str(&format!(
        "<dd>{}</dd>",
        t(
            "The main topics are listed on the <a href=\":help\">Help page</a>. Each topic links to related topics at its end.",
            &[(":help", help_home.clone())],
        )
    ));
    o.push_str(&format!("<dt>{}</dt>", t("Page-specific help", &[])));
    let block = if args.module_exists("block") {
        args.url("/admin/structure/block")
    } else {
        "#".to_owned()
    };
    o.push_str(&format!(
        "<dd>{}</dd>",
        t(
            "The Help block shows the help of the current page. Place it in a region on the <a href=\":blocks\">Block layout</a> page.",
            &[(":blocks", Value::str(&block))],
        )
    ));
    o.push_str(&format!("<dt>{}</dt>", t("Writing help topics", &[])));
    o.push_str(&format!(
        "<dd>{}</dd>",
        t(
            "Rupal's help topics are Rust declarations in the help module. Each paragraph is a translatable string of Rupal's string catalog.",
            &[],
        )
    ));
    o.push_str(&format!("<dt>{}</dt>", t("Translating help", &[])));
    o.push_str(&format!(
        "<dd>{}</dd>",
        t(
            "The help topics are shown in the interface language of the page. Their strings are translated like all other interface text.",
            &[],
        )
    ));
    o.push_str("</dl>");
    o
}
