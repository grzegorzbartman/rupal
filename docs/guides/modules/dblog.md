# dblog (UI part)

Crate `modules/dblog` (`rupal-module-dblog`). The `watchdog` writer is rupal-logger.
PHP: `core/modules/dblog/src/{Controller/DbLogController.php,Form/DblogClearLogConfirmForm.php,
Hook/DblogHooks.php}`, `config/optional/views.view.watchdog.yml`.

## Routes

| Route | PHP | Rupal |
|---|---|---|
| `dblog.overview` `/admin/reports/dblog` | the `watchdog` view (views takes over the route); without views `DbLogController::overview()` | views (`modules/views/src/watchdog.rs`, see "The watchdog view"); without views `overview::Overview` (see "The overview without views") |
| `dblog.event` `/admin/reports/dblog/event/{event_id}` | `DbLogController::eventDetails()` | `controller::EventDetails`: one `watchdog` row (+ `users`, `users_field_data` name), `table` with header cells, date `long`, `username`, `createLink()` for location/referrer, backtrace row; 404 for an unknown wid |
| `dblog.page_not_found`, `dblog.access_denied`, `dblog.search` | `topLogMessages($type)` | `controller::TopLogMessages`: `COUNT(DISTINCT message)` count query, pager of 30, `GROUP BY message, variables`, table sort `Count` (default desc) / `Message`; `dblog.search` needs the search module (not enabled) |
| `dblog.confirm` `/admin/reports/dblog/confirm` | `DblogClearLogConfirmForm` | `form::DblogClearLogConfirmForm`: removes the session `dblog_overview_filter`, `TRUNCATE watchdog`, status message, redirect to `dblog.overview` |

`format_message()` = `DbLogController::formatMessage()`: message through
`Xss::filterAdmin()`, variables unserialized (PHP format), `FormattableMarkup`
placeholders (`@` escaped, `%` in `<em class="placeholder">`, `:` URL); keys without a
placeholder prefix are dropped; `N;` prints the filtered message; other non-arrays print
"Log data is corrupted ...".

Table sort header: `TableSort::header()` + default_admin `preprocessTable()` are done in the
controller (`sort_header()`): the link to the current route with `sort`/`order`, `aria-sort`,
`is-active`, `sortable-heading`, the default_admin `tablesort-indicator` markup and the
`core/drupal.tablesort` library. Another theme answers 501.

## The overview without views

A site without the views module (the `minimal` profile) gets `DbLogController::overview()`
(`overview.rs`, 2026-12-04): `DblogFilterForm` (the message types of `SELECT DISTINCT type`
and the eight severities as multiple selects in an open details element; "Filter" stores the
selection in the session key `dblog_overview_filter` as JSON lists, "Reset" only with a stored
filter; nothing selected: "You must select something to filter by.") and the table: 50 rows a
page, Type / Date (`w.wid`, the default, descending) / User (`ufd.name`) sortable through
`rupal_page::tablesort` (PHP's `TableSort`), the message as `formatMessage()` truncated to 56
characters (title 256, tags stripped) linking to the event page, the row classes
`dblog-<type>` and the severity class, `LEFT JOIN users_field_data` as in PHP (no langcode
condition). Rupal Admin shows the severity icon of each row (`pages.css`). Proof against PHP
on a minimal scratch site (seeded nodes, users, 136 log rows; PHP on `min-scratch`, Rupal on a
copy of its database with Rupal's themes): the table header, rows, links, pager and filter
selects are equal on 8/8 dblog pages and form steps (first page, page 2, sort by type and
user, empty filter error, type + severity filter, severity filter, reset).

## The watchdog view

The views crate renders views on the `watchdog` base table (`dblog_views_data()` in
`modules/views/src/data.rs`, a stand-in of `DblogViewsHooks::viewsData()` like the node and
user data):

- Plugins: fields `custom`, `standard`, `machine_name` (options callback
  `getLogLevelClassMap()`), `date`, `dblog_message` (`FormattableMarkup` of message and
  variables), `dblog_operations` (`Xss::filterAdmin()` of `link`); filter `dblog_types`
  (`DbLogFilters::getMessageTypes()`) and `in_operator` with `RfcLogLevel::getLevels()`
  (`FilterEnv::field_options`); click sort of `standard`/`date`/`machine_name`.
- A base table without an entity type: the base field `wid` is the row ID; the rows are loaded
  with their user names (`watchdog::load_rows()`).
- `renderText()` of the message: strip tags, `trimText()` (cut before the last
  `PREG_CLASS_WORD_BOUNDARY` character, `…`, `Html::normalize()`), link to `dblog.event` with
  the untrimmed text as `title` when it differs (tags stripped like `LinkGenerator`).
- Table: `row_class` tokens (`{{ type }} {{ severity }}`, each class through
  `cleanCssIdentifier()`), `element_class` on cells; no views form without a bulk field.
- Exposed `multiple` filters: a multiple select without "- Any -" (`#size` ≤ 8),
  `type[]=a&type[]=b` input; labels are set after validation (an illegal choice names the
  element key, like PHP).
- The display's `css_class`, views_ui's contextual link (`entity.view.edit_form`) when
  `show_admin_links`, cache plugin `none` = max-age 0, the `dblog/drupal.dblog` library
  (`DblogHooks::viewsPreRender()`).
- Request query arrays: `PageRequest::query_array()` (parse_str() shape) for `currentQuery`,
  the destination and the table sort links; repeated plain keys keep the last value.

## Logging of 404 pages

`ExceptionLoggingSubscriber::on404()` is in rupal-http (`src/exception_log.rs`): when dblog is
enabled, every 404 response writes a `page not found` warning `@uri` with
`$request->getRequestUri()` (path and query as sent). Rows equal to PHP's (type, message,
variables, severity, link, location, referer; scratch site, 2026-12-02). `on403()` (PHP
exception class, function, file and line in the message) is not ported.

## Parity

Shared site: rows change all the time (cron keeps 1000 rows, other agents log). The scenario `parity/scenarios-html-admin-full/020-dblog-help.yml` is `paired`:
`scripts/parity-html-admin.sh` captures each page on PHP and at once on Rupal
(`rupal-parity capture --pair-base-url`), with the rows of `parity/dblog/fixture-rows.sql` in
the log (deleted by their location `http://rupal-parity.fixture/dblog` at the end). The pages: the help pages, both top pages (with fixture `page not found` and `access
denied` rows), the clear-log confirm form, the `watchdog` view filtered by
`type[]=rupal_parity_fixture` (plain, sorted by user name, with `page not found` and two
severities) and five event pages of fixture rows (placeholders, `N;`, a NULL link and referer,
a `:url` placeholder, the access denied row): 18/18 equal on two consecutive runs
(2026-12-03; one earlier run 17/18: cron trimmed real `page not found` rows between the
paired captures).

Before revision 2 (PHP and Rupal captured minutes apart):
`/admin/reports/access-denied` (default and `?order=Message&sort=asc`),
`/admin/reports/page-not-found`, `/admin/reports/dblog/confirm`, `/admin/help/dblog`: full HTML,
headers and assets equal (2026-12-02). Event pages (`event/{wid}` of an access denied row with
`%`/`@` placeholders and of a user row): `<main>` equal by hand (the wid is trimmed by cron, so
it is not in a scenario).

Never clear the log on rupal-ref: the clear-log submit is tested on a scratch site only:
`parity/dblog/journey_clear.py` (two 404 requests, the top page, the confirm form submit, the
redirect, the `watchdog` rows after the submit, the status message): 5/5 equal (2026-12-02).

Watchdog view: `/admin/reports/dblog?type[]=page+not+found` (and with `order=type&sort=desc`)
full HTML and headers equal on rupal-ref (a filter, because each capture's login writes a
"Session opened" row); on the dbl-scratch site `?severity[]=4`, `?type[]=...&order=type&sort=desc`
and `?severity[]=4&severity[]=3` equal except the navigation "Create" link (a scratch site
without node types, not dblog). The unfiltered page differs only by the rows the two logins
add.

## Gaps

- The watchdog view's SQL is not compared with PHP's (`query_matrix` covers node views only);
  fields `serialized`, filters on `uid`/`wid` and arguments of `watchdog` are not ported.
- `DblogFilterForm` and `addFilterToQuery()` (the overview without views).
- `hook_cron()` (row limit) and the `system_logging_settings` form alter.
