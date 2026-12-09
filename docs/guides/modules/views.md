# Views module

Crate: `modules/views` (`rupal-module-views`). PHP source: `core/modules/views/src/{ViewExecutable.php,
Plugin/views/query/Sql.php,Plugin/views/**,Hook/ViewsThemeHooks.php,Form/ViewsExposedForm.php,
Form/ViewsFormMainForm.php,Routing/ViewPageController.php}`.

## Parts

| Module | PHP | Rust |
|---|---|---|
| `config` | `View` config entity, `DisplayPluginBase::getOption()` | `ViewConfig`, `DisplayConfig::option()` (own value, else the default display) |
| `data` | `ViewsData`, `hook_views_data()`, `EntityViewsData` | `ViewsData::collect()` from `ViewsDataRegistration` (node, user stand-ins) |
| `query` | `Sql` (table queue, `addRelationship`, `ensureTable`, `addField`, `addOrderBy`, where groups, `query()`) | `SqlQuery` → `rupal_database::Select` |
| `handlers` | field, filter, sort, relationship, area handlers | `Field`, `Filter`, `Sort`, `Relationship`, `Area` with plugin enums |
| `pager` | `None`, `Some`, `Mini`, `Full` (`SqlBase`) | `Pager` |
| `executable` | `ViewExecutable::build()`/`execute()`, `Table::buildSort()`/`buildSortPost()` | `ViewExecutable` |
| `render` | `ViewsThemeHooks` preprocess, `ViewsExposedForm`, `ViewsFormMainForm`, `BulkForm::viewsForm()`, default_admin alters | `table_element()`, `ExposedForm`, `ViewsForm`, preprocess callbacks (`RenderSetup`) |
| `controller` | `ViewPageController::handle()`, `ViewExecutable::executeDisplay()`/`attachDisplays()` | `ViewPageController` (`Drupal\views\Routing\ViewPageController.handle`), `build_display()` → `Built` (shared with the block) |
| `block` | `ViewsBlock` (`views_block:<view>-<display>`), `Block::execute()`, default arguments `node`, `taxonomy_tid` | `ViewsBlock` (deferred build), `block_arguments()`, umami's `related_recipes` preload |
| `terms` | `TermName` field rows on `taxonomy_term_field_data` | `TermRow`, `term_name` in the rendering language |

Use it from Rust:

```rust
let data = ViewsData::collect();
let mut view = ViewExecutable::new(ViewConfig::from_php(&config)?, "page_1", &data, ctx)?;
let result = view.execute(&conn, &data, Some((&access_ctx, &account))).await?;
```

## Query golden (`tests/query_golden.rs`)

`tests/fixtures/query_matrix.php` runs 29 cases on the reference site (`drush php:script`,
read-only: transaction rolled back, cache plugin `none` in memory, `FormState::$anyErrors`
reset per case) and writes `query_matrix.json`: SQL text and arguments after `execute()`, the
count query, `build_info['abort']`, the row IDs, total rows and current page.

```
docker cp modules/views/tests/fixtures/query_matrix.php ddev-rupal-ref-web:/tmp/views-query-matrix.php
docker exec -u $(id -u dev) -w /var/www/html ddev-rupal-ref-web vendor/bin/drush php:script /tmp/views-query-matrix.php > modules/views/tests/fixtures/query_matrix.json
RUPAL_REF_MYSQL_URL=mysql://db:db@127.0.0.1:<port>/db cargo test -p rupal-module-views --test query_golden
```

Result (2026-12-02): SQL and arguments **29/29 byte-equal** (no normalization), count query
29/29, aborts 2/2 (illegal `type` and `status` options); on the database row IDs, total rows
and current page **29/29 equal**. Cases: default; title contains (`Rust`, `php`, `node 3`,
`50%_x` with LIKE escaping); all "All"; type `article`, unknown type; status published,
unpublished, illegal; langcode (removed: not multilingual); click sorts title asc/desc, type,
status desc, changed asc, `name` (not sortable, still sorts), unknown column, illegal
direction; page 1 of 1; items per page 2 with pages 0, 1, 2 (title desc), 9 (clamped after the
query), -1; a combination; `promoted_content` page_1 anonymous and admin page 1.

## Page parity

| Page | Result |
|---|---|
| `/admin/content` (admin, `<main>`) | **equal** (default, `?title=PHP&type=All&status=All`, `?title=zzz`, `?order=title&sort=asc`, `?order=status&sort=desc&status=1`, `?type=article&order=changed&sort=asc`, `?status=2` empty table) |
| `/node`, `/rss.xml` (anonymous, full page) | **equal** (404: `promoted_content` is disabled on the reference site); `scripts/parity-html.sh`: No differences |

Capture: `parity/journeys/node/capture.py <base> <out> <paths...>` on both sides (form
login), compare the `.main.html` files with the view DOM ID masked
(`js-view-dom-id-[0-9a-f]{64}`). The scenario list is `parity/scenarios-html-admin/060-views.yml`.
The first PHP capture after a cache clear differs by the help block's BigPipe placeholder;
a second capture is equal.

## Cache

The `tag` cache plugin gives the view element `#cache`: the display's `cache_metadata`
contexts and max-age, tags `config:views.view.<id>` and `<entity type>_list`. Rupal writes no
`cache_data`/`cache_render` rows for views.

## Plugins: ported 130 of 227 (127, 116 before revision 10)

`plugins::PORTED` (checked against `tests/fixtures/core_plugins.tsv`, made by
`tests/fixtures/list_plugins.py`):

| Type | Ported | Not ported |
|---|---|---|
| Access (3) | `none`, `perm`, `role` | none |
| Area (12) | `text` (`processed_text`; `tokenize` is 501), `text_custom`, `title`, `node_listing_empty` (the "Add content" link, `entity` (taxonomy terms), `display_link`, `result`, `messages` (header, footer, empty) | `block_content_listing_empty`, `broken`, `http_status_code`, `view` |
| Argument (40) | `numeric`, `taxonomy_index_tid` (ManyToOne: `break_phrase` or/and), `many_to_one`, `node_nid`, `entity_target_id`, `string` and `node_type` (glossary, transform dash, break phrase; `case` options refused), `file_fid`, `null`, `date`, `date_fulldate`, `date_year_month`, `date_year`, `date_month`, `date_day`, `date_week` (MySQL formulas only) | the other 24 |
| ArgumentDefault (10) | `fixed`, `raw` (no `use_alias`), `query_parameter` (no nested key), `current_user`, `user`, `node`, `node_created`, `node_changed`, `date`, `taxonomy_tid` (block displays, `node` option) | none |
| ArgumentValidator (5) | `entity` (`entity:taxonomy_term`), `none`, `numeric` | `taxonomy_term_name`, `user_name` |
| Cache (3) | `none`, `tag`, `time` | none |
| Display (8) | `default`, `page`, `feed`, `block`, `attachment`, `rest_export` (rest, GET route with the `_format` of the style's formats and `_auth`, `CacheableResponse` with the mime type of the request format) | `embed`, `entity_reference` |
| DisplayExtender (1) | none | `default` |
| ExposedForm (2) | `basic`, `input_required` | none |
| Field (51) | `field` (node rows: every field of the node through its formatter, `field_language`, `node_bulk_form`, `user_bulk_form` (render; user actions not ported), `user_roles`, `entity_operations`, `standard`, `numeric`, `entity_label`, `moderation_state_field` (its click sort, `boolean`, `markup`, `url`, `date`, `custom`, `entity_link` (+ `_edit`, `_delete`), `dropbutton` (`fields.rs`), and the others of `plugins::PORTED` | see `core_plugins.tsv` |
| Filter (35) | `string` (all operators; `empty` needs `allow empty`), `bundle`, `in_operator`, `boolean`, `language`, `node_status`, `combine`, `numeric` (all operators), `date` (`strtotime()` subset, offsets), `user_name`, `user_current`, `user_roles`, `user_permissions`, `taxonomy_index_tid`, `many_to_one`, `list_field` (ManyToOne or/and/not/reduce), `dblog_types`, `media_status`, `file_status`, `latest_translation_affected_revision`, `moderation_state_filter` | the other 14 |
| Join (4) | `standard` | `casted_int_field_join`, `field_or_language_join`, `subquery` |
| Pager (4) | `none`, `some`, `mini`, `full` (queries; links of more than one page: 501) | none |
| Query (1) | `views_query` | none |
| Relationship (5) | `standard`, `entity_reverse`, `node_term_data` | `broken`, `groupwise_max` |
| Row (11) | `fields`, `entity:node`, `node_rss`, `entity:user`, `rss_fields` (node rows, `data_entity` (rest: serialization's entity normalizer, the default translation only) | `comment_rss`, `data_field`, `entity`, `entity_reference`, `opml_fields` |
| Sort (10) | `standard`, `date` (all granularities), `random` | `broken`, `comment_ces_last_comment_name`, `comment_ces_last_updated`, `comment_thread`, `datetime`, `groupby_numeric`, `moderation_state_sort` |
| Style (11) | `default` (unformatted, no grouping; rows `entity:node` and `fields`), `grid_responsive` (same rows; HTML golden `tests/fixtures/grid_responsive.json`), `table`, `rss`, `html_list`, `grid`, `default_summary`, `unformatted_summary` (argument summaries on page displays, `serializer` (rest: `json` and `xml`, `formats`; with `data_entity` rows only, `data_field` rows answer 501) | `entity_reference`, `opml` |
| Wizard (11) | `node`, `users` (the default on a site without node; Views UI, `modules/views_ui`, `docs/guides/modules/views_ui.md`) | the other 9 |

## Plugins in scope

the plugins of the views that core, the
three profiles and the core recipes ship, and of the Views UI's default wizards, must be
ported; the rest is deferred (a view that uses one answers 501). Refresh after a port:
`python3 -I parity/views-plugins/plugin_scope.py tmp/drupal --write` (needs the Drupal
source; Rupal never reads it at run time).

<!-- d97:begin -->
Generated by `parity/views-plugins/plugin_scope.py` (`--write`) into this section and
`modules/views/tests/fixtures/plugin_scope.tsv`; the test `plugins::tests::scope_list_matches_ported`
fails when `PORTED` and the list disagree. Do not edit by hand.

- Declared plugin IDs: 227. In scope: 88 (ported 88, missing 0).
  Deferred: 139 (of them already ported: 42).
- Sources: the 21 shipped views (12 of core modules, 9 of the profiles; the recipes ship none,
  they import module views), the default wizards of the Views UI (`node`; `users` on a site
  without node, `ViewAddForm`) with every display they offer (page, block, feed; REST export with rest),
  and the `standard` join. Uses = config items (or wizard lines) that name the plugin.

### In scope, missing (most used first)

| Type | ID | Module | Uses | Sources |
|---|---|---|---|---|
| none | | | | |

### In scope, ported

| Type | IDs |
|---|---|
| Access | `none`, `perm` |
| Area | `display_link`, `entity`, `node_listing_empty`, `text`, `text_custom`, `title` |
| Argument | `entity_target_id`, `file_fid`, `node_nid`, `string`, `taxonomy_index_tid` |
| ArgumentDefault | `node`, `taxonomy_tid` |
| ArgumentValidator | `entity`, `none` |
| Cache | `none`, `tag` |
| Display | `attachment`, `block`, `default`, `feed`, `page`, `rest_export` |
| ExposedForm | `basic` |
| Field | `bulk_form`, `comment_bulk_form`, `commented_entity`, `custom`, `date`, `dblog_message`, `dblog_operations`, `entity_label`, `entity_link_delete`, `entity_link_edit`, `entity_operations`, `field`, `field_language`, `machine_name`, `media_library_select_form`, `moderation_state_field`, `node_bulk_form`, `numeric`, `rendered_entity`, `standard`, `term_name`, `user_bulk_form`, `user_roles` |
| Filter | `boolean`, `bundle`, `combine`, `dblog_types`, `file_status`, `in_operator`, `language`, `latest_translation_affected_revision`, `media_status`, `moderation_state_filter`, `node_status`, `numeric`, `string`, `taxonomy_index_tid`, `user_permissions`, `user_roles` |
| Join | `standard` |
| Pager | `full`, `mini`, `none`, `some` |
| Query | `views_query` |
| Relationship | `standard` |
| Row | `data_entity`, `entity:node`, `entity:user`, `fields`, `node_rss`, `rss_fields` |
| Sort | `date`, `standard` |
| Style | `default`, `grid_responsive`, `html_list`, `rss`, `serializer`, `table` |
| Wizard | `node`, `users` |

### Deferred (a view that uses one answers 501)

| Type | Not ported | Ported anyway |
|---|---|---|
| Access | none | `role` |
| Area | `block_content_listing_empty`, `broken`, `http_status_code`, `view` | `messages`, `result` |
| Argument | `argument_comment_user_uid`, `broken`, `datetime`, `datetime_day`, `datetime_full_date`, `datetime_month`, `datetime_week`, `datetime_year`, `datetime_year_month`, `entity_id`, `formula`, `groupby_numeric`, `language`, `node_uid_revision`, `node_vid`, `number_list_field`, `standard`, `string_list_field`, `taxonomy`, `taxonomy_index_tid_depth`, `taxonomy_index_tid_depth_modifier`, `user__roles_rid`, `user_uid`, `vocabulary_vid` | `date`, `date_day`, `date_fulldate`, `date_month`, `date_week`, `date_year`, `date_year_month`, `many_to_one`, `node_type`, `null`, `numeric` |
| ArgumentDefault | none | `current_user`, `date`, `fixed`, `node_changed`, `node_created`, `query_parameter`, `raw`, `user` |
| ArgumentValidator | `taxonomy_term_name`, `user_name` | `numeric` |
| Cache | none | `time` |
| Display | `embed`, `entity_reference` | none |
| DisplayExtender | `default` | none |
| ExposedForm | none | `input_required` |
| Field | `broken`, `comment_ces_last_comment_name`, `comment_ces_last_updated`, `comment_depth`, `comment_entity_link`, `comment_last_timestamp`, `comment_link_approve`, `comment_link_reply`, `content_translation_link`, `contextual_links`, `file`, `file_size`, `language`, `node`, `node_revision_link`, `node_revision_link_delete`, `node_revision_link_revert`, `serialized`, `taxonomy_index_tid`, `time_interval`, `user_data`, `user_permissions` | `boolean`, `counter`, `dropbutton`, `entity_link`, `markup`, `url` |
| Filter | `boolean_string`, `broken`, `comment_ces_last_updated`, `comment_user_uid`, `datetime`, `entity_reference`, `equality`, `groupby_numeric`, `latest_revision`, `node_access`, `node_comment`, `node_uid_revision`, `standard`, `taxonomy_index_tid_depth` | `date`, `list_field`, `many_to_one`, `user_current`, `user_name` |
| Join | `casted_int_field_join`, `field_or_language_join`, `subquery` | none |
| Relationship | `broken`, `groupwise_max` | `entity_reverse`, `node_term_data` |
| Row | `comment_rss`, `data_field`, `entity`, `entity_reference`, `opml_fields` | none |
| Sort | `broken`, `comment_ces_last_comment_name`, `comment_ces_last_updated`, `comment_thread`, `datetime`, `groupby_numeric`, `moderation_state_sort` | `random` |
| Style | `entity_reference`, `opml` | `default_summary`, `grid`, `unformatted_summary` |
| Wizard | `block_content`, `comment`, `file_managed`, `media`, `media_revision`, `node_revision`, `standard`, `taxonomy_term`, `watchdog` | none |
<!-- d97:end -->

## Part 2 (2026-12-02)

| Item | Result |
|---|---|
| Pager links | `render::pager_element()` (`Full::render()`, `Mini::render()`: tags 0/1/3/4, `buildThemeFunctions('pager')`, `exposed_raw_input` as `#parameters`, quantity, heading level) + `pager.manager->createPager()`; the HTML comes from rupal-page's `pager` preprocess and default_admin's `pager.html.twig`. `tests/pager_html.rs`: render array and HTML equal to PHP for **28/28** cases (items per page 1 and 2, pages 0 to 9, a title filter in the links). `/admin/content` has 6 nodes and 50 items per page, so the live page has no pager links. |
| Routes from config | `routes.rs` (`ViewsRouteSubscriber`): `collectRoutes()` (`view.<id>.<display>`, `%` → `{arg_N}`, default tab path, `perm`/`none` access, `_format: html` for pages, Feed options) and `alterRoutes()` (a view takes over a route whose pattern outline is its path: options merged, `_title_callback` kept, `_view_argument_map` from the path variables). Wired through the new rupal-page hook `RoutesAlter` (+ `RouteConfigPrefix("views.view.")`): rupal-http reads the config objects of the registered prefixes at boot and runs the hook before `RouteMethodSubscriber`. `crates/rupal-http/routes/dynamic/views.routing.yml` (copied from PHP's router) is gone. `tests/routes_golden.rs`: **13/13** routes equal to PHP's router table (8 `view.*`, and `system.admin_content`, `dblog.overview`, `entity.user.collection`, `entity.block_content.collection`, `entity.taxonomy_term.canonical` taken over), no extra view route. Live: `/admin`, `/admin/structure`, `/admin/config` `<main>` unchanged; `/admin/people` and `/admin/reports/dblog` now route to the views controller and answer 501 with the missing plugin (`user_bulk_form`, ...). |
| Configurable fields, taxonomy | `ViewsData::add_field_storages()` (`views_field_default_views_data()`: `<entity>__<field>` tables, join on the ID with the extras `deleted = :views_join_condition_N` and the left `langcode`, one views field per column; reference fields to terms filter with `taxonomy_index_tid`), `taxonomy_views_data()` (`taxonomy_index` joins, `tid` argument, `status`/`sticky`/`created`). Join extras take placeholder numbers of the query (`Select::next_placeholder()`, new in rupal-database), so the condition placeholders continue after them like PHP. Arguments: `taxonomy_index_tid`/`numeric` (`<alias>.tid = :taxonomy_index_tid` in where group 0), `entity:taxonomy_term` validation in `execute()`, default action "not found". Query golden now **39 cases**: SQL of 36 cases equal (32 byte-equal; 4 differ only by PHP's per-process `Sql::placeholder()` suffix, `:taxonomy_index_tid2`), 2 aborts, 1 failed argument (term 999); rows, total and current page **39/39** on the database. Cases: an in-memory view on `node__body`/`node__field_tags` (`fixtures/views.view.rupal_fields.yml`, never saved), the `taxonomy_term` view page for terms 1, 2, 3, 999, page 2 with a mini pager, and its feed. |
| `entity:node` row, `rss` style, `feed` display | Query only: the frontpage and term feed queries are in the golden; rendering rows of other styles than `table` answers 501 ("views style default with rows"); header areas (`entity`) answer 501. |
| Bulk action submit | Not done in this round (gap). |

## Part 3 (2026-12-02)

| Item | Result |
|---|---|
| `taxonomy_term` page (`/taxonomy/term/{tid}`) | `style.rs`: the `default` style (`views_view_unformatted`, `preprocessViewsViewUnformatted()`) with the `entity:node` row (`NodeViewBuilder::view()` in the row's view mode; the teaser read more link is `renderLinks()` with the database, `modules/node/src/theme.rs`), the `entity` header area (a taxonomy term through a `TermViewBuilder` stand-in and `preprocessTaxonomyTerm()`), the argument title (`{{ arguments.tid }}`), the attached feed display (`Feed::attachTo()`: feed icon, `<link rel="alternate">`), `views/views.module` on every view element. **Full page equal** anonymous for `/taxonomy/term/1` (no content) and `/taxonomy/term/2` (six teasers): `scripts/parity-html.sh` with `parity/scenarios-html/030-views.yml`: No differences. Render cache rows of the teasers (`entity_view:node:<nid>:teaser`), the RSS rows (`...:rss:view_rss`) and the term (`entity_view:taxonomy_term:<tid>:full`): cid, tags and expire equal to PHP's. |
| Feed (`/taxonomy/term/{tid}/feed`) | `rss` style + `node_rss` row + `feed` display: `ControllerResponse::Root` (rupal-page `render_root()`, the content type from `#attached http_header`), the item description escaped by a `#post_render` wrapper, `RssResponseRelativeUrlFilter` (`rupal_page::rss`). `parity/feeds/check.sh`: terms 1, 2, 3 **byte-equal** (300, 11505, 11508 bytes) with the same `Content-Type`. |
| Bulk form submit | `modules/node/src/actions.rs`: the 8 node actions of `system.action.*` (publish, unpublish, sticky, unsticky, promote, demote, save, delete), `DeleteMultiple` confirm form (`entity.node.delete_multiple_form`, `_entity_delete_multiple_access` in rupal-http), `ViewsForm` validate/submit. `parity/journeys/views-bulk`: rows equal modulo IDs after all 9 steps, messages and redirects equal. |
| `/admin/people` (`user_admin_people`) | Filters `combine`, grouped `status`, `user_roles`, `user_permissions` (`permissions.rs`: `PermissionHandler` stand-in), `numeric`; fields user name, status, roles (item list), `timestamp_ago`, operations, `user_bulk_form` (the user action list; submitting user actions is not ported). `<main>` **equal** for `/admin/people`, a combination of all four filters, an empty result and a click sort with a permission (warm render cache; the first request after a cache clear differs by the help block's BigPipe placeholder). After the navigation merge the **full page is equal** too (`scripts/parity-html-admin.sh` with `/admin/people`, the four-filter case and `/admin/content`: No differences, tags and aggregate bodies equal); `core/drupal.tableheader` is attached only for a sticky table header. |

## Gaps

- The mini pager template (`views_mini_pager` preprocess) is not proven by a golden.
- User action plugins (block, unblock, cancel, add/remove role): `user_bulk_form` renders,
  its submit answers an error. Action access is ported for the permissions that grant it on
  every node (`bypass node access`, `administer nodes` + `edit any`).
- `entity` area: taxonomy terms only (the term view builder is a stand-in in this crate);
  `default` style grouping; `entity:user` rows; a failed argument (404) answers 501.
- `permissions.rs` and the term view builder belong to the user and taxonomy modules.
- The query golden has no `user_admin_people` cases yet (checked live through `<main>`).
- Multilingual: the language filter and field are dropped like PHP on a monolingual site.
  On a multilingual site (`PageRequest.language.multilingual`) the `language` filter has
  the options of `LanguageFilter::getValueOptions()` (`FilterEnv.languages`: site default,
  negotiated configurable types, every language) and replaces the `***LANGUAGE_*` values with
  `views_views_query_substitutions()` of the request's languages; `field_language` prints the
  language name. Node row URLs carry the node language (prefix, `hreflang`). Checked on the
  lang-scratch site: `/de/admin/content` equal to PHP (`parity/language/`).
- Views data: node and user base fields the default views use, configurable field tables,
  taxonomy, block_content (the parts of its view), comment, file. The node, user and taxonomy registrations
  should move to their module crates.
- Theme hooks: the `views` theme registry entries are still the stand-in in
  `rupal-theme/src/hook_theme/recorded.rs` (moving them here needs dev-dependencies of
  rupal-theme/rupal-form on this crate).
- Routes are built once at boot: saving a view does not rebuild them (no router rebuild).
- Views UI: see `views_ui.md` (list, operations, wizard; no edit page). Arguments other than `numeric`/`taxonomy_index_tid` (with `break_phrase`,
  `not`, `add_table`: NotPorted), attachments, footer areas, aggregation other than `SUM`/`MIN` of the `files` view,
  `query_comment`/`query_tags`/`distinct` options.

## Part 4 (2026-12-02)

| Item | Result |
|---|---|
| `fields` row in the `default` style | `style::fields_rows()` (`Fields::render()` + `preprocessViewsViewFields()`: element and wrapper types and classes, labels with colon) in `views_view_unformatted`; `default_row_class` is TRUE when the style has no options. A wizard view (`/vui-articles` on the `vui-scratch` site, anonymous): full page equal to PHP except the view DOM ID and the form build ID (both masked by the harness). |
| Filters without `operator` | the plugin default (`in` for `bundle`/`in_operator`/`language`, `or` for the many-to-one user filters, else `=`): wizard views store filters unmerged. |
| Views UI | `modules/views_ui` (list, enable/disable, delete, duplicate, node wizard): `views_ui.md`. |
| `block_content` view (`/admin/content/block`) | `block_content_views_data()` (stand-in like node and user: `block_content_field_data` base table with `block_content_access`, the `block_content` table with operations), block types as the bundle filter options (`block_content.type.*`), the table without the views form when no field has form elements (`hasFormElements()`), contextual links of page displays (`ContextualLinksHelper::addLinks()`: `#contextual_links` on the page wrapper, `contextual-region` and the placeholder on the view for users with `access contextual links`; `show_admin_links` defaults to TRUE). Query golden: **45/45** (new: 4 `block_content` cases and 2 cases of the Views UI wizard view `vui_articles`, in memory); rows equal on the reference database. Full page as admin **equal** for `/admin/content/block` and `?info=x&type=basic` (the reference site has no block content: the empty table), and still equal for `/admin/content`, `/admin/people`, `/admin/structure/views` (`scripts/parity-html-admin.sh`, 5/5 pages, tags and aggregates equal). Rows of block content (the `info` link, the `type` label, `changed`) are not rendered yet: `render::load_rows()` loads nodes. |

## Part 5 (2026-12-03): the comment admin view

| Item | Result |
|---|---|
| Views data | `comment_views_data()` (`CommentViewsData` stand-in): `comment_field_data` as base table (`comment_access`: no core alter, so no SQL change), the `uid` author and `pid` parent relationships, `entity_id` as `commented_entity` without a relationship, `thread` (`comment_depth`/`comment_thread`, not ported), the `comment` table (`comment_bulk_form`, operations, approve/reply links), `comment_entity_statistics` joined to `node_field_data` (extra `entity_type = 'node'`, a new `JoinExtraValue::Str`). |
| Handlers | `comment_bulk_form` (a bulk form: `selected_actions` + `include_exclude` through `bulk_options_filter()`, message "Select one or more comments to perform the update on."), `commented_entity` (an `EntityField`: click sort on `entity_id`). The `combine` filter now uses the view's field handlers of its `fields` option (`$this->view->field[$id]->ensureMyTable()`: `users_field_data_comment_field_data.name` through the author relationship) and no `CONCAT_WS` for one field; before it read `users_field_data` only. |
| Rows | `src/comment.rs`: `subject` (`comment_permalink`: the permalink with `#comment-<cid>` and the body's first 128 characters as `title`, tags stripped like `LinkGenerator`), `name` (`comment_username`; a registered author's comment has no `name`, so the field prints its "No results text" `{{ uid }}`: the `uid` field's linked account name), `entity_id` (the host node's linked title), `changed` (`timestamp` with the `long` tooltip), operations (edit, delete in a modal, view, with the destination). |
| Local task | "Unapproved comments (N)": `UnapprovedComments::getTitle()` through `MenuContext::unapproved_comments` (rupal-http counts on the comment admin routes only). |
| Query golden | `tests/fixtures/comment_query_matrix.php` on the comment scratch site, 16 cases (published: default, subject, author name visitor/admin, subject + author, langcode, click sorts subject/uid/changed/entity_id, page 1, 1 item per page page 1; approval: default, subject, author, subject desc): SQL **16/16** equal (13 byte-equal, 3 differ only by PHP's per-process `:views_combineN` suffix), rows, totals and current page **16/16** (`RUPAL_CMT_MYSQL_URL`; the `uid` sort has ties: compared as a set). |
| Full page | `parity/scenarios-html-comment/030-comment-admin-views.yml` (7 pages: both displays, filters, sorts, an empty result) on the scratch site: **7/7** "No differences" (HTML and cache headers), tags and aggregate bodies equal on a warm and on a cold render cache. |

Not ported: submitting the comment bulk actions (the comment action plugins), `comment_link_approve`/`comment_link_reply` rendering, `comment_depth`, `comment_thread`, the statistics field/sort plugins (`comment_ces_last_*`, `comment_last_timestamp`), and a `combine` filter whose field is missing from the display (PHP fails the build).

## Part 6 (2026-12-03): block displays

- `views_block:<view>-<display>` blocks: the block page variant creates `views_block` for an
  unknown derivative whose view is in the page config (rupal-http loads the views of placed
  views blocks and of `rupal_page::umami::EMBEDDED_VIEWS`); the build is a deferred block build.
`block_hide_empty`, `views_label`, the display title as block label, attachment
  displays (before/after: `promoted_items`).
- Arguments: `entity_target_id`; `break_phrase` of the `NumericArgument` family
  (`handlers::break_string()` = `HandlerBase::breakString()`, `IN (:name__0, …)`; not for
  `taxonomy_index_tid`); block default arguments `node` and `taxonomy_tid` with the `node`
  option (the node's term reference fields; `limit` is 501).
- Proof: the umami import pages (`scenarios-umami`): the three views blocks
  (`recipe_collections`, `promoted_items`, `articles_aside`) and the embedded `related_recipes`
  equal PHP on 8/10 pages (the 2 Spanish pages: translation gap).

## Part 7 (2026-12-03): the `media_library` view

The `page` display (`/admin/content/media-grid`: grid style, exposed sorts, the `bulk_form` in
the `default` style) and the `widget`/`widget_table` displays that the media library shows in
its dialog ([media_library.md](media_library.md)):

- the `string` argument (`addWhere()` with the value; glossary, transform dash, break phrase,
  `not` and case options other than `none` are refused) and the `display_link` area
  (`DisplayLink::render()`: the other display's path with the exposed input);
- the `media_library_select_form` field: the views form of the widget displays
  (`MediaLibrarySelectForm::viewsForm()`: checkboxes by media ID, the hidden selection, "Insert
  selected" with `#ajax` to `media_library.ui`), whose form ID ends with the arguments
  (`views_form_media_library_widget_image`); `FieldPlugin::has_form_elements()`;
- `media_library_views_post_render()` (the library state in `ajax_path`) and
  `viewsFormAfterBuild()` (no `form-actions` class on the exposed form of the widget
  displays); the widget displays render at `$view->getUrl()` (`/admin/content/media-widget/
  <type>`) also inside `/media-library` (`controller::view_renderable()`);
- the `_custom_access` of the widget routes (`routes.rs`, `MediaLibraryRouteSubscriber`);
- in an AJAX response the exposed form's submit gets `Html::getUniqueId()`'s random suffix.

Results: [media_library.md](media_library.md) (grid 4/4 pages 0 lines; the widget
display `<main>` 0 lines).

## Part 8 (2026-12-03): `/views/ajax` and the media library table

- `ViewAjaxController::ajaxView()` (`src/ajax.rs`, route `views.ajax`): the view config is read
  from the config storage (`ctx.config` holds the page's config only: a 404 otherwise); the
  view's request is a GET of `view_path` with the query `request + query` minus
  `FILTERED_QUERY_PARAMETERS`, `_drupal_ajax` kept (`Html::setIsAjax()`: the random suffixes of
  the table header IDs, `ViewExecutable::is_ajax`); the DOM ID is kept
  (`controller::build_display_dom()`). Commands: `scrollTop` (with `pager_element`),
  `setBrowserUrl`, `insert` `replaceWith` of `.js-view-dom-id-<id>`, `insert` `prepend` of the
  status messages. `getUrlIfValid()` is not ported (a non-empty `view_path` counts as valid).
- A views form with no rows (`hasFormElements()` of a field plugin, e.g. the
  `media_library_select_form` of an empty media type) wraps the `#empty` output in the form
  (`ViewsFormMainForm` with the `output` element), as PHP's `elementPreRender()` does.
- The table style: `element_default_classes` defaults to TRUE (`views-field
  views-field-<id>` on `th`/`td`), the style's `row_class` (each word through
  `Html::cleanCssIdentifier()`; field tokens not ported) is the row class, and the
  `media_library_select_form` checkbox is the content of its column (`place_select_form_fields()`).
- The `rendered_entity` field of media rows carries the render cache keys of
  `$view_builder->view()` (`rupal_field::formatter::entity_view_cache()`), so the grid writes the
  `entity_view:media:*` items PHP writes.

Results (media scratch site, `parity/journeys/media-library/views.js`): exposed filter of the
grid 5/5 commands, the "Table" link 2/2, exposed filter of the table 5/5. The pager AJAX is not
proven (3 media items).

## Part 9 (2026-12-03): the default views of core

Inventory: every `views.view.*.yml` in `config/install` and `config/optional` of the ported
modules and of the `standard` and `demo_umami` profiles (core 12.0.0-rc1): **21 views, 30
displays** (the `default` displays are not counted). "Missing" lists the plugin IDs that are
not in `plugins::PORTED`. Where: `db` = the shared reference site, a scratch site, or the
imported umami copy (`docs/guides/import.md`, round 5).

| View (module) | Display | Path | Rupal | Missing | Proof |
|---|---|---|---|---|---|
| `block_content` (block_content) | page_1 | /admin/content/block | 200 equal | none | db, `scenarios-html-admin-full/030-block-content.yml` |
| `comment` (comment) | page_published | /admin/content/comment | 200 equal | none | comment scratch, `scenarios-html-comment` (Part 5) |
| `comment` | page_unapproved | /admin/content/comment/approval | 200 equal | none | same |
| `comments_recent` (comment) | block_1 | block | 200 equal (rev 9) | none | vd-scratch (block placed by `comments.php`), 5 pages anonymous and admin |
| `moderated_content` (content_moderation) | moderated_content | /admin/content/moderated | 200 equal (rev 9) | none | vd-scratch, 8 pages; `moderated_matrix.php` 13/13 |
| `watchdog` (dblog) | page | /admin/reports/dblog | 200 equal | none | db, `020-dblog-help.yml` |
| `files` (file) | page_1 | /admin/content/files | 200 equal | none | vd-scratch, 11 pages |
| `files` | page_2 | /admin/content/files/usage/{fid} | 200 equal | none | vd-scratch, 6 pages |
| `media` (media) | media_page_list | /admin/content/media | 200 equal | none | media scratch |
| `media_library` (media_library) | page | /admin/content/media-grid | 200 equal | none | media scratch (Part 7) |
| `media_library` | widget | /admin/content/media-widget | 200 equal (`<main>`, AJAX) | none | media scratch (Parts 7, 8) |
| `media_library` | widget_table | /admin/content/media-widget-table | 200 equal (`<main>`, AJAX) | none | media scratch (Part 8) |
| `content` (node) | page_1 | /admin/content | 200 equal | none | db; vd-scratch 4 pages (moderated articles) |
| `promoted_content` (node, disabled) | page_1 | /node | 200 equal | none | vd-scratch, 2 pages (enabled there) |
| `promoted_content` | feed_1 | /rss.xml | 200 equal (rev 9) | none | vd-scratch (with comments: `UNCACHEABLE` on both); the feed HIT: `050-term-feed.yml` |
| `taxonomy_term` (taxonomy) | page_1 | /taxonomy/term/{tid} | 200 equal | none | db, `scenarios-html/030-views.yml` (Part 3) |
| `taxonomy_term` | feed_1 | /taxonomy/term/{tid}/feed | 200 byte-equal | none | db, `parity/feeds/check.sh` (Part 3) |
| `user_admin_people` (user) | page_1 | /admin/people | 200 equal | none | db; vd-scratch |
| `articles_aside` (demo_umami) | block_1 | block (articles) | 200 equal | none | umami import, article page |
| `featured_articles` (demo_umami) | page_1 | /articles | 200 equal (rev 9) | none | umami import, `scenarios-html-views-umami` (en, es, page 1) |
| `frontpage` (demo_umami) | page_1 | /node (front page) | 200 equal | none | umami import, `/` |
| `frontpage` | feed_1 | /rss.xml | disabled (`enabled: false`): 404 equal | none | umami import, `/rss.xml`, `/es/rss.xml` |
| `promoted_items` (demo_umami) | block_1 | block (front page) | 200 equal | none | umami import, `/` |
| `promoted_items` | attachment_1 | attachment | 200 equal | none | umami import, `/` |
| `recipe_collections` (demo_umami) | block | block (every page) | 200 equal | none | umami import, 8 pages |
| `recipes` (demo_umami) | page_1 | /recipes | 200 equal | none | umami import, `/en/recipes` |
| `related_recipes` (demo_umami) | related_recipes_block | block (recipes) | 200 equal | none | umami import, recipe pages |
| `taxonomy_term` (demo_umami) | page_1 | /taxonomy/term/{tid} | 200 equal (rev 9) | none | umami import, tags and recipe categories, en and es (4 pages) |
| `taxonomy_term` (demo_umami) | feed_1 | /taxonomy/term/{tid}/feed | disabled: 404 equal (Part 15) | none | umami import, `/en`, `/es`, unprefixed and aliased parent paths (the 404 breadcrumb names the term in the content language) |
| `media` (demo_umami) | media_page_list | /admin/content/media | 200 equal (rev 9) | none | umami import: en 2/2 full pages; es `<main>` equal (navigation and block contextual links differ, outside views) |

Result of the rerun of Part 15 (2026-12-05): **30/30 displays equal, 21/21 views** (below).

Result after revision 9 (Part 10): **29/30 displays equal** (18/18 of the modules, 11/12 of
umami; the umami `frontpage` feed is disabled and 404 on both sides; `media` of umami: the
Spanish page's `<main>`); **20/21 views** have every display equal. Not equal: umami's
disabled `taxonomy_term` feed (PHP's 404 page; Rupal's umami 404 page answers 501).

Result of revision 8: **22/30 displays equal** (15 of the modules, 7 of umami), 1 differs by one cache
header (`promoted_content` feed), 2 answer 501, 5 are not proven; **14/21 views** have every
display equal. The `db` and umami rows come from the earlier parts and were not run again in
this part (the shared `db` was not served by Rupal in this round).

Ported in this part:

- Aggregation (`group_by`): `SqlQuery::group_by`, `add_field_fn()` with `SUM()`, GROUP BY of
  the non-aggregate aliases, `MIN()` on the entity IDs; `Field::query()` with
  `field_alias` (the click sort column).
- Views data of `file_managed` and `file_usage` (`file_views_data()`), the `file_fid` argument
  (title: the file name), the `file_status` filter, the `numeric` and `entity_label` fields,
  the `word`/`allwords` string operators (`contains_words()`, a nested condition group), a
  relationship without `plugin_id`.
- `files.rs`: the rows of the `file_managed` base table (file link, size, `is_published`
  status, created/changed dates, the usage count link to `admin/content/files/usage/{{ fid }}`
  with `numeric` plurals, the delete operation as a modal).
- The mini pager's current page, the page `#title` render array, the
  `node_listing_empty` area, `sitename_title` of feeds.

Proof:

- `tests/query_golden.rs` `default_views_*` with `tests/fixtures/default_views_matrix.php`
  (19 cases of the `files` view): SQL 19/19 (13 byte-equal, 6 only by the placeholder suffix),
  rows, columns, totals and current page 19/19 on the reference database. The other goldens
  still pass (45/45, comment 16/16).
- `parity/scenarios-html-views-default` on the scratch site `vd-scratch`
  (`parity/default-views/scratch.sh up`, then `rupal serve` on `vd_scratch`):

```
PHP_URL=http://127.0.0.1:<web port> SITE_URI=http://vd-scratch RUPAL_PARITY_HOST=vd-scratch \
  RUPAL_DB=vd_scratch SCENARIOS=parity/scenarios-html-views-default \
  RUPAL_URL=http://127.0.0.1:<port> scripts/parity-html-admin.sh
```

  25/25 pages 0 lines, script tags and aggregate bodies 25/25 equal, 1 differing header line
  (above). The files pages are two scenario files.

Gaps: `moderated_content` (the `node_field_revision` base table, the subquery join of
`latest_translation_affected_revision`, `moderation_state_filter`), `comments_recent`
(`html_list`), the dynamic page cache of feeds, the umami displays without a scenario.

## Part 10 (2026-12-03): the remaining default views

- `moderated_content`: the revision base table `node_field_revision` (rows are revisions,
  `revisions.rs`), `latest_translation_affected_revision` (a subquery join), the
  `moderation_state_filter` (exposed, grouped options, `reduce`; the second, hidden one
  excludes `published`), the moderation state click sort. Golden:
  `tests/fixtures/moderated_matrix.php` (run with `drush --uri=http://<scratch>`; 10 cases of
  `moderated_content` and 2 of `comments_recent` block_1): SQL 13/13 (12 byte-equal, 1 abort),
  rows 13/13 with `RUPAL_VD_MYSQL_URL=mysql://root:root@127.0.0.1:<port>/<scratch db>`.
- `comments_recent`: the `html_list` style, the `node` relationship of comments (`relationship
  field` and `extra` of the views data), the comment subject as a `string` link, `timestamp_ago`.
- Views block displays get the views contextual links (`location=block`) on the view (PHP
  also merges them into the block's group: not ported, a block module gap).
- Feeds: the dynamic page cache stores the feed response; RSS items carry the
  `comments` element of comment fields.
- Umami: the term argument title in the content language, hreflang links of term pages, the
  `media` view per translation (language, anonymous author, Translate operation).

Scratch sites:

- `DV_SITE=<name> parity/default-views/scratch.sh up` (standard, content moderation,
  comments with the comment_base recipe, `setup.php` and `comments.php` data, the fixed clock
  1796200000); `parity/scenarios-html-views-default`: 41/41 pages 0 lines, headers equal, tags
  and aggregate bodies 41/41 equal (command in Part 9).
- Umami: `IMP_PREFIX=<name> import_sites.sh install umami`, serve a page with PHP, then `copy`,
  `import`, `parity umami parity/scenarios-html-views-umami <port>`: 11/12 pages 0
  lines, the 12th (`/es/admin/content/media`) with an equal `<main>`. `scenarios-umami` 10/10
  equal; `scenarios-umami-admin` unchanged at 2/10 (outside views: block contextual link
  groups, the content view's translation rows and Translate operation, node edit form).

Gaps: the content view (`/admin/content`) on a multilingual site lists each translation in the
default translation and without the Translate operation (the media view has both now);
`timestamp_ago` does not bubble its max-age. (The Rupal read that failed on a missing
`key_value_expire` table was the Views UI tempstore: fixed.)

## Part 11 (2026-12-04): the plugins site builders meet first

Ranking (what a site builder meets first): the handlers that the standard profile's views data
gives to node, user and taxonomy fields in "Add filter/sort/contextual filter/relationship"
(dates, authors, the current user, terms), then the plugin options of every display (access,
cache, exposed form, default arguments and validators of contextual filters). Ported:
32 plugin IDs (table above); the `ManyToOneHelper` (`many_to_one.rs`), MySQL date SQL and a
`strtotime()` subset (`date_sql.rs`), default arguments and validators (`arguments.rs`).

Golden (`tests/plugins_golden.rs`, `tests/fixtures/plugins_matrix.php`): 91 cases on an
in-memory view (`plugins/views.view.rupal_plugins.yml`) with display options per case, on the
`vp-scratch` site (16 nodes by 4 users over two years, a tags hierarchy, roles):

```
VP_SITE=vp-scratch parity/views-plugins/scratch.sh up
docker cp modules/views/tests/fixtures/plugins_matrix.php ddev-rupal-ref-web:/tmp/views-plugins-matrix.php
docker cp modules/views/tests/fixtures/plugins/views.view.rupal_plugins.yml ddev-rupal-ref-web:/tmp/views.view.rupal_plugins.yml
docker exec -u $(id -u dev) -w /var/www/html ddev-rupal-ref-web vendor/bin/drush --uri=http://vp-scratch php:script /tmp/views-plugins-matrix.php > modules/views/tests/fixtures/plugins_matrix.json
RUPAL_VP_MYSQL_URL=mysql://root:root@127.0.0.1:<port>/vp_scratch cargo test -p rupal-module-views --test plugins_golden
```

Result: SQL, arguments and count SQL 91/91 (PHP's `IN(:x[])` expanded and the placeholder
counter dropped before the comparison), flags (`abort`, `fail`, `denied`, `empty`), arguments
after the default arguments and display access 91/91, rows 91/91 on the scratch database.
Cases: numeric operators (8), string operators (6), date filter (10, dates and offsets,
exposed), current user (2), user names (2), ManyToOne filters (9: or one/two, reduce, and, not,
empty, exposed, `field_tags`, `user_roles` through a relationship), random and date
granularity sorts (7), date arguments (8, with the exception value), default arguments (13),
default actions and validators (9), `node_type`, `null`, ManyToOne and string arguments (8),
relationships (3), access `role` (2), `input_required` (1).

Not proven here: `list_field` and `many_to_one` filters (the same helper as
`taxonomy_index_tid`, no views data on the scratch site), the `date` default argument of
non-date arguments, `time` cache (unit only), `input_required` rendering on a page.

Render plugins of revision 10: the areas `result` and `messages` in the header, the footer (now
built: `text`, `text_custom`, `result`, `messages`, `display_link`) and the empty area; the
`counter` field in content rows (`ViewExecutable::counter_value()`); `input_required` shows
its text in its format as the empty area; a failed argument of a page display answers 404, a
denied one 403. `result` and `counter` are checked by `result_summary_and_counter_like_php`
(PHP's formulas) and on the journey page; `messages` is not proven.

Views UI (`views_ui.md`, "The views plugins journey"): the options forms of the `numeric` and
`date` filters (not exposed) and the `random` sort; config 8/8 byte-equal with PHP on
`rupal_admin`.

## Part 12 (2026-12-04): field plugins, summaries, grid, feeds of fields

Ported: the field plugins `boolean`, `markup`, `url`, `date`, `numeric`, `standard`, `custom`,
`entity_link`/`entity_link_edit`/`entity_link_delete` and `dropbutton` on node rows (`fields.rs`:
`render()` and the empty handling of `advancedRender()`/`renderText()`, one `Output` per row and
field; the row renderer makes the render array), the `field` plugin of every field of the
row's node through its formatter (`EntityFieldRenderer` in the `_custom` view mode: the node is
loaded in the content language, the deltas joined by `separator` or listed with `multi_type`;
`group_rows` off, fields of other entities and unported formatters answer 501), the
`entity:user` row, the `rss_fields` row of node feeds (the link field must be an `entity_link`
with `output_url_as_text`), the `grid` style (`grid_positions()`: PHP's cell order), the argument
summaries (`default_action: summary`: `Argument::summary_query()`, `summary_name()`,
`summary_argument()`, the `default_summary` and `unformatted_summary` styles on page
displays). A feed display has its own `some` pager of 10 items (`usesPager()` FALSE).
Rupal's templates: `views-view-grid`, `views-view-summary`, `views-view-summary-unformatted`,
`views-view-fields` (now with an `r-view__field--<id>` wrapper per field).

Goldens (`tests/plugins_golden.rs`, `tests/fixtures/plugins_matrix.php` on the scratch site with
the fields of `parity/views-plugins/setup.php`: a `text_long` body, an integer rating and a
boolean on articles): 112 cases, SQL/arguments/count SQL 112/112 (84 byte-equal after the list
expansion), rows 112/112 on the database; the `render-*` cases compare the text of each field
of each row with PHP's `getField()`: 656/656 (7 cases; the `views_data` key of a case replaces
the views data's field handler through reflection); the `summary-*` cases compare
the summary rows (name, argument, count): 102/102 (14 cases). PHP limits: `markup` with a
format column crashes PHP 12 (typed `$format`), `format_plural` of numbers with a thousands
separator crashes PHP 8.5: not in the goldens.

Page check (`parity/views-plugins/pages.sh`, views `views.view.rupal_v11.yml` and
`views.view.rupal_v11_users.yml` saved on the scratch site, the copy on Rupal's themes):
`pages_compare.py` compares the values of PHP's and Rupal's pages (not the HTML):
128/128 equal (112 field cells of 14 rows: title, body, rating, featured, tags, created, the
dropbutton's texts and links, custom; the grid cells and widths; both summaries' links and
counts; the 10 feed items; the user rows). `pages_check.js` (Playwright, axe A/AA): 19/19
(the pages anonymous and as administrator, the dropbutton links, the Views UI forms of
`journey11.sh` with axe on `<main>`).

Not ported here: `url` links are unrouted `base:` URLs (no alias), `output_url_as_text` of the
edit/delete links and `absolute` of those links (501), the field tokens of `alter_text` beyond
`{{ field }}`, summaries outside page displays, the `base_path` summary option, the active
class of a summary link, grouped grids, `getCustomClass()` tokens.


## Part 13 (2026-12-04): the runtime parts of the Views UI preview

- `controller::preview()` builds a display from given config values (the Views UI tempstore
  copy) instead of the stored config (`build_display_config()`), and `DisplayBuild.query` /
  `ViewExecutable::last_query` keep the main query that ran (the preview prints it).
- Fixes found by `modules/views_ui/tests/preview_golden.rs`: the `taxonomy_index_tid` and
  `many_to_one` arguments honour `reduce_duplicates` (a join per value, `LEFT` joins with
  `OR` for several values); an exposed `numeric` or `date` filter whose identifier is not in
  the request takes its configured value.


## Part 14 (2026-12-04): exposed sort order, field tables under aggregation

- The exposed form's `sort_order` select (`ExposedFormPluginBase::exposedFormAlter()`, the
  option `expose_sort_order`, labels `sort_asc_label`/`sort_desc_label`): its default is the order
  of the chosen exposed sort (`sort_by` in the request) or of the view's first sort;
  `ViewExecutable::sort_order()` gives the request's `ASC`/`DESC` or that default, and the query
  applies it to the chosen sort (`ExposedFormPluginBase::query()`). Before, a view with an
  exposed sort and `expose_sort_order` answered 501.
- `EntityField::query()` with aggregation on a dedicated field table (`node__field_tags`): the
  group column is `<field>_<column>` (`field_tags_target_id`), not the field name.
- Proof: the page check of `parity/views-plugins/journey13_pages.py` (the saved view of the
  journey: a grouped exposed title filter, the exposed sort with both orders, two
  relationships, the Tags field with two values and a separator): row values, the `sort_by`,
  `sort_order` and grouped filter options equal to PHP's (`views_ui.md`).

## Part 15 (2026-12-05): the inventory again on current main (Phase 6 exit)

All 30 displays of the 21 default views of Part 9 run again on scratch sites with the
`drupal-themes` build: PHP and Rupal serve the same database one after the other, the
whole page and the cache headers of the first and second request compared (`compare --stat`;
the criterion is the rows and SQL, the full HTML is stricter).

- `DV_SITE=<name> parity/default-views/scratch.sh up` (now also `blocks.php`: two reusable
  content blocks), `rupal serve` on its database, then the command of Part 9 with
  `SCENARIOS=parity/scenarios-html-views-default`: **47/47 pages 0 lines, headers equal, tags
  and aggregate bodies equal**. New scenarios: `060-admin-lists.yml` (`block_content` page_1
  with 2 rows, `comment` page_published and page_unapproved) and `061-watchdog.yml` (the
  `watchdog` view with the fixture rows of `parity/dblog/fixture-rows.sql`, `paired`).
  Displays: files page_1/page_2, content page_1, comments_recent block_1, moderated_content,
  promoted_content page_1/feed_1, taxonomy_term page_1/feed_1, user_admin_people page_1,
  block_content page_1, comment page_published/page_unapproved, watchdog page (15).
- `MEDIA_SITE=<name> parity/journeys/media/scratch.sh up`, the scenarios of
  `parity/scenarios-html-media` and `-media-library` through the same script: the views pages
  `/admin/content/media` (4) and `/admin/content/media-grid` (4) **8/8 0 lines** (media
  media_page_list, media_library page). The media and node form pages of those folders differ
  (the managed file widget prints Rupal's markup, outside views). The dialog displays:
  `parity/journeys/media-library/views.js` on both sides and `compare.py open filter table
  tablefilter`: filter 5/5, table 2/2, tablefilter 5/5 commands equal (media_library widget
  and widget_table); `open` 4/5 (the upload form of the dialog, the same widget markup).
- Umami: `IMP_PREFIX=<name> import_sites.sh install umami`, PHP serves `/`, then `copy`,
  `import umami --keep-php-format` (PHP's themes: the theme step would put the copy on
  Rupal's themes), `parity umami parity/scenarios-html-views-umami <port>`: **16/16 pages 0
  lines** (the term feed paths added: 4 pages of PHP's 404, equal since the breadcrumb fix;
  `/es/admin/content/media` is now equal as a whole page) and
  `crates/rupal-import/tests/fixtures/scenarios-umami`: **10/10** (frontpage page_1,
  promoted_items block_1 and attachment_1, recipe_collections, recipes, related_recipes,
  articles_aside).

Fixed: the breadcrumb of a 404 page under `/es/taxonomy/term/1/feed` named the parent term
with its default translation (`Alcohol free`); PHP's parameter converter loads the content
language's translation (`Sin alcohol`). `rupal-http/src/breadcrumb.rs` reads the label of the
node, user and term parents in the content language on a multilingual site. The 501 of
Part 10 was gone before this part (the breadcrumb builds on `system.404`).

**Phase 6 exit "All default views show the same results as PHP for the parity data set": 30/30
displays, 21/21 views.**

## Part 16 (2026-12-06): views in a workspace

workspaces' `ViewsOperations::viewsQueryAlter()` is `src/workspaces.rs` (see
`docs/guides/modules/workspaces.md`): `prepare()` in `execute()` (the table mapping facts of the
supported entity types), `alter()` at the end of `build()` (the `workspace_association` join, the
revision tables of dedicated fields and of the revisionable columns of fields and where
conditions). The query plugin keeps the relationship of each queued table and a join's
`left_formula`. The views of a type that the active workspace tracks no longer answer 501.
`tests/workspaces_golden.rs`: **12/12** cases SQL, arguments and count SQL byte-equal to PHP
(`content` with 4 inputs, `promoted_content`, `rupal_fields`, in Live and in `stage`); rows
12/12 on the scratch database (`RUPAL_WSV_MYSQL_URL`).

## Part 17 (2026-12-06): the field rewrite options

`FieldPluginBase::renderText()` beyond `alter_text` is `src/render_text.rs`: `trim_whitespace`,
`strip_tags` (PHP's `strip_tags()` with `preserve_tags`), `trimText()` (max length, word
boundary, ellipsis, `Html::normalize()`) with the "more" link, `nl2br`, and `renderAsLink()`
(`make_link`: path tokens, `absolute`, `external`, `replace_spaces`, `path_case`, link class,
`alt` as `title`, `rel`, `target`, prefix and suffix), in PHP's order. A rewritten field of a
content row is a wrapper element whose `#post_render` callback reads the rendered field output
and the outputs its `{{ id }}` tokens name; `EntityField` items are rewritten one by one. The
entity links' `output_url_as_text` and `absolute` are ported for the view, edit and delete
links. These options answered 501 on `node_field_data` views before.

Proofs:

- `tests/plugins_golden.rs` `render_text_equals_php` from `tests/fixtures/render_text.php` (31
  cases, run on the views plugins scratch site; command in the script's header):
  **212/212** field outputs byte-equal to PHP's `advancedRender()` (72 rewritten: every option
  above, alone and combined, tokens of earlier fields and of the field itself, query and
  fragment parameters with `%param` and empty values, `<front>`, external URLs, unrouted paths
  with `path_case`, HTML entities and tags in tokens, the default "more" text);
  `entity_link_urls_equal_php` 12/12; `render_text_wrapper_renders_its_children`.
- Page check `parity/views-plugins/render_text_page.php` (saves the view `rupal_rt`, page
  `/rt-page`: 13 fields, every option) and `render_text_page.py` on a scratch site copied to
  Rupal's themes (`pages.sh setup`, `pages.sh serve`, README "Revision 18"): **104/104** table
  cells byte-equal to PHP anonymous (cold and page cache hit) and **104/104** logged in as
  admin (with the edit and delete entity links).

Not ported: the rewrite options on the rows of other base tables (users, terms, comments,
media, files, blocks, dblog keep their own handling or ignore them, as before);
`{{ field__property }}` item tokens and argument and query tokens print nothing; Twig filters
and tags inside link texts are not evaluated; `renderTrimText()`'s `span` element type of a
field with `strip_tags`.
