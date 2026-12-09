# Rupal's demo site (`demo_umami`, theme `rupal_demo`)


```sh
scripts/rupal-ui/demo-site.sh /tmp/rupal-demo target/debug/rupal           # site:install demo_umami on SQLite
scripts/rupal-ui/demo-site.sh /tmp/rupal-demo --serve 8098 target/debug/rupal
# log in as admin / admin; /es for Spanish
```

`rupal site:install demo_umami` needs `file_public_path` in the settings (the pictures are
copied there). It reads no Drupal file.

## What is installed

| Part | Where | What |
|---|---|---|
| Profile config | `modules/demo_umami/default_config/demo_umami.yml` | 204 objects with the names and keys of Drupal 12.0.0-rc1's `demo_umami` (content types recipe, article, page; fields and displays; vocabularies; the views `frontpage`, `recipes`, `featured_articles`, `related_recipes`, `articles_aside`, `promoted_items`, `recipe_collections`, `taxonomy_term`, `media`; media types; image and responsive image styles; languages en/es and negotiation; the `editorial` workflow; roles; editors and text formats) and 4 own blocks |
| Demo content | `modules/demo_umami/content/` (default content format: `_meta`, `default`, `translations`) | 8 recipes, 6 articles, 1 page, 5 categories, 8 tags, 15 pictures with their media, a banner and a disclaimer block; each with a Spanish translation and aliases in both languages |
| Pictures | `scripts/rupal-ui/demo-images.py` | flat drawings from shapes (fixed seed): 14 at 1200x800, a banner at 2100x900; 0.66 MB |
| Spanish strings | `modules/demo_umami/src/translations.rs` | 95 strings: theme and page strings, field labels, allowed values, view and menu titles, language names, day and month names; imported with locale's `.po` import and its config step |
| Theme | `themes/rupal_demo` | page, node cards, recipe and article pages, the banner, term pages; `css/demo.css`, `js/demo.js` (phone menu) |

## How it differs from Drupal's Umami

| Drupal 12 `demo_umami` | Rupal |
|---|---|
| Theme `umami` (Twig, CSS, Umami's fonts and look), admin theme `default_admin` | Theme `rupal_demo` (own templates and CSS, system fonts, light and dark), admin theme `rupal_admin` |
| Content from `demo_umami_content` (CSV files, Umami's text and photos), installed by the module `demo_umami_content` | Rupal's own recipes, articles and drawn pictures in the default content format, imported by `site:install`; the module `demo_umami_content` is not installed |
| 14 `block.block.umami_*` + 4 optional content blocks | the theme's 13 blocks (`block.block.rupal_demo_*`, language switcher in the header) + 4 profile blocks (banner, disclaimer, related recipes, articles aside) |
| Related recipes from the theme's preprocess (`preprocessNodeRecipeFull()`) | a views block below the recipe (`entity_bundle:node` = recipe) |
| Responsive styles on the `umami` theme's breakpoints | `sizes` on `responsive_image.viewport_sizing`, the same image styles |
| Spanish from localize.drupal.org | 95 strings of Rupal's own |
| Text of descriptions, view headers, the date format label | Rupal's own text (same keys) |
| `content_translation_*` columns on the translatable entity tables | not added during the install (known gap) |
| `drush site:install demo_umami` | `rupal site:install demo_umami`; `--drupal-defaults` is refused |

Unchanged: config names and keys, the content model (bundles, fields, vocabularies,
media types), the views, the editorial workflow, languages and URL prefixes (`/en`, `/es`).

## Proof

`scripts/without-drupal.sh scripts/rupal-ui/demo-check.sh <rupal> <site dir> <port>` (no
Drupal file, loopback only; `AXE_CORE=<axe.min.js>`), 2026-12-04:

- install: 48 modules, themes `rupal_base`, `rupal_demo`, `rupal_admin`, 93 tables, 341 config
  objects, 60 content entities;
- `config:export`: 372 files (341 + 31 `language.es`); `config:inspect`: 0 violations
  (`selected_langcode: site_default` is valid); `config:import` of the export: 0
  changes;
- crawl of 24 pages (12 English, 12 Spanish, two 404s) in light, phone and dark: 72/72 with the
  expected status, 0 axe A/AA violations, 0 requests below `/core/`, 0 missing templates, 0 JS
  errors; journey 14/14 (phone menu, card to recipe, language switcher, edit form, translations
  overview, save); 25 screenshots in [`docs/screenshots/rupal/demo/`](../screenshots/rupal/demo/README.md).
- `cargo test -p rupal-cli --test demo_profile` (content counts, translations, aliases, files,
  moderation state, blocks, Spanish strings and config, schema check, `--drupal-defaults` refused).
