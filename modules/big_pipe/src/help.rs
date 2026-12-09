//! `BigPipeHooks::help()`. On Rupal's
//! themes the documentation sentence is left out (the wording table of
//! `rupal_string_translation::wording`).

use rupal_page::help::{Help, HelpArgs, HelpOutput, t};
use rupal_php_compat::Value;

/// `BigPipeHooks::help()`.
#[rupal_hook::hook(Help)]
pub fn help(args: &mut HelpArgs<'_>) -> HelpOutput {
    Ok(match args.route_name {
        "help.page.big_pipe" => Some(page()),
        _ => None,
    })
}

/// The text of `help.page.big_pipe`.
#[must_use]
pub fn page() -> String {
    let mut o = format!("<h2>{}</h2>", t("About", &[]));
    o.push_str(&format!("<p>{}</p>", t(
        "The BigPipe module sends pages with dynamic content in a way that allows browsers to show them much faster. For more information, see the <a href=\":big_pipe-documentation\">online documentation for the BigPipe module</a>.",
        &[(
            ":big_pipe-documentation",
            Value::str("https://www.drupal.org/documentation/modules/big_pipe"),
        )],
    )));
    o.push_str(&format!("<h2>{}</h2>", t("Uses", &[])));
    o.push_str("<dl>");
    o.push_str(&format!("<dt>{}</dt>", t("Speeding up your site", &[])));
    o.push_str(&format!("<dd>{}</dd>", t(
        "The module requires no configuration. Every part of the page contains metadata that allows BigPipe to figure this out on its own.",
        &[],
    )));
    o.push_str("</dl>");
    o
}
