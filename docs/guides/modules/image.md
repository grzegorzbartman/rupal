# Image module (`rupal-module-image`)


## Parts

| Part | File | PHP |
|---|---|---|
| `ImageStyle` (`buildUri`, `buildUrl` with `itok`, `transformDimensions`, `getDerivativeExtension`, `create_derivative`) | `src/lib.rs` | `Entity\ImageStyle` |
| Effects (`image_scale`, `image_resize`, `image_crop`, `image_scale_and_crop`, `image_desaturate`, `image_rotate` by 90°, `image_convert`, `image_convert_avif`) | `src/lib.rs` `apply_effect()` | `Plugin\ImageEffect\*` |
| Toolkit (GD-like truecolor image, `gdImageCopyResampled()`, encoders) | `src/toolkit.rs` | `GDToolkit` and its operations |
| Route `image.style_public` | `src/derivative.rs` | `ImageStyleDownloadController::deliver()` |
| Preprocess `image_formatter` (with the link), `image_style`, `image` | `src/lib.rs` | `ImageThemeHooks`, `ImagePreprocess` |
| Widget `image_image` markup (templates `data/image-widget-*.html`, `required`, the alt field: `markup_parts()`) | `src/widget.rs` | `ImageWidget` |
| Widget `image_image` in a content entity form (upload/remove before the build, the alt textfield as a real element between two markup parts, items with alt/width/height) | `rupal-entity-form` `image_widget.rs` | `ImageWidget::formElement()`, `process()`, `massageFormValues()` |
| Multi-value image and file fields (`FileWidgets`: one widget per item, the empty upload slot until the cardinality is reached, the `_weight` select per item, Remove renumbers the deltas, Save in weight order, the AJAX wrapper of the whole widget) | `rupal-entity-form` `image_widget.rs` | `FileWidget::formMultipleElements()`, `processMultiple()`, `submit()`, `extractFormValues()` |

The default image (`default_image` of the field, else of the storage):
`rupal_field::formatter::default_image()`/`default_image_item()`, the runtime item of an empty
field on node pages (`modules/node/src/view.rs`), the preview of the empty widget
(`image_widget.rs` `default_preview()`). A `private` source keeps its scheme in `buildUri()`
(`private://styles/...`, URL `/system/files/styles/...`); `image.style_private` answers 501.

The `image` formatter itself is in rupal-field (`formatter.rs`); `image_link: content` needs
`FormatterEnvironment::host_entity_uri()` (modules/user implements it for the user picture).

## The derivative request

1. The web server serves an existing derivative (`rupal-http` static rules,
   `~ ^/sites/.*/files/styles/`).
2. Otherwise `PathProcessorImageStyles` (rupal-http `routes.rs`) gives the route path
   `/sites/default/files/styles/{image_style}/{scheme}` and adds `file=<rest>` to the query.
3. `deliver()`: `.`/`..` segments 404, unknown style 404 (parameter converter), `itok` checked
   against `getPathToken()` of the normalized and the raw URI (404 when wrong, unless
   `allow_insecure_derivatives`), source found (or the URI without the converted extension;
   else 404 text), lock, generate, write, answer (headers).

## Tests

- `cargo test -p rupal-module-image`: `image_styles_parity` (URIs, tokens, dimensions),
  `derivatives_parity` (126 derivative cases against GD; prints a table with `--nocapture`).
- `tests/fixtures/derivatives/generate.sh`: regenerates the PHP derivatives on the shared
  reference site (sources in `public://img-src`, deleted by exact path afterwards; the files
  directory listing is compared with the baseline).
- `tests/fixtures/derivatives/compare.sh`: Rupal's AVIF files decoded by PHP's GD against PHP's.
- `parity/journeys/image/run.sh <out> <rupal url>`: the user picture on /user/1 (full page,
  rupal-parity normalization) and the route behaviour on both sites, with cleanup.

## Pitfalls

- AVIF cannot be decoded in Rust here (no AV1 decoder without C): the fixtures keep GD's decoded
  pixels as lossless WebP (`*.avif.webp`).
- Rupal's Twig `link()` prints only `href`; the image formatter link is built in the preprocess.
- `rupal serve` runs as root: directories it creates under `sites/default/files` are root-owned
  and PHP (user `dev` in DDEV) cannot write into them. Journeys delete what they create.

## Image style delete with a replacement

`delete.rs`: `ImageStyleDeleteForm` ("Optionally select a style before deleting %style", the
"Replacement style" select of `image_style_options()` without the style, the displays that the
delete updates). The submit updates each entity form and view display that uses the style
(`EntityDisplayBase::onDependencyRemoval()` with `ImageFormatter`/`ImageWidget`): the replacement
goes into `image_style`/`preview_image_style` and the dependencies; without one a formatter is
disabled (moved to `hidden`, PHP's warning on the `system` channel) and a widget's preview is
turned off (`''`). PHP logs the warnings also at every build of the form (its dry run); Rupal does the same. Then the style config is deleted and its derivatives are
flushed. Proof: `parity/journeys/standard-501` (`image-style-delete-*`).

A responsive image style that maps the style is deleted with it, also with a replacement (it has no `onDependencyRemoval()`); the displays that show it lose the
`responsive_image` component (moved to `hidden`, PHP's warning) and their `responsive_image`
dependencies. The form lists it under "Configuration deletions". Proof:
`parity/journeys/image/style_delete_journey.py` (12/12 and 11/11 parts vs a demo_umami scratch
site), `crates/rupal-cli/tests/image_forms.rs`.

A view that uses the style is fixed: `View::onDependencyRemoval()`, registered
by views_ui as a `rupal_page::config_entity::DependencyRemoval`, removes the field handlers whose
formatter settings name the style (also with a replacement), disables the view and recalculates
its dependencies and cache metadata; the form lists it under "View" in "Configuration updates"
(demo_umami: `thumbnail` → the `media` view). Other dependents without a registration answer
501. The `media_library` style cannot be deleted (media_library's `hook_image_style_access()`:
403, no Delete operation in the list). Proof: the same journey, `thumbnail` with and without a
replacement 18/18 and 18/18 parts, `media_library` 9/9 (403); `image_forms.rs`.
