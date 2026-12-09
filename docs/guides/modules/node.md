# Node pages: modules `node`, `filter`, `image` (view part)

Milestone M2 ("Rust shows the pages of a PHP-created database, read-only"). Crates: `modules/node`
(`rupal-module-node`), `modules/filter` (`rupal-module-filter`), `modules/image`
(`rupal-module-image`), the display and formatter code in `crates/rupal-field`
(`entity_view.rs`, `formatter.rs`). Read `docs/guides/page.md` (page assembly) and
`docs/guides/field.md` first.

PHP source: `core/lib/Drupal/Core/Entity/{Controller/EntityViewController.php,EntityViewBuilder.php,
Entity/EntityViewDisplay.php,EntityDisplayBase.php}`, `core/lib/Drupal/Core/Field/FormatterBase.php`,
`core/modules/node/src/{NodeViewBuilder.php,Hook/NodeThemeHooks.php}`,
`core/modules/user/src/Hook/UserThemeHooks.php`, `core/modules/image/src/{Entity/ImageStyle.php,
Hook/ImageThemeHooks.php,Plugin/ImageEffect/*}`, `core/lib/Drupal/Core/Theme/ImagePreprocess.php`,
`core/modules/filter/src/{Element/ProcessedText.php,Plugin/Filter/*,FilterPluginCollection.php}`.

## Request flow of `GET /node/1`

| Step | PHP | Rupal |
|---|---|---|
| Parameter conversion | `paramconverter.entity` | `rupal-http` `params::convert()` (missing node: 404) |
| Access `_entity_access: node.view` | `NodeAccessControlHandler::access()` | `rupal-http` `node_access()` → `rupal_entity::access::access()`: unpublished node of another user for anonymous: 403 |
| Controller | `EntityRouteEnhancer`: `_entity_view` → `EntityViewController::view()` | `rupal-http` maps `_entity_view` to the plugin `Drupal\Core\Entity\Controller\EntityViewController.view` (`modules/node/src/controller.rs`), called with `main_content_async(ctx, conn)` |
| Loading | lazy (`$node->getOwner()`, `$item->entity`) | `view::load()`: node (`SqlContentEntityStorage`), field definitions (`rupal_field::definitions`), author users, referenced terms, files |
| Display | `EntityViewDisplay::collectRenderDisplays()`, `init()` | `rupal_field::entity_view::collect_render_display()`: stored `full`/`default` display, display-configurable base fields not in the display get their definition options (`title` string −5, `uid` author 0, `created` timestamp 0), extra field `links` (100) |
| Build | `view()` + `#pre_render build()` → `buildComponents()` → `FormatterBase::view()` | `view::view()` at once; `rupal_field::entity_view::field_view()` (`#theme field` wrapper); `#weight` from the display |
| Links | `#lazy_builder NodeViewBuilder::renderLinks` | same name; `links__node` with `Link::preRenderLinks`; read more (teaser) not ported |
| Title | `buildTitle()`: rendered `title` field with `#is_page_title` | `MainContent::title` = `nl2br(escape(label))` (what `field--node--title.html.twig` prints inline) |
| Head links | canonical + shortlink, `url.site` | same (`http://` + `Host` header) |
| Body class | `node_preprocess_html()` (`node_type`) | `PageRequest::parameters["node"]` |
| Help, local tasks/actions blocks | `hook_help()`, `LocalTasksBlock` (single tab hidden) | rupal-page stand-ins: entity view routes for anonymous users are empty |

Render-time callbacks are registered through the `rupal_page::hooks::RenderSetup` hook under
their PHP names:

| Callback | Crate |
|---|---|
| `Drupal\node\Hook\NodeThemeHooks:preprocessNode`, `node_preprocess_field__node`, `node_preprocess_html` | node |
| `Drupal\user\Hook\UserThemeHooks:preprocessUser`, `:preprocessUsername` (real accounts; anonymous falls back to the rupal-theme port) | node (stand-in for the user module) |
| `Drupal\Core\Datetime\DatePreprocess:preprocessTime` | node |
| `Drupal\node\NodeViewBuilder::renderLinks` (lazy builder), `Drupal\Core\Render\Element\Link::preRenderLinks` | node |
| `Drupal\image\Hook\ImageThemeHooks:preprocessImageFormatter`, `:preprocessImageStyle`, `Drupal\Core\Theme\ImagePreprocess:preprocessImage` | image |
| element `processed_text`, `Drupal\filter\Element\ProcessedText::preRenderText` | filter |

Entity objects in render arrays (`#node`, `#object`, `#account`, `#user`) are PHP object values
with recorded method results (`rupal_theme::values::TWIG_METHODS`): `node.bundle`,
`node.isPromoted()`, `node.isPublished()`, `node.id`, `label`, ... work in templates.

## Formatters added to `rupal-field`

| Formatter | Notes |
|---|---|
| `timestamp` | `#theme time`, `datetime` (RFC 3339), `title` tooltip (`long`), `#text` (`medium`); date formats from `core.date_format.*`, time zone `system.date:timezone.default`; `time_diff` not ported |
| `author` | `#theme username`, `#account`, `rel=author`; profile link when the viewer may view the account (`access user profiles`) |
| `image` | `#theme image_formatter`, `#item` (with the file URI), `loading`, `#image_style`; `image_link` (content/file) not ported |
| `entity_reference_label` | existing; `route:` URIs become `Url` objects in the node crate, entity URLs get `hreflang` |
| `text_default` | existing (`#type processed_text`) |

## Image styles (`modules/image`)

`ImageStyle::from_config()`: effects by weight; `build_uri()` (`public://styles/<style>/<scheme>/<target>`
plus the derivative extension: `image_convert`, `image_convert_avif` → `avif` as on the reference site's
GD), `path_token()` = first 8 characters of `Crypt::hmacBase64("<style>:<uri with extension>",
private key . hash salt)`, `build_url()` (root-relative `/sites/default/files/...?itok=`),
`transform_dimensions()` (scale with `Image::scaleDimensions()`, resize, crop, scale and crop).
No derivative files are generated.

Golden data: `modules/image/tests/fixtures/image_styles.json` (`generate.sh`, read-only; the
PHP process uses a fixed test private key and hash salt so that no site secret is stored):
`tests/image_styles_parity.rs` **44/44** (the 4 styles × 6 URIs: derivative URI, token, URL;
4 styles × 5 dimension pairs).

## Text formats and filters (`modules/filter`)

`TextFormat::from_config()` sorts filters like `FilterPluginCollection::sortHelper()` (enabled,
weight, provider, ID); `process_text()` is `ProcessedText::preRenderText()` (newline
normalization, enabled filters, `config:filter.format.<id>` tag; unknown or disabled format:
empty markup).

| Filter | Port |
|---|---|
| `filter_html` | `getHTMLRestrictions()` of `allowed_html`, `Xss::filter()` with the allowed tags, attribute and value filtering (global `lang`, `dir` = ltr/rtl), `Html::serialize()`, `trim()`; `filter_html_nofollow` (`rel="nofollow"` on every `<a>`) |
| `filter_autop` | full (`fancy-regex`; PCRE `\s` and `$` spelled out) |
| `filter_url` | full (three tasks, comment escaping, `filter_url_length` truncation) |
| `filter_htmlcorrector` | `Html::normalize()` |
| `filter_html_escape` | `Html::escape()` |
| `filter_align`, `filter_caption` | full (`dom_filters.rs`): the classes of `data-align`; the `<figure>` of `data-caption` from `C14N()` of the element or its `<a>`, in the starterkit/admin theme markup; a second captioned element in a replaced `<a>` (a PHP error) answers 501 |
| `filter_html_image_secure`, `filter_image_lazy_load`, `editor_file_reference` | `image_filters.rs` with the site facts of `FilterEnv`; without them (`filter_html_image_secure` without a site root, `editor_file_reference` without preloaded files) the page answers 501 |
| `media_embed` | text without `<drupal-media>` only; otherwise 501 |

Golden data: `modules/filter/tests/fixtures/filters.json` (`generate.sh`, read-only on the
reference site): 35 inputs × 12 filter configurations and × 4 formats (the 10 inputs and the
`nofollow` configuration added; the 375 older cases unchanged).
`tests/filters_parity.rs` (with a `FilterEnv` like the reference site's):
**filters 413/420 equal, 0 not ported, 7 known differences**; **formats 135/140 equal, 0 not
ported, 5 known differences** (2026-12-06). The 25 older inputs: filters 273/275, formats 99/100.
The known differences are parse trees of `Html::load()` (html5ever against masterminds/html5): the newline after `<pre>` (html5ever drops it), `<tbody>` added to `<table><tr>`, a nested
`<a>` (html5ever closes the outer one) and the stray `</p>` after a `<figure>` in a `<p>`
(html5ever adds `<p></p>`).

## Run and parity

```sh
scripts/ref-node-setup.sh            # once: the article view display on the reference site
port=$(su - dev -c "cd ~/rupal-ref && ddev describe -j" | python3 -c 'import json,sys; print(json.load(sys.stdin)["raw"]["dbinfo"]["published_port"])')
export RUPAL_HASH_SALT=$(sed -n "s/^\$settings\['hash_salt'\] = '\(.*\)';$/\1/p" /home/dev/rupal-ref/web/sites/default/settings.ddev.php)
RUPAL_DATABASE_URL=mysql://db:db@127.0.0.1:$port/db target/debug/rupal \
  --settings /home/dev/rupal-ref/web/sites/default/settings.php \
  serve --docroot /home/dev/rupal-ref/web --listen 127.0.0.1:8088
RUPAL_URL=http://127.0.0.1:8088 scripts/parity-html.sh
```

`RUPAL_HASH_SALT`: the reader of `settings.php` does not run its `require` of
`settings.ddev.php`, where DDEV sets the real salt; without it the image `itok` tokens
differ. `scripts/ref-node-setup.sh` creates `core.entity_view_display.node.article.default`
(Drupal 11 standard components) because spike S3 made the type without displays; undo:
`drush php:eval "\Drupal\Core\Entity\Entity\EntityViewDisplay::load('node.article.default')->delete();"`.

Result on 2026-12-02 (standard profile, MySQL, anonymous, aggregation off, warm cache):
`parity/scenarios-html/020-node.yml` **`/node/1` and `/node/2` equal** (with
`010-error-pages.yml`: 6/6). Raw bytes differ only in masked values (`form_build_id`,
`permissionsHash`) and in the absolute URLs (`BASE_URL`, replaced by the harness).
Status parity (`scripts/parity-status.sh`, 92 requests): 57 equal (anonymous `GET /node/1`
is now 200 like PHP), 34 not implemented (as admin, `/node/1` needs the local tasks block),
1 different (`/user//login`, the DDEV router, see http.md).
Unpublished node for anonymous: 403, missing node: 404 (`crates/rupal-http/tests/oneshot.rs`;
the reference site has no unpublished node).

## Gaps

Re-checked against the code on 2026-12-07 (the list of 2026-12-02):

- Ported since: the taxonomy term page (views, `modules/views/src/terms.rs`), the teaser "Read
  more" link (`theme.rs`), `entity_reference_entity_view` (rupal-field, media lazy builder),
  `time_diff` of the `timestamp` formatter, comment links, contextual links
  (`modules/contextual`), node suggestions `node__<view mode>`, path aliases in node URLs
  (`rupal_page::path_alias`), the public files path from settings (`file_public_path`), the
  render cache, the filter DOM rewrites.
- Still open (edge cases): `image_link` of the `image` formatter (the link to the content needs a
  host URL that the formatter does not have: `host_entity_uri()` answers `None`);
  `#filter_types_to_skip`; the user theme hooks for real accounts still live in the node crate.

## Node forms

See `docs/guides/form.md`, "Entity forms". Routes: `node.add_page` (one type: 302 to its add
form; a list of types answers 501), `node.add` (`_entity_create_access` in rupal-http),
`entity.node.edit_form`, `entity.node.delete_form` (local tasks: node operation access is
computed before rendering for the menu access checker). Help block on `node.add` and
`entity.node.edit_form`: empty when no node type has `help`.

## `/admin/content` without views (2026-12-04)

`list.rs`: node's `RouteSubscriber::alterRoutes()` (a `RoutesAlter` hook) gives
`system.admin_content` the defaults `_title: Content`, `_entity_list: node` and the requirement
`_permission: access content overview` (it replaces the admin block page and with it the
`_access_admin_menu_block_page` check that answered 403 on `minimal`). With views the `content`
view takes the route over afterwards (views' weight is 10). `NodeListController`
(`entity_list.node`) is `NodeListBuilder`: an access-checked entity query sorted by `nid`, 50 a
page; title, content type, author, status, updated (`short`), the language on a multilingual
site, operations edit/delete (modal attributes)/view by entity access with the destination.
Equal to PHP on the minimal scratch site (53 nodes, 2/2 pages). Not ported: other modules'
`hook_entity_operation()`.

## Revisions

`/node/{node}/revisions` (`NodeController::revisionOverview()`, `src/revisions.rs`): the
revisions that affected the language (`revision_translation_affected = 1`), 50 a page, PHP's
"current revision" rule (the default revision, or the newest one that was a default revision),
"Revert" or "Set as current revision", "Delete" by revision access. The revision page
(`NodeController::revisionShow()`) is the node view controller on `{node_revision}`
(`controller.rs`). The confirm forms `NodeRevisionRevertForm`,
`NodeRevisionRevertTranslationForm` and `NodeRevisionDeleteForm` are
`rupal_entity_form::revision::RevisionForm` (`createRevision()` and `deleteRevision()` of
`rupal_entity::save`). The parameter converter `entity_revision:node` and the revision access are
in rupal-http (`params.rs`, `pipeline.rs`). Journey: `parity/journeys/revisions-user` (35/35
steps equal: rows of the four node tables, messages, redirects, access of admin, an editor and
anonymous). Not ported: the revert of a translated node (501).

