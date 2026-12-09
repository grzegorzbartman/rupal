# Module `link`

Crate: `modules/link` (package `rupal-module-link`, Drupal module name `link`).
Source: `core/modules/link` of Drupal 12.0.0-rc1., port procedure 10.2.

## Inventory of the PHP module

2,074 lines of PHP outside `tests/` (21 files), plus 141 lines of YAML, Twig and CSS.

| Item | PHP | Rupal | Status |
|---|---|---|---|
| Info, dependency `drupal:field` | `link.info.yml` | `rupal_hook::module!("link")`; info declared in `rupal-extension` (`src/defs/link.rs`) | Done. No `field` module crate exists, so the dependency is not declared (add it with the `field` crate, phase 3). |
| Service `DefaultContentSubscriber` (`PreExportEvent`, default content export of `entity:` links as `target_uuid`) | `link.services.yml`, `src/EventSubscriber/` | none | Deferred: needs the event bus and the default content exporter (phase 5, recipes). |
| Parameter `link.skip_procedural_hook_scan` | `link.services.yml` | none | Not needed: Rupal has no procedural hook scan. |
| Field type `link` (`LinkItem`): columns `uri` varchar 2048, `title` varchar 255, `options` blob big serialized; index `uri(30)`; properties `uri`, `resolvable_uri` (computed), `title`, `options` (map); main property `uri`; settings `title` (1) and `link_type` (17); `isEmpty`, `getTitle`, `getUrl`, `isExternal`, `setValue`/`onChange` for `resolvable_uri` | `src/Plugin/Field/FieldType/LinkItem.php`, `LinkItemInterface.php`, `LinkTitleVisibility.php` | `item.rs` | Done. Registered as plugin `FieldType` `link` (`#[plugin]` on `LinkItem`). `options` round-trips as PHP `serialize()` bytes. |
| `LinkItem::fieldSettingsForm()` | same | none | Deferred: Form API (phase 4). |
| `LinkItem::generateSampleValue()` | same | none | Deferred: needs `Random` (phase 1 component) and the sample value API (phase 3). |
| Data type `resolvable_uri` (`LinkResolvableUriComputed`) | `src/Plugin/DataType/` | `LinkItem::resolvable_uri`, `set_resolvable_uri` | Done (get and set). Cache metadata of the generated URL: deferred (phase 1 cache, phase 4 URL generator). Not a TypedData plugin (no TypedData yet, phase 3). |
| Widget `link_default` (`LinkWidget`): `getUriAsDisplayableString`, `getUserEnteredStringAsUri`, `validateUriElement`, `validateTitleNoLink`, `settingsSummary`, `massageFormValues`, `defaultSettings` | `src/Plugin/Field/FieldWidget/LinkWidget.php` | `widget.rs` | Done. Registered as plugin `FieldWidget` `link_default` (`plugins.rs`). |
| Widget `formElement`, `settingsForm`, `flagErrors`, `errorElement`, `#states`, `entity_autocomplete` element | same | none | Deferred: Form API, form elements, `#states` (phase 4). |
| Formatter `link` (`LinkFormatter`): `viewElements`, `buildUrl`, `settingsSummary`, `defaultSettings` | `src/Plugin/Field/FieldFormatter/LinkFormatter.php` | `formatter.rs` | Done, including `trim_length`, `url_only`, `url_plain`, `rel`, `target`, token clearing in titles. `settingsForm`: deferred (phase 4). Field item `_attributes` (RDF/metadata): not ported (no caller yet). |
| Formatter `link` in page render arrays (entity view displays) | `LinkFormatter::viewElements()` | `rupal-field` `formatter.rs` (`"link"`), URL from `FormatterEnvironment::link_url()` (node `PageEnvironment` → `rupal_page::path_validator`) | Done for titled links (`#type link`, `rel`, `target`, `trim_length`; `internal:`/`entity:`/external URIs through the page path validator: decode, language prefix, alias, router). 501: `url_only`, an empty title, title tokens. |
| Formatter `link_separate` (`LinkSeparateFormatter`) | `LinkSeparateFormatter.php` | `formatter.rs` | Done. Both formatters are registered as `FieldFormatter` plugins (`plugins.rs`), settings parsed from config. |
| Link generation (`#type => link`, `LinkGenerator::generate()`, `<nolink>` span, `<button>` button) | core `LinkGenerator` | `formatter::generate_link` | Done for the cases the formatters use. Not: `hook_link_alter`, `set_active_class`, `hreflang`/language option. |
| Constraints `LinkType`, `LinkAccess`, `LinkExternalProtocols`, `LinkNotExistingInternal`, `LinkTitleRequired` | `src/Plugin/Validation/Constraint/` (10 files) | `constraints.rs` | Done. Registered as `Constraint` plugins with their message options (`plugins.rs`). Validation does not dispatch through the plugins yet (TypedData, phase 3). |
| `AttributeXss` | `src/AttributeXss.php` | `attribute_xss.rs` | Done. |
| `hook_help` | `src/Hook/LinkHooks.php` | `hooks::help` | Done as a function. Not registered: the `help` module declares the hook type (phase 5). |
| `hook_field_type_category_info_alter` (adds `link/drupal.link-icon`) | `LinkHooks.php` | `hooks::FIELD_TYPE_CATEGORY_LIBRARY` | Data only. Not registered: needs `field_ui`/field type categories (phase 5). |
| `hook_theme`: `link_formatter_link_separate` (variables `title`, `url_title`, `url`), preprocess `link` = `Link::fromTextAndUrl(url_title, url)` | `src/Hook/LinkThemeHooks.php` | `formatter::THEME_HOOKS`, `render_element` | Data and preprocess done. Not registered: no theme registry (phase 4). |
| Template `link-formatter-link-separate.html.twig` | `templates/` | none in the crate: the theme's template; PHP's module and default_admin templates are test fixtures (`tests/fixtures/templates/`) | Done; rendered with `rupal-twig` in `tests/fixtures_parity.rs`. |
| Config schema (`field.storage_settings.link`, `field.field_settings.link`, `field.value.link`, `field.formatter.settings.link*`, `field.widget.settings.link_default`) | `config/schema/link.schema.yml` | `src/config_schema.rs` (Rust declaration) | Done. |
| Library `drupal.link-icon` and CSS | `link.libraries.yml`, `css/` | none (the copies of `link.info.yml`, `link.libraries.yml`, `link.services.yml` and `css/` were never read and are deleted; extension info is a declaration in `rupal-extension`) | Not ported (Rupal themes bring their own CSS). |

## Infrastructure that the port uses

The link module uses the shared crates. It keeps no
copy of their code:

| Need | PHP | Rupal |
|---|---|---|
| `parse_url()`, `parse_str()`, `(string)` casts | PHP | `rupal_component::php` |
| `UrlHelper::parse()`, `buildQuery()`, `isExternal()`, `stripDangerousProtocols()` | `UrlHelper` | `rupal_component::url_helper` (`AllowedProtocols`) |
| `Html::decodeEntities()`, `Unicode::truncate()` | `Html`, `Unicode` | `rupal_component::html`, `rupal_component::unicode` |
| `Url::fromUri()`, `Url` targets and options, `UnroutedUrlAssembler::assemble()` | `Drupal\Core\Url` | `rupal_routing::{Url, UrlGenerator}`: `url::from_uri()` passes the environment as `PathValidator` |
| `isExternal()`, `isRouted()`, `access()`, `toString()` over the environment | `Url` | `url::LinkUrl` (extension trait) |
| Path matching, route generation, route access, permissions, node autocomplete labels, allowed protocols, base path, token replacement | routing, access, entity, token services | `LinkEnvironment` |

`LinkEnvironment` has only test implementations, and no other crate calls this crate's code
(the binary links it for its plugins and theme data). Routed URLs are generated by the
environment (`generate()`), unrouted ones by rupal-routing's assembler.

Behavior that changed with the move, toward PHP (no fixture had these cases):
`entity:node` without `/` is a routed URL with a NULL `node` parameter (PHP: `$entity_id === ''`
is false), not an error; `Html::decodeEntities()` decodes every HTML5 name, not 12.

## PHP behavior worth knowing (all in the fixtures)

- `getUserEnteredStringAsUri()` trims only in the default branch: `" /node/1 "` becomes
  `internal: /node/1 `, `"  "` becomes `internal:  `, but `"0"` stays `0` (PHP `empty("0")`).
  `" https://example.com "` has no scheme for `parse_url()`, so it becomes `internal: https://example.com `.
- `x(1)` is not an autocomplete value (the regex needs whitespace before `(`); `a (b) (7)` is `entity:node/7`.
- `internal://example.com` parses with a host and no path, so it is the `<none>` route (empty URL).
- `internal:?x=1&x=2` gives `?x=2`; `internal:?i[j[k]]=l` gives `?i%5Bj%5Bk%5D=l`; `a+b=c` gives key `a_b`.
- `//example.com/x` is an external URL, but `LinkExternalProtocols` rejects it (no scheme).
- `LinkAccess` needs `link to any page` or route access: anonymous users get a violation for
  `internal:/admin`, and also for routes that do not exist.
- `title` `"0"` is empty for `getTitle()` (fixture). The formatters use `!empty($item->title)`
  too; Rupal applies the same rule (no fixture for this case).
- The `link_separate` formatter uses the URL as link text with `url_only`, but still `NULL` when the item has no title.
- The default admin theme overrides `link-formatter-link-separate.html.twig`; the fixtures render both templates.

## Tests

- `tests/fixtures/link.json`: 914 golden cases from PHP 8.5 (`tests/fixtures/generate.sh`; the
  script copies `generate.php` into the DDEV project).
- `tests/fixtures_parity.rs`: 12 tests. Routing facts recorded by the same PHP run feed a fake `LinkEnvironment`.
- `tests/url_validation.rs`: the 54 URLs of `LinkItemUrlValidationTest`.
- `tests/plugins_parity.rs`: 3 tests. Plugin IDs and attribute fields equal PHP (`fixtures/plugins.json`); `create_instance` for each plugin type; no link plugins without the module.
- Unit tests in `url.rs`; the URL helpers are tested in rupal-component and rupal-routing.

## Coverage of the 18 PHP test classes

| PHP test class | Status | Rust test / reason |
|---|---|---|
| `Unit/AttributeXssTest` | covered | `attribute_xss_sanitize` (all 17 provider cases + 6) |
| `Unit/.../LinkAccessConstraintValidatorTest` | covered | `constraint_violations` (admin, anonymous). `testUnexpectedValue`: not applicable, the Rust type is `&LinkItem`. |
| `Unit/.../LinkExternalProtocolsConstraintValidatorTest` | covered | `constraint_violations` |
| `Unit/.../LinkNotExistingInternalConstraintValidatorTest` | covered | `constraint_violations` (not found, invalid parameter, missing parameter) |
| `Unit/.../LinkTitleRequiredConstraintValidatorTest` | covered | `constraint_violations` (title setting 0, 1, 2) |
| `Unit/.../LinkTypeConstraintValidatorTest` | covered | `constraint_violations` (link_type 1, 16, 17; invalid URIs) |
| `Unit/LinkFormatterTest` | covered | `formatter_output` (malformed URI gives `<none>`, summaries); URL errors are `Err(UrlError)` |
| `Kernel/LinkItemUrlValidationTest` | covered | `url_validation.rs` (link violations; `PrimitiveType` belongs to TypedData) |
| `Kernel/LinkFormatterTest` | covered | `formatter_output` ("With attributes": `on*` removed, `class` kept), both formatters |
| `Kernel/LinkItemTest` | partial | item values, `resolvable_uri` get/set, `getTitle`, options. Gap: entity save/load (needs `entity_test` and phase 3 storage), `generateSampleValue`. |
| `Kernel/LinkFormatterDisplayTest` | partial | element HTML for the input value set. Gap: field template wrapper and entity view display (phase 3/4). |
| `Kernel/LinkSeparateFormatterDisplayTest` | partial | element HTML with module and default_admin templates. Gap: entity view display (phase 3/4). |
| `Kernel/GenericTest` | partial | `hook_help`. Gap: module install/uninstall with config schema (phase 2/5). |
| `Kernel/LinkFieldWidgetTest` | gap | form elements (phase 4) |
| `Kernel/LinkItemSerializationTest` | gap | serialization normalizers (phase 7) |
| `Functional/LinkFieldTest` | gap | Field UI and node forms in a browser (phase 5 parity journey) |
| `Functional/Views/LinkViewsTokensTest` | gap | Views (phase 6) |
| `FunctionalJavascript/LinkFieldFormStatesTest` | gap | `#states` JavaScript (phase 4) |

Result: 9 of 18 covered, 4 partial, 5 gaps. `parity/coverage.yml` does not exist yet; this table is the input for it.

## Gaps in the registries

The field type, the widget, the 2 formatters and the 5 constraints are plugins
(`rupal_entity::plugin`), filtered by the enabled modules of the snapshot
(`snapshot.plugins::<FieldFormatter>()`). `tests/plugins_parity.rs` checks the IDs, the provider
and the attribute fields against the PHP definitions (`tests/fixtures/plugins.json`, made by
`tests/fixtures/plugins.sh` with Drush). Field storage still reads the column layout from the
compiled-in `FieldType` registrations (not filtered), as before.

Still not registered: theme hooks (no theme registry, phase 4), `hook_help` and
`hook_field_type_category_info_alter` (their hook types belong to `help` and `field_ui`, phase 5),
the `DefaultContentSubscriber` service (event bus, phase 5). The link crate exposes data
(`formatter::THEME_HOOKS`, `hooks::FIELD_TYPE_CATEGORY_LIBRARY`) and plain functions for them.
