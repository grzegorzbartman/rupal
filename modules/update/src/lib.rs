//! Rupal port of the Drupal core module `update` (`docs/guides/modules/update.md`).
//!
//! - [`version`]: `ExtensionVersion`, `ProjectRelease`.
//! - [`xml`][]: `UpdateProcessor::parseXml()`.
//! - [`calculator`]: `UpdateProject`, `UpdateCalculator`.
//! - [`projects`]: `ProjectInfo::processInfoList()` over the enabled
//!   modules and themes.
//! - [`manager`]: `UpdateManager`, `UpdateProcessor`, `UpdateFetcher`: the
//!   `update_fetch_tasks` queue, the `update`, `update_available_releases`
//!   and `update_fetch_task` stores in PHP format.
//! - [`requirements`][]: `UpdateRequirements::runtime()`.
//! - [`cron`]: `UpdateCronHooks::cron()` and the notification mail.
//! - [`report`]: `/admin/reports/updates` and the theme hooks.
//! - [`settings_form`][]: `UpdateSettingsForm`.

use rupal_php_compat::Value;

pub mod calculator;
pub mod cron;
pub mod feed;
pub mod manager;
pub mod projects;
pub mod report;
pub mod requirements;
pub mod settings_form;
pub mod version;
pub mod xml;

rupal_hook::module!("update");

/// A public item that keeps this crate linked (`link_modules!`).
pub const MODULE: &str = "update";

/// `UpdateManagerInterface::NOT_SECURE`.
pub const NOT_SECURE: i64 = 1;
/// `UpdateManagerInterface::REVOKED`.
pub const REVOKED: i64 = 2;
/// `UpdateManagerInterface::NOT_SUPPORTED`.
pub const NOT_SUPPORTED: i64 = 3;
/// `UpdateManagerInterface::NOT_CURRENT`.
pub const NOT_CURRENT: i64 = 4;
/// `UpdateManagerInterface::CURRENT`.
pub const CURRENT: i64 = 5;
/// `UpdateFetcherInterface::NOT_CHECKED`.
pub const NOT_CHECKED: i64 = -1;
/// `UpdateFetcherInterface::UNKNOWN`.
pub const UNKNOWN: i64 = -2;
/// `UpdateFetcherInterface::NOT_FETCHED`.
pub const NOT_FETCHED: i64 = -3;
/// `UpdateFetcherInterface::FETCH_PENDING`.
pub const FETCH_PENDING: i64 = -4;

/// `UpdateFetcherInterface::UPDATE_DEFAULT_URL`.
pub const UPDATE_DEFAULT_URL: &str = "https://updates.drupal.org/release-history";

/// An error of the update module (a store or HTTP failure).
#[derive(Debug, thiserror::Error)]
#[error("update: {0}")]
pub struct Error(pub String);

impl From<rupal_update::UpdateError> for Error {
    fn from(e: rupal_update::UpdateError) -> Self {
        Self(e.to_string())
    }
}

impl From<rupal_database::Error> for Error {
    fn from(e: rupal_database::Error) -> Self {
        Self(e.to_string())
    }
}

impl From<Error> for rupal_page::PageError {
    fn from(e: Error) -> Self {
        Self::Setup(e.0)
    }
}

impl From<Error> for rupal_cron::CronError {
    fn from(e: Error) -> Self {
        Self::KeyValue(e.0)
    }
}

/// PHP's boolean cast.
pub(crate) fn php_truthy(v: &Value) -> bool {
    rupal_component::nested_array::php_truthy(v)
}

/// A string value.
pub(crate) fn s(v: &str) -> Value {
    Value::str(v)
}

/// `(string) $this->t(...)`.
pub(crate) fn tr(template: &str, args: &[(&str, Value)]) -> String {
    rupal_form::php::to_str(&rupal_form::php::t(template, args))
}

/// `(string) $value` of a stored value.
pub(crate) fn text(v: &Value) -> String {
    rupal_form::php::to_str(v)
}

// Config schema and default config of the module.
mod config_schema;
rupal_config::default_config!("update", include_str!("../default_config/update.yml"));
