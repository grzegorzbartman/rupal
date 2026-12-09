//! Rupal port of the Drupal core module `syslog` (Drupal 12.0.0-rc1,
//! `docs/guides/modules/syslog.md`):
//!
//! - [`logger`]: `SysLog` (`logger.syslog`), registered with
//!   [`rupal_logger::LoggerRegistration`]: every log call of the site goes to
//!   the system logger in the format of `syslog.settings`;
//! - `SyslogHooks::formSystemLoggingSettingsAlter()`: the identity, facility
//!   and format fields of the logging settings form (`#config_target`,
//!   saved by `ConfigFormBase`);
//! - `SyslogHooks::help()`.
//!
//! `syslog_install()` (the facility `LOG_LOCAL0`) is in rupal-installer's
//! `hook_install()`. The config schema, the default config and the update
//! facts stay in the shared crates (`rupal-config`, `rupal-update`), so the
//! tools that link no module crate (import inspection, config inspection)
//! keep knowing them.

rupal_hook::module!("syslog");

pub mod logger;

use rupal_form::FormAlterArgs;
use rupal_form::php::t;
use rupal_page::help::{Help, HelpArgs, HelpOutput};
use rupal_php_compat::{PhpArray, Value};

/// A public item that keeps this crate linked (`link_modules!`).
pub const MODULE: &str = "syslog";

/// `SyslogHooks::formSystemLoggingSettingsAlter()`.
#[rupal_hook::hook(rupal_module_system::config_forms::FormSystemLoggingSettingsAlter)]
pub fn form_system_logging_settings_alter(args: &mut FormAlterArgs<'_>) {
    let help_exists = args
        .ctx
        .hooks
        .as_ref()
        .is_some_and(|s| s.module_exists("help"));
    let help = if help_exists {
        let mut params = PhpArray::new();
        params.insert("name", Value::str("syslog"));
        let url = args
            .ctx
            .url
            .as_ref()
            .and_then(|u| {
                u(&rupal_routing::Url::from_route(
                    "help.page",
                    params,
                    PhpArray::new(),
                ))
            })
            .unwrap_or_else(|| "/admin/help/syslog".into());
        format!(
            " <a href=\"{}\">{}</a>.",
            rupal_component::html::escape(&url),
            rupal_page::context::php_text(&t("More information", &[]))
        )
    } else {
        String::new()
    };
    let described = |text: Value| -> Value {
        rupal_render::markup::markup_value(&format!(
            "{}{help}",
            rupal_page::context::php_text(&text)
        ))
    };

    let mut identity = PhpArray::new();
    identity.insert("#type", Value::str("textfield"));
    identity.insert("#title", t("Syslog identity", &[]));
    identity.insert("#config_target", Value::str("syslog.settings:identity"));
    identity.insert(
        "#description",
        described(t(
            "A string that will be prepended to every message logged to Syslog. If you have multiple sites logging to the same Syslog log file, a unique identity per site makes it easy to tell the log entries apart.",
            &[],
        )),
    );
    args.form.insert("syslog_identity", Value::Array(identity));

    if cfg!(unix) {
        let mut options = PhpArray::new();
        for (value, label) in logger::facility_list() {
            options.insert(value, Value::str(&label));
        }
        let mut facility = PhpArray::new();
        facility.insert("#type", Value::str("select"));
        facility.insert("#title", t("Syslog facility", &[]));
        facility.insert("#config_target", Value::str("syslog.settings:facility"));
        facility.insert("#options", Value::Array(options));
        facility.insert(
            "#description",
            described(t(
                "Depending on the system configuration, Syslog and other logging tools use this code to identify or filter messages from within the entire system log.",
                &[],
            )),
        );
        args.form.insert("syslog_facility", Value::Array(facility));
    }

    let mut format = PhpArray::new();
    format.insert("#type", Value::str("textarea"));
    format.insert("#title", t("Syslog format", &[]));
    format.insert("#required", Value::Bool(true));
    format.insert("#config_target", Value::str("syslog.settings:format"));
    format.insert(
        "#description",
        t(
            "Specify the format of the syslog entry. Available variables are: <dl><dt><code>!base_url</code></dt><dd>Base URL of the site.</dd><dt><code>!timestamp</code></dt><dd>Unix timestamp of the log entry.</dd><dt><code>!type</code></dt><dd>The category to which this message belongs.</dd><dt><code>!ip</code></dt><dd>IP address of the user triggering the message.</dd><dt><code>!request_uri</code></dt><dd>The requested URI.</dd><dt><code>!referer</code></dt><dd>HTTP Referer if available.</dd><dt><code>!severity</code></dt><dd>The severity level of the event; ranges from 0 (Emergency) to 7 (Debug).</dd><dt><code>!uid</code></dt><dd>User ID.</dd><dt><code>!link</code></dt><dd>A link to associate with the message.</dd><dt><code>!message</code></dt><dd>The message to store in the log.</dd></dl>",
            &[],
        ),
    );
    args.form.insert("syslog_format", Value::Array(format));
}

/// `SyslogHooks::help()`.
#[rupal_hook::hook(Help)]
pub fn help(args: &mut HelpArgs<'_>) -> HelpOutput {
    use rupal_page::help::t;
    Ok(match args.route_name {
        "help.page.syslog" => {
            let mut o = format!("<h2>{}</h2>", t("About", &[]));
            o.push_str(&format!("<p>{}</p>", t(
                "The Syslog module logs events by sending messages to the logging facility of your web server's operating system. Syslog is an operating system administrative logging tool that provides valuable information for use in system management and security auditing. Most suited to medium and large sites, Syslog provides filtering tools that allow messages to be routed by type and severity. For more information, see the <a href=\":syslog\">online documentation for the Syslog module</a>, as well as PHP's documentation pages for the <a href=\"http://php.net/manual/function.openlog.php\">openlog</a> and <a href=\"http://php.net/manual/function.syslog.php\">syslog</a> functions.",
                &[(":syslog", Value::str("https://www.drupal.org/documentation/modules/syslog"))],
            )));
            o.push_str(&format!("<h2>{}</h2>", t("Uses", &[])));
            o.push_str("<dl>");
            o.push_str(&format!(
                "<dt>{}</dt>",
                t("Logging for UNIX, Linux, and Mac OS X", &[])
            ));
            o.push_str(&format!("<dd>{}</dd>", t(
                "On UNIX, Linux, and Mac OS X, you will find the configuration in the file <em>/etc/syslog.conf</em>, or in <em>/etc/rsyslog.conf</em> or in the directory <em>/etc/rsyslog.d</em>. These files define the routing configuration. Messages can be flagged with the codes <code>LOG_LOCAL0</code> through <code>LOG_LOCAL7</code>. For information on Syslog facilities, severity levels, and how to set up <em>syslog.conf</em> or <em>rsyslog.conf</em>, see the <em>syslog.conf</em> or <em>rsyslog.conf</em> manual page on your command line.",
                &[],
            )));
            o.push_str(&format!(
                "<dt>{}</dt>",
                t("Logging for Microsoft Windows", &[])
            ));
            o.push_str(&format!("<dd>{}</dd>", t(
                "On Microsoft Windows, messages are always sent to the Event Log using the code <code>LOG_USER</code>.",
                &[],
            )));
            o.push_str("</dl>");
            Some(o)
        }
        _ => None,
    })
}
