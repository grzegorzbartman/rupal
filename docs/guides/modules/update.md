# update (Update Status, Phase 9.3)

Crate `modules/update` (`rupal-module-update`). PHP: `core/modules/update/src/{UpdateManager,
UpdateProcessor,UpdateFetcher,ProjectInfo,UpdateSettingsForm,UpdateMessageTrait}.php`,
`src/Hook/{UpdateHooks,UpdateCronHooks,UpdateRequirements,UpdateThemeHooks}.php`,
`update.compare.inc` (the calculator), `src/Controller/UpdateController.php`.

## Parts

| Rupal | PHP |
|---|---|
| `projects::get_projects()` | `ProjectInfo::processInfoList()` of the enabled modules and installed themes, then the uninstalled ones with `check.disabled_extensions`; core modules are the project `drupal` (`VERSION` = 12.0.0-rc1). Only `core/` is scanned (no contrib) |
| `manager::UpdateManager` | `UpdateManager` (`getProjects()`, `refreshUpdateData()`, `getAvailable()`, `calculateProjectData()`, `projectStorage()`) and `UpdateProcessor` (`createFetchTask()`, `fetchData()`, `processFetchTask()`), the queue `update_fetch_tasks` |
| `manager::UpdateManager::fetch_data()` | `UpdateFetcher` (`buildFetchUrl()`, `getFetchBaseUrl()`, `doRequest()` with `fetch.timeout`, site key = `Crypt::hmacBase64($base_url, private key)`) through `rupal-http-client`; a 4xx/5xx/connect error logs `Error::logException()` in the `update` channel with Guzzle's message (URI without query, body summary of 120 bytes) |
| `xml::parse_xml()` | `UpdateProcessor::parseXml()` (SimpleXML casts: empty elements are `""`) |
| `calculator` | `update_process_project_info()`, `update_calculate_project_update_status()` (`UpdateProject` keeps PHP's key order; `devVersion` is stored as PHP stores it) |
| `report` | `update.status` (`UpdateController::updateStatus()`), the theme hooks `update_report`, `update_project_status`, `update_version`, `update_last_check`, `update_fetch_error_message`, `hook_help()`, `hook_page_top()` (a `PagePreload` step) |
| `settings_form` | `UpdateSettingsForm` (`update.settings`): `ConfigFormBase` with `ConfigTarget` callbacks (`intval`, `arrayToMultiLineString`/`multiLineStringToArray`) |
| `requirements::runtime()` | `UpdateRequirements::runtime()`: `update_core`, `update_contrib` (`requirementCheck()`, `getText()`) |
| `cron` | `UpdateCronHooks::cron()`: refresh + fetch when `check.interval_days` passed, else `getAvailable(TRUE)`; the notification check |

## Storage

All rows are PHP format: `key_value_expire` `update` (`update_project_projects`,
`update_project_data`, `fetch_failures`), `update_available_releases`; `key_value`
`update_fetch_task`; `state` `update.last_check`, `update.last_email_notification`; `queue`
`update_fetch_tasks`. After a `state` write the `cache_bootstrap` rows `state` and
`last_write_timestamp_cache_bootstrap` are deleted (PHP's APCu-backed state cache).

`getProjects()` resets the module and theme extension lists, as PHP does: it deletes the
`state` keys `system.{module,theme}.files` and the `cache_default` rows
`core.extension.list.{module,theme}` and `system.{module,theme}.info`. The next rendered page
writes `system.theme.files` again (`ThemeExtensionList::getPathNames()`), so the `page_top`
step does too; a cron run alone leaves it deleted.

## PHP behaviors kept

- `UpdateSettingsForm::submitForm()` calls `reset()` when `check.disabled_extensions` changes,
  but `ConfigFormBase::validateForm()` already copied the values into the editable config, so
  the comparison never sees a change: the stored data is never cleared. Rupal does the same.
- `preprocessUpdateProjectStatus()` reads `$project['dev_version']`, but the calculator stores
  `devVersion`: the "Development version" line never shows.
- `formatTimeDiffSince()` of the last check uses the wall clock (`REQUEST_TIME`), not the parity
  clock, with granularity 2 (for example "11 months 2 days" under the parity clock); Rupal does
  the same, so the page compare needs no mask.
- Each view of the report on a parity site fetches again: the info files are newer than the
  parity clock's `last_fetch` (`FETCH_PENDING`).

## Rupal release feed

`$settings['rupal_release_feed_url']` (or `settings.toml` `rupal_release_feed_url`, or
`RUPAL_RELEASE_FEED_URL`). Unset (default): nothing changes. Set: the project `rupal`
(`project_type` `core`, version `CARGO_PKG_VERSION`) is added to the projects with
`project status url` = the feed, so it is fetched from `<feed>/rupal/current` in the
drupal.org release history format, while Drupal core stays on `update.settings:fetch.url`.
It shows on the report under "Drupal core" and counts in `update_contrib` ("modules or
themes"). Fixture: `tests/fixtures/release-history/rupal/rupal.xml`; test
`tests/release_feed.rs`. The publisher side ([release.md](../release.md)): `feed.rs`
(`FeedRelease::to_xml()`, `feed_document()`, `validate_document()`: the parser,
`ProjectRelease`, `ExtensionVersion` and the calculator read the document back) and the
example `release_feed` (`entry`, `check`) that `scripts/release.sh` and `release.yml` run.

## Not ported

The notification
mail (a due mail is a logged error), `coverage_core`, the status report page, contrib
`ProjectCoreCompatibility`, projects outside `core/`, the dev datestamp format,
`hook_page_top()` on a dynamic page cache HIT.

Ported (2026-12-07): the report without data (`noData()` with the "Run cron"
and "check manually" links and their CSRF tokens) and `update.manual_status` ("Check manually":
`refreshUpdateData()`, then `fetchDataBatch()` on Rupal's no-JS batch pages, the finished
messages, back to the report).

## Proofs

- `crates/rupal-cli/tests/update_manual_check.rs`: the report without data, the manual check
  against a loopback server of the recorded fixtures (rows, queue, messages).
- `parity/journeys/cron/journey.py` `update-report-nodata`, `update-manual` (2026-12-07): with the
  14 earlier scenarios 16/16 equal on a fresh `upd-scratch`.

- `parity/journeys/cron/journey.py` scenarios `update-*` (report with the fixtures `current`,
  `security`, `missing`; cron with a due and a fresh check; the settings form): DB rows equal.
- `parity/scenarios-html-update/010-update.yml` with `scripts/parity-html-admin.sh` on the
  scratch site (variables in the file header), once per fixture.
- Fixtures: `tests/fixtures/release-history/{current,security}/drupal.xml` (drupal.org XML of
  2026-12-03, trimmed), served by `parity/journeys/cron/fixture_server.py`; no live network.
