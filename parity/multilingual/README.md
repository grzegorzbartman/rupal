# Two-language journeys (phase 8 exit)

The phase 5 journeys and the translation journeys on one site with two languages
(English, German with the URL prefix `de`), PHP against Rupal. Each side starts from the
same database snapshot; after the journey the whole database is compared.

| File | Does |
|---|---|
| `site.sh [drop]` | scratch site `sites/ml-scratch` (DB `ml_scratch`): `standard` + `language locale content_translation config_translation rupal_parity`, German, the article type with translation on and node 1 (`../content_translation/setup.php`), `drush locale:import de ../locale/de.po`; no automated cron (it ran on one side only); `cache.backend.database` for the bootstrap, config and discovery bins (no APCu item may outlive a snapshot restore); at the end PHP's `/user/login` and `/de/user/login` are requested once, so the snapshot has the Twig cache prefix state and LocaleLookup's sources |
| `run.sh <out> [journey ...]` | the journeys below; the `drupal-themes` build of `rupal` in `$CARGO_TARGET_DIR/debug`; Rupal on port `ML_PORT` (8617), restarted for each side |
| `dbdump.py dump\|compare` | every table except `cache_*`, `sessions`, `semaphore`; masked: UUIDs, `watchdog` `wid`/`hostname`/`timestamp`, the `form`/`form_state` rows and `expire` of `key_value_expire`, the state `system.javascript_parsed`, the `_info_file_ctime` integers inside the update module's rows (PHP: the info file's ctime, Rupal: the binary's); `cachetags` and `locales_*` are reported as `[info]` (PHP's LocaleLookup writes sources on page views) |
| `login.py` | log in through `/de/user/login`, pages in both interface languages, log out through `/de/user/logout/confirm` |

Journeys of `run.sh`: `login`, `node-ce` / `node` (`../journeys/node/journey.py`, create +
edit / + delete), `fui-ce` / `fui` (`../journeys/field_ui/journey.py`, steps up to `display` /
all), `block`, `menu` (`../journeys/block`, `../journeys/menu`, plus `block/compare.py`), `ct`
(`../content_translation/journey.py`: add, edit, outdated, delete translation, plus its
`compare.py`); `lang` (`../language/journey_edit.py` on `de`), `cfg`
(`../config_translation/journey_save.py`: add and empty the German `system.site`, add the
German `system.maintenance`), `locale` (`../locale/journey_translate.py`). Opt-in: `block-vis`, `menu-move`
(`../journeys/block/visibility.py`, `../journeys/menu/move.py`; `menu-move` needs
`../journeys/menu/move_setup.php` and `drush cr` on the site before the first run). The last three run
both sides themselves (`JOURNEY_DB`, `JOURNEY_HOST`, `JOURNEY_LANG2`, `JOURNEY_SITE_OP`).

```sh
parity/multilingual/site.sh
CARGO_TARGET_DIR=<target> parity/multilingual/run.sh /tmp/ml
parity/multilingual/site.sh drop
```

## Result (2026-12-05)

Tables equal (non-info tables of the whole database, after the journey), before and (the same warmed snapshot for both runs):

| Journey | Before | After | Remaining difference |
|---|---|---|---|
| login | 44/44 | 44/44 | |
| node-ce, node | 43/44 | 44/44 | (was: the `entity_autocomplete` row; the node add form redirected to `/node/2`, PHP and now Rupal to `/nform-journey-ml`) |
| fui-ce | 46/48 | 46/48 | `config.entity.key_store.*` and `entity.definitions.*` rows of a new bundle (by design), field_ui tempstore in Rust format |
| fui | 43/44 | 43/44 | field_ui tempstore format |
| block | 44/44 | 44/44 | per step 0 differences (`block/compare.py`) |
| menu | 43/44 | 44/44 | per step 0 differences (was: the `entity_autocomplete` row of the link widget) |
| ct | 43/44 | 44/44 | per step 36/36 table dumps equal (`compare.py`); the redirect after "Save (this translation)" of a new translation is PHP's `/de/hallo-welt` (was `/de/node/1`) |
| lang | 5/5 | 5/5 | |
| cfg | 12/12 | 12/12 | `locales_target` (not counted) now equal at every step (`LocaleConfigSubscriber`); `locales_source`/`locales_location` differ by PHP's LocaleLookup page view sources |
| locale | 4/4 | 4/4 | |

The node bulk delete (`../journeys/views-bulk/journey.py` on this site, both sides from the
snapshot): the 2 `watchdog` rows of the delete equal (uid, type, message, variables, severity,
link, location).
