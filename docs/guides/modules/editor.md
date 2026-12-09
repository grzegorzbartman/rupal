# editor

Crate `modules/editor` (`rupal-module-editor`), server side: on a Drupal theme the `editor/*`
JavaScript libraries are PHP's files in the docroot; a Rupal theme runs Rupal's own editor
(section "Rupal's rich text editor"). PHP: `core/modules/editor/src/{Element.php,
Plugin/EditorManager.php,Entity/Editor.php,EditorXssFilter/Standard.php,EditorController.php}`.

## What is ported

| PHP | Rust |
|---|---|
| `plugin.manager.editor`, `#[Editor]` | `rupal_module_editor::Editor` (`declare_plugin_type!`), `EditorDefinition`, `EditorBehavior` (`getJSSettings()`, `getLibraries()`), `editor_plugin(ctx, id)` |
| `Drupal\editor\Entity\Editor` | `EditorEntity` (`load()`, `image_upload_status()`, `filter_format()`) |
| `Element::preRenderTextFormat()` | `element::pre_render_text_format()`, registered by the `RenderSetup` hook under `element.editor:preRenderTextFormat` |
| `EditorManager::getAttachments()` | `element::attachments(ctx, format_ids)` |
| `Element::filterXss()`, `Standard::filterXss()` | `xss::filter_xss()`, `xss::standard()` (deny-list `Xss::filter()`: `rupal_component::xss::filter_removing()`) |

The `text_format` element info of rupal-form lists `element.editor:preRenderTextFormat` in
`#pre_render`. rupal-page registers that name as a chain: the editor module's callback (if the
module is enabled, through `CallbackRegistry::pre_render_callback()`), then default_admin's
`ThemeHooks::textFormat()`.

## Rupal's rich text editor (Rupal themes)

A Rupal theme loads no CKEditor 5 and no `drupalSettings`.
In a Rupal theme,
`pre_render_text_format()` does the same as on a Drupal theme (the select's `editor` class and
`data-editor-for`, the guidelines of formats with an editor hidden, the XSS filtering of the
value) but writes `data-r-editor` on the textarea instead of attaching the editor libraries and
settings:

```json
{"src": "/rupal/themes/rupal_base/js/prosemirror.min.js?v=…",
 "formats": {"basic_html": {"format": "basic_html", "label": "Basic HTML",
   "toolbar": ["bold", "italic", "|", "link", …], "headings": [2, 3, 4, 5, 6],
   "codeBlockLanguages": [], "allowed": {"a": {"href": true, "hreflang": true}, …},
   "imageUpload": {"url": "/ckeditor5/upload-image/basic_html?token=…", "accept": ".jpg,…,.gif"},
   "unmapped": []}},
 "strings": {"bold": "Bold", …}}
```

| Part | Where |
|---|---|
| Settings of one format: the plugin's toolbar limited to the elements `filter_html` allows (`allowed`: tag => attribute => `true` or values; `null` without `filter_html`) | `rupal_module_editor::rupal_editor` (`format_settings()`, `COMMANDS`, `STRINGS`) |
| The editor plugin's part | `EditorBehavior::rupal_settings()` (default `None`: no Rupal editor, a plain textarea) |
| CKEditor 5 configuration → Rupal editor commands | `rupal_module_ckeditor5::rupal_editor` (`TOOLBAR`, heading levels, code block languages) |
| Client | `themes/rupal_base/files/js/editor.js` (global), `css/editor.css`; the ProseMirror bundle `js/prosemirror.min.js` (loaded on demand; `scripts/rupal-ui/vendor-prosemirror.sh`) |

CKEditor 5 toolbar items of `editor.editor.*` (the config stays as it is):

| CKEditor 5 item | Rupal command | Element (must be allowed) | Keys |
|---|---|---|---|
| `bold` | `bold` | `<strong>` (pastes `<b>`) | Ctrl+B |
| `italic` | `italic` | `<em>` (pastes `<i>`) | Ctrl+I |
| `underline` | `underline` | `<u>` | Ctrl+U |
| `strikethrough` | `strike` | `<s>` (pastes `<del>`, `<strike>`) | |
| `superscript`, `subscript` | `superscript`, `subscript` | `<sup>`, `<sub>` | |
| `code` | `code` | `<code>` | Ctrl+` |
| `removeFormat` | `removeFormat` | (removes the marks except links) | |
| `link` | `link` | `<a href>` (other allowed attributes kept) | Ctrl+K |
| `bulletedList`, `numberedList` | `bulletList`, `orderedList` | `<ul>`/`<ol>` and `<li>` | Enter, Ctrl+[ / Ctrl+] |
| `blockQuote` | `blockquote` | `<blockquote>` | |
| `heading` | `heading` (a select: Paragraph, Heading N) | `<hN>` of `ckeditor5_heading.enabled_headings` that are allowed | |
| `codeBlock` | `codeBlock` | `<pre><code class="language-…">` | |
| `horizontalLine` | `horizontalRule` | `<hr>` | |
| `sourceEditing` | `source` | (the textarea with the HTML) | |
| `undo`, `redo` | `undo`, `redo` | | Ctrl+Z, Ctrl+Y |
| `\|`, `-` | group separator | | |
| `drupalInsertImage` (image uploads on) | `image` (file chooser, upload, the alternative text panel) | `<img src alt data-entity-uuid data-entity-type width height>` (each attribute only if allowed) | |
| `insertTable`, `drupalMedia`, `alignment`, `style`, `specialCharacters`, `indent`, `outdent`, `textPartLanguage`, `drupalInsertImage` with uploads off, any other | unmapped (listed in `unmapped`, skipped) | | |

The schema holds every element of the allowed HTML that the editor knows, also without a
button (`<cite>`, `<dl>`/`<dt>`/`<dd>`, `<img>`, `<br>`, `id` on headings, `start`/`type` on
lists), so text from source editing or from CKEditor 5 keeps them. Attributes outside the allowed
HTML, `on*` attributes and `javascript:`/`data:` URLs are dropped. A value the schema would change
opens in source mode with a notice; leaving source mode with such markup is refused (no silent
loss). An unchanged text is saved as it was (the textarea gets the editor's HTML only after a
change). Lists are written like CKEditor 5: `<li>text</li>` for an item of one paragraph.

Keyboard: the toolbar is one tab stop (`role="toolbar"`, arrow keys, Home/End), Alt+F10 goes
from the text to the toolbar and Escape back; the text area has `role="textbox"`, the field's
label (`aria-labelledby`), its description, `aria-required`/`aria-invalid`/`aria-disabled`.
`#states` disabled/required follow the textarea (the hidden textarea's `required` moves to
`aria-required`, so the browser does not block an empty submit on a control it cannot focus;
the server validates); visible/invisible hide the form item with the
editor in it. The format select detaches and attaches; switching to a format with an editor
while the field has content asks first (Drupal's "Change text format?" dialog, Escape cancels).

Proof: `cargo test -p rupal-module-editor` (`rupal_editor` unit tests, `tests/rupal_theme.rs`),
`cargo test -p rupal-module-ckeditor5 rupal_editor` (the mapping of `standard`'s two editors),
the journey `scripts/rupal-ui/editor-journey.js` (section "Checks"). Test scripts fill a text
field with `scripts/rupal-ui/fill-text.js` (through source mode).

## Writing an editor plugin

```rust
#[rupal_plugin::plugin(Editor, id = "my_editor", definition = EditorDefinition {
    label: "My editor",
    supports_content_filtering: true,
    supports_inline_editing: false,
    is_xss_safe: false,
    supported_element_types: &["textarea"],
})]
#[derive(Debug, Default)]
pub struct MyEditor;
// impl CreatePlugin<Editor> and EditorBehavior (js_settings, libraries).
```

- Return `Err(EditorError(..))` for a configuration you cannot build: the page answers 501.
  Never return settings that differ from PHP's.
- A URL with a CSRF token in the settings: `env.csrf_url("path/without/leading/slash")`. The
  token is a placeholder until rupal-page's `process_attachments()` replaces it with the
  session's token (attachment `rupal_csrf_settings`).

## Gaps

- `editor.filter_xss` (`/editor/filter_xss/{filter_format}`, used when a user switches the text
  format) answers 501.
- `hook_editor_js_settings_alter()`, `hook_editor_xss_filter_alter()`: no hook (core has no
  implementation). The file usage on entity delete and revision delete
  (`EditorHooks::entityDelete()`: `SqlContentEntityStorage::editor_entity_delete()`; `entityRevisionDelete()`: `delete_revision()`) is ported and compared with PHP
  (`parity/journeys/block-content-revisions`). `editor_file_reference` runs where the node page
  loader renders the entity (node pages and placed content blocks; the loader
  preloads the files by UUID) and in the term view (`modules/views/src/style.rs` `term_view()`:
  the term page's `entity` area, the term revision and latest version pages; `style::Term`
  preloads the files, `parity/journeys/block-content-filters` `term-image` and
  `term-missing-file` equal); views field rows (`description__value` as a views field) were not
  compared.

## Image upload

| PHP | Rust |
|---|---|
| `EditorHooks::entityInsert()`/`entityUpdate()` (`_editor_get_formatted_text_fields()`, `_editor_parse_file_uuids()`, `recordFileUsage()`, `deleteFileUsage()`) | `rupal_entity::save` (`editor_file_usage()` in `post_save()`, `editor_file_uuids()`) |
| `EditorFileReference` (`editor_file_reference`) | `rupal_module_filter::image_filters::editor_file_reference()`, the files from the `processed_text` element's `#rupal_editor_files` (`rupal_field::formatter::editor_files_value()`, `FormatterEnvironment::editor_file()`; the node page loads them) |
| `Standard::filterXssDataAttributes()` | `xss::filter_xss_data_attributes()` |
| `CKEditor5ImageController` (`ckeditor5.upload_image`) | `rupal_module_ckeditor5::image_upload` |

The upload URL is in the format's `imageUpload` settings of `data-r-editor`; its CSRF token is a
placeholder (`#attached['placeholders']`, the `route_processor_csrf` lazy builder) that the page
fills in. `editor.js` posts the file as `upload` (`FormData`), reads `{url, uuid, entity_type}`,
asks for the alternative text and inserts the image with its natural size.

## Checks

- `cargo test -p rupal-module-editor`: golden `tests/attachments.rs` (fixture from drush on the
  reference site), the XSS filter, Rupal's editor settings (`tests/rupal_theme.rs`).
- Rupal's editor in a browser: `scripts/rupal-ui/site.sh <dir> <bin>`, `site.sh <dir> --serve
  <port> <bin>`, then `AXE_CORE=<axe.min.js> node scripts/rupal-ui/editor-journey.js --url
  http://127.0.0.1:<port> --site <dir>` (screenshots 39–46 in `docs/screenshots/rupal/`,
  `--no-shots` to skip them); the image upload: `node scripts/rupal-ui/image-upload-journey.js`
  with the same arguments (screenshots 47–49).
- Write parity of the upload, the file usage and the rendered image against PHP:
  `parity/journeys/ckeditor5/run.sh` (step `step_image_upload`).
- `scripts/parity-html-admin.sh`: `/block/add/basic`, `/taxonomy/term/1/edit`,
  `/admin/structure/taxonomy/manage/tags/add` equal to PHP (HTML, cache headers, aggregates).
