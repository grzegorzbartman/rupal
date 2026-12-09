# Content translation (`rupal-module-content-translation`)

 and its revision 1
.
 PHP source: `core/modules/content_translation`
(Drupal 12.0.0-rc1).

## What is ported

| Part | Rust | PHP |
|---|---|---|
| Local tasks | `rupal_menu::tasks`: the "Translate" tab (`entity.<type>.content_translation_overview`, weight 100) for the supported entity types (recorded on umami) | `ContentTranslationLocalTasks` |
| Routes | `routes_alter()`: overview, `add/{source}/{target}`, `edit/{language}`, `delete/{language}` under `<canonical path>/translations` (`MANAGE_ROUTES`) | `ContentTranslationRouteSubscriber` |
| Install | `pm:install content_translation`: weight 10, the `content_translation_*` base fields of translatable entity types (rupal-installer) | `hook_install()`, `entity_base_field_info()` |
| Metadata fields | `rupal_entity::translation`: `content_translation_source`, `_outdated`, `_uid`, `_status`, `_created`, `_changed` (`TranslationInfo`, `translation_info()`); `metadata_field_definitions()`: installed by the `entity.definitions.installed` row of a PHP or imported site, else (a Rupal-installed site) by the data table's `content_translation_source` column. Entity saves fill them with the defaults (`und`, `0`, current user, request time) like PHP; proof `parity/content_translation/metadata_journey.py`, `crates/rupal-cli/tests/content_translation_metadata.rs` | `ContentTranslationHandler::getFieldDefinitions()`, `ContentTranslationHooks::entityBaseFieldInfo()` |
| Storage | `rupal_entity::save::ContentEntity` holds every translation (`switch_translation`, `add_translation`, `remove_translation`, `untranslatable_fields`); `SqlContentEntityStorage::save()` writes one data/revision-data row per translation, shared untranslatable values, `revision_translation_affected` per translation; `PathFieldItemList::computeValue()` (the `path` item of the entity's language, `sql.rs` `path_item()`) | `ContentEntityBase`, `SqlContentEntityStorage` |
| Overview | `overview.rs`: the translations table (source, status, operations: add/edit/delete links) | `ContentTranslationController::overview()` |
| Add/edit forms | `translation_forms.rs`: `AddController`/`EditController` (the node form in the target language) and `form_node_form_alter` (the `FormNodeFormAlter` hook): the title "Create %language translation of %title" / "@title [%language translation]", the "Translation" details (retranslate / outdated, author, status, created), `#multilingual`, the "(all languages)" clue (`#process` `entityFormSharedElements`), " (this translation)" on the submit button, the `delete_translation` link. Node side: `modules/node/src/translation.rs` (`TranslationFacts`, `entity_form_entity_build()`, the content log channel) | `ContentTranslationHandler::entityFormAlter()`, `NodeTranslationHandler` |
| Term, content block and media translation forms | `rupal_entity_form::translation` (`facts()`, `form_alter()`, `entity_build()`, the shared elements callback) used by `TermForm` (`modules/taxonomy/src/term.rs`: `translation_add_page()`, `translation_edit_page()`, the edit/delete pages in the content language, `TermDeleteForm` of a translation); manage access of terms in `rupal-http/src/content_translation.rs`. Content blocks (rev 10): `BlockContentForm` (`modules/block_content/src/form.rs`: the `add` operation `TranslationAdd` with the form ID `block_content_<bundle>_add_form`, `translation_add_page()`, `translation_edit_page()`, the edit and delete pages in the content language, `BlockContentDeleteForm` of a translation); media (rev 10): `MediaForm` (`modules/media/src/media_form.rs`: `translation_add_page()`, `translation_edit_page()`, the message and log links in the item's language) and `MediaDeleteForm` of a translation (`modules/media/src/form.rs`); `existing_translation_redirect()`. Proofs `crates/rupal-cli/tests/content_translation_term_forms.rs` (2 tests) and `parity/content_translation/term_journey.py` (PHP `demo_umami` scratch site vs Rupal on a copy of its dump, 85/85 parts equal) | `ContentTranslationHandler::entityFormAlter()`, `TermTranslationHandler`, `ContentEntityDeleteForm` |
| Delete translation | `NodeDeleteForm` on a translation: the question and button "Delete @language translation", `removeTranslation()` + save, the path aliases of that language, message "@language translation of the @type %label has been deleted.", log "@type: deleted %title." | `ContentEntityDeleteForm`, `NodeDeleteForm` |
| Access | `rupal-http/src/content_translation.rs`: `_access_content_translation_overview` and `_access_content_translation_manage` (`ManageFacts`: forbidden on the original language for update/delete and when the user can already update/delete the entity); also for the top bar and breadcrumb (`MenuAccess::with_content_translation`); other entity types (menu links, terms, ...): the overview answers neutral when the bundle is not translatable (`overview_other()`, the page's tabs: `overview_others_for_page()`), else 501 | `ContentTranslationOverviewAccess`, `ContentTranslationManageAccessCheck` |
| Content language | Node pages, the overview, the translation forms, navigation's top bar entity, block_content blocks, media views and term labels load the translation of the content language (`rupal_module_node::view::load_in()`/`load_entity_in()`, `getTranslationFromContext()`); views entity rows follow the display option `rendering_language` (row language field `langcode` on multilingual sites: `ResultRow::langcode`) | `EntityRepository::getTranslationFromContext()`, `EntityTranslationRenderTrait` |
| hreflang | `lib.rs` `page_attachments`: `<link rel="alternate" hreflang>` of each viewable translation of the route's node | `pageAttachments()` |
| Content language settings | `content_settings.rs`: the alter of `language_content_settings_form` (translatable bundles and fields, "Hide non translatable fields", `FieldSyncWidget` column groups), its validation and submit (field configs and base field overrides, `setEnabled()`, `setBundleTranslationSettings()`, `translation_sync`, the metadata columns of `installFieldStorageDefinitions()`) | `ContentTranslationFormLanguageHooks`, `FieldSyncWidget`, `ContentTranslationManager::setEnabled()`, `ContentTranslationThemeHooks::preprocessLanguageContentSettingsTable()` |
| default_admin | page title of a translation edit form ("(German translation)"), the title field span of a translation's canonical page, `delete_translation` as an action link | `PreprocessHooks::preprocessPageTitle()`, `FormHooks::formAlter()` |

## Not ported

- Users and comments in the translation forms (their forms answer 501; they
  are not translatable on `minimal`, `standard` and `demo_umami`; the shared
  part `rupal_entity_form::translation` is ready for them).
- The manage delete form `entity.<type>.content_translation_delete` (no
  controller: editors get 403 and use the entity's own delete form).
- The "Change" source language submit (`content_translation_source` select
  with a submit button) of the add form; the field synchronizer
  (`content_translation_synchronized_fields`); the language fallback alters;
  the contextual links deriver; the `contentTranslationDependentOptions`
  JavaScript of image fields on the content language settings page; bulk translation status changes.
- `***LANGUAGE_entity_translation***` rows of views whose base table is not a
  `*_field_data` table; the `field_or_language_join` of fields translatable
  on some bundles only (joined on the language).

## Known differences

- The watchdog `link` of the "updated" entry after editing a translation:
  PHP writes `/de/node/1` (its alias lookup in that request misses the
  `/hallo-welt` alias), Rupal writes the alias. The redirect location after
  the add (PHP: the alias, Rupal: `/de/node/1`) and the edit (the reverse)
  differ in the same way: Rupal's alias map is loaded at request start.

## Parity

- `crates/rupal-installer/tests/fixtures/pm_ct.sh`: `pm:install
  content_translation` database delta equal to drush.
- `parity/content_translation/site.sh up|drop` makes the scratch site
  `ct-scratch` (standard, language with `de`, content_translation, one
  article with translatable title and body). `run.sh <out> [scenarios]`
  compares full pages; `scenarios/` is the base state, `scenarios-translated/`
  the state after step 1 of the journey.
- `journey.py <base url> <out.json>` runs add translation, edit it (new
  revision), mark outdated, delete translation through the forms and dumps
  `node*`, `path_alias*` and the `content` watchdog rows after each step;
  `JOURNEY_STEPS=<n>` stops after n steps. `compare.py <php.json>
  <rupal.json>` masks uuids, times, hostnames and wids. Recipe: dump the
  site's DB (base), run the journey on PHP, restore, empty Rupal's cache
  rows, run it on Rupal from the same dump.
- umami (`crates/rupal-import/tests/fixtures/import_sites.sh parity umami
  .../scenarios-umami`): `/es` and `/es/recipes/pastel-victoria` equal.
