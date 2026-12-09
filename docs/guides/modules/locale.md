# Interface translation (`rupal-string-translation`, `rupal-module-locale`)

 PHP source: `core/lib/Drupal/Core/StringTranslation`, `core/modules/locale`
(Drupal 12.0.0-rc1), drush 14 `LocaleImportCommand`.

## How a string gets translated

1. rupal-http negotiates the languages, then calls
   `rupal_page::locale::translation_manager(conn, interface_langcode, module_enabled,
   rupal_wording)`. It asks the `StringTranslatorProvider`s of the enabled modules (locale:
   `load_translation()`), and builds a `TranslationManager` (default langcode = interface
   language; `locale: true` when the locale module is enabled). No provider module and no
   Rupal wording: no manager. `rupal_wording` is `HttpSite::rupal_site()` (the default theme is
   a Rupal theme): the manager then replaces Drupal's product wording with Rupal's source
   string before the lookup (`rupal_string_translation::wording::WORDING`).
2. The kernel runs in `rupal_string_translation::scope_current(manager, ...)` (a task-local).
   rupal-theme takes `current()` into every template job and enters it on the template thread;
   the BigPipe replacement task gets it like the database scope.
3. Code translates with `rupal_string_translation::translate(source, context)`,
   `translate_in(source, context, langcode)`, `format_plural(count, singular, plural, context,
   langcode)` and `format_date(date, pattern, langcode)`.

| Caller | Rust |
|---|---|
| Twig `|t`, `|trans`, `{% trans %}`, `{% plural %}` (with `{'context': ...}` / `langcode` options) | `rupal-twig/src/engine.rs` (`translation_options()`) |
| `t()` of form and module code | `rupal_form::php::t()` |
| Menu links, local tasks and actions (`title`, `title_context`) | `rupal_menu::title::Title::translated()`, `to_markup_value()`, `link_title()` |
| Route titles (`_title`, `_title_context`) | `rupal-http/src/page.rs`, `breadcrumb.rs` |
| Day and month names (`DrupalDateTime::format()`, `F` = `Long month name`) | `format_date()`; node dates (`modules/node/src/view.rs`), tokens (`rupal-token/src/date.rs`) |
| View labels (config translation, read side) | `modules/views/src/controller.rs` merges `language.<interface>` |

Literal English elsewhere in Rust code is not translated yet: when you port or compare a page
on a translated site, route its strings through these functions.

## Rupal's string catalog

`translations/rupal.pot` lists every interface source string of Rupal (code, Jinja templates,
declarations, help topics; 2 378 strings on 2026-12-04), for translators who make `.po` files for Rupal.
`rupal locale:import <langcode> <file>` imports such a file like Drupal's.

- Generated: `RUPAL_CATALOG_UPDATE=1 cargo test -p rupal-cli --test catalog` (the test fails
  when the file is stale: refresh it in the commit that changes interface strings).
- `rupal locale:extract [--source <checkout>] [--output <file>]`: prints the catalog built into
  the binary, or builds it from a source checkout.
- Extractor: `rupal_string_translation::catalog` (`extract_rust()`, `extract_jinja()`); the
  declarations and help topics: `crates/rupal-cli/src/catalog.rs`. Recognized calls (literal
  first argument): `t(`, `tr(`, `t_str(`, `translate(`/`translate_in(` (with a literal context),
  `Title::t(`, `format_plural(` (singular, plural, context), the Views UI form templates'
  `("$t", Str(...))`; Jinja `'...'|t`, `(a if c else b)|t`, `t('...')`. A string built at
  runtime or passed through a variable is not listed: give it a literal at the call.
- Rupal's product wording: the catalog lists Rupal's source string, not the Drupal string it
  replaces. Drupal's `.po` files still translate every shared string.

## The locale module

| Part | Rust | PHP |
|---|---|---|
| Lookup | `LocaleTranslation`, `load_translation()` (all translations of a language, reloaded when the `locale` cache tag counter changes), `@count[N]` → `@count` | `LocaleTranslation`, `LocaleLookup` |
| Plural formulas | `plural_formulae()` (state `locale.translation.formulae`), `PluralFormula::index()`, `TranslationManager::plural_index()`/`select_plural_form()` | `PluralFormula`, locale's `TranslationManager::getPluralIndex()`, `selectPluralForm()` |
| Import | `import::import_po()`, `ImportOptions` (`locale.settings` overwrite flags, drush `--type`, `--override`), `Report`; CLI `rupal locale:import <lc> <file> [--type] [--override] [--uri]` | `Gettext::fileToDatabase()`, `PoDatabaseWriter`, `LocaleImportBatch`, drush `locale:import` |
| Config translation | `config::LocaleConfigManager` (`translatable_default_config()`, `update_config_translations()`), `config::DefaultConfigStorage` (shipped `config/install` + `config/optional` in `ExtensionInstallStorage` order, predefined languages), `config::string_names()`; `import::config_batch()` (drush's second batch); the refresh step of `import_po()` and the translate form submit | `LocaleConfigManager`, `LocaleDefaultConfigStorage`, `LocaleConfigBatch`, `LocaleImportBatch::batchRefresh()` |
| XSS check | `xss::string_is_safe()` | `LocaleXss::stringIsSafe()` |
| Storage | `storage::{find, insert_source, insert_translation, update_translation, delete_translation, any_location}` | `StringDatabaseStorage` |
| Translate page | `translate::TranslatePage` (controller), `TranslateFilterForm` (session `locale_translate_filter`, filter/reset submit), `TranslateEditForm` (30 per page, plural textareas, context line, validate, submit as customized) | `LocaleController::translatePage()`, `TranslateFilterForm`, `TranslateEditForm`, `TranslateFormBase` |
| Translation status | `status::TranslationStatusPage` + `TranslationStatusForm` (projects of `locale.project`, the `locale_file` row of `sourceBuild()`, "File not found at ..." per language, the `select-all` table of a tableselect without checkboxes), theme hooks `locale_translation_last_check`/`locale_translation_update_info` with their preprocess callbacks | `TranslationStatusForm`, `LocaleSource::loadSources()`, `LocaleThemeHooks` |
| Help | `help()` (`locale.translate_page`, `locale.translate_export`, the language overview) | `LocaleHooks::help()` |
| Asset hooks | `rupal_page::asset_hooks::Locale`: `core/drupal` depends on `locale/translations`; the placeholder `locale.translation.js` is removed | `LocaleThemeAlterHooks` |
| Node `lang` | `modules/node/src/theme.rs` (node object method `rupal:langcode`) | `LocaleThemeHooks::preprocessNode()` |

Core changes made for this task: the `pager` render element (`rupal-render`
`PAGER_PRE_RENDER`, `url.query_args.pagers:<element>` cache context); before it, `#type pager`
rendered nothing anywhere.

## Parity (2026-12-03)

Scratch site `sites/loc-scratch` (DB `loc_scratch`), `parity/locale/site.sh`: standard profile,
`language locale rupal_parity`, no remote translation source, `parity/language/setup.php` (de,
pl, article type, two nodes). Imports from the handcrafted `parity/locale/de.po` (plural, context,
empty and unsafe items) and `pl.po` (three plural forms). Snapshots with `parity/locale/db.sh`.

Unit tests: `modules/locale/tests/import.rs` (SQLite: both `.po` files, report counts, the
`locale.translation.formulae` state byte-equal to PHP's `tests/fixtures/formulae.php-serialized`,
the watchdog messages, lookup with context, Polish plural forms, overwrite/delete/`--override
none`), `crates/rupal-twig/tests/translation.rs`, `rupal-string-translation` unit tests.

Import rows (`parity/locale/import_check.sh` → `compare_rows.py`; base snapshot, then `drush locale:import de`, `pl`
vs `rupal locale:import de`, `pl`): `locales_target` 21/21, `locales_source` 52/52 (2 differ
only in `version`, which the configuration step sets), `locales_location` (not
configuration) 49/49, state 2/2 (`locale.translation.formulae` byte-equal,
`system.javascript_parsed`), watchdog 4/4 outside the configuration step. Not equal (not ported):
the 210 sources and 304 locations that the configuration step adds, 6 `language.*` config rows,
4 configuration-step log rows. A re-import of both files on the imported database (12 and 9
updates on each side) is equal too, including the configuration rows (none change).

Pages (`parity/locale/run.sh`, both sides on PHP's imported database, `Host: loc-scratch`):
anonymous 10/10 (`/de/user/login`, `/pl/user/login`, `/pl/user/password`, `/de/user/password`,
`/de/node/1`, `/pl/node/1`, `/de/node/2`, `/node/1`, `/user/login`, `/de`), admin 7/7
(`/de/node/1`, `/de/admin/content`, `/pl/admin/content`, `/admin/content`,
`/admin/config/regional/translate`, `/de/admin/config/regional/translate`,
`/admin/reports/translations`); HTML, cache headers and assets.

Translate form journey (`parity/locale/journey_translate.py`: each side logs in, opens the
translate page filtered with `?langcode=de&string=n`, changes the translation of "Skip to main
content" and adds one for "Create new account", follows the redirect; rows restored between and
after the sides): 4/4 equal (status 303, `Location` with the filter query, the status message,
the `locales_target` rows with `customized = 1`).

Regression on rupal-ref with this build: `scripts/parity-html.sh` 17/17, `scripts/parity-html-admin.sh`
55/55 twice. Language scratch site (`parity/language/run.sh`): 23/25 (the two known 501 pages).

## Configuration step (2026-12-03)

`rupal locale:import` loads one `LocaleConfigManager` (shipped config and
schema from `--drupal-root`/`RUPAL_DRUPAL_ROOT`), passes it to the import's
refresh step and then runs `import::config_batch()` for the language. The
translate form submit updates the config objects of the changed strings'
`configuration` locations.

Import rows on a fresh `loc-scratch` (`parity/locale/import_check.sh`, base
snapshot, then de and pl imports on each side): `locales_target` 21/21,
`locales_source` 227/227 (lid, source, context, version),
`locales_location` (configuration) 304/304, `language.*` config rows 7/7,
state 2/2, watchdog 8/8 (4 configuration-step messages). Re-import of both
files on the imported database: the same, watchdog 16/16.

`rupal pm:install locale` on a fresh `standard` site
(`crates/rupal-installer/tests/fixtures/pm_locale.sh`): tables 4/4, config
added 8/8, changed 6/6 (the `language` display re-saves), menu links
4/4, key_value 7/7.

## Gaps

- No `locales_source` rows on lookup misses; no `cache_default` lookup items.
- No JavaScript translation files (`LocaleJs::jsTranslate()`, `_locale_parse_js_file()`): pages
  whose JS strings have translations differ from PHP.
- Strings in a language other than the interface language (`$options['langcode']`).
- The translation status of projects with an imported file (update checkboxes, "Update
  translations"), contributed projects, "Last checked: @time ago"; `tableselect` is not a form
  element type yet. `locale.check_translation`, cron updates. (The import and export forms: `import_form.rs`, `export.rs`, journey `parity/journeys/locale-media`.)
- `updateDefaultConfigLangcodes()` (a site whose default language is not English),
  `LocaleConfigSubscriber` (config saves that update locale translations).
- `LocaleThemeHooks::preprocessNode()` sets no `dir` (all configured languages are `ltr`).
- `locale` part of `Ckeditor5Hooks::jsAlter()`.
