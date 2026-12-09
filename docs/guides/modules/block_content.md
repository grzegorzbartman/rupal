# block_content

Crate `modules/block_content` (`rupal-module-block-content`). PHP:
`core/modules/block_content/src/{Hook/BlockContentHooks.php,BlockContentForm.php,
BlockContentTypeListBuilder.php,Controller/BlockContentController.php,
Plugin/Block/BlockContentBlock.php,Form/BlockContentDeleteForm.php}`.

## What exists

| Part | Where | State |
|---|---|---|
| Entity type `block_content` (base fields, six tables) | `crates/rupal-entity/src/definitions.rs` | SQL load and save of rupal-entity; access control handler in `rupal_entity::access` |
| Block types `block_content.type.*` | rupal-config (`block_content_type`); page config prefix `block_content.type.` (rupal-http) | read |
| `/admin/structure/block-content` (`entity_list.block_content_type`) | `src/types.rs` | `BlockContentTypeListBuilder`: Field UI operations (15, 20, 25), edit (30, `destination`, `aria-label`), permissions (50), delete (100, dialog) |
| `/admin/structure/block-content/add`, `/admin/structure/block-content/manage/{type}` | `src/type_form.rs` | `BlockContentTypeForm` (label, machine name, description, revision; the machine name is disabled on edit), field_ui's "Save and manage fields" on add, messages and `watchdog` notice |
| `/admin/content/block` | the `block_content` view (`modules/views`, rows: `modules/views/src/block_content.rs`) | `info` link, block type label, `changed` time, operations (edit, delete with dialog, `destination`) |
| Block library | `modules/block/src/admin.rs` | the content block derivatives are listed ("Content block" category) |
| `/block/add` (`EntityController::addPage()`, `block_content.add_page`) | `src/form.rs` | one block type: 302 to `/block/add/{type}` with the request query (`theme`, `region` of the block library action); more types: 501 |
| `/block/add/{type}` (`BlockContentController::addForm()`) | `src/form.rs` | `BlockContentForm` on `rupal_entity_form::ContentEntityForm` (widgets with field access, revision UI, copy of the values, new revision, validation, save are the shared steps; form display `info` + `body`, `langcode`, revision UI, default_admin sidebar layout); title closure "Add %type content block"; `theme` of an installed theme in the query: "Save and configure", the save redirects to `block.admin_add` with `plugin_id=block_content:<uuid>` and the `region`; without `theme` and with `administer blocks`: a second "Save and configure" button (`::configureBlock`) |
| `/admin/content/block/{id}` (`entity.block_content.canonical` / `edit_form`) | `src/form.rs` | edit form ("Edit content block %label"), delete link as default_admin action link; update without a new revision keeps the stored log |
| `/admin/content/block/{id}/delete` | `src/form.rs` | `BlockContentDeleteForm`: deletes the six tables' rows and the placed blocks (`block.block.*` with the plugin `block_content:<uuid>`), message, `watchdog` row |
| `/admin/content/block/{id}/revisions`, `.../revision/{rev}/revert`, `.../revision/{rev}/delete` | `modules/taxonomy/src/revisions.rs` (the generic `VersionHistoryController`), `src/revisions.rs` | version history (plain dates: no `revision` link template; log `revision_log`), `RevisionRevertForm`/`RevisionDeleteForm` (`rupal_entity_form::revision`, `Flavor::Generic`) |
| "Delete all content blocks" (`/admin/modules/uninstall/entity/block_content`) | `src/form.rs` (`EntityDelete` registration) | the batch of `modules/system/src/entity_uninstall.rs` deletes each block with its placed blocks |
| Block plugin `block_content:<uuid>` | `src/block.rs` | see below |
| Access | `crates/rupal-http/src/pipeline.rs` | `_entity_access: block_content.*` (rupal-entity handler), `_entity_create_access: block_content:{block_content_type}` / `block_content_type`, `_block_content_reusable`, `block_content_type` update/delete; tabs of a block page through `page.rs` |
| `hook_help()` | `src/lib.rs` | `/admin/help/block_content` equal to PHP |

### The block plugin

PHP derives one `block_content:<uuid>` plugin per reusable content block. Rupal derivers
are synchronous and see no content, so:

- the block page variant creates the base plugin `block_content` when the snapshot's
  definitions do not have the derivative (`rupal_module_block::CONTENT_DERIVATIVE_BASES`); the
  plugin reads the UUID from `settings.id`;
- `build()` returns a request-bound `#lazy_builder` (`rupal_block_content_view`,
  registered with `RequestCallbacks`) that loads the block by UUID, checks `view` access
  (published, or `administer block content` / `access block library` / `view unpublished
  block content`) and renders `BlockContentViewBuilder::view()` (fields of the view display,
  no entity template, `#cache` keys `entity_view:block_content:<id>:<view mode>`);
  `createPlaceholder()` is TRUE;
- the block admin (`block.admin_add`, `entity.block.edit_form`) reads the derivative
  definitions from the database (`rupal_module_block::admin::content_block_definitions()`:
  admin label = `info`, provider `block_content`, `view_mode: full` in `settings`,
  `dependencies.content: ['block_content:<bundle>:<uuid>']`).

## Parity

- Revisions UI and "Delete all content blocks":
  `parity/journeys/block-content-revisions/journey.py` on the scratch site `bcr-scratch`,
  8/8 scenarios equal (version history table, access, revert, revision delete, delete all of
  blocks and terms, the `editor_file_reference` image of a placed block; rows of the six tables,
  `file_usage`, config, `watchdog`); `crates/rupal-cli/tests/revisions_cancel.rs`
  `block_content_revisions` (SQLite, Rupal's themes).

- Reference site, `scripts/parity-html-admin.sh` with
  `parity/scenarios-html-admin-full/030-block-content.yml` (full HTML, cache headers):
  `/admin/structure/block-content` and `/admin/content/block` **equal** (0 lines);
  `/block/add/basic` (with and without `theme`/`region`) equal except the CKEditor 5
  attachments (`editor.formats` settings, `ckeditor5.css`/`ckeditor5.umd.js` and the library
  list: the `editor`/`ckeditor5` server parts are not ported); `<main>` and headers equal.
- Scratch site (`bc-scratch`, a block present): `<main>` of the content block list (one row),
  the block library, the block type add and edit forms equal (the scratch site's admin pages
  differ outside `<main>` by its navigation top bar, the same on every admin page).
- `parity/journeys/block_content/types.py` (add a block type with "Save", edit description and
  revision): 2/2 steps equal (config row, redirect).
- Journey `parity/journeys/block_content/` (README there): add page redirect, create with
  "Save and configure" from the block library, place in `content`, front page as anonymous,
  edit, delete: **5/5 steps equal** (rows of the six tables, the placed block's config, the
  redirect targets, the front page shows the block). The anonymous front page (`/`, a 403 page
  of `standard` with the block in `content`) is equal to PHP after each step except the
  `css_js_query_string` token (each side ran after its own `drush cr`).

- Exposed filters and contextual links: `parity/journeys/block-content-filters/journey.py`
  on the scratch site `bce-scratch`: `list-filters` (13 queries of `/admin/content/block` with
  `info`, `type`, `langcode`, sort and an unknown type: rows, links, exposed form values,
  messages) and `contextual` (the contextual IDs of the term page as admin; the rendered links
  of the placed block's `block|block_content` ID, of two `block_content` IDs, the term and the
  view): 2/2 scenarios equal, nothing masked. PHP prints no contextual placeholder inside a
  placed content block (a placeholdered lazy builder), Rupal neither; the links of the
  `block_content` group come from `/contextual/render`, whose `_entity_access` checks rupal-http
  computes for the posted IDs. Test: `crates/rupal-cli/tests/term_editor_files.rs`
  `contextual_links_of_content_blocks`.

## Not ported (501 or missing)

- (Ported since this list was written: the block type delete form `src/type_delete.rs`; the Field UI pages of block types, `modules/field_ui`; `/block/add` with several
  block types, revision 2.)
- The `view` access result's cacheability, unpublished blocks hidden by access (the block
  wrapper stays).
- Inline (non-reusable) blocks are layout_builder's.
