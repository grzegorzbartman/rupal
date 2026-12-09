# HTTP layer and `rupal serve`

Crate: `rupal-http` (axum 0.8 + tower). Binary: `rupal serve` (`rupal-cli`).
Drupal source: `core/lib/Drupal/Core/{DrupalKernel.php,StackMiddleware,EventSubscriber,Routing,Access}`,
`core/modules/user/src/{Access,EventSubscriber/AccessDeniedSubscriber.php,UserAccessControlHandler.php}`,
Symfony 8.2 `HttpFoundation\Request` (host rules), the reference site's nginx config
(`~/rupal-ref/.ddev/nginx_full/nginx-site.conf`, nginx 1.26).

## Run

```sh
port=$(su - dev -c "cd ~/rupal-ref && ddev describe -j" | python3 -c 'import json,sys; print(json.load(sys.stdin)["raw"]["dbinfo"]["published_port"])')
RUPAL_DATABASE_URL=mysql://db:db@127.0.0.1:$port/db target/debug/rupal \
  --settings /home/dev/rupal-ref/web/sites/default/settings.php \
  serve --site-root /home/dev/rupal-ref/web --listen 127.0.0.1:8088 [--debug-login]
```

`--site-root` (or `RUPAL_SITE_ROOT`) is the folder of the site's files (`sites/default/files`):
Rupal serves its public files and the site's own `favicon.ico` and `robots.txt`. A site on a
Drupal theme (the reference site above) needs the build with the legacy Drupal-theme path,
`cargo build -p rupal-cli --features drupal-themes`: there `--site-root` (alias
`--docroot`, env `RUPAL_DOCROOT`) is the PHP site's web root and Rupal serves every static file
of it, as nginx does. `--debug-login` enables
`GET /_rupal/debug/login?name=<user>` and `GET /_rupal/debug/logout` (a real Rupal session:
`finalize_login()` writes the `sessions` row, logout deletes it). With the user module linked,
the real login form works too (`POST /user/login`, logout through `/user/logout/confirm`;
docs/guides/modules/user.md); use the flag only for tests and parity runs, never on a public
server.
`rupal serve` refuses a site with an enabled module that is neither compiled into the binary
nor a core module or profile of the docroot (`core/modules/<name>`, `core/profiles/<name>`):
the hooks of such a module, access hooks included, would be ignored (security review S-02,
`docs/security/review-2026-12.md`). Without `--docroot` every module that is not compiled in
is refused.
`--template-threads N` (or `RUPAL_TEMPLATE_THREADS`) limits the templates that render at once
(one thread per top-level render; default 8 per CPU, at least 16; 0 = no limit; guide `theme.md`).

## Pipeline (Drupal order)

```rust
let site = Arc::new(HttpSite::boot(settings, Arc::new(conn), SiteOptions { docroot, ..Default::default() }).await?);
site.serve(tokio::net::TcpListener::bind("127.0.0.1:8088").await?).await?;
// tests: let app: axum::Router = site.router(); app.oneshot(request).await
```

| # | Rupal (tower layer or step) | Drupal / Symfony | Result |
|---|---|---|---|
| 1 | `web_server_layer` ([`static_files`]) | nginx `location` rules (Apache: `.htaccess`) | file, 301, 403/404 server page, 501 for PHP scripts, or Drupal |
| 2 | `drupal_kernel_layer` | `DrupalKernel::handle()` → `initializeSettings()` → `setupTrustedHosts()`; boot | 400 `text/plain` "The provided host name is not valid for this server."; else one `RegistrySnapshot` + request time in `RequestContext` (task-local) |
| 2b | `page_cache_layer` (`src/page_cache.rs`) | `http_middleware.page_cache` (priority 200) | stored anonymous response (`X-Drupal-Cache`), see page.md "Caches" |
| 3 | `session_layer` | `http_middleware.session` (`Session` middleware: `start()` … `save()`) | lazy session from the cookie; `Set-Cookie` after the kernel |
| 4 | kernel step | `RedirectLeadingSlashesSubscriber` (request, 1000) | 302 to the path with merged slashes |
| 5 | kernel step | path processors `PathProcessorDecode` (1000), `PathProcessorFront` (200) | `/` → `system.site:page.front` (empty: 404) |
| 6 | kernel step | `OptionsRequestSubscriber` (request, 1000) | `OPTIONS`: 200 + `Allow` = methods of all candidate routes |
| 7 | kernel step | `AuthenticationSubscriber` (300), cookie provider | `user_from_session()`: uid + roles (`users_field_data`, `user__roles`), else anonymous |
| 8 | kernel step | `RouterListener` (32) → `AccessAwareRouter` → `Router::matchRequest()` | 404 (no route), 405 + `Allow`, 415, 406 |
| 9 | kernel step | route enhancers: `ParamConversionEnhancer` (entity converters) | missing entity → 404 |
| 10 | kernel step | `AccessManager::checkRequest()` (`andIf` of all checks) | 403, or 501 for unported checks |
| 11 | kernel step | controller | `rupal_page::Controller` plugin of `_controller`/`_form`/`_entity_view` (`route_controller_id()`), called with the request (`GET`/`POST`; form-urlencoded and `multipart/form-data` bodies with PHP's `post_max_size`, `upload_max_filesize`, `max_file_uploads` from `Settings::upload_limits`; uploads in `ControllerRequest::files`) → full HTML page, a redirect (Symfony `RedirectResponse` body) or another response (docs/guides/page.md); none → 501 `X-Rupal-Not-Implemented: <route>` |
| 12 | kernel step | `kernel.exception`: user `AccessDeniedSubscriber` (75), `CsrfExceptionSubscriber` (0), `DefaultExceptionHtmlSubscriber` | 302 redirects for user routes, 302 to the `_csrf_confirm_form_route` (relative URL, as PHP) for a missing CSRF token; HTML 403/404 pages rendered from `system.403`/`system.404` (page.md) |

Not ported layers: `http_middleware.negotiation` (only `?_format=` is read), reverse proxy,
kernel pre-handle, `content_length`. The page cache, the dynamic page cache and the
finish-response headers of HTML pages are ported. BigPipe streaming is
ported (`src/page.rs`). `ajax_page_state` is read by the AJAX renderers of rupal-page.

## Routes (first version)

`RouteTable::build(enabled, extra)` for every module in `core.extension` that is declared in
`rupal-extension` (core and registered extensions; no routing file is
read):

1. the routes of the module's routing file (`RouteSource::Static`, `src/defs/<m>.rs`);
2. its PHP `#[Route]` routes (`RouteSource::Attribute`, 65 in core: `system.admin`,
   `user.login`, ...);
3. entity routes and other dynamic routes that the page set needs (`RouteSource::Dynamic`: node,
   user, block_content, path_alias, taxonomy, navigation, the image style route, field_ui,
   media, layout_builder, workflows, content_moderation, workspaces_ui);
4. `extra`, routing YAML of the caller (tests);
5. the `RoutesAlter` hook of the module crates (`RouteTable::build_with()`): Views routes and
   overrides (`modules/views/src/routes.rs`), JSON:API routes (`modules/jsonapi/src/routes.rs`);
6. `RouteMethodSubscriber` (`GET`, `POST`) and `ModuleRouteSubscriber` (`_module_dependencies`).

The table is rebuilt in a running `rupal serve` (`LiveSite`): on a new
`core.extension`, and at the end of a request whose config saves need it (revision 1: the
`RouterRebuildConfig` registrations of the module crates, recorded by `rupal_config::ConfigChanges`;
then the router rebuild cache tags and the menu links, like PHP's `RoutingEvents::FINISHED`).

Parts 2 and 3 were generated once from PHP's router dumps
(`crates/rupal-routing/tests/fixtures/routes*.json`) by the former `routes/generate.py`; they
are Rust declarations now, and `crates/rupal-extension/tests/oracle.rs` compares them with the
dumps (192/192 equal; the 7 workspace routes have no committed dump).

## Access checks

| Requirement | Port | Notes |
|---|---|---|
| `_access` | `DefaultAccessCheck` | `TRUE` allowed, `FALSE` forbidden |
| `_permission` | `PermissionAccessCheck` | `a,b` all, `a+b` one; permissions from `rupal_access::AccessPolicyProcessor` (`user.role.<rid>` config, `is_admin`; uid 1 has all with `security.enable_super_user`, default TRUE) |
| `_role` | `RoleAccessCheck` | `a,b` all, `a+b` one |
| `_user_is_logged_in` | `LoginStatusCheck` | `FILTER_VALIDATE_BOOLEAN` |
| `_csrf_token` | `CsrfAccessCheck` | `?token=` against `ltrim(route path)` with raw parameters; `rupal-keyvalue` `CsrfTokenGenerator` |
| `_access_user_register` | `RegisterAccessCheck` | anonymous and `user.settings:register` is not `admin_only` |
| `_entity_access: user.*` | `UserAccessControlHandler` | `rupal_entity::access::user_access()`; view/update/delete; workspaces' `hook_entity_access()` is neutral for users |
| any other `_…` key | — | 501 `access: <keys>`, unless a ported check already denies (then 403, as `andIf()` cannot become allowed) |

Requirement keys that are not access checks: path variables, `_format`,
`_content_type_format`, `_module_dependencies`. A route without access checks is denied.

Parameter conversion: a parameter with `type: entity:<t>` in the route's `parameters`
option, or (simplified `EntityResolverManager`) a path variable named like a known entity
type, must exist: content entities by ID in the base table (`node.nid`, `users.uid`, ...),
config entities by config name (`node.type.<id>`, ...). Other converters: 501 `param: <type>`.

## Web server rules (nginx of the reference site)

The URI is decoded and normalized like nginx `$uri` (`%XX`, `//`, `.`, `..`; `..` above the
root: 400). Then, in nginx order: `/favicon.ico` (file or 404); `/system/files/` → Drupal;
`/sites/*/files/*.php` → 403; `/sites/*/files/styles/` → file or Drupal; code and config
files (`.yml`, `.twig`, `.module`, `.inc`, `.install`, `.theme`, `.sql`, `composer.json`,
`web.config`, ...) → 403; dot files except `/.well-known/` → 403; backups and logs → 403;
`*.php`: missing → 404, `/index.php[/path]` → Drupal with that path, others (`update.php`,
`core/install.php`, `sites/default/settings.php`) → 501 `php`; images, fonts, media, JS,
CSS → file or Drupal (404 page); everything else → file, directory (no slash: 301 to
`uri/`; index file or 403), or Drupal. Files below `file_public_path` are resolved with the
`public://` stream wrapper (rupal-file containment checks). Content types are nginx's
`mime.types` (`.js` → `text/javascript`, unknown → `application/octet-stream`). Static files
answer `GET`/`HEAD`; other methods get 405 (no `Allow`, like nginx).

## Status parity v1

```sh
scripts/parity-status.sh /tmp/rupal-parity-status   # with rupal serve --debug-login on :8088
```

`rupal-parity capture --status-only` records status, `Allow`, `Location` and the
`X-Rupal-Not-Implemented` marker for each request of `parity/scenarios` (the HTML page set)
and `parity/scenarios-status` (HTTP layer requests: static files, deny rules, methods,
`OPTIONS`, `HEAD`, entity routes). `compare --status-only` puts each request in one
class: equal (status and `Allow`), 501 (Rupal's marker), or different. Admin scenarios log
in on PHP with the login form and log out with the logout confirm form; on Rupal with the
debug endpoints. The `sessions` row count of the reference site is the same before and after.

Result on 2026-12-02 (standard profile, MySQL, 92 requests): **56 equal, 35 "501 not
implemented", 1 different**. With the user module and Rupal logging in through the real
login form (`capture --status-only --login form`): **65 equal, 26 "501", 1 different**.

- The one difference: `GET /user//login`: PHP 200, Rupal 302 to `/user/login`. The DDEV
  router (Traefik v3, `sanitizePath`) merges the slashes before nginx sees the request;
  PHP behind nginx alone answers 302 like Rupal (`RedirectLeadingSlashesSubscriber`;
  checked on the web container port).
- The 501s: controllers (HTML pages: `system.admin`, `user.reset.form`, …; also
  `/user/login?_format=json`, where PHP answers 406 from `MainContentViewSubscriber`),
  access checks `_entity_access` (node), `_entity_create_access`,
  `_entity_create_any_access`, `_custom_access`, and the PHP scripts `update.php` (PHP 403)
  and `core/install.php` (PHP 200).

## Tests

- `cargo test -p rupal-http`: unit tests (host rules, nginx URI normalization and content
  types, access check combinations, generated route files) and `tests/oneshot.rs` (axum
  `oneshot` on SQLite: host check, 404/405/403/501, OPTIONS, front page, parameter
  conversion, CSRF, user redirects, static file rules, session cookie round trip, user
  entity access).
- `tests/live.rs` with `RUPAL_TEST_MYSQL_URL` (and `RUPAL_TEST_DOCROOT`): the pipeline on
  the reference database, including a debug login whose session row is deleted again.

## Gaps

- Controllers: a route without a `Controller` or `ApiController` plugin is 501 (the module
  crates register about 60 controllers; [contrib-porting.md](contrib-porting.md) section 8).
  Without a docroot (or with a theme that has no recorded registry data) the 403/404 pages are
  the old minimal HTML (`HttpSite::page_error()`).
- Route build: entity route providers of types other than the generated files, layout_builder
  (the asset routes are served by `src/assets.rs`), the alter subscribers other than Views (44 config entity
  requirements, admin route option), the 42 attribute class aliases, the `router` table, route
  rebuild without a restart.
- Inbound path processing: path aliases (`path_alias`), `/system/files`, image styles;
  front page query strings are not merged into the request query.
- Access: entity access for other entity types, `_custom_access`, `_entity_create_access`,
  `_format`-dependent checks, access policies other than roles and super user, access
  result cacheability; permission lookups read config on each request (no cache).
- HTTP: reverse proxy and trusted proxies (client IP is the TCP peer), HTTPS detection
  (`secure` cookies), base paths other than `/`, `X-Forwarded-*`, request size limits,
  `Content-Length`/`ETag`/`Last-Modified`/`Expires` of static files, `If-Modified-Since`,
  range requests, nginx error page text (says `rupal`).
- Exceptions: 401 (no basic auth), `CustomPageExceptionHtmlSubscriber` (`system.site:page.403/404`),
  JSON error responses for `_format=json`, exception logging (dblog).
