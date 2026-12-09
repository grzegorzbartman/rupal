# Update system: `rupal updatedb`

Crate: `rupal-update`. Commands: `rupal updatedb:status` (`updbst`), `rupal updatedb` (`updb`),
`rupal node:access-rebuild` in `rupal-cli`.

## Use

```sh
export RUPAL_DATABASE_URL=mysql://root:root@127.0.0.1:<port>/<db>
export RUPAL_DRUPAL_ROOT=<checkout>/tmp/drupal   # extension list, config schema
rupal updatedb:status                 # table like drush; --format=json
rupal updatedb -y                     # --force, --no-cache-clear
rupal node:access-rebuild             # NodeAccessRebuild::rebuild()
```

## Register updates in a module crate

```rust
// modules/<name>/src/updates.rs
use rupal_update::{UpdateContext, UpdateFuture};

rupal_update::update_last_removed!("mymodule", 10000);
rupal_update::hook_update_n!("mymodule", 10001, "Add the foo table.", mymodule_update_10001);
rupal_update::hook_update_n!("mymodule", 10002, "Not ported yet.", not_implemented);
rupal_update::post_update!("mymodule", "fix_bar", "Fix the bar config.", mymodule_post_update_fix_bar);
rupal_update::removed_post_updates!("mymodule", [("mymodule_post_update_old", "11.0.0")]);
rupal_update::update_dependencies!("mymodule", [("mymodule", 10001, "system", 12000)]);

fn mymodule_update_10001<'a>(ctx: &'a mut UpdateContext<'_>) -> UpdateFuture<'a> {
    Box::pin(async move {
        // ctx.conn, ctx.config (ConfigFactory with schema), ctx.state (JSON),
        // ctx.php_state (PHP format), ctx.schema, ctx.settings, ctx.sandbox
        Ok(None) // or Some(message)
    })
}
```

- The description is what PHP shows: for `hook_update_N()` the doc comment after the
  `update_get_update_list()` patterns (without `N - `), for post updates
  `trim(str_replace(["\n", '*', '/'], '', $doc))`. `crates/rupal-cli/tests/update_registry.rs`
  checks them against the Drupal source; add the module to its `MINIMAL` list (or remove it
  from `NOT_REGISTERED`) when you register a module's updates.
- Batches: set `ctx.sandbox.finished = Some(done / total)`; the runner calls the body again
  with the same `ctx.sandbox.data` until it is unset or at least 1. Config entity batches:
  `rupal_update::config_entity_updater::update(ctx, "filter_format", Some(&mut callback), false)`.
- Return `Err(UpdateError::NotImplemented(..))` for a case the port does not cover: the run
  aborts, dependents are skipped, no post update runs.
- Link the crate in the binary (`link_modules!`) and name it in tests that need its
  registrations (`use rupal_module_x as _;`).

## Order and bookkeeping (PHP rules)

| Step | PHP | Rust |
|---|---|---|
| Status list | `update_get_update_list()`: system first, then `system.schema` name order; post updates sorted | `list::update_get_update_list()`, `list::pending_post_updates()` |
| Run order | `update_resolve_dependencies()` (Graph, `hook_update_dependencies()`, system updates first) | `list::update_resolve_dependencies()` |
| Installed versions | `key_value` `system.schema`, PHP `serialize()` | `bookkeeping::SchemaStore` (PHP format) |
| Post updates that ran | `post_update.existing_updates`, appended | `bookkeeping::PostUpdateStore` |
| Equivalent updates | `core.equivalent_updates` | `SchemaStore::equivalent_update()` |
| Maintenance mode | state `system.maintenance_mode` TRUE, then FALSE (a `b:0;` row stays) | same, PHP format |
| Cache flush | `drupal_flush_all_caches()` | `flush::drupal_flush_all_caches()` (= `rupal cr`) |
| Requirements | `hook_requirements('update')` | `requirements::get_requirements()` (update-system checks only) |

## Tests and goldens (`crates/rupal-update/tests/fixtures/`)

| File | What |
|---|---|
| `parity.sh golden` | PHP minimal install into `upd_php` (`--sites-subdir=upd-php`), `simulate.py`, then `php_status.txt`, `php_status.json`, `php_updatedb.txt`, `php_rows_after.json` |
| `parity.sh rust <rupal>` | Rupal install into `upd_rust` + `simulate.py`; prints `RUPAL_UPD_MYSQL` for `crates/rupal-cli/tests/update_parity.rs` |
| `parity.sh php-check` | After the Rupal run: PHP `drush updatedb:status` on `upd_rust` says "No database updates required" |
| `resolve.php` → `resolve.json` | `update_resolve_dependencies()` golden (`tests/resolve.rs`) |
| `node_access.sh prepare|php|rows|clean <ref|grants>` | `node_access_rebuild()` on copies `upd_<set>_php` / `upd_<set>_rust`; goldens `node_access_*_php_rows.tsv`; Rust: `rupal node:access-rebuild` (ref) and `modules/node/tests/live_access_rebuild.rs` with `RUPAL_UPD_GRANTS_MYSQL` (grants) |
| `tests/batch.rs` | SQLite: `#finished` passes, PHP-format rows, abort rules |

`tests/update_registry.rs` and the live tests need `RUPAL_DRUPAL_ROOT` in a worktree (it has no
`tmp/drupal`); without it they skip.

## Cleanup

`parity.sh clean`, `node_access.sh clean ref`, `node_access.sh clean grants`. Drush may leave
an empty `web/sites/sites.php`.
