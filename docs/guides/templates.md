# Rupal templates and themes

 Rupal renders pages with its own
themes: Jinja2 templates (MiniJinja syntax), its own CSS and its own JS (htmx and small plain
JS modules). No Drupal template, CSS or JS is read for a page in a Rupal theme.

## 1. Themes

| Theme | Crate | Base theme | Use |
|---|---|---|---|
| `rupal_base` | `themes/rupal_base` (`rupal-theme-rupal-base`) | — | Base templates of all render elements and hooks, design tokens, front end |
| `rupal_admin` | `themes/rupal_admin` (`rupal-theme-rupal-admin`) | `rupal_base` | Administration layout and CSS |
| `rupal_front` | `themes/rupal_front` (`rupal-theme-rupal-front`) | `rupal_base` | Front end of `standard`: page layout, menus with a mobile menu, teasers, articles, comments, term pages |

A theme crate holds constants: `NAME`, `LABEL`, `DESCRIPTION`, `BASE_THEME`, `REGIONS`,
`STYLESHEETS`, `SCRIPTS`, `BLOCKS` (placements for `theme:enable`) and `FILES` (every file below
`files/`, embedded). `rupal_front` also has `BLOCK_VISIBILITY` (block ID, pages, negate): the
`request_path` condition of a placement (its login block is hidden on `/user` and `/user/*`). After adding or removing a file run `scripts/theme-files.py`; the unit test
`every_file_is_embedded` of `rupal-template` fails when a file is missing from `FILES`.

```
themes/rupal_base/
  src/lib.rs            constants + FILES
  files/templates/      *.html.jinja
  files/css/base.css    design tokens (light/dark), base, forms, tables, pager, messages
  files/js/             htmx.min.js (+ license), rupal.js (module loader), ajax.js, states.js,
                        tabledrag.js, machine-name.js, autocomplete.js, vertical-tabs.js,
                        password.js, editor.js, bigpipe.js (async): section 7;
                        prosemirror.min.js (+ license, loaded on demand by editor.js)
  files/css/editor.css  the rich text editor
  files/images/         favicon.svg
```

`rupal site:install minimal|standard` installs them: `rupal_front`
default (with its base theme `rupal_base`), `rupal_admin` admin, their blocks, `system.theme`;
one switch, `RUPAL_DEFAULT_THEME` in `crates/rupal-installer/src/lib.rs`, picks the default
theme. For `standard` it also installs `comment` and `responsive_image`, the article's picture,
tags and comment displays, `/node` as the front page (`rupal_profile_additions()`).
`--drupal-defaults` installs the profile's Drupal themes instead (PHP's database, parity).

Enable on another site (no Drupal file needed):

```
rupal --settings <settings> theme:enable rupal_front --default
rupal --settings <settings> theme:enable rupal_admin --admin
```

`theme:enable` adds the theme and its base themes to `core.extension`, saves the theme's blocks
(`block.block.<theme>_<id>`, only blocks whose provider module is enabled and whose menu
exists), sets
`system.theme:default`/`admin` and flushes caches. A running `rupal serve` swaps its site.

## 2. Template lookup

A theme hook `form_element` renders `form-element.html.jinja` (`_` → `-`, `__` → `--`). The
theme manager (`TwigThemeManager::with_rupal_templates`) tries, in order:

1. the suggestions of the hook, most specific first (`page__admin__content`, `page__admin`, ...);
2. the hook name the render array asked for, shortened at each `__`
   (`links__dropbutton__operations`, `links__dropbutton`, `links`);
3. the hook and its base hook.

Each name is looked up in the active theme, then in its base themes. A hook with no template
prints `<!-- rupal: no template for <hook> -->`; `scripts/screenshots-rupal.js` reports them.

Overrides at runtime (no rebuild): `RUPAL_THEME_DIR=<dir>`.

| File | Overrides |
|---|---|
| `<dir>/<theme>/templates/<name>` | the template `<name>` of `<theme>` |
| `<dir>/templates/<name>` | `<name>` for every Rupal theme |
| `<dir>/<theme>/css/...`, `js/...`, `images/...` | the asset of `<theme>` (URL hash follows the content) |

`{% extends "@rupal_base/page.html.jinja" %}` names the base theme's own template from an
override. For theme development: symlink `<dir>/rupal_base` to `themes/rupal_base/files`.

## 3. Variables

The variables are those of the theme hook after preprocess, with Drupal's names (`attributes`,
`title_attributes`, `content_attributes`, `children`, `items`, `label`, `content`, `page.<region>`
...): the render API, the preprocess callbacks and the variable defaults of `hook_theme()` are
unchanged. Render arrays are printed with `{{ x }}` (rendered through the renderer, with their
cache metadata and attachments). `attributes` and friends are attribute objects.

## 4. API

Syntax is plain Jinja2 (MiniJinja). Autoescape is on (HTML) for every template; markup from the
renderer and from `t()` is safe.

| Kind | Name | Meaning |
|---|---|---|
| filter | `x\|t`, `x\|t({'@a': b})` | Translate (the request's interface language), with placeholders `@`, `%`, `:` |
| function | `t('Text @a', {'@a': b})` | The same as a function |
| filter | `x\|items` | `(key, value)` pairs of a PHP array: lists give `(index, value)`, maps `(key, value)` |
| filter | `x\|values` | The values of a PHP array |
| test | `x is empty` | PHP `empty()`: `none`, `""`, `"0"`, `0`, `false`, an empty array |
| filter | `x\|without('a', 'b')` | A render array without the children `a`, `b` |
| filter | `x\|render` | Render a render array to markup now |
| filter | `x\|clean_class`, `x\|clean_id` | `Html::getClass()`, `Html::getId()` |
| filter | `list\|safe_join(', ')` | Join with escaping of unsafe items |
| filter | `x\|placeholder` | `<em class="placeholder">x</em>` |
| filter | `ts\|format_date('medium')` | Date formatter of the site |
| function | `path('route.name', {params}, {options})` | Relative URL of a route |
| function | `url('route.name', {params}, {options})` | Absolute URL of a route |
| function | `link(text, url, {attributes})` | `<a>`: a URL object becomes a `#type link` render array printed by the renderer (CSRF tokens, cache metadata); a string prints directly |
| function | `create_attribute({'class': ['a']})` | A new attribute object |
| function | `file_url('public://x.png')` | URL of a stream wrapper file |
| methods | `attributes.addClass('a', none, 'b')`, `.removeClass()`, `.setAttribute(n, v)`, `.removeAttribute(n)`, `.hasClass(c)` | Attribute objects (mutating, like Drupal); `none` is skipped |

All MiniJinja built-ins work (`join`, `length`, `default`, `trim`, `lower`, loops, macros,
`include`, `extends`, `import`). PHP-like `length` and `default` replace MiniJinja's.

Example (`menu-local-task.html.jinja`):

```jinja
<li{{ attributes.addClass('r-tabs__tab', 'r-tabs__tab--active' if is_active) }}>{{ link }}</li>
```

## 5. Assets

 A theme's files are served from
the binary at `/rupal/themes/<theme>/<path>?v=<hash>` (cached for a year). Its CSS and JS come in
**libraries** (`rupal_template::libraries`): `<theme>/global` is the theme crate's `STYLESHEETS`
and `SCRIPTS`; `LIBRARIES` declares more (`rupal_admin/views-ui`: `views-ui.js`). A page loads the
global libraries of the theme chain (base theme first) and the libraries that its attached Drupal
library names map to (`rupal_template::library_map::MAP`: `views_ui/admin.styling` →
`rupal_admin/views-ui`; `core/drupal.ajax` → `rupal_base/global`, which already holds Rupal's
client; `core/drupal.tablesort` → nothing). A name that is not in the map loads nothing.
`drupalSettings` is never loaded.

With `system.performance` `css.preprocess`/`js.preprocess` (on by default) the page links one
aggregate per kind: `/rupal/assets/css/<hash>.css?include=rupal_base/global,rupal_admin/global`
(the hash follows the bytes; comments and indentation of the CSS removed, relative `url()`s made
absolute). BigPipe's `bigpipe.js` (`async`) and the favicon stay single files. A site without a
`robots.txt` or `favicon.ico` file in its site root gets Rupal's (`rupal-http/src/rupal_assets.rs`).

Adding a file: put it below `themes/<theme>/files/`, run `scripts/theme-files.py`, and list it in
`STYLESHEETS`/`SCRIPTS` (every page) or in a `LIBRARIES` entry plus a `MAP` line (pages that
attach the Drupal library). A library outside `global` loads with the full page only: htmx
responses do not add scripts, so client modules that swapped content needs stay global.

Server code names a core library with a constant (`rupal_template::library_map::core::
DRUPAL_DIALOG_AJAX`), never with a `"core/..."` literal; the guard test
`rupal_theme_path_reads_no_drupal_files` keeps the Rupal-theme path (`rupal-template`,
`themes/`, `rupal_page::rupal_assets`, `rupal-http`'s `rupal_assets.rs`) free of Drupal paths,
library names (except the map's keys) and of the legacy path (`rupal_asset`,
`rupal_page::legacy_theme`).

CSS design tokens are custom properties `--r-*` in `base.css` (light and dark via
`prefers-color-scheme`). Class names of Rupal templates start with `r-`.

### The admin sidebar (rupal_base, used by rupal_admin and rupal_front)

The look of Drupal 12's Navigation sidebar. Its files are in `rupal_base`, so
`rupal_admin` (always) and `rupal_front` (for users with "access navigation") print one copy.

| Part | Where |
|---|---|
| Layout: narrow-screen top bar (`r-sidebar-bar`), logo, the menus region, the footer region, collapse button, drawer overlay | `rupal_base/templates/navigation-sidebar.html.jinja`, included by a page template with `{% with sidebar_menus = page.<region>, sidebar_footer = page.<region> %}{% include %}{% endwith %}`; the page around it: `r-sidebar-frame` (wrapper, the sidebar's column) and `r-sidebar-page` (shifted right on wide screens) |
| Regions: `rupal_admin`: `sidebar`, `sidebar_footer`; `rupal_front`: `navigation`, `navigation_footer` (each theme's `NAVIGATION_REGIONS`, `ThemeDefinition::navigation_regions`) | the theme crate's `REGIONS`, `NAVIGATION_REGIONS`, `BLOCKS` |
| Menus: `content` (navigation module: Create, Blocks, Content, Files), `admin` (depth 4: items, flyout, accordion; Help at the bottom), `account` (flyout) | `rupal_base/templates/menu--content--navigation`, `menu--admin--navigation`, `menu--account--navigation.html.jinja`; shared macros `navigation-macros.html.jinja` (`{% import %}`). A menu block in a navigation region gets the theme hook `menu__<menu>__navigation` (`rupal_template::navigation_menu_hook()`, set in `rupal_module_block::view_block()`); the same menu elsewhere (the front header's account menu) keeps `menu__<menu>` |
| When `rupal_front` prints it | the page variable `navigation_sidebar` (Rupal themes only): navigation installed and the user has "access navigation" (`NavigationHooks::pageTop()`'s condition; `rupal-page/src/themes.rs`, `preprocessPage`) |
| Icons: CSS masks keyed by the menu link plugin ID (`r-icon--system-admin-structure`), Rupal's own drawings | `scripts/rupal-ui/admin-icons.py` rewrites the block between `/* icons:start */` and `/* icons:end */` in `rupal_base/css/sidebar.css` |
| Behavior: collapse (localStorage `rupal.admin.sidebar`, shared by both themes), one open flyout, Escape and outside click, drawer, transitions only during a toggle | `rupal_base/js/sidebar.js` (does nothing on a page without the sidebar) |
| Font: Inter 4.1 (upstream release, SIL OFL 1.1) | `rupal_base/fonts/InterVariable.woff2`, `fonts/InterVariable.LICENSE.txt` |
| Visual reference against Drupal 12's Navigation sidebar (measured values, pixel diffs) | `scripts/rupal-ui/sidebar-compare.js`, `sidebar-diff.py`, `docs/screenshots/rupal/sidebar/`; on the front theme: `docs/screenshots/rupal/front-sidebar/` |

Existing sites: `site:install` and `theme:enable` of a theme that is not installed yet place the
three menu blocks. A site that had `rupal_front` before revision 20 has no blocks in its
`navigation` regions, and `rupal_front` prints no sidebar while `navigation` is empty: place
the content, administration and account menu blocks there on the block layout page (the region
decides the template, so any placement works).

### The content area (rupal_admin)

Everything right of the sidebar follows the look of Drupal 12's Claro in light mode (values
measured with `getComputedStyle` on the reference site, written as Rupal's own CSS; dark mode is
Rupal's own).

| Part | Where |
|---|---|
| Tokens (page `#fafaff`, cards, accent, danger, toggle, message colors), page frame, top bar, title, tabs, actions, messages, form items, inputs, selects (own arrow), checkboxes (a single checkbox is a switch, boxes in tables and option lists), radios, fieldsets, details, buttons (primary, secondary, small, danger, danger action link), exposed filters, tables (sort icons, sorted column), status markers, dropbuttons, bulk actions, pager, admin index and config cards, the node form's two columns, Field UI's field list | `css/content.css` (icons: own drawings as masks in its `:root`) |
| Top bar: breadcrumb ("Back to site" + trail), header region without the site name, the local actions block moved out of `content_above` (`page.content_above.rupal_admin_local_actions`) | `templates/page.html.jinja`, `templates/breadcrumb.html.jinja` |
| Messages with a visible title and icon | `templates/status-messages.html.jinja` |
| Node form: main column (fields, actions) and the side column (`advanced` as a container: last saved, author, revision log, published toggle, details), fixed at the right edge on wide screens | `templates/node-edit-form.html.jinja`; the theme's node form alter `rupal_admin_node_form_alter` in `crates/rupal-page/src/theme_form_alters.rs` (default_admin's alter) |
| Status markers ("Active", "Published") | `views-view-field--user-admin-people--status`, `views-view-field--content--status.html.jinja` (a `#theme` list picks a suggestion that has a Rupal template: `TwigThemeManager::has_hook()`) |
| Mini pager (current page in a circle) | `templates/views-mini-pager.html.jinja` |
| Visual reference against Drupal 12's Claro (measured values, pixel diffs of 9 pages) | `scripts/rupal-ui/claro-compare.js`, `claro-diff.py`, `docs/screenshots/rupal/claro/` |

A template change shows only after `rupal cache:rebuild` when the page part is render cached
(blocks, views rows): `RUPAL_THEME_DIR` overrides are read per render, cached markup is not.

### The status report (rupal_admin)

| Part | Where |
|---|---|
| Rows: `rupal_page::requirements::RuntimeRequirements` of each module (system: `modules/system/src/status.rs`, update: `modules/update/src/requirements.rs`) | |
| Templates: `status-report-page`, `status-report-counter`, `status-report-general-info` (the "Runtime" card reads the `php`/`php_memory_limit` variables), `status-report-grouped` | `themes/rupal_admin/files/templates/` |
| CSS and icons (CSS masks, light and dark) | `themes/rupal_admin/files/css/status-report.css` |
| Screenshots PHP vs Rupal, video | `docs/screenshots/rupal/status/`, `scripts/rupal-ui/record-status.js` → `docs/screenshots/rupal/video/status-report.webm` |

### The admin pages (rupal_admin)

| Part | Where |
|---|---|
| Templates of the list pages and reports (Drupal's variables): `system-modules-details` (Extend packages and the module description details), `system-modules-uninstall`, `views-ui-views-listing-table`, `views-ui-view-displays-list`, `field-ui-table` (Field UI display forms; tabledrag through `rupal_theme::client`), `help-section`, `announcements-feed`, `announcements-feed-admin`, `update-report`, `update-project-status`, `update-version`, `update-last-check`, `update-fetch-error-message` | `themes/rupal_base/files/templates/` |
| CSS of these pages (list card, module rows, large filter fields, views list, views UI display bar, update report, Field UI settings button, sorted columns of plain tables) | `themes/rupal_admin/files/css/pages.css` |
| Text filter of list tables (`table-filter-text`, `views-filter-text`, `block-filter-text`; hides empty packages) | `themes/rupal_base/files/js/table-filter.js` |
| Views UI edit page: display actions as a dropbutton, the "Add" display menu | `themes/rupal_admin/files/js/views-ui.js` |
| Image buttons with a Drupal icon below `core/` (Field UI's cog) get Rupal's icon (data URI) | `rupal_theme::client::enhance()` |
| Appearance (theme cards with a drawn preview) | `themes/rupal_base/files/templates/system-themes-page.html.jinja`, `pages.css` |
| The list pages and forms (permissions, roles, date formats, URL aliases, image styles, text formats, display modes, ...) use the core element templates (`table`, `form-element`, `details`, `confirm-form`, `admin-page`); shared builders in `rupal_page::admin_list` and `rupal_page::config_entity` | `pages.css` (permissions table) |
| Crawl, journey and screenshots of all admin pages; before/after table | `scripts/screenshots-rupal-admin.js` → `docs/screenshots/rupal/admin/`; `docs/guides/independence.md` (13.7) |

## 6. Proof and tools

- `cargo test -p rupal-template` (lookup, overrides, embedded files),
  `cargo test -p rupal-theme --test rupal_templates` (every template compiles, template API,
  `link()` as a render array), `cargo test -p rupal-theme client`, `cargo test -p rupal-page htmx`.
- `scripts/rupal-ui/site.sh <dir> [bin]` makes a scratch site (`rupal site:install standard` on
  SQLite, which installs both Rupal themes with their blocks and the `article` and `page` types; `scripts/rupal-ui/site.sh <dir> --serve <port> [bin]` starts `rupal serve` on
  it.
- `node scripts/screenshots-rupal.js --url http://127.0.0.1:<port>` runs the browser journey
  (login, node form, site information save, content filter; the client side of section 7:
  tabledrag, dialogs, form AJAX, upload, autocomplete, `#states`, machine names, vertical
  tabs, password strength, the logout token of two sessions), takes desktop and mobile
  screenshots, runs axe-core (WCAG 2.x A/AA) and counts `/core/` requests and missing templates
  per page: `docs/screenshots/rupal/README.md`.
- `node scripts/screenshots-rupal-admin.js --url http://127.0.0.1:<port>` (on a site of
  `site.sh`; it creates node 1 and term 1 through the forms when missing) crawls the admin pages (the scenario list of `parity/scenarios-html-admin-full` and the admin menu
  links), classifies each page (status, 501, missing templates, axe, JS errors, `/core/`
  requests, BigPipe placeholders left, overflow at 1280 and 390 px), runs an 11-step journey and
  writes 256-color screenshots from number 62 on into `docs/screenshots/rupal/admin/`
  (`--no-shots`, `--md <file>` for the table only, `--only <text>` for some pages).
- `node scripts/screenshots-rupal-front.js --url http://127.0.0.1:<port>` (after it, on the same
  site) is the front-end journey: it creates content through the forms (12 articles, 8 with a
  picture from `scripts/rupal-ui/sample-images.js`, tags (term form, then the autocomplete tags field), a basic page and its main menu link, a
  reader account, comments), then checks the front page and its pager, `/rss.xml`, an article,
  a tag page, the basic page, 404, 403 and the mobile menu as an anonymous visitor, and the
  login block, a comment and a reply as the reader; each page in light, mobile and dark, with
  axe: numbers 50 and up in `docs/screenshots/rupal/`.
- The scratch site serves public files below `/files` (`file_public_base_url = "/files"`: the
  public path is outside the docroot, `Settings::public_files_url_path()`).

## 7. Client side

 No jQuery, no
Drupal behaviors, no `drupalSettings`: htmx 2 and small plain JS modules of `rupal_base`.

**Writing a module.** One file in `themes/<theme>/files/js/`, listed in the theme's `SCRIPTS`
(run `scripts/theme-files.py`):

```js
(function () {
  'use strict';
  var Rupal = window.Rupal = window.Rupal || { modules: [] };
  Rupal.modules.push(function myWidget(root) {
    Rupal.once('my-widget', Rupal.find(root, '[data-r-my-widget]'), function (el) {
      // read data-* attributes, add listeners; the markup must work without this
    });
  });
})();
```

Modules run on `DOMContentLoaded` and on every element htmx loads (`htmx:load`); `Rupal.once`
marks an element (`data-r-once-<name>`) so a module binds it once. `Rupal.announce(text)`
speaks to screen readers; `Rupal.t()` only fills placeholders (texts come translated from the
server, in attributes).

**Facts from the render array.** Settings that the form API attaches for Drupal's JS become
attributes in a Rupal theme (`rupal_theme::client::enhance`, after preprocess):

| Render array | Attribute | Module |
|---|---|---|
| `#ajax` | `hx-post`/`hx-get`, `hx-trigger`, `hx-target`, `hx-swap`, `hx-vals`, `data-r-ajax-progress` | htmx + `ajax.js` |
| `#tabledrag` (table) | `data-r-tabledrag` (JSON groups) | `tabledrag.js` |
| `machine_name` | `data-r-machine-name` (JSON) | `machine-name.js` |
| `password_confirm` | `data-r-password` (JSON texts) | `password.js` |
| `#states` | `data-drupal-states` | `states.js` |
| `#autocomplete_route_name`, `entity_autocomplete` | `data-autocomplete-path` | `autocomplete.js` |
| `vertical_tabs` | `.r-vertical-tabs` with `<details>` | `vertical-tabs.js` |
| `use-ajax` links (`data-dialog-type`) | as in Drupal | `ajax.js` (`htmx.ajax()`) |
| `text_format` with an editor (`editor.editor.*`) | `data-r-editor` on the textarea (JSON: bundle URL, settings of each format, strings), written by editor's `preRenderTextFormat()` | `editor.js` (loads `prosemirror.min.js` on demand; `docs/guides/modules/editor.md`) |

**AJAX responses.** With `HX-Request: true` the server answers HTML (`rupal_page::htmx`): the
content for `hx-target`, then `<template hx-swap-oob="r-...:<selector>">` for the other
commands (dialogs, build ID, messages, focus, module commands). A module command arrives as
`document` event `rupal:command` (`detail.command`, `detail.data`); Views UI's handlers are in
`rupal_admin/js/views-ui.js`.

**Dialogs.** `<dialog class="r-dialog r-dialog--modal|--dialog|--off-canvas">`, opened by the
`r-dialog` swap, closed by the close button, Escape or `closeDialog`
(`Rupal.dialog.open()/close()`).

**BigPipe.** Placeholders arrive as `<template data-r-bigpipe="<id>">` before `</body>`;
`bigpipe.js` (async) swaps them in while the page streams.

**Without JS** everything still submits: weight and parent fields show, file fields keep their
Upload button, machine names are text fields, vertical tabs are stacked `<details>`, dialog
links open the form as a page, autocomplete fields take typed text, text fields with an
editor are plain textareas with the HTML.

## 8. The front-end theme `rupal_front`

revision 3. Templates of its own: `page` (header with the branding, the main and account
menus and a "Menu" button, breadcrumb bar, main column with an optional sidebar, footer), `node`
(teasers as cards with the picture, title, author and date, summary, tags and links; the full view
as an article: byline, large picture, a reading column, tags, links, comments), `comment`,
`field--comment` (thread, "Add new comment"), `taxonomy-term`, `views-view-unformatted` (a card
grid; the newest item of the front page leads, wide), `user` (nothing for an empty view, so an
author without a picture prints no empty element). Everything else comes from `rupal_base`, which
also has the generic templates the front end needs: `image-style`, `image-formatter`,
`responsive-image`, `responsive-image-formatter`, `feed-icon`, and `views-view-rss` with
`views-view-row-rss` (the RSS feeds of views are rendered by the active theme's templates too).

- CSS: `files/css/front.css` on the tokens of `base.css`: a warm light scheme and a dark scheme
  (`prefers-color-scheme`), serif headings, cards, pills for tags, a 44rem reading column, touch
  targets of at least 24px (axe `target-size`, WCAG 2.2) for menus, breadcrumbs and links.
- JS: `files/js/front.js` (the mobile menu): without JS the navigation stays visible; with JS,
  below 48rem, the "Menu" button (`aria-expanded`, `aria-controls`) shows and hides it; Escape and
  a click outside close it.
- Block placements and the blocks of `standard` (Drupal 12 places them in `default_admin`):
  breadcrumbs → `breadcrumb`, messages → `highlighted`, page title, tabs and actions →
  `content_above`, help → `help`, main content → `content`, user login (`content` in
  `default_admin`, hidden on `/user*`) → `sidebar`; and Rupal's own: branding → `header`, main
  menu → `primary_menu`, account menu → `secondary_menu`, footer menu and "Powered by" →
  `footer`; the content, administration and account menus → `navigation` and
  `navigation_footer` (the Navigation sidebar, printed for users with "access navigation"; section 5 "The admin sidebar").
- Proof: `scripts/screenshots-rupal-front.js` (section 6).

## 9. Not yet

- The media library and layout builder dialogs and off-canvas (their modules are not in the
  scratch site), the Views UI preview and its rearrange dialog, `#ajax` on `#type link`
  elements, upload errors of an AJAX file upload (501 as before).
- The rich text editor's image upload, tables and media embedding.
- The demo theme (13.8 part 2); layout CSS of `layout_discovery` layouts (no layout templates
  yet).
- Templates for hooks outside the slice: they print the "no template" comment.
