# Field UI journey (Phase 5 exit criterion: content type, field)

Scripts (`docs/guides/modules/field_ui.md`). They write to the shared
reference database: read the cleanup first. Run as root with `python3 -I -B` (they import
`nform_client.py` from `../node` and their own helpers).

| Script | Does |
|---|---|
| `journey.py <base> <label> <out> [steps]` | logs in as admin, runs the steps through the forms (`type`, `text`, `int`, `form`, `display`, `deltext`, `deltype`; see the docstring), saves each page, dumps the rows after each step (`<out>/<label>-<step>.json`) and the baseline first |
| `fui_rows.py <out.json>` | the dump: journey config rows (unserialized), dedicated tables' `SHOW CREATE TABLE` (`sql_mode ''`), `key_value` rows of the journey, tempstore names, `cachetags`, `watchdog` after the baseline, counts |
| `compare.py <out> [php] [rupal]` | per step: config equal modulo `uuid`, DDL byte-equal, `key_value`, invalidated cache tags (journey-related tags only: other agents use the site), watchdog `node` rows, tempstore |
| `cleanup.py <baseline.json>` | deletes everything the journey created by name (config + `cache_config` rows, tables, `key_value` rows, tempstore rows, new journey cache tags, `node` watchdog rows of "R Journey", Rupal cache rows `serialized = 2`), drops `key_value_expire` when the baseline had none and no row is left, prints the counts |
| `serve.sh <target dir> <port>` | `rupal serve` on the reference database with `RUPAL_HASH_SALT` |
| `pages.txt`, `compare_main.py` | the pages of the `<main>` parity check (`../node/capture.py`) and their comparison |
| `phpser.py` | PHP `unserialize()` (with objects) for the dumps |

Order: `journey.py http://rupal-ref.ddev.site php <out>`; `cleanup.py <out>/php-baseline.json`;
`serve.sh` (pick a free port); `journey.py http://127.0.0.1:<port> rupal <out>`;
`cleanup.py <out>/rupal-baseline.json`; `compare.py <out>`.

Never leave config or tables behind: if a run fails in the middle, run `cleanup.py` with its
baseline at once. PHP's first tempstore write creates `key_value_expire` (DDL); `cleanup.py`
drops it again when it was not there before.

## Result (2026-12-02)

`compare.py`: config rows equal after all 7 steps (modulo UUID), all dedicated tables
byte-equal, watchdog and tempstore equal. Remaining differences: the `key_value`
rows of a new storage (`entity.definitions.installed`, `entity.storage_schema.sql`,
`entity.definitions.bundle_field_map`, `config.entity.key_store.*`) and the router rebuild tags
of a new content type.

`<main>` parity as admin (`compare_main.py`): see `docs/guides/modules/field_ui.md`.

2026-12-05 (scratch sites `rr_php` from `drush si standard` and `rr_rust` from
`rupal site:install standard --drupal-defaults` + `theme:enable rupal_front --default` and
`rupal_admin --admin`; one `rupal serve` for the whole journey, no restart): the router rebuild
of the `type` step is ported. `compare.py`: 27 differences, all of them the `key_value` rows
above (0 cache tag differences in the 7 steps; config, DDL, watchdog, tempstore equal). The tags
of the compared prefixes after `type` are 16/16 equal by name and counter (`4xx-response`,
`route_match`, `http_response`, `local_task`, `routes`, six `config:system.menu.*`); the row of
`navigation.content.node_type.rjourney` is byte-equal (without `mlid`/`p*`), `menu_tree` 67/67
rows. With baselines that differ (a Rupal-defaults install), `compare.py` can print
`route_match` for `type`: both sides truncate `cachetags` in that step, so "changed since the
previous step" misreads equal counters. The menu journey on the same sites (article and node 1
made with drush on both): 20/20 equal, 0 differences.

Re-run 2026-12-06 (`drupal-themes` build): on the scratch site `fui9-scratch` (one database,
restored with DROP/CREATE between the sides): 7/7 steps, config 44/44, DDL 16/16, cache tags,
watchdog and tempstore equal; 25 differences, all the `key_value` rows.
