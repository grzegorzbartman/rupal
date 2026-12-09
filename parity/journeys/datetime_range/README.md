# datetime_range journey (PHP vs Rupal)

Guide: `docs/guides/modules/datetime_range.md`. Scratch
databases only (never the shared `db`). Run as root.

| Script | Does |
|---|---|
| `run.sh php <out>` | `crates/rupal-installer/tests/fixtures/pm_datetime_range.sh golden` (drush `site:install standard` into `pm_drange_php`, site `pm-drange-php`, `pm:install datetime_range`), then `journey.py` with `Host: pm-drange-php` |
| `run.sh rupal <out> <rupal> <port>` | `rupal site:install standard` (Rupal's defaults and themes; the default build) into `pm_drange_rj` on the DDEV MySQL, `pm:install datetime_range`, `rupal serve`, `journey.py`, `compare.py` |
| `run.sh cleanup` | drops `pm_drange_php`, `pm_drange_rust`, `pm_drange_rj` and the PHP site folder |
| `journey.py <base> <label> <db> <out>` | logs in as admin; steps `type` (content type `dr` through its add form), `fields` (three `daterange` fields: date, datetime, allday), `display` (`daterange_plain`, `daterange_custom`), `cog` (custom format `d.m.Y H:i`, separator `to`), `cog-default` (`long` format), `bad` (end before start: the error), `add` (node and its page), `edit` (the edit form's values, a change, the page); the `datetime` widgets: `dt-fields` (admin time zone Europe/Berlin by SQL, five fields), `dt-widgets` (Manage form display, the cog of `dt_list`), `dt-form` (controls and select options), `dt-bad` (six invalid submissions, the messages), `dt-add`, `dt-edit`. After each step `<out>/<label>-<step>.json` |
| `compare.py <out>` | per step: config of the `dr` fields and displays (decoded without `uuid`; serialized with the UUID masked), `SHOW CREATE TABLE` and rows of the dedicated tables (node ID as position, `revision_id` masked), formatter texts; the requests (status, redirect, status messages). Exit 1 on a difference |

## Result (2026-12-05)

config 56/56 decoded and 56/56 serialized, tables (DDL and rows) 84/84, texts 8/8, requests
30/30.

With the `dt-*` steps (2026-12-06): config 164/164 decoded and 164/164 serialized, tables
276/276, texts 14/14 (the node form controls with 877 options of 19 selects, 12 error messages,
the edit form's values), requests 69/69. Not compared: the HTML of forms and pages (PHP's and Rupal's themes differ), the settings
summaries of the display pages (`crates/rupal-cli/tests/datetime_range.rs` checks two lines).
