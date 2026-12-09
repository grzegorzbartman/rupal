# announcements_feed

Crate `modules/announcements_feed` (`rupal-module-announcements-feed`), linked into rupal-cli.
PHP: `core/modules/announcements_feed/src/{AnnounceFetcher.php,Announcement.php,
AnnounceRenderer.php,Controller/AnnounceController.php,Plugin/Block/AnnounceBlock.php,
Hook/*.php}` and `announcements_feed.post_update.php`.

## What is ported

| Part | Rust | Notes |
|---|---|---|
| Install | module installer | `announcements_feed.settings` (`max_age`, `cron_interval`, `limit`), the permission, the menu link `announcements_feed.announcement`; installed by the `standard` and `core_recommended_maintenance` recipes |
| `AnnounceFetcher::fetch()` | `fetcher::Fetcher::fetch()` | `key_value_expire` `announcements_feed`/`announcements` first; else the feed URL through `reqwest`, `validateUrl()` (drupal.org hosts), `isRelevantItem()` (`semver::satisfies()` = `Composer\Semver\Semver`), `array_filter()` keys kept, stored for `max_age`; then `array_slice()` to `limit` and featured items last (`uasort()`); PHP's log messages on errors |
| `AnnouncementsFeedCronHooks::cron()` | `cron()` | `fetch(TRUE)` when `cron_interval` has passed since `key_value` `announcements_feed`/`last_fetch`. Rupal has no cron runner: the tests call it. |
| `/admin/announcements_feed` | `controller` (`AnnounceController::getAnnouncements()`) | the `announcements_feed_admin` theme hook; on a fetch error PHP's error text; cache tag `announcements_feed:feed` |
| `AnnounceBlock` (`announce_block`) | `block` | the `announcements_feed` theme hook |
| `hook_help()` | `help()` | `help.page.announcements_feed` |
| Post update | `updates` | `announcements_feed_post_update_migrate_last_fetch_state_to_keyvalue` |

The feed URL is `https://www.drupal.org/announcements.json`; `RUPAL_ANNOUNCEMENTS_FEED_URL`
overrides it (PHP: a `parameters:` entry in the site's `services.yml`). No test uses the network.

There is no settings form: Drupal 12 has none.

## Data

`key_value_expire` and `key_value` rows of the collection `announcements_feed` are written in PHP
`serialize()` format, so PHP and Rupal read the rows of each other
(`docs/guides/data-formats.md`).

## Proofs

- `cargo test -p rupal-module-announcements-feed`: `tests/cron.rs` serves
  `tests/fixtures/feed.json` from a local server; cron fetches once per interval, the stored rows
  are byte-equal to PHP's format, bad feeds fail with PHP's messages.
- `scripts/parity-html-admin.sh` with `parity/scenarios-html-admin-full/080-announcements.yml`:
  the full page `/admin/announcements_feed`, with the feed row of
  `parity/announcements/fixture.py` (written before the captures, the earlier row put back at
  the end). The navigation link is on every admin page of the other scenarios.
- `crates/rupal-recipe/tests/fixtures/recipe_parity.sh`: `core_recommended_maintenance` and
  `standard` install the module, equal to drush.

## Not ported

- A cron runner.
- Nothing else of the module is left.
