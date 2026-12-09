//! Rupal port of the Drupal core module `automated_cron`: `AutomatedCronHooks::formSystemCronSettingsAlter()`, the "Run cron
//! every" select (`automated_cron.settings:interval`, filled and saved by
//! `ConfigFormBase`). The terminate subscriber that runs cron after a
//! response is not ported (Rupal has no cron runner).

rupal_hook::module!("automated_cron");

pub mod help;

use rupal_form::FormAlterArgs;
use rupal_form::php::{self, t};
use rupal_php_compat::{PhpArray, Value};

/// A public item that keeps this crate linked (`link_modules!`).
pub const MODULE: &str = "automated_cron";

/// `AutomatedCronHooks::formSystemCronSettingsAlter()`.
#[rupal_hook::hook(rupal_module_system::settings_forms::FormSystemCronSettingsAlter)]
pub fn form_system_cron_settings_alter(args: &mut FormAlterArgs<'_>) {
    let mut options = PhpArray::new();
    options.insert(0, t("Never", &[]));
    for interval in [3600_i64, 10800, 21600, 43200, 86400, 604_800] {
        options.insert(
            interval,
            Value::str(&rupal_token::date::format_interval(interval, 2)),
        );
    }
    let mut select = PhpArray::new();
    select.insert("#type", Value::str("select"));
    select.insert("#title", t("Run cron every", &[]));
    select.insert(
        "#description",
        t(
            "More information about setting up scheduled tasks can be found by <a href=\":url\">reading the cron tutorial on drupal.org</a>.",
            &[(
                ":url",
                Value::str(
                    "https://www.drupal.org/docs/8/administering-a-drupal-8-site/cron-automated-tasks",
                ),
            )],
        ),
    );
    select.insert(
        "#config_target",
        Value::str("automated_cron.settings:interval"),
    );
    select.insert("#options", Value::Array(options));
    php::arr_mut(args.form, "cron").insert("interval", Value::Array(select));
}

// Config schema and default config of the module.
mod config_schema;
rupal_config::default_config!(
    "automated_cron",
    include_str!("../default_config/automated_cron.yml")
);
