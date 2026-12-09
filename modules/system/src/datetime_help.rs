//! `DatetimeHooks::help()` and `DatetimeRangeHooks::help()`. The two modules have no crate (framework modules: the
//! field types are in rupal-entity and rupal-field); their `hook_help()` is
//! registered here under their names. On Rupal's themes the documentation
//! sentence is left out (the wording table of
//! `rupal_string_translation::wording`).

use rupal_page::help::{Help, HelpArgs, HelpOutput, t};
use rupal_php_compat::Value;

/// `DatetimeHooks::help()`.
#[rupal_hook::hook(Help, module = "datetime")]
pub fn datetime_help(args: &mut HelpArgs<'_>) -> HelpOutput {
    Ok(match args.route_name {
        "help.page.datetime" => Some(page(
            Module::Datetime,
            &|p| args.url(p),
            args.module_exists("field_ui"),
        )),
        _ => None,
    })
}

/// `DatetimeRangeHooks::help()`.
#[rupal_hook::hook(Help, module = "datetime_range")]
pub fn datetime_range_help(args: &mut HelpArgs<'_>) -> HelpOutput {
    Ok(match args.route_name {
        "help.page.datetime_range" => Some(page(
            Module::DatetimeRange,
            &|p| args.url(p),
            args.module_exists("field_ui"),
        )),
        _ => None,
    })
}

/// The module whose help page [`page`] makes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Module {
    /// `datetime`.
    Datetime,
    /// `datetime_range`.
    DatetimeRange,
}

/// The text of `help.page.datetime` or `help.page.datetime_range`; `url`
/// makes the URL of an internal path, `field_ui` is
/// `moduleExists('field_ui')`. The two texts differ only in the first
/// paragraph.
#[must_use]
pub fn page(module: Module, url: &dyn Fn(&str) -> String, field_ui: bool) -> String {
    let field_ui = Value::str(&if field_ui {
        url("/admin/help/field_ui")
    } else {
        "#".to_owned()
    });
    let args = |docs: &str| {
        [
            (":field", Value::str(&url("/admin/help/field"))),
            (":field_ui", field_ui.clone()),
            (":datetime_do", Value::str(docs)),
        ]
    };
    let about = match module {
        Module::Datetime => t(
            "The Datetime module provides a Date field that stores dates and times. It also provides the Form API elements <em>datetime</em> and <em>datelist</em> for use in programming modules. See the <a href=\":field\">Field module help</a> and the <a href=\":field_ui\">Field UI module help</a> pages for general information on fields and how to create and manage them. For more information, see the <a href=\":datetime_do\">online documentation for the Datetime module</a>.",
            &args("https://www.drupal.org/documentation/modules/datetime"),
        ),
        Module::DatetimeRange => t(
            "The Datetime Range module provides a Date field that stores start dates and times, as well as end dates and times. See the <a href=\":field\">Field module help</a> and the <a href=\":field_ui\">Field UI module help</a> pages for general information on fields and how to create and manage them. For more information, see the <a href=\":datetime_do\">online documentation for the Datetime Range module</a>.",
            &args("https://www.drupal.org/documentation/modules/datetime_range"),
        ),
    };
    let mut o = format!("<h2>{}</h2>", t("About", &[]));
    o.push_str(&format!("<p>{about}</p>"));
    o.push_str(&format!("<h2>{}</h2>", t("Uses", &[])));
    o.push_str("<dl>");
    o.push_str(&format!(
        "<dt>{}</dt><dd>{}</dd>",
        t("Managing and displaying date fields", &[]),
        t(
            "The <em>settings</em> and the <em>display</em> of the Date field can be configured separately. See the <a href=\":field_ui\">Field UI help</a> for more information on how to manage fields and their display.",
            &[(":field_ui", field_ui)],
        )
    ));
    o.push_str(&format!(
        "<dt>{}</dt><dd>{}</dd>",
        t("Displaying dates", &[]),
        t(
            "Dates can be displayed using the <em>Plain</em> or the <em>Default</em> formatter. The <em>Plain</em> formatter displays the date in the <a href=\"http://en.wikipedia.org/wiki/ISO_8601\">ISO 8601</a> format. If you choose the <em>Default</em> formatter, you can choose a format from a predefined list that can be managed on the <a href=\":date_format_list\">Date and time formats</a> page.",
            &[(
                ":date_format_list",
                Value::str(&url("/admin/config/regional/date-time")),
            )],
        )
    ));
    o.push_str("</dl>");
    o
}
