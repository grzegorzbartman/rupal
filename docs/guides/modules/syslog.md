# syslog

Crate `modules/syslog` (`rupal-module-syslog`), linked into rupal-cli. PHP:
`core/modules/syslog/src/{Logger/SysLog.php,Hook/SyslogHooks.php}`, `syslog.install`.

## What is ported

| Part | Rust | Notes |
|---|---|---|
| Install | module installer | `syslog.settings` from the default config, then `syslog_install()` (in `rupal-installer` `hook_install()`): `facility` = `LOG_LOCAL0` (128) on Unix, `LOG_USER` (8) elsewhere |
| `SysLog::log()` | `logger::format_entry()`, `logger::log_with()` | placeholders as `LogMessageParser` gives them (raw values, PSR-3 `{x}` → `@x`, `strtr()`), then `syslog.settings:format` with `!base_url`, `!timestamp`, `!type`, `!ip`, `!request_uri`, `!referer`, `!severity`, `!uid`, `!link` (`strip_tags()`), `!message` (`strip_tags()`); nothing when `format` is empty or `identity`/`facility` is not set |
| `logger` service tag | `rupal_logger::LoggerRegistration` | `DbLog::log()` (every log call of Rupal) hands each record to the registered loggers before the `watchdog` insert. The logger reads `syslog.settings` itself: the object exists only while the module is installed |
| `syslog()` | `logger::DevLog` | one datagram to `/dev/log` per entry, glibc's format `<PRI>Mmm dd hh:mm:ss identity: entry` (PRI = facility \| level, time in UTC); no socket, no error (PHP's `syslog()` fails silently too). `logger::set_sink()` replaces it (tests) |
| `formSystemLoggingSettingsAlter()` | `form_system_logging_settings_alter()` | `syslog_identity`, `syslog_facility` (`LOG_LOCAL0` .. `LOG_LOCAL7`, Unix only like `defined('LOG_LOCAL0')`), `syslog_format` (required), the "More information" help link when help is installed; saved by `ConfigFormBase` through `#config_target` |
| `hook_help()` | `help()` | `help.page.syslog` |

The config schema (`crates/rupal-config/src/schema/declared/syslog.rs`), the default config
(`crates/rupal-config/default_config/syslog.yml`) and the update fact (`update_last_removed`
8400, `crates/rupal-update/src/core_modules.rs`) stay in the shared crates: the tools that link no
module crate (import inspection, `config:inspect`) keep knowing them.

`$base_url` is the scheme and host of the request URI (`rupal_logger::base_url_of()`): Rupal sites
have no base path. Under `drush` PHP uses the `--uri`; `rupal` CLI commands log with their own
request URI.

## Proofs

- `cargo test -p rupal-module-syslog`: `tests/format_golden.rs`, 5/5 entries equal to PHP's
  (`tests/fixtures/syslog_entries.json`: a `SysLog` subclass whose `syslogWrapper()` records the
  entry, run with `drush php:script` on the scratch site `pm-sys-php`), the sink, the settings,
  the datagram format, `strtr()`.
- `crates/rupal-installer/tests/fixtures/pm_syslog_ife.sh`: `pm:install syslog` (then
  `inline_form_errors`) on a fresh `standard` site, drush against `rupal pm:install`, compared with
  `pm_delta.py` (goldens `pm/install-syslog.json`, `pm/install-inline_form_errors.json`).
- `crates/rupal-cli/tests/inline_form_errors_syslog.rs`: the logging settings form submit stores
  `syslog.settings` byte-equal to PHP's row after the same submit on the scratch site
  (identity `rupal-site`, facility 152, format `!type|!severity|!message`), and a 404 reaches the
  logger as `page not found|4|/<path>`.

## Not ported

- Windows: no Event Log (the select is hidden like PHP's when `LOG_LOCAL0` is undefined, and
  entries are dropped).
- The time zone of the datagram timestamp is UTC (glibc uses the local time zone).
