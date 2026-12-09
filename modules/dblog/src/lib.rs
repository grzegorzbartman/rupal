//! Rupal port of the Drupal core module `dblog`, UI part (`docs/guides/modules/dblog.md`). rupal-logger writes the
//! `watchdog` rows.
//!
//! - [`controller`]: `DbLogController::eventDetails()` (`dblog.event`) and
//!   `topLogMessages()` (`dblog.page_not_found`, `dblog.access_denied`,
//!   `dblog.search`).
//! - [`form`]: `DblogClearLogConfirmForm` (`dblog.confirm`).
//! - [`format_message()`](crate::format_message): `DbLogController::formatMessage()`.
//! - [`overview`]: `DbLogController::overview()` (`dblog.overview`) with
//!   `DblogFilterForm`, the page of a site without views; with views the
//!   `watchdog` view takes the route over.

rupal_hook::module!("dblog");

pub mod controller;
pub mod cron;
pub mod form;
pub mod overview;

use rupal_page::help::{Help, HelpArgs, HelpOutput, t};
use rupal_php_compat::{PhpArray, Value};

/// A public item that keeps this crate linked (`link_modules!`).
pub const MODULE: &str = "dblog";

/// `RfcLogLevel::getLevels()` by severity.
pub const LEVELS: [&str; 8] = [
    "Emergency",
    "Alert",
    "Critical",
    "Error",
    "Warning",
    "Notice",
    "Info",
    "Debug",
];

/// `DbLogController::getLogLevelClassMap()` by severity.
pub const LEVEL_CLASSES: [&str; 8] = [
    "dblog-emergency",
    "dblog-alert",
    "dblog-critical",
    "dblog-error",
    "dblog-warning",
    "dblog-notice",
    "dblog-info",
    "dblog-debug",
];

/// What [`format_message`] returns.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FormattedMessage {
    /// The message markup.
    pub message: String,
    /// `$row->backtrace` (set when `@backtrace_string` is a variable that the
    /// message does not print).
    pub backtrace: Option<String>,
}

/// `DbLogController::formatMessage()`: the message (`Xss::filterAdmin()`)
/// with the unserialized variables as `t()` placeholders. `variables` is
/// the raw column (`None`: SQL NULL, the message is not formatted).
#[must_use]
pub fn format_message(message: &str, variables: Option<&[u8]>) -> Option<FormattedMessage> {
    let variables = variables?;
    let filtered =
        rupal_component::xss::filter_admin(message, &rupal_routing::default_filter_protocols());
    let parsed = rupal_php_compat::unserialize(variables).ok();
    let (mut args, ok) = match parsed {
        // @unserialize() of 'N;' is NULL.
        Some(Value::Null) => {
            return Some(FormattedMessage {
                message: filtered,
                backtrace: None,
            });
        }
        Some(Value::Array(a)) => (a, true),
        _ => (PhpArray::new(), false),
    };
    if !ok {
        return Some(FormattedMessage {
            message: rupal_form::php::format(
                "Log data is corrupted and cannot be unserialized: @message",
                &[("@message", Value::str(&filtered))],
            ),
            backtrace: None,
        });
    }
    let mut backtrace = None;
    if let Some(bt) = args.get("@backtrace_string").cloned() {
        let pre = format!(
            "<pre class=\"backtrace\">{}</pre>",
            rupal_component::html::escape(&rupal_form::php::to_str(&bt))
        );
        if !message.contains("@backtrace_string") {
            backtrace = Some(pre.clone());
        }
        args.insert(
            "@backtrace_string",
            rupal_render::markup::markup_value(&pre),
        );
    }
    // FormattableMarkup::placeholderFormat(): keys without `@`, `%` or `:`
    // are dropped.
    let pairs: Vec<(String, Value)> = args
        .iter()
        .filter_map(|(k, v)| {
            let k = String::from_utf8_lossy(&k.to_php_string()).into_owned();
            matches!(k.chars().next(), Some('@' | '%' | ':')).then(|| (k, v.clone()))
        })
        .collect();
    let refs: Vec<(&str, Value)> = pairs.iter().map(|(k, v)| (k.as_str(), v.clone())).collect();
    Some(FormattedMessage {
        message: rupal_form::php::format(&filtered, &refs),
        backtrace,
    })
}

/// `DblogHooks::formSystemLoggingSettingsAlter()`: the row limit select
/// (`dblog.settings:row_limit`; `ConfigFormBase` fills its default).
#[rupal_hook::hook(rupal_module_system::config_forms::FormSystemLoggingSettingsAlter)]
pub fn form_system_logging_settings_alter(args: &mut rupal_form::FormAlterArgs<'_>) {
    let mut options = PhpArray::new();
    options.insert(0, rupal_form::php::t("All", &[]));
    for limit in [100_i64, 1000, 10000, 100_000, 1_000_000] {
        options.insert(limit, Value::Int(limit));
    }
    let cron = args
        .ctx
        .url
        .as_ref()
        .and_then(|u| {
            u(&rupal_routing::Url::from_route(
                "system.status",
                PhpArray::new(),
                PhpArray::new(),
            ))
        })
        .unwrap_or_else(|| "/admin/reports/status".into());
    let mut select = PhpArray::new();
    select.insert("#type", Value::str("select"));
    select.insert(
        "#title",
        rupal_form::php::t("Database log messages to keep", &[]),
    );
    select.insert("#config_target", Value::str("dblog.settings:row_limit"));
    select.insert("#options", Value::Array(options));
    select.insert(
        "#description",
        rupal_form::php::t(
            "The maximum number of messages to keep in the database log. Requires a <a href=\":cron\">cron maintenance task</a>.",
            &[(":cron", Value::str(&cron))],
        ),
    );
    args.form.insert("dblog_row_limit", Value::Array(select));
}

/// `DblogHooks::help()` (`t()` with PHP's source strings; "the site
/// database" on Rupal's themes through the wording table).
#[rupal_hook::hook(Help)]
pub fn help(args: &mut HelpArgs<'_>) -> HelpOutput {
    let overview = Value::str(&args.url("/admin/reports/dblog"));
    Ok(match args.route_name {
        "help.page.dblog" => {
            let mut o = format!("<h2>{}</h2>", t("About", &[]));
            o.push_str(&format!("<p>{}</p>", t(
                "The Database Logging module logs system events in the Drupal database. For more information, see the <a href=\":dblog\">online documentation for the Database Logging module</a>.",
                &[(":dblog", Value::str("https://www.drupal.org/documentation/modules/dblog"))],
            )));
            o.push_str(&format!("<h2>{}</h2>", t("Uses", &[])));
            o.push_str("<dl>");
            o.push_str(&format!("<dt>{}</dt>", t("Monitoring your site", &[])));
            o.push_str(&format!("<dd>{}</dd>", t(
                "The Database Logging module allows you to view an event log on the <a href=\":dblog\">Recent log messages</a> page. The log is a chronological list of recorded events containing usage data, performance data, errors, warnings and operational information. Administrators should check the log on a regular basis to ensure their site is working properly.",
                &[(":dblog", overview.clone())],
            )));
            o.push_str(&format!("<dt>{}</dt>", t("Debugging site problems", &[])));
            o.push_str(&format!("<dd>{}</dd>", t(
                "In case of errors or problems with the site, the <a href=\":dblog\">Recent log messages</a> page can be useful for debugging, since it shows the sequence of events. The log messages include usage information, warnings, and errors.",
                &[(":dblog", overview)],
            )));
            o.push_str(&format!(
                "<dt>{}</dt>",
                t("This log is not persistent", &[])
            ));
            o.push_str(&format!("<dd>{}</dd>", t(
                "The Database Logging module logs may be cleared by administrators and automated cron tasks, so they should not be used for <a href=\":audit_trail_wiki\">forensic logging</a>. For forensic purposes, use the Syslog module.",
                &[(":audit_trail_wiki", Value::str("https://en.wikipedia.org/wiki/Audit_trail"))],
            )));
            o.push_str("</dl>");
            Some(o)
        }
        "dblog.overview" => Some(format!(
            "<p>{}</p>",
            t(
                "The Database Logging module logs system events in the Drupal database. Monitor your site or debug site problems on this page.",
                &[],
            )
        )),
        _ => None,
    })
}

// Config schema and default config of the module.
mod config_schema;
rupal_config::default_config!("dblog", include_str!("../default_config/dblog.yml"));

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn placeholders_are_formatted_like_php() {
        // a:2:{s:5:"%name";s:5:"admin";s:4:"link";s:1:"x";}
        let vars = br#"a:2:{s:5:"%name";s:5:"admin";s:4:"link";s:1:"x";}"#;
        let m = format_message("Session opened for %name.", Some(vars)).unwrap();
        assert_eq!(
            m.message,
            "Session opened for <em class=\"placeholder\">admin</em>."
        );
        assert_eq!(format_message("x", None), None);
        let m = format_message("<script>a</script>b", Some(b"N;")).unwrap();
        assert_eq!(m.message, "ab");
        let m = format_message("@uri <b>", Some(br#"a:1:{s:4:"@uri";s:3:"<a>";}"#)).unwrap();
        assert_eq!(m.message, "&lt;a&gt; <b>");
    }
}
