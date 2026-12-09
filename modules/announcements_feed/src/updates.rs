//! `announcements_feed.post_update.php` update registrations.

use rupal_php_compat::Value;
use rupal_update::bookkeeping::PhpKeyValue;
use rupal_update::{UpdateContext, UpdateFuture};

// The description is what PHP shows: `getPendingUpdateInformation()`
// removes every `/` of the doc comment ("key/value" becomes "keyvalue").
rupal_update::post_update!(
    "announcements_feed",
    "migrate_last_fetch_state_to_keyvalue",
    "Migrates last fetch timestamp from State API to keyvalue storage.",
    announcements_feed_post_update_migrate_last_fetch_state_to_keyvalue
);

/// `announcements_feed_post_update_migrate_last_fetch_state_to_keyvalue()`:
/// state `announcements_feed.last_fetch` (default 0, cast to int) moves to
/// `key_value` `announcements_feed` / `last_fetch`.
fn announcements_feed_post_update_migrate_last_fetch_state_to_keyvalue<'a>(
    ctx: &'a mut UpdateContext<'_>,
) -> UpdateFuture<'a> {
    Box::pin(async move {
        let last_fetch = ctx
            .php_state
            .get("announcements_feed.last_fetch")
            .await?
            .map_or(0, |v| crate::fetcher::to_int(&v));
        PhpKeyValue::new(ctx.conn, "announcements_feed")
            .set("last_fetch", &Value::Int(last_fetch))
            .await?;
        ctx.php_state
            .delete("announcements_feed.last_fetch")
            .await?;
        Ok(None)
    })
}
