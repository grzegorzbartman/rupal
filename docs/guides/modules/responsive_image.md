# responsive_image (and breakpoint)

Crate `modules/responsive_image` (`rupal-module-responsive-image`).

## What is ported

- The `responsive_image` formatter (`ResponsiveImageFormatter::viewElements()`) in
  `crates/rupal-field/src/formatter.rs`: `#theme responsive_image_formatter` with the item (plus
  the file URI), `loading`, the style ID (empty when the style does not exist) and the cache
  tags of the responsive style and its image styles (not the file's tags, like PHP).
  `FormatterEnvironment::responsive_image_style_cache_tags()` (node's `PageEnvironment` reads
  `responsive_image.styles.*` from the page config) and
  `rupal_field::formatter::responsive_image_style_ids()` (`getImageStyleIds()`).
- `ResponsiveImageStyle` (`responsive_image.styles.*`: `getKeyedImageStyleMappings()` with empty
  mappings left out, the fallback style).
- The breakpoint plugin discovery (`breakpoints()`, `breakpoints_by_group()`): the
  `<extension>.breakpoints.yml` files of the enabled modules (module order), then the installed
  themes (`PageContext::installed_themes`); the group defaults to the provider. Only the group's
  membership matters for output: sources follow the order of the style's mappings.
- `ResponsiveImageThemeHooks::preprocessResponsiveImageFormatter()` and
  `preprocessResponsiveImage()` with `ResponsiveImageBuilder` (`srcset` with width descriptors
  for `sizes` mappings, multipliers for `image_style` mappings, `media`, `type` when one MIME
  type, `sizes`, the dimensions of the last style; one source without `media` gives a plain
  `<img>`), the `responsive_image` element type, the theme hooks (PHP's templates).
- Image style URLs: `rupal_module_image::ImageStyle::build_url()` (`itok`), the empty image's
  data URI, `rupal_module_image::file_url()` for a missing style.

## Proof

- `tests/umami_parity.rs`: the 4 umami styles (`3_2_image`, `hero` with 4 `<source>`s,
  `square`, `hero_or_banner`) at two source sizes: the `<source>`/`<img>` attributes equal
  PHP's HTML in order (`tests/fixtures/umami_responsive_images.json`, from `drush php:script`
  on an installed demo_umami site; `itok` masked).

## Field UI

The formatter's settings form and summary behind the cog of "Manage display" are
`rupal_module_field_ui::plugin_settings` (`responsive_image`, offered for image fields while this
module is installed); the saved display depends on the style (`responsive_image.styles.<id>`) and
the module. Golden `modules/field_ui/tests/plugins_golden.rs` (`plugins_more.json`), journey
`parity/journeys/field-ui-bundles` steps `x-ri*`.

## Ported

- Items without `width`/`height`: `file_dimensions()` reads the file (`ImageFactory`,
  `getimagesize()` facts of `rupal_file::image_info`); a missing file gives no dimensions.
- A missing style in `#type responsive_image`: an empty `<picture>` (PHP's log row to
  `responsive_image` is not written).
- `getMimeType()` on the whole MIME map of Drupal core (`rupal_file::mime_type_map`).
- The formatter's `image_link`: `content` and `file` (`FormatterEnvironment::file_link_uri()`,
  node and user pages; other hosts answer 501).
- Proof: `tests/formatter_cases.rs` (11/11 cases and 2/2 file links vs PHP).
- Deleting an image style that a responsive image style maps deletes the responsive style and
  disables the `responsive_image` components that show it, like PHP (`modules/image/src/delete.rs`; `parity/journeys/image/style_delete_journey.py` 12/12 and 11/11).

## Not ported (501)

- The admin UI (`entity.responsive_image_style.*` routes) and the breakpoint module's API
  beyond discovery.
