# Rupal UI screenshots (Rupal themes, no Drupal files)

Pages rendered by Rupal's own themes `rupal_front` (front end, base theme `rupal_base`) and `rupal_admin`
(administration) with Rupal's own Jinja2 templates, CSS and JS.
Made by `node scripts/screenshots-rupal.js` on a scratch site from `scripts/rupal-ui/site.sh`
(`rupal site:install standard` on SQLite: the Rupal themes and the `article` and `page` types). Each page has a
desktop screenshot (1280 wide) and a mobile one (390 wide, `-mobile.png`), both at device
scale factor 2 and quantized to 256 colors. "axe" counts the axe-core violations of the WCAG 2.x A/AA rules; "core files"
counts the files below `/core/` that the browser loaded (Drupal CSS, JS, images); "missing"
lists theme hooks without a Rupal template on the page; "JS errors" counts uncaught errors and
console errors of the page (the journey also fails when a BigPipe placeholder is left).

Visual references against Drupal 12 (measured values, pixel diffs): the admin sidebar
([sidebar/](sidebar/README.md)) and the content area next to it, in the look of Claro
([claro/](claro/README.md)).

All admin pages and the later admin pages (the scenario list, the admin menu links,
the help topics; a journey over their client behavior): [admin/](admin/README.md)
(`node scripts/screenshots-rupal-admin.js`). The demo profile `demo_umami` on `rupal_demo` in
English and Spanish: [demo/](demo/README.md) (`scripts/rupal-ui/demo-check.sh`).

Order of a refresh (each on a scratch site of `scripts/rupal-ui/site.sh`): this journey (pages
01-38), `scripts/screenshots-rupal-front.js` on the same site (50-61), then
`scripts/rupal-ui/editor-journey.js` (39-46) and `scripts/screenshots-rupal-admin.js`, each on a
fresh site.

| # | Page | URL | Status | axe | core files | missing | JS errors | Notes |
|---|---|---|---|---|---|---|---|---|
| 01 | [user-login](01-user-login.png) ([mobile](01-user-login-mobile.png)) | `/user/login` | 200 | 0 | 0 | - | 0 | Login form (front-end theme rupal_front). |
| 02 | [not-found-404](02-not-found-404.png) ([mobile](02-not-found-404-mobile.png)) | `/this-page-does-not-exist` | 404 | 0 | 0 | - | 1 | 404 page (system.404) in rupal_front. |
| 03 | [access-denied-403](03-access-denied-403.png) ([mobile](03-access-denied-403-mobile.png)) | `/admin` | 403 | 0 | 0 | - | 1 | 403 page (system.403) for an anonymous visitor. |
| 04 | [user-page-after-login](04-user-page-after-login.png) ([mobile](04-user-page-after-login-mobile.png)) | `/user/1` | 200 | 0 | 0 | - | 0 | The account page after logging in through the form. |
| 05 | [admin](05-admin.png) ([mobile](05-admin-mobile.png)) | `/admin` | 200 | 0 | 0 | - | 0 | Administration index (system.admin) in rupal_admin. |
| 06 | [node-add-article](06-node-add-article.png) ([mobile](06-node-add-article-mobile.png)) | `/node/add/article` | 200 | 0 | 0 | - | 0 | Node form: title, body (Rupal's rich text editor), select, checkboxes, side settings. |
| 07 | [node-saved](07-node-saved.png) ([mobile](07-node-saved-mobile.png)) | `/node/1` | 200 | 0 | 0 | - | 0 | The article after "Save": status message and the front-end node page in rupal_front. |
| 08 | [admin-content](08-admin-content.png) ([mobile](08-admin-content-mobile.png)) | `/admin/content` | 200 | 0 | 0 | - | 0 | Content view: exposed filters, bulk form, table with sortable headers, operations. |
| 09 | [admin-content-filtered](09-admin-content-filtered.png) ([mobile](09-admin-content-filtered-mobile.png)) | `/admin/content?title=Release&type=All&status=All` | 200 | 0 | 0 | - | 0 | Exposed filter "Title contains Release": 1 row(s). |
| 10 | [admin-people](10-admin-people.png) ([mobile](10-admin-people-mobile.png)) | `/admin/people` | 200 | 0 | 0 | - | 0 | People view (user_admin_people). |
| 11 | [site-information](11-site-information.png) ([mobile](11-site-information-mobile.png)) | `/admin/config/system/site-information` | 200 | 0 | 0 | - | 0 | Config form (ConfigFormBase) with details, text fields and the front page field. |
| 12 | [site-information-saved](12-site-information-saved.png) ([mobile](12-site-information-saved-mobile.png)) | `/admin/config/system/site-information` | 200 | 0 | 0 | - | 0 | After "Save configuration": the status message. |
| 13 | [admin-structure](13-admin-structure.png) ([mobile](13-admin-structure-mobile.png)) | `/admin/structure` | 200 | 0 | 0 | - | 0 | An admin overview page (system.admin_structure): admin block content list. |
| 14 | [admin-404](14-admin-404.png) ([mobile](14-admin-404-mobile.png)) | `/admin/does-not-exist` | 404 | 0 | 0 | - | 1 | 404 inside the admin area (rupal_admin). |
| 15 | [block-layout](15-block-layout.png) ([mobile](15-block-layout-mobile.png)) | `/admin/structure/block` | 200 | 0 | 0 | - | 0 | Block layout: tabledrag handles, region rows, "Show row weights" (weights hidden by JS, shown without JS). |
| 16 | [block-layout-dragged](16-block-layout-dragged.png) ([mobile](16-block-layout-dragged-mobile.png)) | `/admin/structure/block` | 200 | 0 | 0 | - | 0 | After Up keys on the drag handle of "Powered by": the row is in Sidebar, its region select says Sidebar, the unsaved-changes note shows. |
| 17 | [block-place-dialog](17-block-place-dialog.png) ([mobile](17-block-place-dialog-mobile.png)) | `/admin/structure/block` | 200 | 0 | 0 | - | 0 | "Place block": the block library opens in a modal <dialog> (no page load). |
| 18 | [menu-edit](18-menu-edit.png) ([mobile](18-menu-edit-mobile.png)) | `/admin/structure/menu/manage/main` | 200 | 0 | 0 | - | 0 | Menu edit form: the link tree with drag handles. |
| 19 | [menu-edit-saved](19-menu-edit-saved.png) ([mobile](19-menu-edit-saved-mobile.png)) | `/admin/structure/menu/manage/main` | 200 | 0 | 0 | - | 0 | After the Right key on "Guides" and Save: "Guides" is saved as a child of "Docs". |
| 20 | [taxonomy-overview](20-taxonomy-overview.png) ([mobile](20-taxonomy-overview-mobile.png)) | `/admin/structure/taxonomy/manage/tags/overview` | 200 | 0 | 0 | - | 0 | Taxonomy overview: terms with drag handles (parent, depth and weight fields hidden by JS). |
| 21 | [taxonomy-overview-saved](21-taxonomy-overview-saved.png) ([mobile](21-taxonomy-overview-saved-mobile.png)) | `/admin/structure/taxonomy/manage/tags/overview` | 200 | 0 | 0 | - | 0 | After the Right key on "Performance" and Save: the term is a child of "Accessibility". |
| 22 | [node-add-widgets](22-node-add-widgets.png) ([mobile](22-node-add-widgets-mobile.png)) | `/node/add/article` | 200 | 0 | 0 | - | 0 | Node form in two columns (the settings in the side column) with an image field, unlimited tags (autocomplete) and notes. |
| 23 | [node-add-widgets-used](23-node-add-widgets-used.png) ([mobile](23-node-add-widgets-used-mobile.png)) | `/node/add/article` | 200 | 0 | 0 | - | 0 | After "Add another item" (second note, first kept), the image upload (preview, file link, Remove button, alt text) and typing "Ru" in Tags (the suggestion list). |
| 24 | [node-saved-widgets](24-node-saved-widgets.png) ([mobile](24-node-saved-widgets-mobile.png)) | `/node/3` | 200 | 0 | 0 | - | 0 | The saved article: image, both tags (one picked from the autocomplete, one typed as a bare label) and both notes (the second one added with "Add another item"). |
| 25 | [field-ui-manage-fields](25-field-ui-manage-fields.png) ([mobile](25-field-ui-manage-fields-mobile.png)) | `/admin/structure/types/manage/article/fields` | 200 | 0 | 0 | - | 0 | Field UI: manage fields of the article type. |
| 26 | [field-ui-add-field](26-field-ui-add-field.png) ([mobile](26-field-ui-add-field-mobile.png)) | `/admin/structure/types/manage/article/fields/add-field` | 200 | 0 | 0 | - | 0 | Field UI: the field type choice (links that open a dialog; plain links without JS). |
| 27 | [field-ui-add-field-dialog](27-field-ui-add-field-dialog.png) ([mobile](27-field-ui-add-field-dialog-mobile.png)) | `/admin/structure/types/manage/article/fields/add-field` | 200 | 0 | 0 | - | 0 | The "Add field: Plain text" dialog: the machine name follows the label ("Machine name: field_subtitle  Edit"). |
| 28 | [field-ui-field-settings](28-field-ui-field-settings.png) ([mobile](28-field-ui-field-settings-mobile.png)) | `/admin/structure/types/manage/article/add-field/node/field_subtitle` | 200 | 0 | 0 | - | 0 | Field settings: "Unlimited" hides the number of values (#states). |
| 29 | [views-ui-edit](29-views-ui-edit.png) ([mobile](29-views-ui-edit-mobile.png)) | `/admin/structure/views/view/content` | 200 | 0 | 0 | - | 0 | Views UI edit page: display tab, buckets, settings links. |
| 30 | [views-ui-add-fields-dialog](30-views-ui-add-fields-dialog.png) ([mobile](30-views-ui-add-fields-dialog-mobile.png)) | `/admin/structure/views/view/content` | 200 | 0 | 0 | - | 0 | The "Add fields" dialog: search "ID" filters the list; "Content: ID" checked. |
| 31 | [views-ui-configure-field-dialog](31-views-ui-configure-field-dialog.png) ([mobile](31-views-ui-configure-field-dialog-mobile.png)) | `/admin/structure/views/view/content` | 200 | 0 | 0 | - | 0 | "Add and configure fields": the configure form replaces the dialog content. |
| 32 | [views-ui-field-added](32-views-ui-field-added.png) ([mobile](32-views-ui-field-added-mobile.png)) | `/admin/structure/views/view/content` | 200 | 0 | 0 | - | 0 | After Apply: the dialog closes and the display tab shows "Content: ID" (replaced by htmx). |
| 33 | [node-type-add](33-node-type-add.png) ([mobile](33-node-type-add-mobile.png)) | `/admin/structure/types/add` | 200 | 0 | 0 | - | 0 | Content type form: machine name, vertical tabs. |
| 34 | [node-type-add-filled](34-node-type-add-filled.png) ([mobile](34-node-type-add-filled-mobile.png)) | `/admin/structure/types/add` | 200 | 0 | 0 | - | 0 | Name "Press release": machine name press_release; the "Display settings" tab selected. |
| 35 | [user-edit](35-user-edit.png) ([mobile](35-user-edit-mobile.png)) | `/user/1/edit` | 200 | 0 | 0 | - | 0 | Account form: password confirm. |
| 36 | [user-edit-password](36-user-edit-password.png) ([mobile](36-user-edit-password-mobile.png)) | `/user/1/edit` | 200 | 0 | 0 | - | 0 | Typing a password: strength meter and hints, "Passwords match: no". |
| 37 | [status-report](37-status-report.png) ([mobile](37-status-report-mobile.png)) | `/admin/reports/status` | 200 | 0 | 0 | - | 0 | Status report (opened from /admin/reports): counters, general information cards (Rupal version, web server, last cron run with "Run cron", runtime, database), rows grouped by severity. |
| 38 | [status-report-cron-ran](38-status-report-cron-ran.png) ([mobile](38-status-report-cron-ran-mobile.png)) | `/admin/reports/status` | 200 | 0 | 0 | - | 0 | "Run cron": back on the status report with "Cron ran successfully." and a new "Last run". |

Generated 2026-12-04T09:14:11Z against http://127.0.0.1:8197. Details: `results.json`.

## Front-end theme `rupal_front` (standard profile)

Made by `node scripts/screenshots-rupal-front.js` on the same scratch site after the journey above:
it creates 12 articles (8 with an uploaded picture, tags made with the term form and picked in the autocomplete tags field), a basic page
with a main menu link, a reader account and comments through the forms, then visits the public
pages as an anonymous visitor and as the reader (login block, comment, reply). Each page has a
desktop (light), a mobile and a dark one (`prefers-color-scheme: dark`, viewport at scale 1),
each checked by axe; "JS errors" counts uncaught errors and console errors of the three visits.

| # | Page | URL | Status | axe (light / mobile / dark) | core files | missing | JS errors | Notes |
|---|---|---|---|---|---|---|---|---|
| 50 | [front-page](50-front-page.png) ([mobile](50-front-page-mobile.png), [dark](50-front-page-dark.png)) | `/node` | 200 | 0 / 0 / 0 | 0 | - | 0 | Front page: the promoted_content view (10 teasers, pager, feed link), login block in the sidebar. |
| 51 | [front-page-2](51-front-page-2.png) ([mobile](51-front-page-2-mobile.png), [dark](51-front-page-2-dark.png)) | `/node?page=1` | 200 | 0 / 0 / 0 | 0 | - | 0 | Second page of the front page (pager). |
| -- | rss | `/rss.xml` | 200 | - | 0 | - | - | RSS feed of the front page view: application/rss+xml; charset=utf-8, 10 items (not a theme page; no screenshot). |
| 52 | [article-anonymous](52-article-anonymous.png) ([mobile](52-article-anonymous-mobile.png), [dark](52-article-anonymous-dark.png)) | `/node/15` | 200 | 0 / 0 / 0 | 0 | - | 0 | Article as an anonymous visitor: responsive picture, body, category, topics, tags, the comment thread; no comment form (standard lets only authenticated users post). |
| 53 | [tag-page](53-tag-page.png) ([mobile](53-tag-page-mobile.png), [dark](53-tag-page-dark.png)) | `/taxonomy/term/1` | 200 | 0 / 0 / 0 | 0 | - | 0 | Taxonomy term page: the taxonomy_term view (teasers of the tag, feed link). |
| 54 | [basic-page](54-basic-page.png) ([mobile](54-basic-page-mobile.png), [dark](54-basic-page-dark.png)) | `/node/16` | 200 | 0 / 0 / 0 | 0 | - | 0 | Basic page (no author line), linked from the main menu ("About"). |
| 55 | [not-found](55-not-found.png) ([mobile](55-not-found-mobile.png), [dark](55-not-found-dark.png)) | `/this-page-does-not-exist` | 404 | 0 / 0 / 0 | 0 | - | 3 | 404 page in rupal_front. |
| 56 | [access-denied](56-access-denied.png) ([mobile](56-access-denied-mobile.png), [dark](56-access-denied-dark.png)) | `/admin` | 403 | 0 / 0 / 0 | 0 | - | 3 | 403 page in rupal_front for an anonymous visitor. |
| 57 | [mobile-menu-open](57-mobile-menu-open.png) ([mobile](57-mobile-menu-open-mobile.png), [dark](57-mobile-menu-open-dark.png)) | `/node` | 200 | 0 / 0 / 0 | 0 | - | 0 | The mobile menu opened through the "Menu" button (mobile screenshot); the desktop and dark ones show the header. |
| 58 | [front-page-reader](58-front-page-reader.png) ([mobile](58-front-page-reader-mobile.png), [dark](58-front-page-reader-dark.png)) | `/node` | 200 | 0 / 0 / 0 | 0 | - | 0 | Front page after logging in through the login block (account menu: My account, Log out; no login block); viewport screenshots. |
| 59 | [article-comment-form](59-article-comment-form.png) ([mobile](59-article-comment-form-mobile.png), [dark](59-article-comment-form-dark.png)) | `/node/15` | 200 | 0 / 0 / 0 | 0 | - | 0 | Article for an authenticated user: the comment thread and the "Add new comment" form. |
| 60 | [comment-reply-form](60-comment-reply-form.png) ([mobile](60-comment-reply-form-mobile.png), [dark](60-comment-reply-form-dark.png)) | `/comment/reply/node/15/comment/1` | 200 | 0 / 0 / 0 | 0 | - | 0 | The reply page: the comment being answered and the reply form. |
| 61 | [article-thread](61-article-thread.png) ([mobile](61-article-thread-mobile.png), [dark](61-article-thread-dark.png)) | `/node/15` | 200 | 0 / 0 / 0 | 0 | - | 0 | The article after the comment and the reply: threaded comments (1 indented). |

## Rich text editor

Made by `node scripts/rupal-ui/editor-journey.js --url <url> --site <site dir>` on a fresh scratch
site: an article written with the editor (heading, bold, link, list), the saved row and page, the
edit form (round trip, toolbar state, paste, undo, `#states`), source editing and the format switch.
Every step: axe-core WCAG 2.x A/AA, JS errors, `/core/` requests; 1280 px wide, 256 colors.

| Screenshot | URL | axe | core files | JS errors | Notes |
|---|---|---|---|---|---|
| [39-editor-empty](39-editor-empty.png) | `/node/add/article` | 0 | 0 | 0 | Node form of rupal_admin: the body field (basic_html) with Rupal's editor; the toolbar comes from editor.editor.basic_html. |
| [40-editor-link](40-editor-link.png) | `/node/add/article` | 0 | 0 | 0 | The link panel (Link button or Ctrl+K): a labelled URL field, Apply, Cancel. |
| [41-editor-filled](41-editor-filled.png) | `/node/add/article` | 0 | 0 | 0 | A heading, bold text, a link and a bulleted list written with the toolbar and the keyboard. |
| [42-editor-saved](42-editor-saved.png) | `/node/N` | 0 | 0 | 0 | The saved article in rupal_front: basic_html's filters print the editor's HTML unchanged. |
| [43-editor-edit](43-editor-edit.png) | `/node/N/edit` | 0 | 0 | 0 | The edit form: the saved text in the editor; the cursor in bold text presses Bold. |
| [44-editor-source](44-editor-source.png) | `/node/N/edit` | 0 | 0 | 0 | Source editing: the HTML in the textarea, the other buttons disabled. |
| [45-editor-format-off](45-editor-format-off.png) | `/node/N/edit` | 0 | 0 | 0 | Text format "restricted_html" (no editor): the plain textarea with the HTML. |
| [46-editor-format-confirm](46-editor-format-confirm.png) | `/node/N/edit` | 0 | 0 | 0 | Back to Basic HTML: the confirmation of Drupal's editor.js ("Change text format?"). |

The image upload, made by `node
scripts/rupal-ui/image-upload-journey.js --url <url> --site <site dir>` after the editor journey on
the same site: Insert image, the upload, the alternative text, the saved article with the image.

| Screenshot | URL | axe | core files | JS errors | Notes |
|---|---|---|---|---|---|
| [47-editor-image-alt](47-editor-image-alt.png) | `/node/add/article` | 0 | 0 | 0 | After the upload: the alternative text panel (a labelled field with its help, Insert, Cancel). |
| [48-editor-image-inserted](48-editor-image-inserted.png) | `/node/add/article` | 0 | 0 | 0 | The uploaded image in the editor. |
| [49-editor-image-saved](49-editor-image-saved.png) | `/node/N` | 0 | 0 | 0 | The saved article in rupal_front: the uploaded image with loading="lazy". |

## Server-side trace

`rupal serve` ran under `strace -f -e trace=openat,open` for this run (2026-12-03, branch with `main` f4a108d merged: embedded theme files, no `RUPAL_THEME_DIR`, no
`--docroot`, `RUPAL_DRUPAL_ROOT` unset; the site from a plain `rupal site:install standard`).
From the start of the server to the end of both journeys (pages 01-36 and the front-end pages
50-61 with their content setup, mobile and dark variants) the trace has 290 `openat` calls and 0
paths below a Drupal root: no Twig template, CSS, JS, PHP file, image, YAML definition or config
schema file of Drupal.

## Not in this slice

The client side (htmx and Rupal's plain JS modules) is in the slice: form AJAX (pages 22-24), dialogs (17, 27, 30-32), tabledrag
(15-21), autocomplete (23), `#states` (28), machine names (27, 34), vertical tabs (34),
password strength (36), BigPipe placeholders (streamed as `<template>`; none left on any
page). Not yet: the media library and layout builder dialogs and off-canvas (their modules
are not in `standard`), the Views UI preview and the other Views UI dialogs beyond adding a
field, the rich text editor's image upload, the navigation module's sidebar (not printed: the admin
theme has its own), and all pages on sites whose theme is still `default_admin`/Olivero
(they keep the Twig path).
