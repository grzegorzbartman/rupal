# Page assembly: from main content to a full HTML page

Crates: `rupal-page` (core page assembly), `modules/system` (`rupal-module-system`),
`modules/block` (`rupal-module-block`); dispatch in `rupal-http` (`src/page.rs`).
PHP source: `core/lib/Drupal/Core/Render/MainContent/HtmlRenderer.php`,
`Render/HtmlResponseAttachmentsProcessor.php`, `Render/BareHtmlPageRenderer.php`,
`Asset/{Css,Js}CollectionRenderer.php`, `EventSubscriber/DefaultExceptionHtmlSubscriber.php`,
`modules/block/src/{Plugin/DisplayVariant/BlockPageVariant.php,BlockRepository.php,BlockViewBuilder.php}`,
`modules/system/src/{Controller/Http4xxController.php,Hook/*}`, `themes/default_admin/src/Hook/*`.

## Request flow

| Step | PHP | Rupal |
|---|---|---|
| Route matched, access allowed | controller resolver | `rupal_page::Controller` plugin for `_controller` (`controller_id()`: `Class.method`); none → 501 `controller` |
| 404 / 403 (HTML) | `DefaultExceptionHtmlSubscriber::makeSubrequest('/system/404')` | `page_response(.., "system.404")`: content of the `system.404` controller, current path = original path, `<current>` = `/system/404`, destination = original path (`/` when no route matched) |
| Title | `_title` / `#title` | route `_title` (attribute routes: generated from the `#[Route]` source) |
| Variant | `SELECT_PAGE_DISPLAY_VARIANT` event | hook `SelectPageDisplayVariant`; block module → `block_page` |
| Blocks | `BlockRepository::getVisibleBlocksPerRegion()`, `BlockViewBuilder` | `rupal_module_block::visible_blocks()`, `view_block()`; normal blocks through the `#lazy_builder` `BlockViewBuilder::lazyBuilder` (`LazyContent`), `#create_placeholder` when the plugin's `create_placeholder()` is TRUE |
| Regions | `#theme_wrappers region` for non-empty regions | same, theme region order |
| Attachments | `hook_page_attachments()`, `_alter()`, theme alter | hooks `PageAttachments`, `PageAttachmentsAlter`, `themes::page_attachments_alter()` |
| HTML | `#type html` → `html.html.twig` | renderer `render_in_isolation()`; `themes::register_preprocess()` (`preprocessHtml`, forms) |
| Response attachments | `HtmlResponseAttachmentsProcessor` | `process_attachments()`: CSS/JS lists (aggregated when `system.performance` says so), `drupalSettings` (system + user `js_settings_alter`), font preload links, `html_head_link`, `html_head` |
| Headers | `FinishResponseSubscriber` | `Content-Language`, `X-Content-Type-Options`, `X-Frame-Options`, `X-Generator`; cache headers from `system.performance:cache.page.max_age` (see Caches) |

## Ported pieces

| Piece | Where | Notes |
|---|---|---|
| `Http4xxController` (`on4xx`, `on401`, `on403`, `on404`) | `modules/system/src/controller.rs` | |
| `system_page_attachments()` | `modules/system/src/lib.rs` | favicon: default only (`/core/misc/favicon.ico`) |
| `system_main_block`, `system_messages_block`, `system_powered_by_block` | `modules/system/src/blocks.rs` | |
| `system_breadcrumb_block` | same | `BreadcrumbManager::build()->toRenderable()`: rupal-http builds `ctx.breadcrumb` (rupal-menu: term, help and path-based builders, layout_builder/menu_ui alters) when the block is placed or the navigation top bar shows; `#cache` = the breadcrumb's contexts (`url.path.parent`, `url.path.is_front`, `route`, the access contexts of parent routes) and tags; core `preprocessBreadcrumb()` in rupal-theme. default_admin's `preprocess_breadcrumb` is ported only inside the navigation top bar |
| `system_branding_block` | same | logo (`logo.url` theme setting), site name, slogan; `#access` per block configuration; tag `config:system.site`; `system_preprocess_block` sets `site_logo`/`site_name`/`site_slogan` |
| `system_menu_block` | same | build and render array ported (`docs/guides/menu.md`, menu blocks); no deriver yet, so a placed `system_menu_block:<menu>` is not found and its lazy build fails when a page prints it |
| `page_title_block`, `local_tasks_block`, `local_actions_block` | `crates/rupal-page/src/blocks.rs` | tasks/actions: empty on `system.4xx` routes; else built from rupal-menu ([menu.md](menu.md)); 501 only without a menu context |
| `help_block` | `modules/help` | `hook_help()` is the typed hook `rupal_page::help::Help`; empty on exception pages; 501 on routes only unported modules answer ([modules/help.md](modules/help.md)) |
| `user_login_block` | `modules/user/src/block.rs` | the real plugin: form through a request-bound lazy builder |
| Request-aware controllers (`HtmlController::handle`, `ControllerRequest`, `ControllerResponse`), `route_controller_id()` (`_controller`, `_form`, `_entity_view`, `_entity_form`), hook `RequestCallbacks` (preprocess callbacks: `RenderSetup`) | `controller.rs`, `hooks.rs` | the user module uses them ([modules/user.md](modules/user.md)) |
| Main content rendered before the blocks (`HtmlRenderer::prepare()`) | `render.rs` | |
| `BlockPageVariant`, block access, `request_path`/`user_role`/`response_status` | `modules/block` | other conditions: 501 |
| `ThemePreprocess::preprocessHtml()`, `FormPreprocess::preprocessForm()`/`preprocessInput()` | `crates/rupal-page/src/themes.rs` | registered over the rupal-theme stubs |
| default_admin `pageAttachmentsAlter`, `preprocessHtml`, `preprocessInput`, `messagePlaceholder` | same / `render.rs` | settings of the admin theme, no user overrides |
| `system_theme_suggestions_html()`/`_page()` (`theme_get_suggestions()`, `page__4xx`) | `themes.rs` | `page--node.html.twig` on `/node/999999` |
| `hook_element_info_alter()` of system (`off_canvas_page_wrapper`) and default_admin (`status_messages`) | `render.rs` | default_admin `container` pre-render not added (only `#accordion`) |
| Form element pre-renders (`textfield`, `password`, `hidden`, `submit`, `preRenderGroup`) | `form.rs` | |
| `Json::encode()` (`JSON_HEX_*` flags) | `json.rs` | |

## Recorded data (stand-ins until the module ports exist)

- The theme registry is built at boot from the `hook_theme()` registrations of the enabled
  modules and the theme (`rupal_theme::hook_theme`; stand-ins for modules
  without a crate in `crates/rupal-theme/src/hook_theme/recorded.rs`). Templates are
  discovered in the docroot.
- The recorded `user_login_block` (`data/user_login_block.json`) is removed: the user module
  builds the block with the Form API.

## Parity

```sh
# rupal serve on 127.0.0.1:8088 (see docs/guides/http.md), then:
scripts/parity-html.sh [/tmp/rupal-parity-html]
```

The script captures `parity/scenarios-html` on PHP and on Rupal and compares the normalized HTML.
CSS/JS aggregation stays on: then
`scripts/parity-assets.py` checks that the `<link>`/`<script>` URLs are byte-equal and that each
aggregate body Rupal serves is byte-equal to PHP's. `PARITY_NO_AGG=1` turns aggregation off on the
PHP site during the capture (the old mode; a trap restores the config).

Result on 2026-12-02 (standard profile, MySQL, anonymous): **4/4 equal**: `/does-not-exist`
(404), `/admin` (403), `/node/999999` (404), `/admin/config` (403). Raw bytes differ only in the
masked values: `form_build_id` (random in PHP too) and `permissionsHash` (at that time a
stand-in; it is PHP's hash with the private key and hash salt,
`rupal_page::permissions_hash()`).

Header differences (the harness now compares the cache headers, see below): PHP sends `X-Drupal-Cache` (page cache) and
`X-Drupal-Dynamic-Cache: UNCACHEABLE (404, sub-request: ...)`, `Vary: Accept-Encoding`,
`Server: nginx`, chunked encoding; Rupal sends `content-length`. Status and `Content-Type` are
equal.

## Caches (Page Cache, Dynamic Page Cache)

Crate `rupal-page-cache`; wiring in `crates/rupal-http/src/page_cache.rs` (tower layer) and
`crates/rupal-http/src/page.rs` (dynamic page cache step). Each cache is on while its module
(`page_cache`, `dynamic_page_cache`) is enabled in `core.extension`.

| PHP | Rupal |
|---|---|
| `PageCache` middleware (priority 200), bin `page` | `page_cache_layer` between the kernel layer (trusted host) and the session layer |
| request policy: `CommandLineOrUnsafeMethod` (deny), `NoSessionOpen` (allow without the session cookie) | `policy::page_cache_request_policy()`; not ALLOW → pass and `X-Drupal-Cache: UNCACHEABLE (request policy)` for GET/HEAD |
| response policy: `KillSwitch`, `DenyNoCacheRoutes` (`no_cache` route option), `NoServerError` | `policy::page_cache_response_policy()` → `UNCACHEABLE (response policy)`; `KillSwitch` is a request extension |
| only `CacheableResponseInterface` responses | only HTML pages of the page pipeline (a `ResponseCacheability` extension); others (501, redirects, OPTIONS) → `UNCACHEABLE (no cacheability)` |
| cid `getSchemeAndHttpHost() . getRequestUri() . ':' . format` | `page_cache::cache_id()` (`http://127.0.0.1:8088/node/1:`) |
| expire: 4xx → request time + `cache_ttl_4xx` (3600), else `Expires` or permanent; tags of the response | `page_cache::expire_for()`; tags = bubbled page tags + `http_response`, `4xx-response` (4xx), `config:user.role.anonymous` (anonymous) |
| `X-Drupal-Cache: HIT` / `MISS` | same; a hit replays the stored headers (also `X-Drupal-Dynamic-Cache` of the stored response) |
| revalidation: `Last-Modified` + `If-Modified-Since` and `If-None-Match` both equal → 304 with `Content-Location`, `Expires`, `Cache-Control`, `Vary` only | `page_cache::revalidate()` |
| `FinishResponseSubscriber`: max_age > 0 and cacheable → `Cache-Control: max-age=N, public`, `Last-Modified` = request time, `ETag: "<request time>"`, `Vary: Cookie`; else `must-revalidate, no-cache, private`; `Expires: Sun, 19 Nov 1978 05:00:00 GMT` | `page_cache::finish_cache_headers()` |
| `DynamicPageCacheSubscriber` (request 27, response 7), bin `dynamic_page_cache`, keys `['response']`, contexts `route`, `request_format` | `DynamicPageCache` on `VariationCache`; the stored data is the `PreparedPage` of `PageSite::prepare_page()` (HTML with placeholders); a hit runs only `PageSite::finish_page()` (placeholders, attachments) |
| `shouldCacheResponse()`: max-age ≤ 0, contexts `session`/`user` (after optimizing), tags → `UNCACHEABLE (poor cacheability)`; request policy `CommandLineOrUnsafeMethod`; response policy + `DenyAdminRoutes` → `UNCACHEABLE (response policy)` | `dynamic::should_cache_response()`, `policy::dynamic_page_cache_response_policy()`; an unknown cache context is also `poor cacheability`; Rupal adds `url.path` to the stored contexts (its preprocess callbacks do not bubble every PHP context) |
| 403/404 (sub-request): `UNCACHEABLE (404, sub-request: HIT)` | `dynamic::sub_request_header()`; the `system.403`/`system.404` content is cached under the exception route |
| cache tags invalidation | `rupal_cache::invalidate_tags_now()`: `Config::save()`/`delete()` (`config:<name>`), content entity `save()` (`<type>_list`, `<type>_list:<bundle>`, `4xx-response`, `<type>:<id>` on update); PHP invalidations (shared `cachetags`) invalidate Rupal rows too; `rupal cr` empties all bins |

Rows are Rupal format (JSON, `serialized = 2`). PHP and Rupal never
read each other's rows; with a different host (Rupal on `127.0.0.1:8088`) the cids differ too.

Cache header parity in the harness: `rupal-parity capture` writes
`<stem>.headers` for each page with the first (warm-up) and the second request's
`X-Drupal-Cache`, `X-Drupal-Dynamic-Cache`, `Cache-Control`, `Expires`, `Content-Type`,
`Vary` (without nginx's `Accept-Encoding`) and the presence of `ETag`/`Last-Modified`;
`compare` fails on a difference (`--stat` prints the differing lines).
`scripts/parity-html.sh` and `scripts/parity-html-admin.sh` empty PHP's `page` and
`dynamic_page_cache` bins and Rupal's rows before the captures, so first requests are misses
on both sites. `rupal serve` with `RUPAL_DYNAMIC_CACHE_LOG=1` prints why a page is
`UNCACHEABLE (poor cacheability)` (max-age, contexts).

| Run (2026-12-02) | Anonymous (16 pages) | Admin full page (11 pages) |
|---|---|---|
| Before (breadcrumb stub, redirects, menu form) | 16 header files differ: 14 `rupal: failed block`, 2 redirects (`/user`, `/user/logout`) without cache headers | 3 differ: `/node/1`, `/user/1` (failed block), menu edit form (`poor cacheability` vs `response policy`) |
| After | No differences (HTML and headers) | No differences (HTML and headers) |

Header parity on 2026-12-02 (anonymous, `/does-not-exist`, `/admin`, `/node/1`, `/node/2`,
first and second request, after emptying both bins): `X-Drupal-Cache`,
`X-Drupal-Dynamic-Cache`, `Cache-Control`, `Expires` equal on all 8 requests with
`cache.page.max_age` 0 and with 300 (also `ETag`/`Last-Modified` present, same values with
the parity clock, `Vary: Cookie`). Differences are the web server's: nginx adds
`Vary: Accept-Encoding` and sends the ETag weak (`W/"1767225600"`), so a client that echoes
it gets 200 from PHP (`If-None-Match` ≠ `getEtag()`); with the strong ETag PHP answers 304
like Rupal. The HTML of a dynamic page cache hit equals the miss (form build IDs masked);
`scripts/parity-html.sh` (page cache hits on Rupal): No differences.

## Render cache

Every page request has one `RenderCache` (`PageContext::render_cache`, built in
`crates/rupal-http/src/page_cache.rs`): bin `render`, the request's cache context manager
(`rupal_page_cache::contexts`, PHP's context values), one cache tags checksum service shared
with the dynamic page cache bin. Elements with `#cache` keys (lazy blocks
`entity_view:block:<id>`, `entity_view:node:<nid>:<view mode>`, `entity_view:user:<uid>:compact`)
are read before they render and written after, with cache redirects (`VariationCache`).

| What | Value |
|---|---|
| Cache IDs | PHP's (keys + `[context]=value`, `normalizeCid()` over 255 bytes), stored as `rupal:<cid>` (`PrefixedBackend`): `cache_render` and `cache_dynamic_page_cache` are shared with PHP, and PHP fails on Rupal rows |
| Rows | JSON, `serialized = 2`; tags and checksums PHP's (invalidations work both ways) |
| Off switch | `RUPAL_RENDER_CACHE=0` on `rupal serve` |
| CID log | `RUPAL_RENDER_CACHE_LOG=1`: `rupal render cache set: <cid>` on stderr |
| Cleanup after live runs | `DELETE FROM cache_render WHERE cid LIKE 'rupal:%'` (also `serialized = 2` in all `cache_*` tables); never `cachetags` |

CID parity (cold, 2026-12-02; PHP rows after `\Drupal::cache('render')->deleteAll()` and one
request, Rupal rows after deleting its `rupal:` rows and one request; cid modulo `url.site`,
tags, contexts, max-age, expire, redirect contexts): anonymous `/node/1` 11/11 rows equal;
admin `/node/1` 7/7, `/admin/content` 7/7 (with the Views route parameters `view_id`,
`display_id` in the `route` hash), `/user/1` 4/4 of Rupal's rows equal, and PHP has 5 more
rows of the navigation module (not ported at that time; ported since). A second request writes no render cache row.
Golden: `crates/rupal-page/tests/fixtures/render_cache_node1_*.json`. Check: `reference/render-cache-dump.php` (PHP rows; `RCACHE_RUPAL=1`: Rupal's rows) and
`scripts/render-cache-cids.py` with the stderr of `rupal serve` run with
`RUPAL_RENDER_CACHE_LOG=1`.

`session.exists` is the presence of the session cookie (PHP `hasSession()`), not of a session
row: a page for a request with a cookie that names no session carries big_pipe's `<noscript>`
and must not be served to a request without the cookie.

## BigPipe

Requests with the session cookie (module `big_pipe` enabled) go through the placeholder strategy
chain in `PageSite::finish_page()` (`rupal_page::big_pipe`):

| PHP | Rupal |
|---|---|
| `CachedStrategy` (render cache hit → render now) | `big_pipe::cached_strategy()` on the request's render cache: hits replace the placeholder's render array, the rest goes to BigPipe; cold state = empty `cache_render` (PHP's rows and Rupal's `rupal:` rows) |
| `BigPipeStrategy` (JS, no-JS, attribute-safe placeholders) | `rupal_render::placeholder::BigPipeStrategy` |
| `BigPipe::sendNoJsPlaceholders()` | rendered into the page before the attachments are processed (their assets join the page's) |
| `BigPipeResponse` headers | `Surrogate-Control: no-store, content="BigPipe/1.0"`, `X-Accel-Buffering: no` |
| `BigPipe::sendPlaceholders()` (fibers, page order) | rupal-http task in the request's scopes (request context, `DatabaseScope::enter()`, entity memory cache), page order, channel to the body stream |
| `AjaxResponseAttachmentsProcessor` | `rupal_page::ajax::AjaxAssets` with the page's libraries as `ajax_page_state`: `settings` (library settings, `ajaxPageState.theme`, attached settings, system/user alters, no `path`), `add_css`, `add_js` (aggregated like the page) for libraries not loaded yet |
| `BigPipeHooks::pageAttachments()` | `modules/big_pipe` |
| block `#cache` of `BlockViewBuilder::viewMultiple()` | `modules/block` (`block_cache()`): the BigPipe IDs and tokens equal PHP's |

Parity (admin, `<main>`, BigPipe parts, headers). Scripts used: a capture
that logs in, keeps the raw streamed body and chunk count, with and without the
`big_pipe_nojs` cookie, and for the cold state deletes the `entity_view:block:default_admin_%`
rows of `cache_render` on the PHP site before each page (cache rows only).

## Gaps (what blocks the next pages)

- Controllers: each route needs a `Controller` plugin of a module crate (system, user, node,
  block, menu_ui, menu_link_content, field_ui, views, image, jsonapi have them); the others
  answer 501.
- Forms: form pages and the login block are real (rupal-form, modules/user); the page
  prints the messages of the session flash bag (`render_messages()`, [menu.md](menu.md)).
- Caches: page cache, dynamic page cache and render cache: see Caches and "Render cache"
  below. Route access result cacheability is not
  added to the response (PHP `RouteAccessResponseSubscriber`).
- AJAX: `_wrapper_format=drupal_ajax`, `drupal_dialog`, `drupal_modal` render the main
  content with `AjaxRenderer`/`DialogRenderer`/`ModalRenderer` (`PageSite::main_content_ajax()`,
  then `PageSite::ajax_body()`: `AjaxResponseAttachmentsProcessor` with the request's
  `ajax_page_state[libraries]`, headers `application/json`, `X-Drupal-Ajax-Token: 1`); the
  off-canvas renderers and htmx answer 501; `AjaxRenderer` prints no status messages.
- Block plugins of other modules (views, menu, branding) and other visibility conditions: 501.
- The local tasks
  block is hidden when the navigation top bar shows the tabs as page actions
  (`rupal_page::entity_route`).

## Full-page parity of logged-in pages

A page is equal only when the whole document is equal. Run
`RUPAL_URL=http://127.0.0.1:<port> scripts/parity-html-admin.sh [out]`: it logs in through the
login form on both sides, prints the differing normalized lines per page of
`parity/scenarios-html-admin-full` (`rupal-parity compare --stat`) and checks the asset tags and
aggregate bodies byte for byte (`scripts/parity-assets.py --login`). Full diffs:
`rupal-parity compare <out>/php <out>/rupal`.

Outside `<main>` of a logged-in admin page:

- `hook_page_top()` (`rupal_page::hooks::PageTop`, `HtmlRenderer::buildPageTopAndBottom()`):
  the navigation module adds the sidebar and the top bar as lazy builder placeholders
  (`modules/navigation`).
- `<body>`: `edit-form` when `rupal_page::themes::is_content_form()` (default_admin
  `Helper::isContentForm()`: a content entity `_entity_form` or one of its content form routes);
  `page-node-type-<bundle>` needs the upcast `node` parameter (`MainContent::parameters`; the
  node edit and delete forms set it).
- `drupalSettings`: `ajaxPageState.libraries` is compressed after the alter hooks;
  `currentPathIsAdmin` follows `NodeAdminRouteSubscriber`; `permissionsHash` is PHP's;
  `contextual` comes from the contextual library (`modules/contextual`).
- Libraries: modules' `hook_library_info_alter()` that change libraries of these pages are in
  `rupal_page::asset_hooks` (ckeditor5: `core/drupal.dialog`).
