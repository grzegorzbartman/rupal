# Cron

Crate `crates/rupal-cron` (`rupal-cron`). PHP: `core/lib/Drupal/Core/Cron.php`,
`core/modules/system/src/{CronController,Access/CronAccessCheck}.php`,
`core/modules/automated_cron/src/EventSubscriber/AutomatedCron.php`, the `hook_cron()`
implementations of the core modules.

## The run

`Cron::run(&CronContext)` is `Cron::run()`:

1. The lock `cron` (`DatabaseLockBackend`, 900 s, the wall clock like PHP's `microtime()`). A
   held lock logs "Attempting to re-run cron while it is already running." and returns `false`.
2. Each `hook_cron()` implementation of the enabled modules, in module list order, with PHP's
   rows of `system.cron:logging` ("Starting execution of @module_cron().", "Starting execution
   of @module_cron(), execution of @module_previous_cron() took @time.", "Execution of
   @module_previous_cron() took @time."); an error is logged like PHP logs an exception and the
   run goes on.
3. The queues of the queue worker definitions with a cron time (`queue_worker!`).
4. `state` `system.cron_last` (PHP format) and "Cron run completed.".

The current user is anonymous during the run: every row has `uid` 0. The log rows use the wall
clock (`LoggerChannel` calls `time()`), also under a parity clock.

`CronContext` carries the database, the settings, the time service, the enabled modules and
themes, the Drupal root, and the request facts of the log rows (`CronRequest`: location,
referer, IP, base URL). Helpers: `config_get()`, `php_state()`, `key_value()` (PHP format),
`php_int()`, `php_bool()`.

## Registrations

```rust
rupal_cron::hook_cron!("dblog", dblog_cron);                       // a ported hook_cron()
rupal_cron::hook_cron!("comment", not_implemented "CommentHooks::cron()");
rupal_cron::queue_worker!("locale_translation", "locale", Some(30), "LocaleTranslation");
```

Module crates register their own (`modules/{system,dblog,file,layout_builder,update}/src/
cron.rs`); `rupal_cron::core_modules` registers the modules without a crate. A
`not_implemented` entry (or a `CronError::NotImplemented`) logs
"not implemented in Rupal: ..." as an error row of the `cron` channel.

| Module | Rupal |
|---|---|
| system | flood, cache bins, expirable key values and queue garbage collection, `.htaccess` files of the stream wrappers, the security advisories fetch (`system.advisories`), `FieldPurger::purgeBatch()` of the deleted fields (`rupal_field::purge`; batch size `field.settings:purge_batch_size` or 50) |
| dblog | `row_limit` |
| file | temporary files older than `system.file:temporary_maximum_age` that no module uses |
| layout_builder | unused inline blocks: none → nothing, some → logged error (`removeUnused()` not ported) |
| update | see [modules/update.md](modules/update.md) |
| announcements_feed | interval check; a due fetch is a logged error (`AnnounceFetcher` not ported) |
| comment, locale, workspaces, package_manager | logged error |

## Entry points

| Entry | Rupal |
|---|---|
| `/cron/{key}` (`system.cron`) | `CronAccessCheck` in rupal-http (`src/cron.rs`): the key must be `state` `system.cron_key`, no maintenance mode; a refusal logs a `cron` notice; then `CronController::run()` (204) in modules/system |
| `/admin/reports/status/run-cron` (`system.run_cron`) | CSRF token of the route path (`_csrf_token`, seeded from the session), `runManually()`: "Cron ran successfully." or "Cron run failed.", redirect to the status report |
| "Run cron" on `/admin/config/system/cron` | the `CronForm` button (`runCron()`), the same messages |
| automated_cron | after the response (`kernel.terminate`, `rupal-http/src/pipeline.rs`): when `automated_cron.settings:interval` has passed since `system.cron_last`. Under a parity clock only with `$settings['rupal_parity_automated_cron'] = TRUE` |
| `rupal core:cron` (alias `cron`) | the CLI, as `drush core:cron` (`--uri` for the log rows) |

## Proof

`parity/journeys/cron/journey.py` on the scratch site of `parity/journeys/cron/scratch.sh`
(`upd-scratch`): each scenario starts from one dump, runs on PHP, records the rows, restores the
dump, runs on Rupal and compares `watchdog`, `key_value`, `key_value_expire`, `flood`,
`semaphore`, `queue`, `file_managed`, `file_usage`, `users`, the seeded cache items and the files
on disk. Masks are listed in the script header. Never run cron on the shared reference DB.

## Not ported

`ExceptionLoggingSubscriber::on403()` (no `access denied` row), the maintenance page (503) of
`/cron/{key}`, image derivative flushes, `InlineBlockEntityOperations::removeUnused()`, the
announcements feed fetch, the cron of comment, locale, workspaces and package_manager, the queue
workers of media, locale and package_manager.
