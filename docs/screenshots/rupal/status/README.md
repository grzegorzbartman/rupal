# Status report: PHP Drupal (Claro) and Rupal (rupal_admin)


Visual reference only: the rows differ by design (Rupal shows its own runtime rows instead of
PHP's, and the two sites are not the same site).

| File | What |
|---|---|
| [php-status-report.png](php-status-report.png) | `http://rupal-ref.ddev.site/admin/reports/status`, PHP Drupal 12.0.0-rc1, Claro, 1280 wide (the shared reference site, read only) |
| [rupal-status-report.png](rupal-status-report.png) | The same page on Rupal, `rupal_admin`, a scratch SQLite site of `scripts/rupal-ui/site.sh`, 1280 wide |
| [side-by-side.png](side-by-side.png) | Both, half size |
| [../video/status-report.webm](../video/status-report.webm) | 27 s walkthrough on Rupal: log in, Reports, Status report, the cards, collapse and expand the groups, "Run cron", "Last run 0 sec ago" (`node scripts/rupal-ui/record-status.js --url <site>`) |

What the Rupal page shows on a fresh scratch site: 3 errors (the settings file is writable, no
`config_sync_directory`, no `trusted_host_patterns`), warnings for the update data (no network:
"Failed to get available update data"; with network: "Up to date") and "Rupal update status: Not
checked" (no `rupal_release_feed_url`), and the checked rows.

Rows of the page (key: title, severity):

| Key | Title | Severity |
|---|---|---|
| `drupal` | Rupal (version, "Drupal core 12.0.0-rc1 compatible") | checked (general info card) |
| `webserver` | Web server | checked (card) |
| `cron` | Cron maintenance tasks | checked; warning/error after `system.cron` thresholds (card, "Run cron") |
| `rupal_build`, `rupal_memory` | Rupal build, Memory | checked ("Runtime" card) |
| `database_system`, `database_system_version` | Database system, version | checked (card) |
| `database_connection` | Database connection | checked |
| `database_support_json` | Database support for JSON | OK / error |
| `mysql_transaction_level` | Transaction isolation level (MySQL) | OK / warning |
| `configuration_files` | Configuration files | checked / error |
| `config sync directory` | Configuration sync directory | error when missing |
| `file system` | File system | checked / error |
| `update` | Database updates | checked / error |
| `update status` | Update notifications | checked / warning |
| `update_core`, `update_contrib` | Drupal core / Module and theme update status (update module) | checked / warning / error |
| `rupal_update` | Rupal update status (update module) | checked / warning / error |
| `password_hashing` | Password hashing | checked |
| `php_session_samesite` | SameSite cookie attribute | OK / warning |
| `trusted_host_patterns` | Trusted Host Settings | checked / error |
| `rupal_binary`, `operating_system`, `rupal_uptime` | Rupal binary, Operating system, Uptime | checked |
