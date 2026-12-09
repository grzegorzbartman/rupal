# Language module (`rupal-module-language`)


PHP source: `core/modules/language` (Drupal 12.0.0-rc1), `ThemePreprocess::preprocessLinks()`,
`ActiveLinkResponseFilter`, `system_js_settings_alter()`.

## What is ported

| Part | Rust | PHP |
|---|---|---|
| Languages from config | `language::LanguageList` (`from_config`, `default_language`, `configurable`, `is_multilingual`, `sort`) | `ConfigurableLanguageManager::getLanguages()`, `getDefaultLanguage()`, `isMultilingual()`, `Language::sort()` |
| Negotiation config | `negotiation::NegotiationConfig` (`language.negotiation` + `language.mappings`), `LanguageTypes` (`language.types`) | config objects |
| Negotiator | `negotiation::Negotiator::negotiate()`: interface, content, URL and the other `language.types:all` types; per-method cache shared by the types; default language as `language-default` | `LanguageNegotiator::initializeType()`, `getCurrentLanguage()` |
| Methods | URL (path prefix, domain), URL fallback, session (query parameter; session value when given), user, user admin (`is_admin_path`), browser (`best_matching_langcode` = `UserAgent::getBestMatchingLangcode()`, mappings; sets the page cache kill flag), selected, interface (UI), content entity (query) | `Plugin/LanguageNegotiation/*` |
| Path processors | `path::process_inbound`, `LanguageInbound` (router processor), `LanguageOutbound` (`OutboundPathProcessor`: prefix + `languages:language_url`, domain + `absolute`/`base_url` + `url.site`, session query + `url.query_args:<param>`), `path_prefix()` (`drupalSettings.path.pathPrefix`) | `PathProcessorLanguage`, `LanguageNegotiationUrl::processInbound/processOutbound()`, `LanguageNegotiationSession::processOutbound()` |
| Hook | `negotiate` (`rupal_page::language::LanguageNegotiation`) | `LanguageRequestSubscriber::onKernelRequestLanguage()` |
| Switcher | `switcher::LanguageBlock` (`language_block:language_interface`, `language_block:language_content`), `switch_links()`, request-bound lazy builder `rupal:language_block:links` | `LanguageBlock`, `LanguageNegotiationUrl::getLanguageSwitchLinks()` |
| Admin pages | `admin::LanguageListController` + `LanguageOverviewForm` (`language_admin_overview_form`: name, default radio, weight, operations, tabledrag), `LanguageEditController` + `LanguageEditForm` (`language_admin_edit_form`), `LanguageDeleteController` + `LanguageDeleteForm` (`language_delete_form`). The edit form submits (label, direction, `updateLockedLanguageWeights()`, `language` log entry, message, redirect); the overview and delete submits save through `delete.rs` (`save_overview()` = `LanguageListBuilder::submitForm()`, `delete_language()` = `ConfigurableLanguage::delete()` with the `configurable_language_delete` hooks of block and node and `LanguageDeletedRegistration`s; locale's in `modules/locale/src/language_delete.rs`). Access: `configurable_language` in `pipeline::config_entity_access` (locked: forbidden; delete of the default language: forbidden; else `administer languages`), create access and menu link access in `access.rs`; help text in `rupal_page::blocks::admin_help` | `LanguageListBuilder`, `LanguageEditForm`, `LanguageDeleteForm`, `LanguageAccessControlHandler`, `LanguageHooks::help()` |
| Detection form | `negotiation_configure::NegotiationConfigureForm` (`METHODS`: the core negotiation plugins as Rust declarations; `types_info()`), its submit (`updateConfiguration()`, `saveConfiguration()`, switcher blocks) | `NegotiationConfigureForm`, `LanguageNegotiator` |
| Add form | `add::LanguageAddForm` (predefined and custom, `ConfigurableLanguage::postSave()`), `add::LanguageAddedRegistration` (locale: render cache, the translation update batch `rupal_module_locale::language_add`) | `LanguageAddForm`, `LocaleFormHooks::formLanguageAdminAddFormAlterSubmit()` |
| Content language settings | `content_settings::ContentLanguageSettingsForm` (`language.content_settings_page`: entity types, bundles, `language_configuration`, the submit of `ContentLanguageSettings`), `FormLanguageContentSettingsFormAlter` (content_translation's alter), `preprocess_table` and Rupal's template `language-content-settings-table.html.jinja`; parity `parity/language/content_settings_*.py`, browser journey `scripts/rupal-ui/content-language-journey.js` | `ContentLanguageSettingsForm`, `LanguageConfiguration`, `ContentLanguageSettings`, `LanguageThemeHooks::preprocessLanguageContentSettingsTable()` |
| Theme | `hook_theme::registration()` (two form theme hooks), `language_preprocess_block` (`role="navigation"`); Rupal's template `language-negotiation-configure-form.html.jinja` | `LanguageThemeHooks` |

Core parts that this task changed (they work without the module, monolingual):

- `rupal_page::language::PageLanguage` on `PageRequest.language`: `<html lang dir>`,
  `drupalSettings.path.pathPrefix`/`currentLanguage` (URL language), aggregate `language=`,
  the `languages` cache context value, `Content-language` (interface language).
- `rupal_routing::UrlContext::outbound` (`OutboundProcessors`); `PageLanguage::url_context(host)`
  and `path_in_language(path, langcode)`. Users so far: Twig/link URLs (`render.rs`), the
  breadcrumb, the navigation sidebar, user forms, the login block action, node canonical and
  shortlink head links, the navigation logo and the top bar's entity link (entity language),
  the BigPipe no-JS meta refresh, contextual link IDs (`langcode` = URL language), the username
  link, views (exposed form and views form action, node row URLs in the node language), the
  block layout (destination, enable/disable URLs, the demo link).
- `rupal_page::active_link::set_link_active_class()` (anonymous HTML responses, `kernel()`).
- `preprocess_links`: `data-drupal-language` on `<li>` of links with a `language`.
- Config overrides: `rupal-http/src/language.rs::apply_overrides()` (the interface language's
  `language.<lc>` collection on the page config objects).
- `PageRequest.path_info`: the path before inbound processing (`root_path` of exception pages,
  the form action = request URI).

## Request flow

1. `kernel()` (rupal-http): account from the session, then `language::negotiate()` reads
   `language.*` + `system.site` (cached config storage) and invokes the hook.
2. `kernel_handle()`: decode processor, the language inbound processor, front page.
3. Page assembly: config overrides, `PageRequest.language`; URLs through the context's
   outbound processors.
4. `kernel()`: `Content-language`, then the active link filter (anonymous, `text/html`).

## Parity (2026-12-02)

Scratch site `sites/lang-scratch` of `~/rupal-ref` (DB `lang_scratch`): `drush site:install
standard --sites-subdir=lang-scratch --db-url=mysql://root:root@db/lang_scratch`, `en language
rupal_parity`, `parity/language/setup.php` (de, pl with prefixes, `system.site` name and slogan
for de, the switcher block in default_admin's content region, article type, an English and a
German article). `parity/language/run.sh` (both sides `Host: lang-scratch`, cache bins emptied
before each side): 11/11 full pages and cache headers equal: `/`, `/de`, `/pl` (403 front),
`/node/1`, `/de/node/1`, `/pl/node/1`, `/node/2`, `/de/node/2` (German node), `/de/does-not-exist`,
`/pl/does-not-exist`, `/de/node/1?a=1` (switcher links with the query, dynamic page cache HIT).

As admin (`parity/language/scenarios/020-admin.yml`): 7/10 equal: `/de/node/1`, `/de/user/1`,
`/de/admin/content` (views language filter and column), `/pl/admin/structure/block`,
`/admin/config/regional/language`, `.../edit/de`, `.../delete/pl`. Not equal:
`/de/admin/structure/block/library/default_admin` (the "Add content block" local action is
missing; not language related), `/admin/config/regional/language/add` and `.../detection` (not
ported, 501). Anonymous forms (`030-anonymous-forms.yml`): 4/4: `/de/user/login`,
`/pl/user/password`, `/pl/node/2`, `/de/user/1` (403 with the login block: the block's
`request_path` condition reads the unprocessed path of the exception sub-request).

Regression check on rupal-ref with this build: `scripts/parity-html.sh` 16/16 equal;
`scripts/parity-html-admin.sh` 10/11 (`/admin/content`: path aliases of two journey nodes,
`/nform-journey-*`, that another agent left; path alias processing is not ported).

Edit form journey (`parity/language/journey_edit.py`: each side logs in, saves `pl` as
"Polski", follows the redirect; the script restores the config rows between and after the
sides): 5/5 equal (status 303, `Location`, the status message markup, every
`language.entity.*` row byte for byte, the `language` watchdog row).

URL generation: `tests/url_generation.rs` against `tests/fixtures/url_generation.json`
(`tests/fixtures/generate.sh`, drush on the scratch site): 50 routes × en/de/pl × relative/absolute
= 300/300 (URL string and cache contexts, or exception class).

## Gaps

- Admin UI: the delete of a language that other configuration depends on (`ConfigEntityBase::preDelete()`'s fixes, 501); `LocaleJs::invalidate()` on delete.
- Views: the language filter options list the configurable types `language_interface` and
  `language_content` only; `***LANGUAGE_entity_translation***` rendering languages are not
  ported (one translation per entity on the parity site).
- Session method: the session value is not read (`session_language: None`) and `persist()`
  does not write; anonymous `?language=` query rewriting is ported.
- `hook_language_switch_links_alter()`, link access checks of the switcher, native names
  (locale), the session switcher.
- `UrlContext::root()` call sites without the language context (see consequences).
- Cache context facts: all `languages:<type>` values are the interface langcode.
- Entity translations (`content_translation`), interface translation (`locale`): Phase 8.2/8.3.
