# Render API: render arrays, renderer, render cache, placeholders

Crate: `rupal-render` (with `rupal-cache` for cache contexts and the variation cache).
PHP source: `core/lib/Drupal/Core/Render/` of Drupal 12.0.0-rc1 (`Renderer`, `RenderContext`,
`BubbleableMetadata`, `Element`, `ElementInfoManager`, `PlaceholderGenerator`, `RenderCache`,
`PlaceholderingRenderCache`, `Element/{HtmlTag,Container,Link,StatusMessages,Page,Html,InlineTemplate}`),
`Cache/Context/CacheContextsManager`, `Cache/VariationCache`,
`core/modules/big_pipe/src/Render/Placeholder/BigPipeStrategy`.


## API

```rust
use rupal_render::*;
use std::sync::Arc;

let mut callbacks = CallbackRegistry::with_core();          // core element callbacks
callbacks.pre_render("my_module\\Foo::preRender", |mut el, _renderer| { /* ... */ Ok(el) });
callbacks.post_render("my_module\\Foo::postRender", |children, _el| Ok(children));
callbacks.lazy_builder_sync("my_module\\Foo::build", |args| Ok(Element::markup("x")));

let renderer = Renderer::builder()
    .callbacks(callbacks)
    .contexts(Arc::new(contexts))          // rupal_cache::CacheContextsManager
    .theme(Arc::new(my_theme))             // impl ThemeManager (#theme, #theme_wrappers)
    .render_cache(RenderCache::new(backend, contexts, time))   // optional
    .config(RendererConfig::default())     // renderer.config defaults of core.services.yml
    .build();

let mut el = Element::from_php(&php_array)?;     // or build with set_prop()/set_child()
let html = renderer.render_in_isolation(&mut el).await?;    // renderInIsolation()
let html = renderer.render_root(&mut el).await?;            // renderRoot()
let mut ctx = RenderContext::new();
let html = renderer.render(&mut el, &mut ctx).await?;       // render(): placeholders stay
// Bubbled metadata is on the element: el.cache (contexts/tags/max-age), el.attached.

let (skeleton, placeholders) = bigpipe::prepare_page(Arc::new(renderer), el).await?;
let body = bigpipe::body(format!("{head}{skeleton}"), placeholders, "</body></html>".into());
```

## Model

- `Element` = one render array. Known properties are typed fields (`type_`, `theme`,
  `markup`, `plain_text`, `prefix`, `suffix`, `weight`, `access`, `printed`, `cache`,
  `attached`, `pre_render`, `post_render`, `theme_wrappers`, `lazy_builder`,
  `create_placeholder`, `attributes`, `sorted`, `children_markup` = `#children`).
  Other `#` properties are in `props` (a `PhpArray`, keys with `#`). Children are an ordered
  `Vec<(ArrayKey, Element)>`. `set_prop(name, &Value)` / `get_prop(name)` / `remove_prop(name)`
  work for every property name, typed or not; `from_php()` / `to_php()` convert from and to the
  PHP shape. The element remembers the PHP order of its properties: the placeholder token is
  `Crypt::hashBase64(serialize($render_array))`, so the order is part of the output.
- Strings: `RenderString::Markup` (a `MarkupInterface` object, printed as is) or
  `RenderString::Plain` (filtered with `Xss::filterAdmin()` / escaped). In the property map a
  `Markup` object is `Value::Object` of class `Drupal\Core\Render\Markup` (`markup::markup_value`).
- `#attached` stays a `PhpArray` (`library`, `drupalSettings`, `placeholders`, `html_head`, ...):
  `BubbleableMetadata::mergeAttachments()` uses `array_merge_recursive()`, `NestedArray::mergeDeepArray()`
  and `+`, and the result is compared with PHP as is. Libraries are not de-duplicated (PHP does
  not either).
- `#access`: `Access::Bool`, `Access::Result(AccessResult)` (kind + cacheability; a forbidden
  result still bubbles the element's metadata), `Access::Other` (no effect, deprecated in PHP).
- Callbacks are names (`CallbackId`, `Class::method`; PHP `[Class, method]` reads as the same
  name) looked up in `CallbackRegistry`. An unknown name is `RenderError::UntrustedCallback`.
  Lazy builders are async (`BoxFuture`); `lazy_builder_sync` wraps a sync function.
- `#theme` and `#theme_wrappers` call `ThemeManager::render(hook, &element, &renderer, &mut ctx)`.
  `Ok(None)` is PHP `FALSE` (renderer renders the children); `NullTheme` renders every hook as `''`
  (PHP for a missing hook). `inline_template` calls `ThemeManager::render_inline()`.

## Renderer rules (same as PHP)

- `renderInIsolation()` adds `renderer.config` `required_cache_contexts`
  (`languages:language_interface`, `theme`, `user.permissions`) to the root, then replaces the
  placeholders: each placeholder is rendered in isolation (status messages last), the markup is
  `str_replace`d, the placeholder's metadata is merged into the root and the key is removed
  (`#attached['placeholders']` stays as an empty array).
- Children order: `floor($weight * 1000) + $i / $count`, stable sort; `#sorted` TRUE skips the
  sort, `#sorted` FALSE forces it; float and numeric-string weights work. `child_keys(sort)`.
- Bubbling order: `RenderContext::update()` merges the element first, then the frame;
  `bubble()` merges the child frame first, then the parent. Tags and libraries come out in
  that order.
- Auto-placeholdering (`renderer.config` `auto_placeholder_conditions`): a `#lazy_builder`
  element without `#create_placeholder: FALSE` is placeholdered when max-age is 0 or, after
  `optimizeTokens()`, a context is `session` or `user` (`user.roles` alone is not; `user` +
  `user.permissions` is).
- Render cache: the cache ID is `implode(':', $keys + [context]=value keys)`, contexts sorted and
  optimized. Contexts that bubble up later (`url.path` from a child) give a cache redirect at the
  initial ID. Items have the tag `rendered`. Max-age 0 is never cached. A cached element that
  should be auto-placeholdered is placeholdered (`PlaceholderingRenderCache`).
- Render cache in the page path: one shared `Arc<RenderCache>` per
  request (`RendererBuilder::shared_render_cache()`); `RenderCache::get_multiple()` is what
  `CachedStrategy` asks; a context that the request's manager cannot compute makes the element
  uncacheable instead of failing the render.
- BigPipe: `placeholder::BigPipeStrategy::new(BigPipeRequest)` is PHP's
  strategy: nothing without a session cookie, for sub-requests, POST and `_no_big_pipe` routes;
  attribute-safe placeholders → `big_pipe_nojs_placeholder_attribute_safe:…`; with the
  `big_pipe_nojs` cookie → `<span data-big-pipe-nojs-placeholder-id>`; else the JS form
  (`#prefix` span, `big_pipe_interface_preview` child, `#suffix`) with ID =
  `callback=...&args[0]=...&token=...`. `bigpipe::placeholder_order()`, `replacement_script()`,
  `split_body()` and `stream()` give PHP's chunks; the page pipeline is in
  `rupal_page::big_pipe` (see `docs/guides/page.md`, Caches).

## Tests and fixtures

`crates/rupal-render/tests/fixtures/generate.sh` (root, DDEV reference site) runs `generate.php` with
`drush php:script`. The PHP script defines a `TrustedCallbackInterface` class `RupalRenderTest`; the
Rust tests register the same callback names (`tests/common/mod.rs`).

| Fixture | Rust test | Result |
|---|---|---|
| `render_cases.json`: 159 render arrays (markup/XSS, plain text, prefix/suffix, weights, access, `#printed`, callbacks, `html_tag`, containers, cache bubbling, `#attached`, lazy builders, auto-placeholders) | `render_fixtures.rs` | 159/159: output, root `#cache`, root `#attached` |
| `render_partial.json`: 7 `render()` cases with placeholders | `render_fixtures.rs`, `bigpipe_render.rs` | 7/7 placeholder markup + tokens; 7/7 BigPipe IDs |
| `render_cache.json`: 11 cacheable arrays rendered twice (incl. keyed lazy builders that `PlaceholderingRenderCache::set()` placeholders) | `render_cache.rs` | 11/11 cids (initial, final), redirects, stored data, tags, hits |
| `children_order.json`: 24 weight sets | `render_fixtures.rs` | 24/24 |
| `element_info.json`: 8 types (`core`: before alter; `site`: with the alters of the reference site) | `render_fixtures.rs` | 8/8 (`core`) |

The test theme implements only `container` (`<div{{ attributes }}>{{ children }}</div>\n`).
The PHP site's active theme in Drush is `default_admin`; its `ThemeHooks::container`
pre-render did not change any fixture output.

## Known gaps

- Theme layer: done in rupal-theme (`TwigThemeManager`, registry, preprocess). The
  `#theme` golden fixtures are in rupal-theme (`render.json`, [theme.md](theme.md)).
- Element types in this crate: `html_tag`, `container`, `link`, `status_messages`, `page`,
  `html`, `inline_template`. `#url` links come from rupal-theme (`register_link_callbacks()`),
  messages from the session messenger (rupal-page `render_messages()`), form elements from
  rupal-form. Module crates add element types in the `RenderSetup` hook of rupal-page.
  `hook_element_info_alter()` is `ElementInfoManager::alter()`, not a hook.
- Not ported: `#access_callback`, `#states`, `#cache_properties`, `#render_children` (read
  only), renderer debug output, the per-request redirect chain cache and `getMultiple()` of
  `VariationCache`, the `#lazy_builder` "no other properties" assertion.
- Cache contexts: `rupal_cache::CacheContextsManager` has no core contexts of its own; the
  tests register fixed values from the reference site. In the page path the request contexts
  (route, url, user, session, theme, languages, cookies) come from `rupal_page_cache::contexts`
  with PHP's values.
