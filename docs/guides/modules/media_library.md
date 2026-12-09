# Media Library module (`modules/media_library`)

`media_library_install()` calls `MediaLibraryDisplayManager::configureFormDisplay()`/
`configureViewDisplay()` for each media type; on a standard site the `media_library` form and
view displays come from the profile's optional config, so the install writes config only and
the delta is equal to drush (`pm_media.sh`, see [media.md](media.md)).

The library works end to end for selecting existing media: the node form
widget, the modal, "Insert selected", the widget update and the save. Since revision 4 it also
adds media: the upload form of file and image types and the oEmbed form of `remote_video` (the
added item's fields, "Save", the new item checked in the view), the type tabs of the dialog
and the AJAX of the view (exposed filters, the table display) through `/views/ajax`.

## Parts

| PHP | Rupal |
|---|---|
| `MediaLibraryWidget::formElement()`, `preRenderWidget()`, `massageFormValues()` | `src/widget.rs` (`MediaLibraryWidgetBehavior`; the opener parameters need the labels `media:<mid>`, `media_bundle:<mid>`, `media_type:<id>` and `revision_id:node` of `WidgetEnv`, filled by `modules/node/src/form.rs`) |
| `form()` with the field state, `addItems()`, `removeItem()`, `validateItems()` | `rebuild_items()` and the handlers in `src/widget.rs`, registered for every form with `rupal_page::form::FormCallbacksRegistration`; the node form builds from `ContentEntityForm::rebuilt(state)` |
| `openMediaLibrary()`, `updateWidget()` | `src/open.rs`, `rupal_page::form::FormAjaxCallback` (the node form answers AJAX submissions with `run_form_with_ajax()`) |
| `MediaLibraryState` (hash: `Crypt::hmacBase64()` of the sorted parameters with the private key and hash salt) | `src/state.rs` |
| `MediaLibraryUiBuilder::buildUi()`, `checkAccess()`, `dialogOptions()` | `src/ui.rs` (type tabs `links__media_library_menu`, the add form, the view; `_custom_access` through `rupal_page::custom_access`) |
| `FileUploadForm` (no media added yet) | `UploadForm` in `src/ui.rs`: Rupal's `managed_file` markup (`UPLOAD_EMPTY`, the copied PHP output `data/upload-empty.html` and `data/added-image.html` are gone) with the Upload button's `#ajax` |
| `OEmbedForm` (no media added yet) | `UploadForm` with `oembed: Some(OEmbedInput)` in `src/ui.rs`: the URL input (`Allowed providers: @providers.`) and the "Add" button (`::addButtonSubmit`, `::validateUrl`) |
| `AddFormBase::buildForm()` with added media, `uploadButtonSubmit()`, `addButtonSubmit()`, `updateFormCallback()`, `updateLibrary()` (Save), `buildEntityFormElement()`, `getSourceFieldName()` | `src/add.rs`: the form cache (`key_value_expire` `form`/`form_state`) keeps the added items (`AddedMedia`); `add_source()` takes the `image` (the `image_image` widget of the `media_library` form display), `file` (an empty display: no widget block) and `oembed:*` sources; `save_added()` saves media and file through `rupal_module_media::media_form::prepare_save()`; the answer is `updateMediaLibrarySelection` (`AjaxCommand::Custom`) and the view with the new item checked |
| The thumbnail of an unsaved item (`Media::getThumbnailUri()`) | `rupal_module_media::media_form::file_thumbnail_uri()` (image: the file; other files: the MIME icon) and `oembed_local_thumbnail()` (oEmbed: the resource's thumbnail downloaded at "Add" time, the file entity at save time); `fetch_resource()` reads and writes the `media`/`oembed_providers` key/value row |
| The type tabs (`media_library_content=1`, a POST without `form_id`) | `UiController` renders the page part; the `drupal_ajax` main content renderer answers with an insert (null selector) |
| `ViewAjaxController::ajaxView()` (`/views/ajax`) | `modules/views/src/ajax.rs` |
| `MediaLibrarySelectForm::updateWidget()`, `MediaLibraryFieldWidgetOpener::getSelectionResponse()` | `src/select.rs` (the CSRF value is the token placeholder) |
| The `media_library` view (`page`, `widget`, `widget_table`) | `modules/views`: `string` argument, `display_link` area, `media_library_select_form` field, the views form of the widget displays, `media_library_views_post_render()` (the state in `ajax_path`), `viewsFormAfterBuild()` (no `form-actions` class on the exposed form) |
| default_admin `preprocessLinksMediaLibraryMenu()` | `rupal-theme` `preprocess.rs` |

## Proofs (media scratch site, `parity/journeys/media/scratch.sh up`)

- `scripts/parity-html-admin.sh` with `SCENARIOS=parity/scenarios-html-media-library`: the grid
  page (4 query variants) and `/node/1/edit` 0 lines; `/node/add/article` 4 lines (the
  `changed` and `created` values: the scratch site has no fixed clock). Run `drush cr` first:
  `/node/1/edit` is equal because the grid pages (fetched first) write the `entity_view:media:*`
  render cache items on both sides and the widget's items are found there, without the form's
  `data-drupal-selector`.
- `/admin/content/media-widget/image?<state>` and `/media-library?<state>` (the state and hash of
  PHP): `<main>` 0 lines, `drupalSettings` equal. A wrong hash answers 403 on both sides.
- `parity/journeys/media-library/journey.js` (Playwright, `node journey.js <php|rupal> <base>
  <out>`): `/node/add/article` → "Add media" → check media 2 → "Insert selected" → the widget
  update → "Save". `compare.py <out>` compares the three AJAX responses after masks (random ID
  suffixes and the selectors made from them, build IDs, tokens, view DOM IDs, library sets of
  `ajaxPageState` and of aggregate URLs); `db_compare.py <php nid> <rupal nid>` compares the
  node's rows (node, node_field_data, node_revision, node_field_revision, node__field_media,
  node_revision__field_media, taxonomy_index, node_access, file_usage, the `content` watchdog
  row; nid, vid, uuid, times and the title suffix masked).
- `parity/journeys/media-library/upload.js` (`node upload.js <side> <base> <out> <image|document|
  remote_video>`): "Add media" → (the type tab) → upload a file or add the recorded YouTube URL →
  the fields (name, alt) → "Save" → "Insert selected" → the widget update → node "Save". The
  upload file is copied to `<out>/upload/`, not `/tmp`: Rupal's `temporary://` is `/tmp` and a
  file of the same name there makes PHP-unequal `_0` names. `compare.py <out> open [tab]
  upload save insert update`; `db_upload.py baseline|snapshot|compare|delete` dumps and
  compares the rows of the new node, media item and files (media, media_field_data,
  media_revision, media_field_revision, the source field tables, file_managed, file_usage,
  node_field_data, node__field_media, node_revision__field_media, watchdog without
  `access denied`) and deletes them with drush. Run each side on cold caches (`drush cr`, a new
  `rupal serve`). `remote_video` needs `oembed_fixture_server.py` and the scratch setup
  below.
- `parity/journeys/media-library/views.js`: the exposed filter of the dialog's grid
  (`/views/ajax`), the "Table" display link, the exposed filter of the table
  (`compare.py <out> open filter table tablefilter`).
- `parity/journeys/media-library/validate.js <side> <base> <out> <mid>`: puts a media item of a
  type the field does not allow into the widget and presses "Update widget" (a reproducer of
  the `validateItems()` finding below).

Scratch setup for `upload.js remote_video` and `validate.js` (scratch site only): `remote_video`
in the `target_bundles` of the article's `field_media`, `media.settings:oembed_providers_url`
= `http://172.17.0.1:8515/providers.json` (the fixture server), an `audio` media item for
`validate.js`.

## Finding: `validateItems()` on PHP 12.0.0-rc1

`validate.js` with an `audio` item (not allowed by `field_media`): PHP adds the item to the
widget without an error (the update response has the item, no `form-item--error-message`);
Rupal drops it when the form is rebuilt (the bundle filter of `rebuild_items()`). The cause on
the PHP side is not known (the error is set on the `media_library_selection` element during
the update button's validation, which `#limit_validation_errors` may skip). Not changed.

## Not ported

- The add form with `media_library.settings:advanced_ui` ("Save and select"/"Save and
  insert"), the "Remove" button of an added item, more than one uploaded file, the validation
  errors of the add forms (a wrong file extension, an oEmbed URL of an unknown provider: 501
  `NotImplemented`), source fields other than `image_image` in the `media_library` form display
  (a widget there: 501).
- The pager AJAX of the view (the scratch site has 3 items: `scrollTop` is sent, not proven), the
  `getUrlIfValid()` check of `view_path` in `/views/ajax`.
- `validateItems()`: see the finding above; the `view` access check of new items, and the error
  response of an "Insert selected" without a checked item (501).
- The opener for editor (CKEditor 5) media embeds, the effect of `media_library.settings`
  (its form is ported: `settings_form.rs`, the
  `media_library` local tasks of `/admin/content/media`.
