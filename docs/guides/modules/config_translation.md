# Configuration translation (`rupal-module-config-translation`)


 PHP source: `core/modules/config_translation`
(Drupal 12.0.0-rc1).

## What is ported

| Part | Rust | PHP |
|---|---|---|
| Mappers | `MAPPERS`: the three simple config mappers of core (`system.site_information_settings`, `system.site_maintenance_mode`, `entity.user.admin_form`) | `*.config_translation.yml`, `ConfigNamesMapper` |
| Routes | `routes_alter()` (`RoutesAlter` hook): `config_translation.item.{overview,add,edit,delete}.<base route>`, paths `<base path>/translate[/{langcode}/{add,edit,delete}]` | `Routing\RouteSubscriber` |
| Access | `rupal-http/src/access.rs`: `_config_translation_overview_access`, `_config_translation_form_access` = permission `translate configuration`; the form controller: 404 for a language that is not configurable, 403 for the source language | `ConfigTranslationOverviewAccess`, `ConfigTranslationFormAccess` |
| Overview | `ItemPage` (`table_element()`/`operations_element()` of rupal-form; the original language links to the base route with a `destination`; the others Add, or Edit and Delete in a modal dialog) | `ConfigTranslationController::itemPage()` |
| Forms | `TranslationForm` (`FormKind::Add`, `FormKind::Edit`): `ListElement` (details for nested mappings and sequences with `getGroupTitle()`), `Textfield` (`label`), `Textarea` (`text`, `#rows` from words and lines); submit: the values that differ from the base config go to `language.<langcode>` (row deleted when empty), `config:<name>` invalidated, the status messages, redirect to the overview | `ConfigTranslationFormBase`, `ConfigTranslationAddForm`, `ConfigTranslationEditForm`, `FormElement\*` |
| Local tasks | `rupal_menu::tasks`: the "Translate system information" (... maintenance, account settings) tabs and the "Translate <type>" tab of every config entity and field mapper of the enabled modules (`rupal_menu::config_translation::CONFIG_ENTITY_MAPPERS`, e.g. "Translate content type", "Translate content fields") | `ConfigTranslationLocalTasks`, `ConfigTranslationLocalTask::getTitle()`, `configTranslationInfo()` |
| Config entity mapper routes | `routes_alter()` also adds `entity.<type>.config_translation_overview` (`entity.field_config.config_translation_overview.<type>`) and the add/edit/delete routes of each config entity and field mapper whose base route exists (the parameter conversion of the base route) | `ConfigEntityMapper`, `ConfigFieldMapper::getOverviewRouteName()`, `processRoute()` |
| Config entity mappers | `mapper::ActiveMapper` (`active_mapper()`: the route's entity, its config names, the field storage, the bundle parameter, `getTitle()`, `hasTranslatable()`); the overview, add and edit pages run on the simple mappers' code | `ConfigEntityMapper`, `ConfigFieldMapper`, `ConfigNamesMapper` |
| Delete form | `delete::TranslationDeleteForm`: the overrides of the mapper's names deleted, every cache bin emptied, the message, the overview | `ConfigTranslationDeleteForm` |
| Mapper lists | `lists::MapperListController` (`config_translation.mapper_list`), `lists::EntityListController` (`config_translation.entity_list`: entity, field and block list builders with the filter field) | `ConfigTranslationMapperList`, `ConfigTranslationListController`, `ConfigTranslation*ListBuilder` |
| Theme | `config_translation_manage_form_element` with the explicit template name (underscores); Rupal's template `config-translation-manage-form-element.html.jinja` (source beside translation) | `config_translation_theme()` |
| Schema | `form_element_class` (rupal-config `config_translation_schema_alter()`; the schema of the page is loaded for `PageContext::modules`) | `config_translation_config_schema_info_alter()` |

## Not ported

- The contextual links.
- The `TextFormat` and `PluralVariants` form elements (their elements are
  left out of the form; a save leaves their values as they are).
- `LocaleConfigSubscriber`: with locale, a saved translation of a shipped
  string also writes the customized `locales_target` row in PHP (the save
  journey shows it: PHP 22 `locales_target` rows after step 3, Rupal 21).
- The tab titles are not translated (`Title::Plain`).

## Parity

Scratch site `loc-scratch` (`parity/locale/site.sh`, then
`drush en config_translation content_translation`), both sides on the same
database, `Host: loc-scratch`:

- Pages `parity/config_translation/run.sh` (scenarios
  `parity/config_translation/scenarios/`), 2026-12-03: the site information
  overview, its German edit form, the Polish add form and the maintenance
  German add form are equal (HTML and headers); the account settings
  overview differs by the three Field UI tabs of the user entity ("Manage
  fields", "Manage form display", "Manage display": Rupal has Field UI routes
  for node bundles only). The base pages (`/admin/config/system/site-information`,
  `/admin/config/people/accounts`) are not ported (501).
- Saves `parity/config_translation/journey_save.py`: edit German
  `system.site`, edit it back to empty (row deleted), add Polish
  `system.maintenance`: status, redirect, messages and `language.*` rows
  12/12 equal; `locales_*` reported apart (see `LocaleConfigSubscriber`).
