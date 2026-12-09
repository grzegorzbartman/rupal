# ckeditor5

Crate `modules/ckeditor5` (`rupal-module-ckeditor5`), server side only: CKEditor 5 itself and the
`ckeditor5/*` libraries are PHP's files in the docroot. PHP: `core/modules/ckeditor5/src/
{Plugin/Editor/CKEditor5.php,Plugin/CKEditor5PluginManager.php,HTMLRestrictions.php,
Plugin/CKEditor5Plugin/*.php,Hook/Ckeditor5Hooks.php}`, `ckeditor5.ckeditor5.yml`.

## What is ported

| PHP | Rust |
|---|---|
| `CKEditor5::getJSSettings()`, `getLibraries()` | `Ckeditor5` (`EditorBehavior`, plugin `ckeditor5` of the `Editor` type) |
| `CKEditor5PluginManager` discovery (`YamlDiscoveryDecorator`) | `definitions::definitions(docroot, modules)`: `<module>.ckeditor5.yml` of the enabled modules, defaults of the plugin attributes, providers filtered, cached |
| `getEnabledDefinitions()`, `isPluginDisabled()` | `manager::enabled_definitions()` (ksort, conditions `toolbarItem`, `imageUploadStatus`, `filter`, `requiresConfiguration`, `plugins`, arbitrary/wildcard HTML support) |
| `getCKEditor5PluginConfig()` | `manager::ckeditor5_plugin_config()` (`mergeDeepArray` of each plugin's dynamic config) |
| `getEnabledLibraries()` | `manager::enabled_libraries()` |
| plugin classes | `Heading`, `Image` (upload URL with CSRF placeholder), `ImageResize`, `ListPlugin`, `SourceEditing`, `CodeBlock`, `GlobalAttribute`, `CKEditor5PluginDefault` |
| `HTMLRestrictions` | `html_restrictions::HtmlRestrictions`: all of it: the constructor's netting of the global `*` attributes, `fromString()`, `fromTextFormat()`/`fromFilterPluginInstance()` (`validation::format_restrictions()`, `filter_restrictions()`), `merge()`, `diff()`, `intersect()` with wildcard tags and wildcard attribute names, the subsets, `getAllowedElements()`, `toCKEditor5ElementsArray()`, `toFilterHtmlAllowedTagsString()`, `toGeneralHtmlSupportConfig()` |
| `getProvidedElements($ids, $editor, $resolve, $creatable_only)` | `manager::get_provided_elements()` (`provided_elements_of()`: the subsets of `SourceEditing`, `Heading`, `ListPlugin`, `Media`, `Alignment`, `Style` and the subset checks) |
| `Plugin/Validation/Constraint/*` (ten constraints) | `validation` (registered with rupal-config's `ModuleConstraint`), `validate_pair()` |
| `CKEditor5::buildConfigurationForm()`, `validateConfigurationForm()`, `getEventualEditorWithPrimedFilterFormat()`, `mapPairViolationPropertyPathsToFormNames()`, `filterFormatEditFormSubmit()` | `format_form` (`submit()`, `eventual_pair()`, `visible_plugin_forms()`) |
| `Ckeditor5Hooks::editorPresave()` | `presave::editor_pre_save()` (also used by recipes) |
| `CKEditor5ImageController` (`ckeditor5.upload_image`) | `image_upload` |
| `ckeditor5_library_info_alter()`, `ckeditor5_js_alter()` | `rupal_page::asset_hooks::Ckeditor5` (without locale) |

## Not ported (fails as not implemented, HTTP 501)

- The dynamic config of the plugin classes `Style`, `Alignment`, `Language`,
  `EntityLinkSuggestions`, and the wildcard HTML support plugin's config (wildcard tags on a page).
- The settings forms of `Alignment`, `Language`, `Style`, `Media` on the format form; the
  `StyleSensibleElement` constraint (reported as not checked).
- The `locale` module: CKEditor 5 translations (`LanguageMapper`, translation libraries).
- The media and entity link suggestion controllers; scaling an upload above the maximum
  dimensions.
- Admin side: admin libraries (the toolbar UI needs JS: the items are a JSON textarea),
  `SmartDefaultSettings` (switching a format to CKEditor 5).

## Checks

- `cargo test -p rupal-module-ckeditor5` (HTMLRestrictions unit tests, `tests/format_form.rs`:
  the format form's save against PHP's rows and messages);
  `cargo test -p rupal-config --test schema_parity editor_config` (the constraints on
  `editor.editor.*` and 382 mutations against PHP, no Drupal file);
  `parity/journeys/ckeditor5/run.sh` (16 format form posts and the image upload on PHP and Rupal);
  `cargo test -p rupal-module-editor --test attachments` (settings and libraries of
  `basic_html`/`full_html` equal to PHP).
- `scripts/parity-html-admin.sh` pages with a `text_format` element: `/block/add/basic`,
  `/taxonomy/term/1/edit`, `/admin/structure/taxonomy/manage/tags/add`.
