//! Rupal port of the Drupal core module `announcements_feed` (`docs/guides/modules/announcements_feed.md`).
//!
//! - [`fetcher`] holds `AnnounceFetcher` (the feed, its `key_value_expire` row in
//!   PHP format, the Drupal version filter) and `Announcement`.
//! - [`semver`] holds `Composer\Semver\Semver::satisfies()` for the
//!   `_drupalorg.version` constraints.
//! - [`controller`] holds `AnnounceController::getAnnouncements()`
//!   (`/admin/announcements_feed`) and `AnnounceRenderer::render()`.
//! - [`block`] holds `AnnounceBlock` (`announce_block`).
//! - [`cron()`] is `AnnouncementsFeedCronHooks::cron()` (Rupal has no cron
//!   runner, the tests call it).
//! - [`updates`] holds the post update of `announcements_feed.post_update.php`.
//!
//! The theme hooks (`announcements_feed`, `announcements_feed_admin`) are
//! registered in `rupal_theme::hook_theme::recorded`; the menu link and the
//! permission come from the module's YAML files.

rupal_hook::module!("announcements_feed");

pub mod block;
pub mod controller;
pub mod fetcher;
pub mod semver;
pub mod updates;

use std::sync::Arc;

use rupal_database::Connection;
use rupal_page::help::{Help, HelpArgs, HelpOutput, t};

pub use fetcher::{Announcement, FeedError, Fetcher};

/// A public item that keeps this crate linked (`link_modules!`).
pub const MODULE: &str = "announcements_feed";

/// `%announcements_feed.feed_json_url%` (`announcements_feed.services.yml`).
pub const FEED_JSON_URL: &str = "https://www.drupal.org/announcements.json";

/// `%announcements_feed.feed_link%`.
pub const FEED_LINK: &str = "https://www.drupal.org/about/announcements";

/// The environment variable that overrides `%announcements_feed.feed_json_url%`
/// (PHP: a `parameters:` entry in the site's `services.yml`). The parity runs
/// point both sides at a local fixture server; Rupal never needs the live
/// feed in tests.
pub const FEED_URL_ENV: &str = "RUPAL_ANNOUNCEMENTS_FEED_URL";

/// The feed URL: [`FEED_URL_ENV`] or [`FEED_JSON_URL`].
#[must_use]
pub fn feed_json_url() -> String {
    std::env::var(FEED_URL_ENV)
        .ok()
        .filter(|u| !u.is_empty())
        .unwrap_or_else(|| FEED_JSON_URL.to_owned())
}

/// `AnnouncementsFeedHelpHooks::help()`.
#[rupal_hook::hook(Help)]
pub fn help(args: &mut HelpArgs<'_>) -> HelpOutput {
    Ok(match args.route_name {
        "help.page.announcements_feed" => {
            // The feed is Drupal's (a true statement); the documentation
            // link is PHP's only.
            let about = if args.rupal_theme() {
                t(
                    "The Announcements module displays announcements from the Drupal community.",
                    &[],
                )
            } else {
                t(
                    "The Announcements module displays announcements from the Drupal community. For more information, see the <a href=\":documentation\">online documentation for the Announcements module</a>.",
                    &[(
                        ":documentation",
                        rupal_php_compat::Value::str(
                            "https://www.drupal.org/docs/core-modules-and-themes/core-modules/announcements-feed",
                        ),
                    )],
                )
            };
            let link = rupal_render::markup::markup_value(&format!(
                "<a href=\"{}\">{}</a>",
                rupal_component::html::escape(&args.url("/admin/announcements_feed")),
                t("Announcements", &[])
            ));
            Some(format!(
                "<h2>{}</h2><p>{about}</p><h2>{}</h2><dl><dt>{}</dt><dd>{}</dd></dl>",
                t("About", &[]),
                t("Uses", &[]),
                t("Accessing announcements", &[]),
                t(
                    "Users with the \"View drupal.org announcements\" permission can access @link to see all announcements relevant to the Drupal version of your site.",
                    &[("@link", link)],
                )
            ))
        }
        _ => None,
    })
}

/// `AnnouncementsFeedCronHooks::cron()`: fetches the feed again (`fetch(TRUE)`)
/// when `cron_interval` seconds have passed since `last_fetch`
/// (`key_value` `announcements_feed`, PHP format), then stores the request
/// time as `last_fetch`.
///
/// # Errors
///
/// The fetch error (PHP's cron logs it and goes on with the next hook).
pub async fn cron(
    conn: &Arc<Connection>,
    client: &reqwest::Client,
    feed_url: &str,
    request_time: i64,
) -> Result<bool, FeedError> {
    let settings = fetcher::Settings::read(conn).await?;
    let store = fetcher::KeyValue::new(conn, "announcements_feed");
    let last_check = store
        .get("last_fetch")
        .await?
        .map_or(0, |v| fetcher::to_int(&v));
    if request_time - last_check > settings.cron_interval {
        let fetcher = Fetcher {
            conn: Arc::clone(conn),
            client: client.clone(),
            feed_url: feed_url.to_owned(),
            request_time,
            log: fetcher::LogContext::cron(),
        };
        fetcher.fetch(true).await?;
        store
            .set("last_fetch", &rupal_php_compat::Value::Int(request_time))
            .await?;
        return Ok(true);
    }
    Ok(false)
}

// Config schema and default config of the module.
mod config_schema;
rupal_config::default_config!(
    "announcements_feed",
    include_str!("../default_config/announcements_feed.yml")
);
