# Content Moderation module (`modules/content_moderation`)

## What is ported

- Install: the crate is compiled in; `rupal pm:install workflows content_moderation` equals drush
  on a standard site (`crates/rupal-installer/tests/fixtures/pm_content_moderation.sh`, golden
  `pm/install-content_moderation.json`).
- The `content_moderation_state` entity type (rupal-entity `definitions.rs`, golden
  `definitions_content_moderation.json` merged by `gen_definitions.py`) with the unique key and
  index of `ContentModerationStateStorageSchema` (`storage_schema.rs`).
- Entity access (rupal-entity `access.rs`): `view` of unpublished entities, `update` of a
  moderated entity (forbidden "No valid transitions exist for given account." when the account
  has no `use <workflow> transition <id>` permission for a transition from the current state;
  cache tag `config:workflows.workflow.<id>`, per permissions), `moderation_state_id()` (the
  latest `content_moderation_state_field_revision` row of the entity revision, else the initial
  state), `pending_revision()`, `latest_version_access()` (`LatestRevisionCheck`, route
  requirement `_content_moderation_latest_version`, rupal-http).
- Local tasks (rupal-menu `tasks.rs`): "Moderated content" under `system.admin_content` and the
  "Latest version" tabs of node, taxonomy term and block content (`DynamicLocalTasks`).
- Routes: `crates/rupal-extension/src/defs/content_moderation.rs` (dynamic routes) (generated).

## Runtime

- `rupal_entity::moderation`: the states and transitions of a workflow (weight, then label),
  `EntityOperations::entityPresave()` inside `SqlContentEntityStorage::save()` (new revision;
  default revision when new, a `default_revision` state or an unpublished default revision;
  `status` from the state), `updateOrCreateFromEntity()` (the `content_moderation_state` entity
  and its revisions, saved with the same storage), `entityDelete()` (`delete_state()`, called by
  `rupal_entity_form::delete_entity()`), `getOriginalState()` and the `ModerationState`
  constraint (the three PHP messages).
- Storage: a non-default revision writes the revision tables only (`doSaveFieldItems()`), no
  `taxonomy_index` rows; `revision_default` is written; `load_active_entity()` loads the latest
  translation-affecting revision (`load_latest_revision`).
- Widget `moderation_state_default` (rupal-field `widget.rs`) and the form parts
  (`rupal_entity_form::moderation`): `entityPrepareForm()` (`createRevision($entity, FALSE)`),
  the widget data (current state, the valid transitions of the account), `formAlter()`
  (revisions required, widget in the footer, the state label in the meta region), the
  constraint, `bundleFormRedirect()` (to the latest version page). Node forms; terms, content
  blocks and media since revision 3 (below).
- `EntityModerationForm` (`content_moderation_entity_moderation_form`, theme hook
  `entity_moderation_form` registered by this crate) on the latest version page and on the
  canonical page of an unpublished latest revision (the `content_moderation_control` extra
  field, weight -20; modules/node `controller.rs`).
- The latest version page `entity.node.latest_version`: the latest revision, no render cache
  keys, the `node_revision` contextual links.
- Navigation top bar (`PageContext`): the state label as badge, "@state (@active available)"
  with a pending revision; on the edit, delete and latest version routes the title and status
  of the latest revision. `/node/{node}/latest` is a content entity route (`entity_route.rs`).
- Views bulk actions: `ModerationOptOutPublish`/`Unpublish` (no access on a moderated node,
  with the PHP warning).
- Journey `parity/journeys/content_moderation` (draft, publish, new draft, publish from the
  latest version page, archive, delete): 45/45 tables equal to PHP.

## Terms, content blocks and media

- The forms of `TermForm` (`modules/taxonomy/src/term.rs`), `BlockContentForm`
  (`modules/block_content/src/form.rs`) and `MediaForm` (`modules/media/src/media_form.rs`)
  build the same parts as the node form through `rupal_entity_form::moderation`:
  `add_field()` (the `moderation_state` field and its form display default),
  `prepare_form()`, `form_alter()` with the entity type's moderation handler
  (`RevisionEnforcement`: "Revisions must be required when moderation is enabled." for terms
  and content blocks, nothing for media), the submitted state, the `ModerationState`
  constraint and `bundle_form_redirect()`. PHP's operations decide where `formAlter()` runs:
  the term forms and the content block add form have `default`, the block and media edit forms
  `edit`, the media add form `add` (no alter, no redirect: only the widget).
- The edit forms load the latest revision (`active_revision()`,
  `ContentModerationRouteSubscriber`).
- The latest version pages `entity.taxonomy_term.latest_version`,
  `entity.block_content.latest_version` and `entity.media.latest_version`
  (`/media/{media}/edit/latest`, declared in rupal-extension; rupal-http drops a
  content_moderation route whose entity type's module is off): the controllers
  `entity_view.<type>` (`modules/views/src/term_revision.rs`, `modules/block_content/src/block.rs`,
  `modules/media/src/revision.rs`) render the latest revision in `full` without render cache
  keys, with `EntityModerationForm` (`latest_version_page()`, `entity_view_control()`).
- `FORM_ENTITY_TYPES` lists the entity types with these parts; the forms of other moderated
  entity types (menu link content) still answer 501 in `edit_denied_fields()`.
- Proofs: `crates/rupal-cli/tests/moderation_forms.rs` (SQLite standard site, the workflow
  over `tags`, `basic`, `image` set through the entity types form); the journey
  `parity/journeys/content_moderation/entity_forms.py` (scratch site `scratch.sh up` with
  `CM_ENTITIES=1`, `setup_entities.php`; the Rupal side serves the PHP database after
  `rupal theme:enable rupal_front --default` and `rupal_admin --admin`, so the default build
  runs it). Result 2026-12-06: 180/180 tables equal (3 types x 5 steps: add as Draft, publish,
  new draft, "Apply" Published on the latest version page, archive; x 12: the 6 entity and
  revision tables, the 4 `content_moderation_state*` tables, the `watchdog` rows, the
  redirect), masks: IDs by order of appearance per column family, UUIDs, times, host names, the
  run label; the latest version pages 200 on both sides; 0 moderation state rows left after
  the delete forms on both sides. The journey found and the revision fixed: the term form's
  log entry and message for a pending revision (PHP writes none: `save()` returns `FALSE`), the
  content block delete leaving the moderation state rows. (The 180/180 run had this branch's
  own term log rows; main's rows replace them with the same message, variables
  and link.)

## Still 501

- The forms of moderated entity types other than node, taxonomy term, content block and media
  (`rupal_entity_form::edit_denied_fields()`).
- JSON:API relationship writes and file uploads of a moderated bundle.

## JSON:API and REST

- `POST`, `PATCH`, `DELETE` of moderated bundles over JSON:API and REST (`json`, `xml`): the
  computed `moderation_state` field in requests and responses of every bundle of a moderated
  entity type (`modules/jsonapi/src/resource_type.rs`, `resource.rs` `field_names()`,
  `modules/rest/src/normalize.rs`; `rupal_entity::moderation::computed_state()`), the default
  state on create, the `ModerationState` constraint (`write::violations()`), the denied `status`
  edit (`rupal_entity::access::field_access()`), new and pending revisions with their
  `content_moderation_state` rows (the storage's presave), JSON:API's working copy 400.
- Proofs: `crates/rupal-cli/tests/jsonapi_rest_moderation.rs`; `parity/jsonapi/moderation.jsonl`
  (jsonapi.md "Parity"): 34/34 status, headers, bodies, rows (2026-12-06).

## Not ported

The "Moderated content" view (`/admin/content/moderated`: filter plugins
`latest_translation_affected_revision` and `moderation_state_filter`, the `moderation_state`
field and views data), content moderation of
translations other than the default one (not tested), moderated bundles in a workspace
(content_moderation's `WorkspaceSubscriber`: a save answers 501). The
moderation control of an unpublished term on its canonical page (the `taxonomy_term` view's
header renders the term without `entityView()`'s control; the latest version page has it); the
moderated forms of non-reusable content blocks (`BlockContentModerationHandler::isModeratedEntity()`:
Rupal's forms make reusable blocks only).
