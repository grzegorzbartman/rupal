# Routing: route model, compiler, provider and matcher

Crate: `rupal-routing`. PHP source: `core/lib/Drupal/Core/Routing/` (Drupal 12.0.0-rc1:
`YamlRouteDiscovery`, `RouteCompiler`, `RouteProvider`, `MatcherDumper`, `Router`,
`MethodFilter`, `ContentTypeHeaderMatcher`, `RequestFormatRouteFilter`) and Symfony Routing 8.2
(`Route`, `RouteCompiler`, `UrlMatcher`) from `vendor/symfony/routing` of the reference site.

## API

```rust
use rupal_routing::{parse_routing_yml, apply_default_methods, RouteCollection, RouteProvider, Router, MatchRequest};

let file = parse_routing_yml(bytes)?;            // routes, aliases, route_callbacks of one file
let mut routes = RouteCollection::new();
routes.add_collection(file.routes);              // RouteCollection::addCollection()
apply_default_methods(&mut routes);              // RouteMethodSubscriber (ALTER, priority 5000)
let provider = RouteProvider::build(&routes, &file.aliases)?;   // MatcherDumper::dump()
let router = Router::new(provider);              // router.no_access_checks without enhancers
let m = router.match_request(&MatchRequest::get("/node/1/edit"))?;
assert_eq!(m.route_name.as_str(), "entity.node.edit_form");
// m.attributes: defaults + raw parameters + _route; m.raw_parameters: the path variables
```

## URL generation (`Url`, `UrlGenerator`)

```rust
use rupal_routing::{Url, UrlGenerator, UrlContext, RouterPathValidator, default_filter_protocols};

let generator = UrlGenerator::new(router.provider(), UrlContext::root("https", "example.com"));
let url = Url::from_route("entity.node.canonical", params, options);   // Url::fromRoute()
let g = generator.to_string(&url)?;          // Url::toString(TRUE): g.url, g.cache_contexts
let validator = RouterPathValidator::new(&router, default_filter_protocols());
let url = Url::from_uri("internal:/node/1?x=1#top", options, &validator, &default_filter_protocols())?;
generator.path_from_route("entity.node.canonical", &params)?;          // Url::getInternalPath()
```

Ported: `UrlGenerator::generateFromRoute()` (`doGenerate()`: tokens from the end, optional trailing
parameters with defaults, requirement check, extra parameters to the query, `_no_path` routes
`<none>`/`<nolink>`/`<button>`, `default_url_options`, `path_processing`, `//` collapse,
`rawurlencode()` with `/` kept, `.`/`..` segments encoded, `prefix`, query (`UrlHelper::buildQuery()`),
trimmed fragment, `base_url` + `https`, absolute URLs with scheme, port and route `schemes`, cache
context `url.site`), the outbound route processors `RouteProcessorCurrent` (`<current>`, context
`route`) and `RouteProcessorCsrf` (the HTML-request placeholder `Crypt::hashBase64(<route path>)`
in the `token` query parameter, recorded in `GeneratedUrl::csrf_placeholders`),
`UnroutedUrlAssembler` (`base:` with the script path of the request, external URLs with query/fragment
merge and `https`), and `Url::fromUri()` for `internal:` (through `PathValidator`:
`RouterPathValidator` matches the path with the router), `base:`, `entity:` (route
`entity.<type>.canonical`), `route:` and external URIs. Outbound path processors
(`path_processor_manager`: path aliases, language prefixes) run on `&mut` options and the
`GeneratedUrl` (PHP `&$options`, `BubbleableMetadata`): the request's processors travel in
`UrlContext::outbound` (`OutboundProcessors`, the language module's `LanguageOutbound`;
page code: `PageLanguage::url_context(host)`), then the generator's own
(`UrlGenerator::add_processor`). A processor may set `prefix`, `base_url`, `absolute` and `query`.
Errors are the PHP exception classes (`UrlError::php_class()`).

Golden: `tests/fixtures/url/url.json` (`tests/fixtures/url/generate.sh`): 547 cases, every route of the
router table with sample parameters and six option sets, 42 edge cases of `fromRoute()` in two request
contexts (site root and `/sub/index.php` on port 8443), 54 URIs in both contexts: 547/547 identical
(URL string and cache contexts, or exception class). The reference site has no path aliases.
`internal:` paths to missing entities are routed in Rust (no parameter conversion) where PHP falls back
to `base:`: the URL string is the same.

## Route model

`Route` keeps the PHP data exactly (path, `defaults` and `options` as `PhpArray`, requirements
as ordered `(String, String)`, methods, schemes, host, condition), so it compares with PHP
byte for byte. `Route::new` applies the PHP constructor rules:

- inline placeholders `{page<\d+>?1}`, `{x?}`, `{id:arg.prop}` → requirement, default, `_route_mapping`;
- the path gets one leading slash (`'/'.ltrim(trim($path), '/')`);
- requirements lose a leading `^`/`\A` and a trailing `$`/`\z`; an empty one is an error;
- methods are upper case, schemes lower case; options start with `compiler_class`.

Typed accessors for the Drupal keys: `handler()` (`_controller`, `_form`, `_entity_form`,
`_entity_view`, `_entity_list`), `title()`, `title_callback()`, `permission()`, `access()`,
`entity_access()`, `custom_access()`, `formats()` (`_format`), `content_type_formats()`,
`parameter_requirements()`, `methods()`, `is_admin_route()`, `no_cache()`, `auth()` (`_auth`),
`parameters()` (type, converter). `RouteName` is the newtype for route names.

`parse_routing_yml` follows `YamlRouteDiscovery::collectRoutes()`: `alias:` entries become
`RouteAlias` (with `deprecated`), other entries become routes (`$route_info + resetGlobals()`;
a missing `path` or a non-map `defaults` is an error, as the PHP `TypeError`). `route_callbacks:`
are recorded in `RoutingFile::route_callbacks`: they are PHP callables that return routes at
router rebuild and need a Rust port each (see gaps).

## Algorithm

1. **Compile** (`compile()`): Symfony `RouteCompiler::compilePattern()` makes tokens (text and
   variables, separator chars `/,;.:-_~+*=@|`, default requirement `[^/]++` or `[^/<next sep>]++`,
   capturing groups in requirements made non-capturing, trailing variables with a default made
   optional). Drupal adds: `fit` (a bit per path part, 1 = static, after
   `getPathWithoutDefaults()` removed `/{key}` for every default key), `pattern_outline` (`%` for
   each placeholder, lower case) and `num_parts` (parts of the full path). `CompiledRoute::regex`
   is the PHP PCRE source; the Rust matcher is built from the same tokens with Rust escaping.
2. **Dump** (`RouteProvider::build()`): index by outline; menu masks = all fits, highest first.
   Drupal keeps old masks in state (`routing.menu_masks.router`); `set_masks()` sets them.
3. **Candidates** (`routes_by_path()`): lower-case the path, split on runs of `/`, make the
   candidate outlines (`getCandidateOutlines()`: all masks `2^n-1..1` for up to 3 parts, else
   the state masks), take the routes with such an outline and `num_parts >= parts`, sort by fit
   (high first), then name (`strcmp`).
4. **Match** (`Router::match_request()`): path info → `rtrim('/')` (not for `/`) → inbound path
   processors (only `PathProcessorDecode` = `urldecode()` so far) → candidates (none:
   `CacheableResourceNotFoundException`) → `MethodFilter` (HEAD is allowed where GET is; none
   left: `MethodNotAllowedException` with the methods) → `ContentTypeHeaderMatcher` (not for safe
   methods and DELETE; routes without `_content_type_format` move to the end) →
   `RequestFormatRouteFilter` (default format = the only format of the candidates, else `html`;
   routes with a matching `_format` first) → fit order (stable) → regex pass on
   `rawurldecode(current path)` case-sensitive, then case-insensitive; a method mismatch here
   adds to the allowed methods. Attributes = defaults, then each named capture, then `_route`.

PHP details that the port keeps (each one changed a fixture result when broken):

- The path is decoded twice: `urldecode()` (processor) for the lookup, then `rawurldecode()`
  for the regex (`/block/add/%2541` gives `block_content_type` = `A`; `/node/add/a+b` gives `a b`).
- `getCandidateOutlines()` decrements the length only once per mask, so a mask list that skips a
  length makes outlines with leading `%`. Fixtures use the state masks of the site.
- Matching is case-insensitive in the second pass (`/NODE/1` → `entity.node.canonical`),
  captures keep the case of the request.
- A path that is not UTF-8 after decoding matches no route (PCRE `/u` fails), but candidates are
  still found (`mb_strtolower()` makes `?` of invalid bytes), so the error is
  `ResourceNotFoundException` (or `MethodNotAllowedException` from the filter) when
  candidates exist.
- Requirements are PCRE: `system.files` uses a lookahead `(?!(module|theme)).*`, so the Rust
  matcher is `fancy-regex` (maintained, not on the RustSec list). The possessive `[^/]++` of the
  compiler is `[^/]+` in Rust (same matches: the next char cannot be in the class).
- `preg_quote()` output is not valid Rust regex syntax (`\<` is a word boundary in regex-syntax
  0.8): build the Rust regex from the tokens, not from the PHP regex string.

## Golden fixtures and counts

Reference site: standard profile, MySQL, 36 enabled extensions (Drupal 12.0.0-rc1).
`crates/rupal-routing/tests/fixtures/generate.sh` (as root; copies `generate.php` to the DDEV
project, runs `drush php:script`).

| Test | What is compared | Pass |
|---|---|---|
| `compiled_routes_match_php` | all routes of `getAllRoutes()`: model round trip, fit, pattern outline, num parts, PCRE regex, variables | 355/355 |
| `yaml_routes_match_php_discovery` | Rust parse of the 24 `*.routing.yml` files = PHP `router.builder.yaml` discovery before alter (path, defaults, requirements, options, methods, ...); aliases; route_callbacks | 156/156 routes, 4/4 aliases, 3 callbacks |
| `router_table_sources` | each router-table route by source; YAML routes after `RouteMethodSubscriber` vs the table (options `utf8`, `_access_checks`, `_admin_route`, `parameters` ignored) | 104/156 identical (52 altered or removed, see below) |
| `match_parity_with_the_php_router_table` | 1095 requests (every route with sample values, wrong values, optional parts left out, other methods, HEAD, formats, near misses, trailing and double slashes, upper case, encodings, query strings) on the PHP route table | 1095/1095 |
| `random_requests_match_php` | 2948 seeded random requests (`random 3000 7`) on the PHP route table | 2948/2948 |
| `match_parity_with_static_yaml_routes` | Rust router built only from the YAML files: requests whose candidates are all unchanged static routes / whose PHP result is an unchanged static route | 281/281, 271/271 |

Results are compared as PHP values: route name, all attributes (defaults, raw parameters,
`_route`), or the exception class (and the allowed methods). PHP results come from a `Router`
built per request with the filters of `router.no_access_checks` and no route enhancers
(parameter conversion would load entities and throw `ParamNotConvertedException` for 423 of
the 1095 sample paths). 17 of 1095 (142 of 2948) requests need PHP inbound path processors
that are not ported (front page `/` → `/admin/welcome` here, `/system/files/…`, image styles):
the test feeds the path that PHP processed.

## Router table of the reference site (355 routes, 46 aliases)

The "Status" column below is the status of rupal-routing when the matcher was ported. Since
then rupal-http builds a route table from more sources ([http.md](http.md), "Routes"): the
`#[Route]` attribute routes and many entity and dynamic routes as generated YAML files, and
Views and JSON:API routes through the `RoutesAlter` hook of rupal-page. Parameter conversion,
the `_form`/`_entity_*` controller lookup (`route_controller_id()`) and the core access checks
run in rupal-http. The `router` table and a route rebuild at runtime are still not ported.

| Source | Routes | Status |
|---|---|---|
| `*.routing.yml` (static) | 155 (156 in files; `dblog.search` removed by views) | parsed; 104 identical in the table |
| PHP `#[Route]` attributes on controllers and forms (Drupal 12) | 65 (+42 aliases) | dynamic, not yet: needs a Rust route registration in module crates |
| Entity route providers (`DefaultHtmlRouteProvider`, `AdminHtmlRouteProvider`, `NodeRouteProvider`, …) | 47 | dynamic, not yet |
| field_ui `RouteSubscriber` (per fieldable entity type) | 48 | dynamic, not yet |
| layout_builder `LayoutBuilderRoutes` (section storages) | 29 | dynamic, not yet |
| Views (`view.<id>.<display>`, `PathPluginBase`) | 8 own routes + 5 overrides of other routes | dynamic, not yet |
| `route_callbacks:` | 3: `image.style_public` (`ImageStyleRoutes::routes`), `system.css_asset`, `system.js_asset` (`AssetRoutes::routes`); `MenuLinksetRoutes::routes` returns none here | dynamic, not yet |

The 52 YAML routes that differ in the table, by alter step:

| Alter step | Routes | Change |
|---|---|---|
| `EntityConverter` via `ParamConverterManager::setRouteParameterConverters()` | 44 | requirement `[\x20-\x7E]+` for config entity parameters (changes matching: allows `/`) |
| Views `PathPluginBase::alterRoutes()` | 3 | `dblog.overview`, `entity.taxonomy_term.canonical`, `entity.user.collection` served by a view |
| system `SystemAdminMenuBlockAccessCheck` subscriber | 2 | requirement `_access_admin_menu_block_page` |
| big_pipe `NoBigPipeRouteAlterSubscriber` | 2 | option `_no_big_pipe` |
| views (dblog integration) | 1 | `dblog.search` removed |
| `RouteMethodSubscriber` | all without methods | `GET`, `POST` (ported: `apply_default_methods`) |

Options added for all routes: `utf8` (compiler), `_access_checks` (access manager),
`_admin_route` (`AdminRouteSubscriber`, paths under `/admin` and `_admin_route` routes),
`parameters` (parameter converters, `EntityResolverManager`).

## Not ported yet (next steps)

Items 2 to 5 are partly done in rupal-http and rupal-page (see the note above the router
table). The list keeps the full scope of each item.

1. **Route build** (`RouteBuilder::rebuild()`): STATIC (YAML + attributes), DYNAMIC and ALTER
   events as typed Rust route subscribers in module crates (hooks/services of `rupal-hook`,
   `rupal-service`), `hook_route_alter`-like ordering by priority, then `MatcherDumper::dump()`
   into the `router` table (same columns: `name`, `path`, `pattern_outline`, `fit`, `route`
   serialized, `number_parts`, `alias`) and state masks. Rebuild on module install.
2. **Dynamic routes**: entity route providers, field_ui, layout_builder, Views, the three
   route callbacks, and the 65 PHP-attribute routes (as Rust attributes on controllers).
3. **Parameter converters** (`paramconverter_manager`, entity/config entity/tempstore/menu
   link converters) and the requirements they add; `EntityResolverManager` (`parameters` from
   controller signatures).
4. **Route enhancers**: param conversion (`_raw_variables`), `_form`/`_entity_form`/
   `_entity_view`/`_entity_list` → `_controller`, entity bundle and revision enhancers.
5. **Access checks** (`_access_checks`): `_permission`, `_access`, `_entity_access`,
   `_entity_create_access`, `_custom_access`, `_csrf_token`, `_format`, ... (`AccessManager`).
6. **Inbound path processors**: front page, path alias, system files, image styles; the path alias
   outbound processor (URL generation itself is ported, see above).
7. Route `condition` expressions (none in core; a route with a condition never matches now),
   host patterns (not used by core), the route lookup cache (`cache.data`, `route:` keys),
   and the MySQL collation of `pattern_outline` (case- and accent-insensitive `IN`; Rust
   compares lower-case strings exactly).
