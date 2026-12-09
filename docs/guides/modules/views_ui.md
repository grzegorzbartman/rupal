# Views UI module

Crate: `modules/views_ui` (`rupal-module-views-ui`). PHP source:
`core/modules/views_ui/src/{ViewListBuilder.php,ViewAddForm.php,ViewDuplicateForm.php,
ViewUI.php,ViewEditForm.php,ViewPreviewForm.php,Controller/ViewsUIController.php,
Form/Ajax/{Display,ViewsFormBase,Rearrange,AddHandler,ConfigHandler}.php}`,
`core/modules/views/src/Plugin/views/{HandlerBase,field/FieldPluginBase,field/EntityField,filter/FilterPluginBase,filter/StringFilter,argument/ArgumentPluginBase,area/*,style/Table}.php`,
`core/modules/views/src/{ViewsDataHelper.php,Entity/View.php,ViewExecutable.php}`,
`core/modules/views/src/Plugin/views/wizard/WizardPluginBase.php`,
`core/modules/node/src/Plugin/views/wizard/Node.php`.

## Parts

| Module | PHP | Rust |
|---|---|---|
| `listing` | `ViewListBuilder` (`entity.view.collection`), `getDisplaysList()`, `preprocessViewsListingTable()` | `ViewListController` (`entity_list.view`), `displays_list()` |
| `operations` | `ViewsUIController::ajaxOperation()`, `EntityDeleteForm`, `ViewDuplicateForm`, `BreakLockForm` | `AjaxOperationController` (non-JS: save + 302 to the list), `ViewDeleteForm`, `ViewDuplicateForm`, `BreakLockForm` |
| `preview` | `ViewPreviewForm` (`entity.view.preview_form`), `ViewUI::renderPreview()`, views_ui's `livePreview`/`viewsTriggerPreview` JS | `ViewPreviewForm`, `ViewPreviewController`, `render_preview()`/`fill_preview()` (the view run by `rupal_module_views::controller::preview()`), `query_text()`, `display_url()`; `views-ui.js` of `rupal_admin` |
| `reports` | `ViewsUIController::reportPlugins()`, `reportFields()` | `ReportPluginsController`, `ReportFieldsController`, `fields_used()` |
| `wizard` | `ViewAddForm` + `WizardPluginBase` + node wizard (`Node`), `Table::wizardSubmit()` | `ViewAddForm` (`entity_form.view.add`), `build_view()` |
| `save` | `View::save()` (`preSave()` display order, `Config::save()` schema cast, `postSave()` tags), `View::postDelete()` | `save_view()`, `delete_view()`, `site_schema()` |
| `ui` | `ViewUI` in the shared tempstore `views` (`SharedTempStore` rows, `getLock()`, `cacheSet()`), `ViewUIConverter` | `ViewUi` (`from_php()`/`to_php()`: PHP's serialized object, class allowlist `ALLOWED_CLASSES`, `stringTranslation` written as `N;`), `ViewsTempStore` |
| `summary` | `DisplayPluginBase`/`PathPluginBase`/`Page`/`Feed`/`Block` `optionsSummary()`, `isDefaulted()`, `defaultableSections()`, handler `adminLabel()`/`adminSummary()` | `Display`, `SummaryContext`, `Labels` (views data labels from `src/data/views_data_labels.rs`, a stand-in drafted from PHP, a `Val` declaration) |
| `edit` | `ViewsUIController::edit()`, `ViewEditForm` (tabs, buckets, Save/Cancel, changed/locked message), default_admin's views_ui alters and preprocesses | `ViewEditController`, `ViewEditForm` (with the preview form of `preview`), `register_preprocess()` |
| `form_base` | `ViewsFormBase::getForm()`, `ajaxFormWrapper()`, `getForm()` of the next stack form, `ViewUI::getStandardButtons()`, the `views_ui` AJAX commands (`viewsSetForm`, `viewsHighlight`, `viewsShowButtons`, `viewsTriggerPreview`, `viewsReplaceTitle`) | `get_form()` (`nojs`: form page or 302; `ajax`: `drupal_ajax` JSON), `make_form()` (stack key → form), `AjaxCommand::Custom` |
| `display_form` | `Form\Ajax\Display` (`views_ui.form_display`), `standardDisplayDropdown()`, `ViewUI::standardSubmit()`/`standardCancel()` | `DisplayFormController`, `DisplayForm` (the simple sections `PORTED_SECTIONS`; the others through `sections`) |
| `sections` | `DisplayPluginBase`/`PathPluginBase`/`Page`/`Block`/`Feed` `buildOptionsForm()`/`validateOptionsForm()`/`submitOptionsForm()` of the plugin sections, the plugins' options forms (`Perm`, `Role`, `Time`, `SqlBase` pagers, `StylePluginBase`, `Grid`, `HtmlList`, `Rss`, `Table` with `preprocessStylePluginTable()`, `Fields`, `EntityRow`, node `Rss` row), `Views::fetchPluginNames()`, `MenuParentFormSelector::parentSelectElement()` | `SECTIONS`, `build_section()`, `plugin_options_form()`, `table_form()`, `preprocess_style_plugin_table()`, `validate_section()`, `submit_section()`; plugin metadata from `src/data/plugin_info.rs` (drafted from `tests/fixtures/plugin_info.php`; a `Val` declaration) |
| `handler_forms` | `Form\Ajax\Rearrange`, `AddHandler` (+ default_admin's alter), `ConfigHandler`, `ViewsDataHelper::fetchFields()`, `ViewExecutable::addHandler()`/`setHandler()`, `HandlerBase::unpackOptions()`, the sort plugins' `buildOptionsForm()` | `RearrangeForm`, `AddHandlerForm`, `fetch_fields()`, `add_handler()`, `ConfigHandlerForm` (sorts `standard`/`date`/`random`: `PORTED_SORT_PLUGINS`; other handlers through `handler_options`), `current_handler()` |
| `handler_options` | `buildOptionsForm()`/`validateOptionsForm()`/`submitOptionsForm()` of `HandlerBase`, `FieldPluginBase` + `EntityField` (formatter settings), `FilterPluginBase` + `StringFilter` (`buildExposeForm()`, `validateExposeForm()`), `NumericFilter`/`Date` (`valueForm()` of a filter that is not exposed, `validateValidTime()`, `ArgumentPluginBase` + `NumericArgument`/node `Nid` (default argument, validator and summary plugin forms, `processContainerRadios`, `preRenderMoveArgumentOptions`), `TokenizeAreaPluginBase`/`Text`/`Result`; default_admin's `formViewsUiConfigItemFormAlter`; the field plugins `Standard`, `Custom`, `Counter`, `Links`/`Dropbutton`, `LinkBase`/`EntityLink*`, `EntityOperations`, `Boolean`, `Markup`, `Url`, `Date`, `NumericField` and the `ManyToOne`/`IndexTid` arguments | `PORTED` (handler type, plugin), `PORTED_FORMATTERS`, `field` (`PLUGINS`), `plugins` (the elements of the revision 12 field plugins), `filter`, `argument` (`VARIANTS`), `area`; templates `src/data/handler_options.rs` (hand-maintained, started with `tests/fixtures/php2yaml.py`) and `src/data/options_forms.rs` (drafted from `tests/fixtures/options_forms.{php,py}`); facts from `src/data/handler_info.rs` (`tests/fixtures/handler_info.php`); all `Val` declarations (the embedded YAML files are gone) |
| `form_tpl` | PHP form arrays | YAML templates: `$t`, `$m`, `$v`, `$str`, `$not`, `$concat`, `$if`, `key\|variant` |
| `cache_metadata` | `View::addCacheMetadata()`, `DisplayPluginBase::calculateCacheMetadata()` | `calculate()`, `add_cache_metadata()` (known plugins only; others keep the stored value), `field_storage_config()` |
| `view_forms` | `Form\Ajax\Analyze` (+ `Analyzer`, node's and views_ui's `hook_views_analyze()`), `EditDetails`, `ReorderDisplays`, `ViewsUIController::autocompleteTag()` | `AnalyzeForm`, `analyze()`, `analyze_facts()`, `format_messages()`, `EditDetailsForm`, `ReorderDisplaysForm`, `reorder()`, `AutocompleteTag` |
| `rearrange_filter` | `Form\Ajax\RearrangeFilter` (+ `arrayKeyPlus()`, `ViewUI::$form_cache`), `preprocessRearrangeFilterForm()` | `RearrangeFilterForm`, `rearrange()`, `array_key_plus()`, `preprocess()` (Rupal's template `views-ui-rearrange-filter-form`) |
| `handler_extra` | `Form\Ajax\ConfigHandlerExtra`, `ConfigHandlerGroup`, `TaxonomyIndexTid::buildExtraOptionsForm()`, `HandlerBase::buildGroupByForm()`, `EntityField::buildGroupByForm()` | `ConfigHandlerExtraForm`, `ConfigHandlerGroupForm`, `AGGREGATION_TYPES` |
| `handler_options::group`, `::relationship` | `FilterPluginBase` grouped filters (`buildGroupForm()`, `buildExposedFiltersGroupForm()`, `buildGroupValidate()`, `buildGroupSubmit()`, `addGroupForm()`), `RelationshipPluginBase`/`NodeTermData` forms | `group::build()`, `validate()`, `submit()`, `preprocess()`; `relationship::build()`, `submit()` |

## The `ViewUI` tempstore

The row (`key_value_expire`, collection `tempstore.shared.views`, name = view ID) is PHP's
`serialize()` of `stdClass{owner, data: ViewUI, updated}`; `ViewUI` holds the `View` config
entity in `storage`, `changed_display`, `lock`, `changed`, ... Rupal writes the same bytes
(private property names carry their class) and reads PHP's rows, so a user can start an
edit on one side and finish it on the other. Rupal writes `stringTranslation` as `N;`; a row
with a class outside `ALLOWED_CLASSES` (a contrib translator) is not read. The edit page
shows the "changed" message when the row exists, and the lock message when its owner is
another user (break lock is not ported).

Access: `ViewAccessControlHandler` in rupal-http (`view` allowed, else `administer views`;
create: `administer views`).

## How the wizard makes PHP's config

`build_view()` follows `instantiateView()` step by step and lets the schema cast do the rest:

1. `buildDisplayOptions()`: the node wizard's default display (access `perm`, the title field
   with the wizard's `alter` values, pager `mini`, ...), the status filter (`getFilters()` with
   `filter_defaults`), the bundle filter, the sort of `show[sort]`; the page, feed and block
   options with `display_options_row()`.
2. `addDisplays()`: `setDefaultOptions()` (the page's options go to the default display when
   the default display has the option), `setOverrideOptions()` for the feed (no `defaults`:
   `Feed::defaultableSections()`) and the block (`style`/`row` are one section).
3. `mergeDefaults()`: `mergePlugin()` adds the plugin's option defaults to an `options` array
   that exists; `mergeHandler()` adds the handler defaults to fields and sorts (not filters)
   and stores the empty handler lists. The defaults are PHP's `$handler->options` /
   `$plugin->options`, dumped by `tests/fixtures/plugin_defaults.php` into
   `src/data/plugin_defaults.rs` (the field label default is `''`: the table style default label
   is not in the wizard's styles).
4. `View::preSave()`: displays `default` first, then by key; `addCacheMetadata()` for the
   node wizard's plugins; `calculateDependencies()` (bundle, view modes, `node`, `user`).
5. The save casts with the site's config schema (`save::site_schema()`): key order and types
   (`'10'` → `10`, `FALSE` → `''`).

## Results (2026-12-02)

| Check | Result |
|---|---|
| `/admin/structure/views` (admin, full page) | **equal** (`scripts/parity-html-admin.sh`: 0 differing lines, tags 17/17, aggregates 11/11 equal; tokens masked) |
| Wizard config golden (`tests/wizard_golden.rs`) | **3/3 byte-equal** after the cast (modulo UUID): fields + mini pager + article filter; teasers + `some` pager + all types; linked titles in an HTML list sorted by title with a feed and a block display |
| `users` wizard golden (`tests/fixtures/users_wizard.php` on a minimal scratch site) | **2/2 byte-equal** after the cast: fields + mini pager + newest first; `entity:user` rows in an HTML list with a table block, unsorted. The add form offers `users` only on a site without node (PHP's default there); switching wizards needs the AJAX/no-JS rebuild, not ported |
| REST export of the wizards (`parity/views-plugins/rest_export/setup.php` on the `vrest-scratch` site) | **4/4 byte-equal** after the cast (`rest_export_wizard_views_equal_php`): node page + export (override with `defaults: {style, row}`), export only (its options become the defaults, the default display gets `style: serializer`), block + export, users page + export. "Provide a REST export" and its path appear when rest is enabled; the form has no `#states` (the path field is always shown) |
| Live journey on the scratch site (`vui-scratch`) | Rupal's `views.view.vui_articles` equal to PHP's except the UUID |
| PHP import (`vui-scratch2`, `drush config:import --partial`) | imported without errors (0 watchdog warnings), the config read back is identical, `/vui-articles` 200 on PHP after `drush cr` |

| Operations journey (`ops.py`, `vui-scratch`) | disable and enable of `vui_titles` and of the Rupal-made `vui_articles`: config **4/4 identical** to PHP's; duplicate of `vui_teasers`: identical modulo UUID; delete: the config is gone on both sides. A loaded view saved again gets `display_extenders: {}` on every display (`init_display_extenders()`, like `DisplayPluginBase::initDisplay()`) |
| `<main>` on `vui-scratch` (admin; CSRF tokens and view DOM IDs masked) | views list **equal**, delete form **equal**, duplicate form **equal**; add form **differs** (190 lines: the wizard form is built without `#states`, the AJAX trigger buttons and wrappers, the fieldset legends, and lists only the `node` wizard) |
| The wizard view's page (`/vui-articles`, anonymous, full page) | **equal** except the view DOM ID and form build ID (`fields` row, `views.md` part 4) |

Journey: `parity/journeys/views-ui/` (see its README).

## Results of the edit page (2026-12-03)

| Check | Result |
|---|---|
| Option summaries golden (`tests/edit_summaries_golden.rs`) | every display of the 7 default views of the standard profile: **479 checks, 0 differ** |
| Tempstore golden (`tests/fixtures/tempstore.content.ser`) | PHP's row read and written again **byte-equal** |
| Edit pages, admin full page on the reference site (`parity/scenarios-html-admin-full/050-views-ui-edit.yml`: content, files, files/page_2, frontpage, frontpage/feed_1, taxonomy_term, user_admin_people, block_content, watchdog; the no-JS title forms of content/page_1 and files/page_2) | **11/11 equal** (0 differing lines; cache headers equal; asset tags and aggregate bodies equal) |
| Title journey on a scratch site (`edit.py`: Apply "Content X" on content/page_1) | 302 to the absolute edit URL like PHP; tempstore row **equal** to PHP's after masking the `updated` times and `stringTranslation` (18569 bytes); the edit page after it: `<main>` equal (form build ID masked) |
| Save after Apply | `views.view.content` **byte-equal** to PHP's after the same steps; 0 tempstore rows; 303 like PHP |
| Cross-read (`cross.sh` steps in the journey README) | Rupal's row read by PHP (changed message, new title) and cancelled by PHP (0 rows); PHP's row read by Rupal and cancelled by Rupal (0 rows); config unchanged |

## Results of the dialogs and handler forms (2026-12-03)

Scratch site `vu2-scratch` (standard profile), PHP and Rupal against the same database;
`ajax.py` runs the dialogs as `Drupal.ajax` sends them, `compare_ajax.py` compares the JSON
command by command (masked: random `--` ID suffixes, build IDs, tokens, `theme_token`;
`ajaxPageState.libraries` compared as a set), `rows.py` the tempstore and config rows
(masked: `updated`, `stringTranslation`).

| Check | Result |
|---|---|
| Cache metadata golden (`tests/cache_metadata_golden.rs`) | every display of the standard profile's views that `calculate()` covers equals PHP's `calculateCacheMetadata()` (frontpage `default`, `page_1`, `feed_1` included) |
| Open the dialogs (AJAX): rearrange fields (content), group by, comment display, add handler for sorts, fields, filters, arguments, relationships, header (content) and fields (frontpage) | every response **equal** (3/3 to 5/5 commands each) |
| Submits (AJAX): rearrange (content, frontpage sorts with override), group by, comment, add → configure chains (content: 5/5, 7/7, 5/5; frontpage, two sorts, "Apply and continue", progress title: 5/5, 7/7, 7/7, 5/5), remove a sort, reconfigure a date sort | every response **equal**; tempstore row **equal** after each |
| No-JS: add sort/field/header, rearrange, config, title | 302 location **equal**, tempstore **equal** |
| Display operations: Add Page, Add Block, Duplicate, Delete Feed, Disable Page | redirect and tempstore **equal** |
| Frontpage journey (`frontpage.sh`: field without JS, Add Block, AJAX add → configure sort, AJAX rearrange, Save) | tempstore **equal** after steps 1–4; `views.view.promoted_content` **byte-equal** (9400 bytes) after Save |

Not run: the edit page dialogs on the shared reference site (`scripts/parity-html-admin.sh`
has no dialog scenario), the HTML of the no-JS handler form pages.

## Results of the display sections and the display journey (2026-12-03)

Scratch site `vu3-scratch` (standard profile), same tools and masks as revision 5.

| Check | Result |
|---|---|
| Display sections (AJAX open + submit, no-JS redirects, error re-renders, type change → options chains): path (+ errors), menu (normal, no title, default tab → `tab_options`), access (perm, role, none), cache (none, time + custom lifespan error), exposed form, pager (some, mini override, items error), query, css_class error, link display, exposed block, use admin theme, rendering language, style (default, html_list, grid, rss) and row (fields, entity view modes, node rss) with options, block description/category (autocomplete)/hide empty/allow/exposed/pager, feed displays/path/title (+ `sitename_title`) | 46/46 cases: tempstore and config rows **equal**, every AJAX response **equal** (3/3 to 6/6 commands) |
| Display journey (`display_journey.sh`: Add Page, path, title override, field `nid`, mini pager with 2 items, Save) | tempstore **equal** after steps 1–5; AJAX 3/3, 5/5, 3/3, 6/6, 5/5; `views.view.content` **byte-equal** (26256 bytes) after Save |
| The new page (`parity/scenarios-html-views-ui-journey`: `/admin/content/journey`, `?page=1`, an exposed filter, the edit page of `page_2`) | 4/4 pages **equal** (HTML and cache headers); aggregate bodies equal; script tags 4/4 equal on warm pages |

## Results of the handler options forms and the build journey (2026-12-03)

Scratch site `vu4-scratch` (standard profile, an `article` type, 5 articles), same tools and
masks as revision 5 (`build_journey.sh` also masks the view's UUID, `MASK_UUID=1`).

| Check | Result |
|---|---|
| Handler cases (`content`/`page_1`): field `title` open and rewrite Apply; filter `title` open, Hide, Apply (operator, label, identifier, use operator, placeholder), restricted identifier `q` (error), Hide → Expose → Apply, Hide → Apply; AJAX "Add and configure" of the argument `nid` (open; Apply with a fixed default, title, `entity:node` validator with bundles, break phrase; Apply with "not found"); headers `text_custom` (tokenize, empty) and `result`; table style options open and Apply | 15/15 cases: tempstore rows **equal**, every AJAX response **equal** (5/5 to 8/8 commands) |
| Build journey (`build_journey.sh`: wizard with a table at `/vu4-journey`, title field rewritten, "Add and configure" of the `nid` field rewritten, of an exposed `title` filter (contains, identifier `t`), of a `nid` contextual filter, of a `text_custom` header; the title column sortable; Save) | tempstore **equal** after each of the 8 steps; 17/17 AJAX responses **equal**; `views.view.vu4_journey` **byte-equal** (9907 bytes) after Save |
| The new page (`parity/scenarios-html-views-ui-build`: `/vu4-journey`, `?t=lph`, `/vu4-journey/2`, two click sorts, the edit page) | 6/6 pages **equal** (HTML and cache headers); script tags and aggregate bodies 6/6 equal on warm pages |
| Earlier journeys rerun on `vu4-scratch` | `frontpage.sh` and `display_journey.sh`: every step equal |

## Results of revision 13 (2026-12-04): the remaining edit page forms

Scratch site `vp13-scratch` (`parity/views-plugins/scratch.sh up` with `VP_SITE=vp13-scratch`),
the Rupal copy on `rupal_admin` (`pages.sh setup`).

| Check | Result |
|---|---|
| Journey (`journey13.sh`: wizard, edit details, Add Block + reorder displays, analyze, two filters + "Create new filter group", rearrange with group 2 (OR), the taxonomy filter's extra settings, its removal, two relationships (author required, terms of the vocabulary tags) and the author's name through the relationship, Expose sort + the exposed form's sort settings, the title filter exposed and grouped (three items, default group 1), the Tags field with its multiple value settings, aggregation on the block display (count, max), Save) | config **14/14 byte-equal** (UUID masked, the saved view 12587 bytes); tempstore **13/13 equal** after the `TranslatableMarkup` mask, 4/13 byte-equal without it |
| The saved view's page and the tag autocomplete (`journey13_pages.py`: no input, `th` = 1, 2, 3, All, both sort orders) | **40/40 equal** (row values, the `sort_by`, `sort_order` and `th` options, status; the autocomplete JSON byte-equal for 5 inputs) |
| AJAX variants (`journey13_ajax.sh`: the 9 dialogs and the edit details submit) | **10/10** command lists equal (`settings`/`add_css`/`add_js` masked) |
| Browser (`pages_check13.js`, Playwright + axe on `<main>`) | **15/15**: 11 forms, the view page, "Create new filter group" and Cancel, the tag autocomplete; axe 0 |
| Earlier journeys rerun on `vp13-scratch` | `journey.sh` config 8/8, tempstore 8/8 (masked); `journey11.sh` 10/10, 10/10 (masked); `journey12.sh` 9/9, 9/9 |

## Gaps

### The 501 inventory scope (2026-12-06)

Every Views UI form or operation that answers 501, split:
**(a)** needed by an in-scope plugin (`modules/views/tests/fixtures/plugin_scope.tsv`, scope
`in`) or by the default views and wizards; **(b)** needed only by deferred plugins (these may
stay 501). Handler counts come from the TSV against `handler_options::PORTED` (`broken` left out).

| Item | Class | Before rev. 16 | After rev. 16 | After rev. 17 |
|---|---|---|---|---|
| "Duplicate as <type>" (`submitDuplicateDisplayAsType`, types attachment, block, embed, feed, page) | a | 501 | ported | ported |
| "Add Feed" (`Feed::newDisplay()`: the row plugin of the base table) | a | 501 | ported | ported |
| Machine name section `display_id` (validation, `new_id`, the rename on Save with the attached displays) | a | 501 | ported | ported |
| Attachment sections `displays`, `attachment_position`, `inherit_arguments`, `inherit_exposed_filters`, `inherit_pager`, `render_pager` (6) and the attachment's edit page summary | a | 501 | ported | ported |
| `rendering_language` section on a multilingual site | a | 501 | 501 | 501 |
| AJAX enable/disable of the views list (`ReplaceCommand`; the no-JS link works) | a | 501 | 501 | 501 |
| Grouped filters (`handler-group`) of in-scope filter plugins other than `string`/`numeric`/`date` (`boolean`, `in_operator` family) | a | 501 | 501 | 501 (a grouped `boolean`/`bundle`/`language` filter answers 501 before its form: the `status` filter of `content`) |
| Formatter settings outside `PORTED_FORMATTERS` of the in-scope `field` plugin | a | 501 | 501 | 501 |
| Options forms of in-scope plugin types: style `grid_responsive`, row `rss_fields` (2) | a | 501 | 501 | `grid_responsive` ported (`plugin_forms_golden.rs`); `rss_fields` 501 |
| Options forms of 35 in-scope handlers: area `display_link`, `entity`, `node_listing_empty`, `text`, `title`; argument `file_fid`; field `bulk_form`, `comment_bulk_form`, `commented_entity`, `dblog_message`, `dblog_operations`, `entity_label`, `field_language`, `machine_name`, `media_library_select_form`, `moderation_state_field`, `node_bulk_form`, `rendered_entity`, `term_name`, `user_bulk_form`, `user_roles`; filter `boolean`, `bundle`, `combine`, `dblog_types`, `file_status`, `in_operator`, `language`, `latest_translation_affected_revision`, `media_status`, `moderation_state_filter`, `node_status`, `taxonomy_index_tid`, `user_permissions`, `user_roles` | a | 501 | 501 | 10 ported (filter `boolean`, `bundle`, `language`, `node_status`, `media_status`; field `bulk_form`, `node_bulk_form`, `user_bulk_form`, `comment_bulk_form`, `rendered_entity`: `plugin_forms_golden.rs`); 25 left |
| The edit page of a `rest_export` display (rest enabled): "Add REST export"/"Duplicate as REST export" (not offered: `DISPLAY_PLUGINS` has no `rest_export`), the `auth` section, the `serializer` style options (3). The runtime and the wizard's REST export are ported; these forms were not checked in a page | a | 501 | 501 | 501 |
| New `entity_reference` display, its "Duplicate as", sections and the `entity_reference` style/row options | b | 501 | 501 | 501 |
| The `entity_reference` filter's extra options (`handler-extra`) | b | 501 | 501 | 501 |
| Options forms of plugin types: exposed form `input_required`, styles `entity_reference`, `opml`, rows `comment_rss`, `data_field`, `entity_reference`, `opml_fields` (7) | b | 501 | 501 | 501 |
| Options forms of 73 deferred handlers (e.g. relationship `groupwise_max`, filter `entity_reference`, `datetime`, the `datetime_*` arguments; the list: `parity/views-plugins/plugin_scope.py` output against `PORTED`) | b | 501 | 501 | 501 |

Counts (one row item per form; the handler and plugin rows count each plugin): **(a) 53 before
revision 16, 44 after it, 33 after revision 17** (revision 16: 9 ported: Duplicate as, Add Feed,
the machine name, the 6 attachment sections; revision 17: 11 ported: the options forms of the
filters `boolean`, `bundle`, `language`, `node_status`, `media_status`, the fields `bulk_form`,
`node_bulk_form`, `user_bulk_form`, `comment_bulk_form`, `rendered_entity` and the
`grid_responsive` style); **(b) 82 before, 82 after**. Next (a) items, most used first: grouped
`boolean` filters (the `status` filter of `content`, `media`, `user_admin_people`: 5 uses), area
`display_link` (4), filter `combine` (3), field `commented_entity`, `media_library_select_form`,
filter `moderation_state_filter` (2 each).

- (`handler_options/in_operator.rs`, `plugins.rs`, `filter.rs`, `sections.rs`):
  the operators, value forms (radios of `BooleanOperator`, checkboxes with "Select all" of
  `InOperator`), `valueValidate()`/`valueSubmit()`, `defaultExposeOptions()` and the "Limit list
  to selected items" expose element; the bundle options from the site's bundles (`asort()`), the
  language options of `listLanguages()` (site default, the configured negotiated types, the
  languages); the bulk forms' actions of the entity type (`system.action.*` in name order) and
  `validateOptionsForm()`; the view modes of `rendered_entity`; `GridResponsive`'s elements.
  Facts loaded for the handler forms: `EditSite::load_handler_facts()`. Not built: the
  `in_operator` plugin itself (its `options callback`), grouped `boolean`/`in_operator` filters
  (501), the exposed form of these filters at run time is the views module's. The boolean
  filter's `label`/`type` come from `in_operator::BOOLEAN_DEFINITIONS` (the modules' views data;
  a field without an entry: its title and True/False). Also corrected for every handler form:
  `preRenderAddFieldsetMarkup` twice (`PluginBase` and `HandlerBase`) and once on the style and
  row options forms, as PHP has them; a field label from `adminLabel()` in the grouping options
  is markup.

- ported Analyze, EditDetails (+ the tag autocomplete), ReorderDisplays,
  RearrangeFilter, ConfigHandlerExtra (taxonomy term filters; other handlers have an empty
  form), ConfigHandlerGroup, Expose sort, grouped `string`/`numeric`/`date` filters, the
  `standard`/`entity_reverse`/`node_term_data` relationship forms with the relationship select,
  and the multiple value settings of `EntityField`. Still 501: the `entity_reference` filter's
  extra options, grouped filters of other filter plugins, the other relationship plugins
  (`groupwise_max`), formatters outside `PORTED_FORMATTERS`. The views data stand-in has one
  field table (`node__field_tags`); other configurable fields cannot be added yet.

- ported the options forms of the field plugins of revision 11 and of the
  `taxonomy_index_tid`/`many_to_one` arguments, the preview, break lock and the fields
  report; the list below names what still answers 501 (preview, break lock and the field
  plugins of the list are done).
- Edit page, answering 501: filter plugins other than `string`, `numeric` and `date` (revision 10; their expose form answers 501); grouped
  filters (`handler-group`, `group_info`) and `rearrange-filter`; `handler-extra`; field
  plugins other than `field`, formatters outside `PORTED_FORMATTERS` and the multiple-value
  settings of a field; argument plugins other than `numeric`/`node_nid`; area plugins other
  than `text_custom`/`result`; every relationship form; the relationship select of any
  handler when a relationship of the display offers the handler's table; "Expose sort"; the
  options forms of the `input_required` exposed form, of the `grid_responsive`,
  `entity_reference` and other unlisted styles and rows; the
  `entity_reference` display sections; preview output (`views_ui.preview`); a new
  `entity_reference` display; break lock; `analyze` (revision 16 ported the attachment
  sections, the machine name, "Duplicate as" and "Add Feed"; the table above is current). The edit
  page lists the views data labels from `src/data/views_data_labels.rs` (standard profile), not from
  the modules' views data.
- the options forms of the argument plugins `date`, `date_fulldate`,
  `date_year_month`, `date_year`, `date_month`, `date_day`, `date_week`, `node_type`, `string`,
  `entity_target_id` are `node_nid`'s dumped form with their class, summary label and trailing
  options (`handler_options::argument::VARIANTS`); `tests/argument_variants.rs` checks them
  against PHP's differences (`tests/fixtures/argument_variants.{py,json}` from a new dump of
  `options_forms.php`: 101/101). Exposed `numeric`/`date` filters: `defaultExposeOptions()`,
  `buildExposeForm()`'s placeholders and labels, the required date validation; the
  `views_ui_expose_filter_form` template of `rupal_base`. Journey `parity/views-plugins/
  journey11.sh`: config 10/10 byte-equal, tempstore 8/10 byte-equal and 10/10 after the
  `TranslatableMarkup` mask (PHP stores the expose labels as markup). `cache_metadata` of a
  display with a summary argument is calculated (it adds `url` like any argument).
- The drafted `options_forms.rs` and the `handler_info.rs` facts are the standard
  profile's (plus an `article` type); the filter operators are dumped on `content` (with a
  relationship): a non-required field's `allow empty` from `EntityViewsData` is not
  known.
- Views runtime of UI-made fields: `alter_text` renders with the `{{ field }}` tokens of the
  row's fields only (no `{{ field__column }}`, `{{ arguments.* }}`, `{{ raw_arguments.* }}`);
  the other rewrite options (`make_link`, `trim`, `strip_tags`, `nl2br`) on a content view
  render like PHP (views.md Part 17); the Views UI's "Rewrite results"
  section of the field options form was already ported.
- `validate_display()` has the path and fields checks of `ViewExecutable::validate()`; the
  checks of the more link, the style, the query, relationships and handlers are not ported.
- `cache_metadata` on save: a display with a plugin or handler outside `calculate()` (an
  argument with the summary action or a default argument plugin other than `fixed`, `raw`,
  `node`, `query_parameter`, `user`, `current_user`, `taxonomy_tid`; a non-standard relationship, a style other than table/default/html_list/grid,
  an exposed form other than `basic`) keeps the value stored before.
- The AJAX variant of enable/disable (`ReplaceCommand` of `#views-entity-list`): a request
  with `_wrapper_format` or `js` (the `use-ajax` link in a browser with JavaScript) answers 501
  before anything is saved; without JavaScript the link saves and redirects like PHP.
- The add form's HTML (190 lines of `<main>` differ): `#states`, the AJAX trigger buttons and
  wrappers of `ViewsFormAjaxHelperTrait::addAjaxTrigger()`, the fieldset legends, the
  `#field_prefix` of the paths and the other wizards' options are not built. Posting the form
  works (the journey).
- Wizards other than `node` (users, taxonomy terms, files, comments, block content, log
  entries, revisions); the wizard form is built without its AJAX rebuilds (`show[type]`
  options are the node types), and its HTML is not compared with PHP's.
- Wizard: the `tagged_with` filter, menu links (`page[link]`), REST export.
- Saving a view does not rebuild routes: Rupal builds view routes at boot, PHP needs
  `drush cr` (`router.builder->setRebuildNeeded()` is not persistent).

## The views plugins journey

`parity/views-plugins/journey.sh` (README in that folder): a wizard view, then through the no-JS
forms a `date` filter (offset `-1 year`), the `random` sort, the `date` sort's granularity, a
`numeric` filter (`between`), the `result` header, Save; PHP on Claro (`vp_scratch`), Rupal on
`rupal_admin` (`vp_rupal`, a copy with `theme:enable`). Result: config rows 8/8 byte-equal
after every step (the UUID masked); tempstore rows 8/8 equal with `updated`,
`stringTranslation` and PHP's `TranslatableMarkup` objects of option defaults (the
`min_label`/`max_label` of the numeric and date filters: Rupal stores the string) masked
(`tempstore_cmp.py`); the saved view's page `/vp-journey`: the same 8 nodes (as a set: random
order) and "Displaying 1 - 8 of 8" on both.

## Results of revision 12 (2026-12-04): field plugin forms, preview, break lock, fields report

Scratch site `vp12-scratch` (`parity/views-plugins/scratch.sh up` with `VP_SITE=vp12-scratch`),
the Rupal copy on `rupal_admin` (`pages.sh setup`).

| Check | Result |
|---|---|
| Field plugin forms (`tests/field_forms_golden.rs`, `tests/fixtures/field_forms.{php,py}`: 22 cases of 13 plugins, defaults and set options) | `standard`'s form **equal** to PHP's; **117/117** differences of the other cases equal, top-level key order equal; the time zone list and the date format labels (fixed clock) equal |
| Argument variants (`tests/argument_variants.rs`) | **12/12** plugins (`taxonomy_index_tid`, `many_to_one` added) |
| Journey (`journey12.sh`: wizard with a table, "Add and configure" of Link to Content, View result counter, Custom text, the edit and delete links, Dropbutton, Operations links, the `taxonomy_index_tid` contextual filter with multiple values and reduce duplicates; Save) | config **9/9 byte-equal** (UUID masked), tempstore **9/9 equal**; `journey.sh` (rev 10) and `journey11.sh` (rev 11) rerun: config 8/8 and 10/10, tempstore as before (equal after the `TranslatableMarkup` mask) |
| Preview golden (`tests/preview_golden.rs`, `tests/fixtures/preview.php`: content, taxonomy_term, `vp_journey12` and `vp_journey11` with 0 to 3 arguments) | query **12/12** and path **12/12** equal; rows **12/12** with `RUPAL_VP_MYSQL_URL` |
| Browser (`pages_check12.js`, Playwright + axe on `<main>`) | **14/14**: 7 handler forms, both reports (fields report = PHP's 4 rows), auto preview, preview with `1` (7 rows, path `/vp-journey12/1`), break lock form and its submit |

Not compared: the HTML of the forms and of the preview (Rupal's own templates); the
AJAX JSON of "Update preview" (Rupal's admin theme sends htmx requests).
