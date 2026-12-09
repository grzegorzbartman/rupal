# Views bulk form journey

`/admin/content`'s `node_bulk_form` with the node action plugins
(`modules/node/src/actions.rs`) on two temporary articles per side. Run as
root from this folder; it writes to the shared reference database.

| Script | Does |
|---|---|
| `baseline.sh` | row counts of the tables the journey can touch (run before and after) |
| `journey.py <base> <label> <out> [--delete-only]` | logs in (form), creates `<label> node 1` and `<label> node 2` through `/node/add/article`, applies unpublish, publish, make sticky, make unsticky, promote, demote and save to both through the bulk form (filtered by `?title=<label>`), then the delete action and its confirm form (`entity.node.delete_multiple_form`); writes the rows of both nodes after each step (`../node/rows.py`) and `<main>` of each page after the redirect; logs out through the confirm form |

Order: `baseline.sh`; `journey.py http://rupal-ref.ddev.site views3-php <out>`;
`journey.py http://127.0.0.1:<port> views3-rupal <out>` (`rupal serve` with
`RUPAL_HASH_SALT`, built after the last merge); for each step and node
`../node/compare.py <out>/views3-php-<step>-<n>.json <out>/views3-rupal-<step>-<n>.json views3-php views3-rupal`;
`baseline.sh` again.

Cleanup (the reference site is shared):

- The nodes are deleted by the journey (all rows 0 after `deleted`).
- `key_value_expire`: the delete action's selection,
  `tempstore.private.entity_delete_multiple_confirm` / `1:1:node`. PHP's
  `DeleteMultipleForm::submitForm()` deletes the key `1` (not `1:node`), so
  the row stays on both sides: delete it by collection and name.
- Rupal's cache rows: `DELETE FROM cache_<bin> WHERE serialized = 2` (the `rupal:` rows are `serialized = 2` too).
- Never delete `cachetags` rows. `watchdog`: PHP's `content`
  entries are trimmed by the automated cron; delete leftovers by label
  (`variables LIKE '%views3-%'`), never by time.

Result (2026-12-02): rows of both nodes equal modulo IDs after each of the 9
steps (create, 7 actions, deleted), `changed` and revision timestamps equal
(fixed clock); messages equal (`Unpublish content was applied to 2 items.`,
..., `Deleted 2 content items.`); the redirect to the confirm form carries
`destination`, `view_id` and `display_id` like PHP; `<main>` of the listing
after an action equal modulo node IDs; `<main>` of the confirm form equal
except the BigPipe help placeholder of a cold Rupal render cache.

Re-run 2026-12-06 (`drupal-themes` build): 18/18 dumps (9 steps x 2 nodes) equal, messages
9/9 equal but the node IDs.
