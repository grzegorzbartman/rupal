//! `AutomatedCronHooks::help()`. On
//! Rupal's themes the documentation sentence is left out (the wording
//! table of `rupal_string_translation::wording`).

use rupal_page::help::{Help, HelpArgs, HelpOutput, t};
use rupal_php_compat::Value;

/// `AutomatedCronHooks::help()`.
#[rupal_hook::hook(Help)]
pub fn help(args: &mut HelpArgs<'_>) -> HelpOutput {
    Ok(match args.route_name {
        "help.page.automated_cron" => Some(page(&|p| args.url(p))),
        _ => None,
    })
}

/// The text of `help.page.automated_cron`; `url` makes the URL of an
/// internal path.
#[must_use]
pub fn page(url: &dyn Fn(&str) -> String) -> String {
    let mut o = format!("<h2>{}</h2>", t("About", &[]));
    o.push_str(&format!("<p>{}</p>", t(
        "The Automated Cron module runs cron operations for your site using normal browser/page requests instead of having to set up a separate cron job. The Automated Cron module checks at the end of each server response when cron operation was last ran and, if it has been too long since last run, it executes the cron tasks after sending a server response. For more information, see the <a href=\":automated_cron-documentation\">online documentation for the Automated Cron module</a>.",
        &[(
            ":automated_cron-documentation",
            Value::str("https://www.drupal.org/documentation/modules/automated_cron"),
        )],
    )));
    o.push_str(&format!("<h2>{}</h2>", t("Uses", &[])));
    o.push_str("<dl>");
    o.push_str(&format!(
        "<dt>{}</dt>",
        t("Configuring Automated Cron", &[])
    ));
    o.push_str(&format!("<dd>{}</dd>", t(
        "On the <a href=\":cron-settings\">Cron page</a>, you can set the frequency (time interval) for running cron jobs.",
        &[(":cron-settings", Value::str(&url("/admin/config/system/cron")))],
    )));
    o.push_str(&format!("<dt>{}</dt>", t("Disabling Automated Cron", &[])));
    o.push_str(&format!("<dd>{}</dd>", t(
        "To disable automated cron, the recommended method is to uninstall the module, to reduce site overhead. If you only want to disable it temporarily, you can set the frequency to Never on the Cron page, and then change the frequency back when you want to start it up again.",
        &[],
    )));
    o.push_str("</dl>");
    o
}
