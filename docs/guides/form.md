# Form API: builder, state, validation, submission, form elements

Crate: `rupal-form` (with `rupal-render` for element info and rendering, `rupal-theme` for
the form preprocess callbacks, `rupal-keyvalue` for CSRF, flood and the form cache,
`rupal-session` for authentication).
PHP source: `core/lib/Drupal/Core/Form/` of Drupal 12.0.0-rc1 (`FormBuilder`, `FormState`,
`FormValidator`, `FormSubmitter`, `FormErrorHandler`, `FormCache`, `FormPreprocess`),
`core/lib/Drupal/Core/Render/Element/*` (form elements), `core/modules/user/src/Form/{UserLoginForm,UserPasswordForm}.php`,
`core/themes/default_admin/src/Hook/{ThemeHooks,PreprocessHooks}.php`.


## API

```rust
use rupal_form::*;

// One request: services, request data, current user.
let mut ctx = FormContext::new(FormRequest {
    method: "POST".into(), request_uri: "/user/login".into(),
    post, query, client_ip: "203.0.113.9".into(),
});
ctx.uid = current_user.id();
ctx.csrf = Some(Csrf { generator: csrf_token, session: session.clone() });   // for authenticated users
ctx.cache = Some(FormCache { form, form_state, expire: 21600 });             // key_value_expire stores
ctx.messenger = messenger;                                                    // impl Messenger
ctx.url = Some(Arc::new(move |url| generator.to_string(url).ok().map(|g| g.url))); // redirects

let mut builder = FormBuilder::new(ctx);
match builder.build_form(&form_object, &mut FormState::new()).await? {   // or get_form(&obj, args)
    BuildResult::Form(form) => { /* Element::from_php(&form) and render */ }
    BuildResult::Response(r) => { /* 303 redirect (r.location) or a handler's response */ }
}

// Programmatic submission (FormBuilder::submitForm()).
let mut state = FormState::new();
state.values = values;               // PhpArray
builder.submit_form(&form_object, &mut state).await?;
state.errors;                        // [(name, message)], first error per name
```

A form class:

```rust
#[async_trait]
impl FormInterface for MyForm {
    fn form_id(&self) -> String { "my_form".into() }
    async fn build_form(&self, mut form: PhpArray, state: &mut FormState, ctx: &FormContext) -> Result<PhpArray> { ... }
    async fn validate_form(&self, form: &mut PhpArray, state: &mut FormState, ctx: &FormContext) -> Result<()> { ... }
    async fn submit_form(&self, form: &mut PhpArray, state: &mut FormState, ctx: &FormContext) -> Result<()> { ... }
    // Other `::method` handlers of #validate / #submit: override call_method().
}
```

Rendering: register the form element info and callbacks once.

```rust
let mut info = ElementInfoManager::with_core();
rupal_form::element_info::register(&mut info);            // 25 form element types
let mut callbacks = CallbackRegistry::with_core();
rupal_form::elements::register_pre_render(&mut callbacks, &info);
callbacks.lazy_builder_sync(rupal_form::builder::RENDER_FORM_ACTION, ...);  // form action placeholder
let mut preprocess = PreprocessRegistry::with_core();
rupal_form::theme::register_preprocess(&mut preprocess);  // form, input, default_admin input/password
```

## Behavior (same as PHP)

- `prepareForm()`: `#type form`, `#action` = placeholder `form_action_p_pvdeGsVG5zNF_XLGPTvYSKCf43t8qZYSwcfZl2uzM`
  with the lazy builder `form_builder:renderPlaceholderFormAction` (value: `buildFormAction()`, the
  request URI without `ajax_form`/`_wrapper_format`), `#build_id` `form-` +
  `Crypt::randomBytesBase64()`, hidden `form_build_id`, for authenticated users `#token` =
  `form_token_placeholder_` + `Crypt::hashBase64(form_id)` and a `token` element (max-age 0), the
  cache context `user.roles:authenticated` (not for programmed forms or `#token` FALSE), hidden
  `form_id`, `#id`/`data-drupal-selector`, `#validate[] ::validateForm`, `#submit[] ::submitForm`,
  `#theme [form_id]`, the cache tag `CACHE_MISS_IF_UNCACHEABLE_HTTP_METHOD:form`, form alters.
- `doBuildForm()`: element info defaults (`$element += $info`), `#required`, `#attributes`,
  `#title_display`, `#description_display`, `#errors` defaults, `#id` from `#parents`
  (`Html::getUniqueId()`), `data-drupal-selector`, `#wrapper_attributes`, `aria-describedby`;
  input elements get `#name` (`a[b][c]`) and `#value` from the input (value callbacks; `FALSE`
  input asks for the default), the value is set in the form state at `#parents` unless set;
  buttons are collected and the clicked button (input `name == decodeEntities(#value)`) is the
  triggering element, else the first button; `#process` callbacks; children get `#tree`,
  `#parents` (`#tree` of child and parent), `#array_parents`, `#weight` = `count / 1000`
  (`#sorted` dropped when a child has its own weight); `#after_build`; the form gets
  `ajaxTrustedUrl`; the triggering element's `#validate`, `#submit`, `#executes_submit_callback`
  and button value.
- CSRF: a submitted form with `#token` must carry a valid `form_token`
  (`CsrfTokenGenerator::validate()` with the session seed); otherwise "The form has become
  outdated..." on `form_token`, input is dropped, and only safe value callbacks run.
- Validation (`FormValidator`): children first (sorted by weight), `#maxlength` (`mb_strlen`),
  `#options` (select options flattened; checkboxes by key), required (`@name field is required.`
  or `#required_error`), `#element_validate`, form `#validate` handlers (or the triggering
  element's), `#limit_validation_errors` sections filter errors and values. Errors go to the
  messenger (type `error`) and to `#errors`/`#children_errors` of the elements
  (`inline_form_errors` off; with it, its `DisplayErrorMessages` hook replaces the messages).
- Submission: `#submit` handlers (form or triggering element), `executed`, redirect: the URL of
  `setRedirect()` (absolute, 303), or the current page when none is set; no redirect for
  programmed and rebuilt forms. A button without `#executes_submit_callback` or a handler with
  `setRebuild()` rebuilds the form (new build ID, `#build_id_old`); POST forms are then cached
  in `key_value_expire` (`form`, `form_state`, expire 21600; Rust format).
- `FormState::$anyErrors` is per form state (PHP: static per request).

## Form elements

`form`, `textfield`, `textarea`, `password`, `password_confirm`, `email`, `number`, `select`,
`checkbox`, `checkboxes`, `radio`, `radios`, `hidden`, `value`, `token`, `submit`, `button`,
`actions`, `fieldset`, `details`, `container`, `item`, `machine_name`, `weight`, `date`: element
info (a `Val` declaration drafted from PHP, `src/element_info_data.rs`), value callbacks, `#process`
(`processAutocomplete` without routes, `processAjaxForm` = `preRenderAjaxForm()` (see AJAX below), `processPattern`,
`processGroup` with `#groups` = the form state's groups as PHP's reference shows it at the end,
`processButton`, `processActions`, `processContainer`, `processCheckbox(es)`, `processRadios`,
`processSelect`, `processWeight`, `processMachineName`, `processPasswordConfirm`),
`#element_validate` (`validateEmail`, `validateNumber`, `validateMachineName`, `validatePattern`,
`validatePasswordConfirm`), `#pre_render` (input types, button, checkbox, radio, select, details,
composite, group, container, date, textarea attachments).

Admin element types (`admin_elements.rs`, `vertical_tabs.rs`, `field_ui_table.rs`): `field_ui_table` (`tablePreRender()`: rows ordered per region by parent and weight,
row IDs, `fieldUIRowsData`; `preRenderRegionRows()`: region title and message rows, cells
with `#cell_attributes`; then `preRenderTable()`), `image_button` (`ImageButton::preRenderButton()`),
`table`
(`preRenderTable()`, `#tabledrag`), `dropbutton`, `operations`, `label`
(`#theme form_element_label`), `vertical_tabs` (`processVerticalTabs()` injects the `group`
details and the `<parents>__active_tab` hidden element, a clean value key;
`preRenderVerticalTabs()`; default_admin's `verticalTabs()` pre-render adds
`vertical-tabs__item` (first/last) and `#vertical_tab_item` to the member details).
Members join a vertical tabs element through `#group` (`processGroup()`/`preRenderGroup()`).
The preprocess callbacks of `fieldset`, `radios`, `checkboxes` are in rupal-theme's default
registry; `preprocessVerticalTabs` in `theme.rs` (registered by rupal-page).

List builders outside a form use `admin_elements::table_element()`,
`operations_element()` and `with_element_info()`: `#type table`/`operations` with the element
info defaults of the theme (built once per process, `theme_element_info()`), so the
renderer runs `preRenderTable()`/`preRenderDropbutton()` (node types, Field UI, block
library, menu list).

## User forms (`rupal_form::user`)

- `UserLoginForm { auth, flood, flood_config, session }`: build (name, pass, actions,
  `config:system.site` cache tag), `::validateAuthentication` and `::validateFinal` with the
  flood rules of PHP (IP limit, per-user identifier `uid-IP`, skip-clear), storage keys
  `flood_control_*` and `uid` like PHP, error messages, the 403 response on flood (the bare
  maintenance page is not ported: the body is the message), submit: redirect to
  `entity.user.canonical` (unless the POST has `destination`) and `user_login_finalize()`
  (session regenerated, `uid`).
- `UserPasswordForm { conn, auth, flood, flood_config, current_user_mail }`: build (anonymous and
  authenticated variants, `?name=` default), validation (password request flood, user name
  validator, email validator, lookup by mail then name), submit: the status message and a
  redirect to `<front>`; the mail goes through the `mailer` field (`PasswordResetMailer`,
  implemented by `UserMailer` of `modules/user`; [mail.md](mail.md)).

## Tests and fixtures

`crates/rupal-form/tests/fixtures/generate.sh` (root, DDEV reference site) runs `generate.php`
with `drush php:script`. Each case that can write runs in a transaction that is rolled back in
`finally`; the form cache writes to a memory store (the site has no `key_value_expire` table:
creating it is DDL, which commits in MySQL); `FormState::$anyErrors` is reset per case.

| Fixture | Rust test | Result |
|---|---|---|
| `element_info.json`: 25 types (`core` and `site`) | `element_info.rs` | 25/25 (`site` incl. default_admin's alter) |
| `forms.json` `sample_*`: 8 builds of a form with all element types (GET, valid POST, invalid, too long, form validation error, `#limit_validation_errors` button with rebuild + cache, no button, GET method form) | `sample_forms.rs` | 8/8: processed form (key order, build ID masked), errors, values, storage, flags, redirect, handler log, messages |
| `forms.json` `user_*`: user_login_form (anonymous, user 1 with token element), user_pass | `user_forms.rs` | 3/3 processed forms |
| `forms.json` `login_*`, `pass_*`: 15 programmatic submissions | `user_forms.rs` | 15/15 errors, storage, values, messages, flood events; SQLite always, MySQL with `RUPAL_TEST_MYSQL_URL` (tables prefixed `rupal_test_form_`) |
| `forms.json` `html` of the user forms under default_admin | `render_html.rs` | 2/2 identical HTML |
| `drupal/`: copies of the form templates of default_admin | | |

## AJAX

| PHP | Rupal |
|---|---|
| `Drupal\Core\Ajax\*Command::render()`, `AjaxResponse` | `rupal_render::ajax::{AjaxCommand, AjaxResponse}` (PHP key order; insert content is rendered HTML, the caller merges its attachments) |
| `RenderElementBase::preRenderAjaxForm()` (from `processAjaxForm()`) | `rupal_form::ajax::pre_render_ajax_form()`: events, `keypress`/`prevent`, `data-refocus-blur`, `core/drupal.ajax`, URL of `<current>` + current query + `ajax_form=1`, `ajaxTrustedUrl`, `submit`, `progress`, `drupalSettings.ajax[#id]` |
| `AjaxResponseSubscriber::onRequest()` (`Html::setIsAjax()`) | `FormBuilder::new()`: `HtmlIds::set_is_ajax()` when the request has `_drupal_ajax` (random ID suffixes) |
| `FormBuilder::buildForm()` → `FormAjaxException`, `FormAjaxSubscriber` | `FormBuilder::build_form_ajax()` → `AjaxBuildResult::Ajax(form)` with `#build_id_old`; `build_form()` answers it with `FormError::NotImplemented` |
| `FormAjaxResponseBuilder::buildResponse()` | the form's controller: `rupal_form::ajax::triggering_callback()`, the callback, `UpdateBuildId` prepended; `ControllerResponse::Ajax` |
| `AjaxHelperTrait::isAjax()` | `rupal_form::ajax::is_ajax_wrapper_format()` |

Ported callbacks: `ManagedFile::uploadAjaxCallback()` for the `user_picture` widget
(`modules/user`). Browser journeys: `parity/journeys/file/ajax-run.sh` (upload and remove with
JavaScript on), `dialog.js` (modal dialogs).

## Known gaps

- AJAX callbacks other than `uploadAjaxCallback` (Field UI `multistepAjax`, machine name,
  views), htmx, file elements other than the user picture and the image widget, batch
  forms, `tableselect` and the other elements are not ported.
  `field_ui_table`, `entity_autocomplete`, `datetime` and `text_format` are ported.
- `processMachineName()` stops where PHP finds no source element (the source element, its
  suffix and `drupalSettings.machineName` need the complete form reference).
- `processAutocomplete()` ignores `#autocomplete_route_name` (needs routes and access).
- `#states` is processed by a pre-render callback that the builder appends
  (`FormHelper::processStates`, after the element's own pre-render like
  `Renderer::doRender()`).
- Form alters are typed hooks (`rupal_form::alter`): `FormAlter` and the form-specific
  types of `declare_form_alter!`, merged per module in PHP order, then the theme chain's
  alters (`theme_form_alter!`; default_admin's are in `rupal-page/src/theme_form_alters.rs`).
  Module alters need `FormContext::hooks` (set by `rupal_page::form::form_context()`).
- The email validator is a simplified RFC check (PHP: egulias `RFCValidation`); the
  `#pattern` check uses the Rust `regex` crate (not PCRE).
- `FormBuilder` uses `MemoryMessenger` by default. Form pages set `SessionMessenger` (the
  session flash bag, `rupal_page::form::form_context()`). The user module writes the `user` log
  channel (`modules/user/src/log.rs`); logger calls inside `rupal-form` itself are not ported.
- The HTML of the sample forms (select, checkboxes, radios, details, fieldset templates and
  their preprocess) is not compared yet; only the user forms' HTML is.
- The form cache, the CSRF token of authenticated users and the rebuild are tested against the
  PHP form state, not against PHP's `key_value_expire` rows (PHP format).

## Entity forms (first part)

Node forms live in `modules/node/src/form.rs` (`NodeForm`, `NodeDeleteForm`, the controllers
`entity_form.node.default|edit|delete` and `Drupal\node\Controller\NodeController.addPage`).
The steps of PHP `ContentEntityForm` are written for nodes there first:

| PHP | Rupal |
|---|---|
| `EntityFormDisplay::collectRenderDisplay()` | `rupal_field::widget::collect_form_display()` (base field `form` options: `node_base_field_form_options()`) |
| `EntityFormDisplay::buildForm()` / `WidgetBase::form()` | `rupal_field::widget::widget_form()` per component |
| `addRevisionableFormFields()`, `footer`, `NodeForm::form()` (meta, author, options) | `NodeForm::form()` |
| `EntityForm::actionsElement()` + `NodeForm::actions()` | `NodeForm::actions()` (preview: not ported, `::preview` is an error) |
| `menu_ui_form_node_form_alter`, default_admin `formAlter`/`formNodeFormAlter` | typed hooks: menu_ui `form_alters::form_node_form_alter` (`FormNodeFormAlter`), default_admin theme alter in rupal-page |
| `validateForm()`: `buildEntity()` + `$entity->validate()` + `flagViolations()` | `NodeForm::validate_form()` (rupal-entity validation, errors by property path) |
| `NodeForm::save()` | `NodeForm::save()`: `changed`, new revision when `revision` is checked, `path_alias` insert/update/delete, `cachetags` bumps, status message, redirect to the node |
| `ContentEntityDeleteForm::submitForm()` | `NodeDeleteForm::submit_form()`: aliases, `taxonomy_index`, `node_access`, all node tables |

New element types (`entity_elements.rs`): `datetime` (value `object` = timestamp),
`entity_autocomplete` (selection settings key = PHP's HMAC, `data-autocomplete-path` set in
`processEntityAutocomplete`; the `entity_autocomplete` key/value row is not written),
`language_select` (no language module: renders nothing). `#states` becomes
`data-drupal-states` after `#process`. Group members are refreshed from the final form after
the build (PHP references); rupal-page now uses rupal-form's `preRenderGroup`.

Part 2 added `text_format` (`TextFormat::processFormat()` with the user's formats in
`#rupal_formats`; editor's `preRenderTextFormat()` and default_admin's `textFormat()` in
rupal-page), `entity_autocomplete` tags (`Tags::explode()`, label matching from
`#rupal_candidates` that the node form reads, autocreate values saved before the node),
`preprocessFieldMultipleValueForm` (single values), `preprocessTextarea`, `preprocessSelect`
(`form_select_options()`), the datetime templates' preprocess, `ajaxPageState` (theme and
libraries, default theme only), optional details, and the hidden revision log of the edit form.

Parity (`<main>`, admin), reference site as is (no stored article form display):
`/node/add` **equal** (302), `/node/add/article` **equal**, `/node/add/page` **equal** (404),
`/node/1/edit` **equal**, `/node/1/delete` **equal**. With the temporary Drupal 11 standard
form display (`parity/journeys/node/form-display.php`: body `text_textarea`, tags, promote,
sticky): `/node/add/article` and `/node/1/edit` **equal**. Outside `<main>` the admin pages
still differ (navigation, BigPipe; scenario `parity/scenarios-html-admin/040-node-forms.yml`).

Journeys (`parity/journeys/node/`, PHP and Rupal on the same reference database, rows
compared modulo IDs, UUIDs and timestamps; both sites use the fixed parity clock, so even
the timestamps were equal):

| Journey | Tables compared | Result |
|---|---|---|
| base fields: create (title, published, revision log, URL alias), edit (new revision, log), delete | node, node_revision, node_field_data, node_field_revision, path_alias, path_alias_revision | create + edit: **0 differences**; delete: all rows gone on both |
| with the form display: + body (`basic_html`), tags `PHP, Rust` → `Drupal (3), php` | + node__body, node_revision__body, node__field_tags, node_revision__field_tags, taxonomy_index | **0 differences**; delete: all rows gone on both |

Not compared or not ported: dblog `content` entries (PHP writes "added/updated/deleted";
Rupal writes none), `cachetags` invalidations (Rupal bumps `node:<nid>` and `node_list` only),
the redirect and message links use `/node/<nid>` (PHP: the alias; outbound path processing is
not ported), autocreate of terms (the reference tags field has no `auto_create`: written, not
compared), the `entity_autocomplete` key/value row (PHP writes it on GET; Rupal does not),
the editor XSS filter of `preRenderTextFormat()`, editor/CKEditor attachments, preview, and
the widgets `image_image`, `link_default`, `email_default`, `number`, `options_*`,
`text_textarea_with_summary` (Drupal 12 has no `text_with_summary`).

## Shared entity form parts

The generic steps above are in `crates/rupal-entity-form` (`rupal_entity_form`).
An entity form holds `base: ContentEntityForm` (entity, field definitions, form display,
`WidgetEnv`, `edit_denied`, services, default langcode) and calls, in PHP order:

| PHP | Rupal |
|---|---|
| `EntityFormDisplay::buildForm()` sets `#access` = `$items->access('edit')` | `edit_denied_fields()` when the form is loaded (security S-03: every entity form), then `base.form(form, RevisionUi::Shown { .. } / Hidden)` |
| `ContentEntityForm::form()` (`advanced`, widgets, `#entity_builders`, revision fields, `footer`) | `ContentEntityForm::form()` |
| `EntityForm::actions()` / `actionsElement()` | `submit_button()`, `delete_link()`, `actions_element()` |
| `EntityForm::buildForm()` `addCacheableDependency($form, $entity)` | `add_cache_dependency()` |
| `copyFormValuesToEntity()`, `buildEntity()` revision part | `copy_form_values()`, `set_new_revision()` |
| `validateForm()` + `flagWidgetsErrorsFromViolations()` | `violations()` + `flag_violations()` |
| `$entity->save()`, `updateChangedTime()` | `save()`, `update_changed_time()` |
| `PathItem::postSave()` / `path_entity_delete()` | `save_entity_path_alias()`, `delete_path_aliases()` |
| `ContentEntityDeleteForm` (`ConfirmFormBase`) | `confirm_form()`, `delete_entity()` |
| `FilterFormatRepository::getFormatsForAccount()` | `text_formats()` |
| `WidgetBase::getWidgetState()` restored from the form cache (`items_count` after "Add another item"/"Remove") | `rebuilt(state)` with `widget_items_counts()`: the widget state of this request, else the number of posted deltas; entity forms are not cached. The node, term, block_content, comment and media forms build from `rebuilt()` |

Users: node (`modules/node/src/form.rs`), taxonomy term (`modules/taxonomy/src/term.rs`),
user (`modules/user/src/account_form.rs`: `actions_element()` and
`add_update_form_langcode()` only, its account fields are not widgets), comment
(`modules/comment`). Proof of the move: (parity scripts "No differences", journeys
node, user and `parity/journeys/taxonomy`).

## Config entity forms

Config entity forms live in the module crates, like the node forms: `NodeTypeForm`,
`NodeTypeDeleteForm` and the list builder in `modules/node/src/node_type.rs`; the Field UI
forms in `modules/field_ui` (`docs/guides/modules/field_ui.md`). Each is a `FormInterface`
with PHP's element names, so the same POST works on PHP and Rupal; `save` handlers write
through `rupal_field::crud::save_config_entity()` (cached config storage) and set the
redirect and the status message like PHP.

- `#machine_name['exists']` callbacks are synchronous (`FormCallbacks::exists(name, f)`): load
  the existing IDs before the build and register a closure under the PHP callable name
  (`Drupal\node\Entity\NodeType::load`, `::fieldNameExists`). A one-element list is not a
  callable name.
- Alters of other modules are typed hooks: menu_ui's menu details
  (`FormNodeTypeFormAlter`), field_ui's "Save and manage fields" (`FormAlter`).
- `table` and `vertical_tabs` are element types (see Form elements); the node type form's
  details are vertical tabs as in PHP.
- List builders use the shared helpers of `admin_elements` (see Form elements).

## Simple config forms: `ConfigFormBase`

`rupal_page::config_form` is the shared part of PHP's `ConfigFormBase`. A form is a
`FormInterface` in its module crate (system: `config_forms.rs`, `settings_forms.rs`) that holds a
`ConfigFormEnv` and calls:

- `config_form::build(&mut form)` at the end of `build_form()` (the "Save configuration" button,
  `#theme` `system_config_form`);
- `config_form::load_default_values(&env, form, editable_names)` in `after_alter()`. PHP loads the
  defaults in a `#process` callback of the form root, after the form alters, so the elements that
  alters add (dblog's `dblog_row_limit`, automated_cron's `interval`) are filled too.
  `FormInterface::after_alter()` (async, default no-op) runs right after `hook_form_alter()`. It
  also adds the `config:<name>` cache tags and, for keys overridden in `settings.php` (`$config`,
  `Settings::config_overrides`), the `#after_build` callback `checkConfigOverrides` (the "These
  values are overridden." message). Module overrides are not checked;
- `config_form::validate()` in `validate_form()` (the values copied into each target config
  object, then the schema constraints; violations go to the element of the property path);
- `config_form::submit()` in `submit_form()` (copy, save through the schema cast, "The
  configuration options have been saved."). Forms that save other keys call
  `config_form::set_and_save(&env, name, &[(key, value)])` first, as PHP's `submitForm()` does
  before `parent::submitForm()`.

The controller is one line: `config_form_controller!(Name, "Drupal\\system\\Form\\XForm", |ctx,
request| ...)` in modules/system (it puts the env into `FormContext::services`). A submit handler
that an alter adds and that saves config is an async handler:
`FormCallbacks::async_handler(name, f)` (registered with `FormCallbacksRegistration`), which gets
the env from `ctx.services` (file's `settingsSubmit`, `modules/file/src/settings_form.rs`).

A `#config_target` is a string (`'system.date:first_day'`) or a `ConfigTarget` object with one
property path: `config_form::config_target(name, path, from_config, to_config)`
builds the array. A form array cannot hold a closure, so the callables are names, registered
once with `inventory::submit! { ConfigTargetCallback { name, callback:
ConfigTargetFn::FromConfig(f) | ConfigTargetFn::ToConfig(f) } }`. A `toConfig` returns
`ToConfig::Value(v)`, `ToConfig::NoOp` or `ToConfig::DeleteKey`, as PHP's `ToConfig` enum does
(examples: `RegionalForm`'s `country.default` and `timezone.default` in
`modules/system/src/site_forms.rs`). `ConfigTarget` objects with several property paths are not
supported.

Forms on `ConfigFormBase`:

| Route | Form | Crate |
|---|---|---|
| `system.logging_settings`, `system.linkset_settings`, `system.site_maintenance_mode`, `system.cron_settings`, `system.image_toolkit_settings`, `system.file_system_settings` | `LoggingForm`, ..., `FileSystemForm` | modules/system (`config_forms.rs`, `settings_forms.rs`) |
| `system.site_information_settings` | `SiteInformationForm` (path checks through the page path validator: `link to any page` skips the access check like PHP) | modules/system (`site_forms.rs`) |
| `system.regional_settings` | `RegionalForm` (country list `countries.rs`, time zones `rupal_form::timezone`) | modules/system (`site_forms.rs`) |
| `system.development_settings` | `DevelopmentSettingsForm` (a `FormBase` in PHP: it writes the `development_settings` key_value rows, not config) | modules/system (`site_forms.rs`) |
| `entity.user.admin_form` | `AccountSettingsForm` (with the user mail texts) | modules/user (`settings_forms.rs`) |
| `user.role.settings` | `RoleSettingsForm` | modules/user (`settings_forms.rs`) |
| `views_ui.settings_basic`, `views_ui.settings_advanced` | `BasicSettingsForm`, `AdvancedSettingsForm` (the advanced form's "Clear Views' cache" button) | modules/views_ui (`settings.rs`) |
| `navigation.settings` | `SettingsForm` of navigation (logo provider, the `file` element of the custom logo, dimensions; an uploaded logo answers 501: no managed file save and image resize) | modules/navigation (`settings_form.rs`) |

The "Run cron" button of the cron form (`system.run_cron`) answers 501: it needs every module's
`hook_cron()`.

Proofs: `parity/scenarios-html-admin-full/060-config-forms.yml` (shared site),
`parity/scenarios-html-config-forms` and `parity/journeys/config-forms/journey.py` (scratch site:
the saved config and `key_value` rows byte-equal to PHP's, 29 steps with valid and invalid
values).
