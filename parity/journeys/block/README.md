# Block and menu journeys (Phase 5 exit criteria "blocks", "menus")

Guides: `docs/guides/modules/block.md`, `docs/guides/modules/menu_ui.md`.
The scripts write to the shared reference database: read the cleanup first. Run as root
with `python3 -I` from this folder (the menu journey is in `../menu/` and uses these helpers;
the HTTP client is `../node/nform_client.py`).

| Script | Does |
|---|---|
| `journey.py <base> <out.json>` | block journey: place, region, visibility (`request_path` `/node/1`), weight, disable, enable, delete (see the guide) |
| `../menu/journey.py <base> <out.json> [link id]` | menu journey: add "RJourney", MenuForm reorder/disable, edit, delete, add and delete the menu "RJourney menu" (with a link ID: resume at the MenuForm step) |
| `visibility.py <base> <out.json>` | block visibility on a two-language scratch site: `language`, `entity_bundle:node`, `request_path`; config, condition order, tags, presence on 4 pages; run by `../../multilingual/run.sh <out> block-vis` (scratch site only) |
| `../menu/move.py <base> <out.json>` | static link moved with its children (under a content link, to `footer`, back), the views link form, a content link deleted with a child, reset; needs `../menu/move_setup.php` + `drush cr` first; run by `../../multilingual/run.sh <out> menu-move` (scratch site only) |
| `compare.py <php.json> <rupal.json>` | compares two journey results step by step |
| `main_diff.py <php.main> <rupal.main>` | compares two `<main>` captures of `../node/capture.py` (masks the help region, BigPipe placeholders, CSRF tokens) |
| `db.py counts \| cachetags <out> \| config <prefix>` | read-only counts, cache tags and decoded config rows of the reference DB |
| `cleanup.py <baseline tags.json> [--since <max wid>] [--dry-run]` | deletes the journeys' `watchdog` rows by label and Rupal's cache rows (`serialized = 2`); prints the journeys' new cache tags (kept) |

Order: baseline (`db.py counts`, `db.py cachetags base.json`), PHP journey, Rupal journey
(`rupal serve` with `RUPAL_HASH_SALT`, docs/guides/modules/node.md), `compare.py`.

Cleanup (the reference site is shared): after both runs and with
`rupal serve` stopped, `python3 -I cleanup.py <baseline tags.json> --since <baseline max wid>`
does the Rupal cache rows and `watchdog` items below. Do not delete `cachetags` rows:
a reset counter makes old cache items with the same checksum valid again.
- Rupal cache rows: `DELETE FROM cache_<bin> WHERE serialized = 2` for each bin.
- `cachetags` rows that did not exist in the baseline (`config:block.block.default_admin_%`,
  `config:block_list`, `menu_link_content:<id>`, ...) stay: their counters must only grow.
- `watchdog`: PHP logs each deletion (`block`, `menu_link_content` rows whose variables hold
  "bmenu Powered" or "RJourney"); delete them by type and label. Each PHP login/logout writes
  `user` rows ("Session opened/closed"), not distinguishable from other agents' rows.
- The journeys delete their block and menu link themselves; check that
  `config` has no `block.block.%poweredby%` row and `menu_link_content*` tables are empty
  for the journey (`db.py counts`). AUTO_INCREMENT of `menu_link_content` and `menu_tree`
  moves on.

Re-run 2026-12-06 (`drupal-themes` build): block journey 7/7 steps (21/21 parts), menu journey 6/6 steps (20/20 parts),
0 differences.
