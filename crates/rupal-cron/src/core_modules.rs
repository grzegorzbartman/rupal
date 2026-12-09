//! `hook_cron()` implementations and queue workers of core modules that have
//! no Rupal crate (`announcements_feed`, `package_manager`) or whose cron
//! part Rupal has not ported yet (the `Body::NotImplemented` entries).
//!
//! Ported module crates register their own implementations
//! (`modules/system`, `dblog`, `file`, `layout_builder`, `update`).

use crate::{CronContext, CronError, CronFuture, php_int};

/// `AnnouncementsFeedCronHooks::cron()`: fetches the feed when
/// `announcements_feed.settings:cron_interval` has passed since the
/// `announcements_feed` key value `last_fetch`. `AnnounceFetcher::fetch()`
/// is not ported: a due fetch fails like an unreachable feed (the error is
/// logged and `last_fetch` stays), so the next run tries again, as PHP does.
fn announcements_feed_cron(ctx: &CronContext) -> CronFuture<'_> {
    Box::pin(async move {
        let interval = ctx
            .config_get("announcements_feed.settings", &["cron_interval"])
            .await?
            .map_or(0, |v| php_int(&v));
        let last_check = ctx
            .key_value("announcements_feed")
            .get("last_fetch")
            .await?
            .map_or(0, |v| php_int(&v));
        if ctx.time.request_time() - last_check > interval {
            return Err(CronError::NotImplemented(
                "AnnounceFetcher::fetch() (the announcements feed)".into(),
            ));
        }
        Ok(())
    })
}

crate::hook_cron!("announcements_feed", announcements_feed_cron);
crate::hook_cron!("comment", not_implemented "CommentHooks::cron()");
crate::hook_cron!("locale", not_implemented "LocaleCronHooks::cron()");
crate::hook_cron!("workspaces", not_implemented "WorkspacesHooks::cron()");
crate::hook_cron!("package_manager", not_implemented "package_manager CronHook");

crate::queue_worker!(
    "media_entity_thumbnail",
    "media",
    Some(60),
    "ThumbnailDownloader"
);
crate::queue_worker!(
    "locale_translation",
    "locale",
    Some(30),
    "LocaleTranslation"
);
crate::queue_worker!(
    "package_manager_cleanup",
    "package_manager",
    Some(30),
    "Cleaner"
);
