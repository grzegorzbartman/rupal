# Rupal Admin's content area next to Drupal 12's Claro

The owner asked (2026-12-03) that the content area of Rupal's admin theme `rupal_admin` (everything
right of the sidebar) looks very much like Drupal 12's admin theme Claro in the browser. Rupal's
pages are written for Rupal: own Jinja2 templates (`page`, `breadcrumb`, `status-messages`,
`node-edit-form`, `views-mini-pager`, `views-view-field--*--status`), own CSS
(`themes/rupal_admin/files/css/content.css`) and own icons (masks). No Drupal template, CSS, JS,
SVG or font file is copied (pages 10–13: revision 6). The values below were
measured with `getComputedStyle` on the PHP reference site. Dark mode is Rupal's own.

`*-drupal-reference.png`: the PHP reference site (admin logged in, read-only, logged out through
`/user/logout/confirm`), for visual reference only. `*-rupal.png`: Rupal on the scratch site of
`scripts/rupal-ui/site.sh` (`site:install standard` on SQLite, embedded theme files) after the
journey of `scripts/screenshots-rupal.js`, 5 cron runs (log rows for the pager) and 6 articles.
`*-diff.png`: the pixels that differ (red) over the faded Rupal image. Viewport 1280x800, device
scale factor 2. Content differs between the sites (titles, dates, fields, log rows, user name),
so part of every diff is data, not style.

Made by:

```
node scripts/rupal-ui/claro-compare.js --drupal http://rupal-ref.ddev.site --rupal http://127.0.0.1:<port>
python3 scripts/rupal-ui/claro-diff.py      # both tables below, *-diff.png
```

## Pairs

| # | Page | URL | Drupal 12 (reference) | Rupal | Diff |
|---|---|---|---|---|---|
| 01 | People list: top bar with "Add user", tabs, exposed filters, table, markers, dropbuttons, bulk actions | `/admin/people` | [png](01-admin-people-drupal-reference.png) | [png](01-admin-people-rupal.png) | [png](01-admin-people-diff.png) |
| 02 | Content list (rows differ: titles and dates are each site's own content) | `/admin/content` | [png](02-admin-content-drupal-reference.png) | [png](02-admin-content-rupal.png) | [png](02-admin-content-diff.png) |
| 03 | Administration index: one card of links with chevrons | `/admin` | [png](03-admin-index-drupal-reference.png) | [png](03-admin-index-rupal.png) | [png](03-admin-index-diff.png) |
| 04 | Configuration: panels in two columns; Rupal prints the site's requirement error message above them (the status report is not ported), which moves the panels down 98px | `/admin/config` | [png](04-admin-config-drupal-reference.png) | [png](04-admin-config-rupal.png) | [png](04-admin-config-diff.png) |
| 05 | Node form in two columns: main card and the side column (the reference site's article form shows only the title; Rupal's has body, category, topics, image, tags, notes and comment settings) | `/node/add/article` | [png](05-node-add-article-drupal-reference.png) | [png](05-node-add-article-rupal.png) | [png](05-node-add-article-diff.png) |
| 06 | Field UI: field list card, cardinality pills (Rupal's article has 6 fields, the reference 3) | `/admin/structure/types/manage/article/fields` | [png](06-manage-fields-drupal-reference.png) | [png](06-manage-fields-rupal.png) | [png](06-manage-fields-diff.png) |
| 07 | Config form: card, details, labels, required marks, inputs, descriptions | `/admin/config/system/site-information` | [png](07-site-information-drupal-reference.png) | [png](07-site-information-rupal.png) | [png](07-site-information-diff.png) |
| 08 | Error message: "Site name field is required." after submitting an empty name (a failed validation; nothing is saved) | `/admin/config/system/site-information` | [png](08-error-message-drupal-reference.png) | [png](08-error-message-rupal.png) | [png](08-error-message-diff.png) |
| 09 | Table with a mini pager, scrolled to the bottom (log rows differ) | `/admin/reports/dblog` | [png](09-table-pager-drupal-reference.png) | [png](09-table-pager-rupal.png) | [png](09-table-pager-diff.png) |
| 10 | Extend: the module filter, packages as details, module rows with checkbox, name and the description details (machine name, version, requires, help and permission links) | `/admin/modules` | [png](10-extend-drupal-reference.png) | [png](10-extend-rupal.png) | [png](10-extend-diff.png) |
| 11 | Uninstall: filter, table of modules with the reasons that prevent an uninstall | `/admin/modules/uninstall` | [png](11-uninstall-drupal-reference.png) | [png](11-uninstall-rupal.png) | [png](11-uninstall-diff.png) |
| 12 | Views list: the filter card, enabled views table (name, description, machine name, displays, operations) | `/admin/structure/views` | [png](12-views-list-drupal-reference.png) | [png](12-views-list-rupal.png) | [png](12-views-list-diff.png) |
| 13 | Views UI edit: display bar (tabs, the "Add" display menu, the display actions dropbutton) | `/admin/structure/views/view/content` | [png](13-views-edit-drupal-reference.png) | [png](13-views-edit-rupal.png) | [png](13-views-edit-diff.png) |

## Pixel difference (content region)

Region x 265..1280, y 0..800 (CSS px; the sidebar is compared in [../sidebar](../sidebar/README.md)).
A pixel counts when its largest channel difference is above 48 of 255.

| Pair | Region (CSS px) | Pixels differing |
|---|---|---|
| 01-admin-people | 1015x800 | 1.26% |
| 02-admin-content | 1015x800 | 4.51% |
| 03-admin-index | 1015x800 | 0.06% |
| 04-admin-config | 1015x800 | 13.62% |
| 05-node-add-article | 1015x800 | 2.16% |
| 06-manage-fields | 1015x800 | 1.90% |
| 07-site-information | 1015x800 | 1.20% |
| 08-error-message | 1015x800 | 0.43% |
| 09-table-pager | 1015x800 | 4.36% |
| 10-extend | 1015x800 | 4.48% |
| 11-uninstall | 1015x800 | 5.35% |
| 12-views-list | 1015x800 | 4.10% |
| 13-views-edit | 1015x800 | 5.48% |

## Measured values

`getComputedStyle` and `getBoundingClientRect` (CSS px: x y width height) of the same element on
both sides, `measure.json` (elements per page: `elements.json`; selectors: `EL` in
`claro-compare.js`). Colors as hex (`/a` is the alpha). `*` marks a value that differs. Most
differing rects come from different content (column widths, row heights, the error message on
04); the selector pairs `card` on 02 and `main` on 05 name different wrapper elements on the two
sides.

| Page | Element | Property | Drupal (reference) | Rupal |
|---|---|---|---|---|
| admin-people | page | rect | `0 64 1280 672` | `0 0 1280 800` * |
| admin-people | page | background | `#fafaff` | `#fafaff` |
| admin-people | page | color | `#222330` | `#222330` |
| admin-people | page | font-size | `16px` | `16px` |
| admin-people | page | font-weight | `400` | `400` |
| admin-people | page | line-height | `24px` | `24px` |
| admin-people | topbar | rect | `0 0 1280 64` | `264 0 1016 64` * |
| admin-people | topbar | background | `#ffffff/0.80` | `#ffffff/0.80` |
| admin-people | topbar | color | `#1950d4` | `#222330` * |
| admin-people | topbar | font-size | `16px` | `16px` |
| admin-people | topbar | font-weight | `400` | `400` |
| admin-people | topbar | line-height | `24px` | `24px` |
| admin-people | topbar | padding-top | `2px` | `2px` |
| admin-people | topbar | padding-left | `280px` | `16px` * |
| admin-people | topbar | border-bottom | `1px solid #000000/0.08` | `1px solid #000000/0.08` |
| admin-people | back | rect | `280 24 94 16` | `280 24 94 16` |
| admin-people | back | color | `#545560` | `#545560` |
| admin-people | back | font-size | `13px` | `13px` |
| admin-people | back | font-weight | `400` | `400` |
| admin-people | back | line-height | `26px` | `26px` |
| admin-people | back | padding-left | `22.75px` | `22.75px` |
| admin-people | back | border-radius | `2px` | `2px` |
| admin-people | crumb | rect | `395 24 88 16` | `395 24 88 16` |
| admin-people | crumb | color | `#545560` | `#545560` |
| admin-people | crumb | font-size | `13px` | `13px` |
| admin-people | crumb | font-weight | `400` | `400` |
| admin-people | crumb | line-height | `26px` | `26px` |
| admin-people | crumb | border-radius | `2px` | `2px` |
| admin-people | action | rect | `1170 17 94 29` | `1170 17 94 29` |
| admin-people | action | background | `#015efe` | `#015efe` |
| admin-people | action | color | `#ffffff` | `#ffffff` |
| admin-people | action | font-size | `13px` | `13px` |
| admin-people | action | font-weight | `575` | `575` |
| admin-people | action | line-height | `13px` | `13px` |
| admin-people | action | padding-top | `6px` | `6px` |
| admin-people | action | padding-left | `12px` | `12px` |
| admin-people | action | border-bottom | `2px solid #015efe` | `2px solid #015efe` |
| admin-people | action | border-radius | `8px` | `8px` |
| admin-people | title | rect | `296 88 89 35` | `296 88 89 35` |
| admin-people | title | color | `#222330` | `#222330` |
| admin-people | title | font-size | `29px` | `29px` |
| admin-people | title | font-weight | `575` | `575` |
| admin-people | title | line-height | `normal` | `normal` |
| admin-people | tab | rect | `353 138 117 32` | `353 138 117 32` |
| admin-people | tab | color | `#222330` | `#222330` |
| admin-people | tab | font-size | `16px` | `16px` |
| admin-people | tab | font-weight | `525` | `525` |
| admin-people | tab | line-height | `19.2px` | `19.2px` |
| admin-people | tab | padding-top | `6px` | `6px` |
| admin-people | tab | padding-left | `12px` | `12px` |
| admin-people | tab | border-radius | `32px` | `32px` |
| admin-people | tabActive | rect | `296 137 53 33` | `296 138 53 33` * |
| admin-people | tabActive | background | `#005eff/0.15` | `#005eff/0.15` |
| admin-people | tabActive | color | `#1950d4` | `#1950d4` |
| admin-people | tabActive | font-size | `16px` | `16px` |
| admin-people | tabActive | font-weight | `525` | `525` |
| admin-people | tabActive | line-height | `19.2px` | `19.2px` |
| admin-people | tabActive | padding-top | `6px` | `6px` |
| admin-people | tabActive | padding-left | `12px` | `12px` |
| admin-people | tabActive | border-bottom | `1px solid #000000/0.00` | `1px solid #000000/0.00` |
| admin-people | tabActive | border-radius | `32px` | `32px` |
| admin-people | filters | rect | `296 194 952 190` | `296 194 952 190` |
| admin-people | filters | background | `#ffffff` | `#ffffff` |
| admin-people | filters | color | `#222330` | `#222330` |
| admin-people | filters | font-size | `16px` | `16px` |
| admin-people | filters | font-weight | `400` | `400` |
| admin-people | filters | line-height | `24px` | `24px` |
| admin-people | filters | padding-top | `8px` | `8px` |
| admin-people | filters | padding-left | `24px` | `24px` |
| admin-people | filters | border-bottom | `1px solid #000000/0.08` | `1px solid #000000/0.08` |
| admin-people | filters | border-radius | `12px` | `12px` |
| admin-people | label | rect | `321 215 377 18` | `321 215 377 18` |
| admin-people | label | color | `#222330` | `#222330` |
| admin-people | label | font-size | `14px` | `14px` |
| admin-people | label | font-weight | `525` | `525` |
| admin-people | label | line-height | `18px` | `18px` |
| admin-people | input | rect | `321 241 377 40` | `321 241 377 40` |
| admin-people | input | background | `#ffffff` | `#ffffff` |
| admin-people | input | color | `#222330` | `#222330` |
| admin-people | input | font-size | `16px` | `16px` |
| admin-people | input | font-weight | `400` | `400` |
| admin-people | input | line-height | `24px` | `24px` |
| admin-people | input | padding-top | `7px` | `7px` |
| admin-people | input | padding-left | `12px` | `12px` |
| admin-people | input | border-bottom | `1px solid #8e929c` | `1px solid #8e929c` |
| admin-people | input | border-radius | `8px` | `8px` |
| admin-people | select | rect | `706 241 114 40` | `706 241 114 40` |
| admin-people | select | background | `#ffffff` | `#ffffff` |
| admin-people | select | color | `#222330` | `#222330` |
| admin-people | select | font-size | `16px` | `16px` |
| admin-people | select | font-weight | `400` | `400` |
| admin-people | select | line-height | `24px` | `24px` |
| admin-people | select | padding-top | `7px` | `7px` |
| admin-people | select | padding-left | `12px` | `12px` |
| admin-people | select | border-bottom | `1px solid #8e929c` | `1px solid #8e929c` |
| admin-people | select | border-radius | `8px` | `8px` |
| admin-people | button | rect | `569 321 70 38` | `569 321 70 38` |
| admin-people | button | color | `#015efe` | `#015efe` |
| admin-people | button | font-size | `14px` | `14px` |
| admin-people | button | font-weight | `525` | `525` |
| admin-people | button | line-height | `14px` | `14px` |
| admin-people | button | padding-top | `10px` | `10px` |
| admin-people | button | padding-left | `16px` | `16px` |
| admin-people | button | border-bottom | `2px solid #015efe` | `2px solid #015efe` |
| admin-people | button | border-radius | `8px` | `8px` |
| admin-people | card | rect | `296 408 952 248` | `296 408 952 249` * |
| admin-people | card | background | `#ffffff` | `#ffffff` |
| admin-people | card | color | `#222330` | `#222330` |
| admin-people | card | font-size | `16px` | `16px` |
| admin-people | card | font-weight | `400` | `400` |
| admin-people | card | line-height | `24px` | `24px` |
| admin-people | card | padding-top | `24px` | `16px` * |
| admin-people | card | padding-left | `24px` | `24px` |
| admin-people | card | border-bottom | `1px solid #000000/0.08` | `1px solid #000000/0.08` |
| admin-people | card | border-radius | `12px` | `12px` |
| admin-people | th | rect | `374 425 137 56` | `374 425 129 56` * |
| admin-people | th | background | `#ffffff` | `#ffffff` |
| admin-people | th | color | `#222330` | `#222330` |
| admin-people | th | font-size | `14px` | `14px` |
| admin-people | th | font-weight | `575` | `575` |
| admin-people | th | line-height | `20px` | `20px` |
| admin-people | th | padding-top | `8px` | `8px` |
| admin-people | th | padding-left | `16px` | `16px` |
| admin-people | thActive | rect | `781 435 119 36` | `777 435 160 36` * |
| admin-people | thActive | color | `#1950d4` | `#1950d4` |
| admin-people | thActive | font-size | `14px` | `14px` |
| admin-people | thActive | font-weight | `575` | `575` |
| admin-people | thActive | line-height | `20px` | `20px` |
| admin-people | thActive | padding-top | `8px` | `8px` |
| admin-people | td | rect | `321 481 53 62` | `321 481 53 63` * |
| admin-people | td | color | `#222330` | `#222330` |
| admin-people | td | font-size | `16px` | `16px` |
| admin-people | td | font-weight | `400` | `400` |
| admin-people | td | line-height | `24px` | `24px` |
| admin-people | td | padding-top | `16px` | `16px` |
| admin-people | td | padding-left | `16px` | `16px` |
| admin-people | row | rect | `321 481 902 62` | `321 481 902 63` * |
| admin-people | row | color | `#222330` | `#222330` |
| admin-people | row | font-size | `16px` | `16px` |
| admin-people | row | font-weight | `400` | `400` |
| admin-people | row | line-height | `24px` | `24px` |
| admin-people | row | border-bottom | `1px solid #000000/0.10` | `1px solid #000000/0.10` |
| admin-people | marker | rect | `527 501 56 23` | `519 502 56 23` * |
| admin-people | marker | background | `#25a56a/0.19` | `#25a56a/0.19` |
| admin-people | marker | color | `#1d6844` | `#1d6844` |
| admin-people | marker | font-size | `12px` | `12px` |
| admin-people | marker | font-weight | `525` | `525` |
| admin-people | marker | line-height | `18px` | `18px` |
| admin-people | marker | padding-top | `1.5px` | `1.5px` |
| admin-people | marker | padding-left | `9px` | `9px` |
| admin-people | marker | border-bottom | `1px solid #000000/0.00` | `1px solid #000000/0.00` |
| admin-people | marker | border-radius | `12px` | `12px` |
| admin-people | dropbutton | rect | `1129 498 78 28` | `1125 498 79 29` * |
| admin-people | dropbutton | color | `#222330` | `#222330` |
| admin-people | dropbutton | font-size | `16px` | `16px` |
| admin-people | dropbutton | font-weight | `400` | `400` |
| admin-people | dropbutton | line-height | `24px` | `24px` |
| admin-people | dropbutton | border-bottom | `2px solid #015efe` | `2px solid #015efe` |
| admin-people | dropbutton | border-radius | `6px` | `6px` |
| admin-people | dropLink | rect | `1131 500 50 24` | `1127 501 50 24` * |
| admin-people | dropLink | color | `#015efe` | `#015efe` |
| admin-people | dropLink | font-size | `13px` | `13px` |
| admin-people | dropLink | font-weight | `525` | `525` |
| admin-people | dropLink | line-height | `12px` | `12px` |
| admin-people | dropLink | padding-top | `5px` | `5px` |
| admin-people | dropLink | padding-left | `12px` | `12px` |
| admin-people | dropLink | border-bottom | `1px solid #000000/0.00` | `1px solid #000000/0.00` |
| admin-people | dropLink | border-radius | `2px 0px 0px 2px` | `0px` * |
| admin-people | bulk | rect | `321 567 902 64` | `321 568 902 64` * |
| admin-people | bulk | background | `#0062ff/0.10` | `#0062ff/0.10` |
| admin-people | bulk | color | `#ffffff` | `#222330` * |
| admin-people | bulk | font-size | `16px` | `16px` |
| admin-people | bulk | font-weight | `400` | `400` |
| admin-people | bulk | line-height | `24px` | `24px` |
| admin-people | bulk | padding-top | `16px` | `16px` |
| admin-people | bulk | padding-left | `16px` | `16px` |
| admin-people | bulk | border-radius | `8px` | `8px` |
| admin-people | bulkButton | rect | `944 583 163 32` | `940 584 163 32` * |
| admin-people | bulkButton | background | `#015efe` | `#015efe` |
| admin-people | bulkButton | color | `#ffffff` | `#ffffff` |
| admin-people | bulkButton | font-size | `12px` | `12px` |
| admin-people | bulkButton | font-weight | `525` | `525` |
| admin-people | bulkButton | line-height | `12px` | `12px` |
| admin-people | bulkButton | padding-top | `6px` | `6px` |
| admin-people | bulkButton | padding-left | `12px` | `12px` |
| admin-people | bulkButton | border-bottom | `2px solid #015efe` | `2px solid #015efe` |
| admin-people | bulkButton | border-radius | `6px` | `6px` |
| admin-people | checkbox | rect | `337 502 21 21` | `337 502 21 21` |
| admin-people | checkbox | background | `#ffffff` | `#ffffff` |
| admin-people | checkbox | color | `#000000` | `#222330` * |
| admin-people | checkbox | font-size | `16px` | `16px` |
| admin-people | checkbox | font-weight | `400` | `400` |
| admin-people | checkbox | line-height | `24px` | `24px` |
| admin-people | checkbox | border-bottom | `1px solid #8e929c` | `1px solid #8e929c` |
| admin-people | checkbox | border-radius | `4px` | `4px` |
| admin-content | filters | rect | `296 194 952 112` | `296 194 952 112` |
| admin-content | filters | background | `#ffffff` | `#ffffff` |
| admin-content | filters | color | `#222330` | `#222330` |
| admin-content | filters | font-size | `16px` | `16px` |
| admin-content | filters | font-weight | `400` | `400` |
| admin-content | filters | line-height | `24px` | `24px` |
| admin-content | filters | padding-top | `8px` | `8px` |
| admin-content | filters | padding-left | `24px` | `24px` |
| admin-content | filters | border-bottom | `1px solid #000000/0.08` | `1px solid #000000/0.08` |
| admin-content | filters | border-radius | `12px` | `12px` |
| admin-content | card | rect | `296 194 952 689` | `296 330 952 933` * |
| admin-content | card | background | `#000000/0.00` | `#ffffff` * |
| admin-content | card | color | `#222330` | `#222330` |
| admin-content | card | font-size | `16px` | `16px` |
| admin-content | card | font-weight | `400` | `400` |
| admin-content | card | line-height | `24px` | `24px` |
| admin-content | card | padding-top | `0px` | `16px` * |
| admin-content | card | padding-left | `0px` | `24px` * |
| admin-content | card | border-bottom | `0px none #222330` | `1px solid #000000/0.08` * |
| admin-content | card | border-radius | `0px` | `12px` * |
| admin-content | thActive | rect | `944 357 151 36` | `962 365 134 36` * |
| admin-content | thActive | color | `#1950d4` | `#1950d4` |
| admin-content | thActive | font-size | `14px` | `14px` |
| admin-content | thActive | font-weight | `575` | `575` |
| admin-content | thActive | line-height | `20px` | `20px` |
| admin-content | thActive | padding-top | `8px` | `8px` |
| admin-content | row | rect | `321 403 902 62` | `321 420 902 82` * |
| admin-content | row | color | `#222330` | `#222330` |
| admin-content | row | font-size | `16px` | `16px` |
| admin-content | row | font-weight | `400` | `400` |
| admin-content | row | line-height | `24px` | `24px` |
| admin-content | row | border-bottom | `1px solid #000000/0.10` | `1px solid #000000/0.10` |
| admin-content | marker | rect | `833 423 77 23` | `854 451 77 23` * |
| admin-content | marker | background | `#25a56a/0.19` | `#25a56a/0.19` |
| admin-content | marker | color | `#1d6844` | `#1d6844` |
| admin-content | marker | font-size | `12px` | `12px` |
| admin-content | marker | font-weight | `525` | `525` |
| admin-content | marker | line-height | `18px` | `18px` |
| admin-content | marker | padding-top | `1.5px` | `1.5px` |
| admin-content | marker | padding-left | `9px` | `9px` |
| admin-content | marker | border-bottom | `1px solid #000000/0.00` | `1px solid #000000/0.00` |
| admin-content | marker | border-radius | `12px` | `12px` |
| admin-content | bulk | rect | `321 794 902 64` | `321 1174 902 64` * |
| admin-content | bulk | background | `#0062ff/0.10` | `#0062ff/0.10` |
| admin-content | bulk | color | `#ffffff` | `#222330` * |
| admin-content | bulk | font-size | `16px` | `16px` |
| admin-content | bulk | font-weight | `400` | `400` |
| admin-content | bulk | line-height | `24px` | `24px` |
| admin-content | bulk | padding-top | `16px` | `16px` |
| admin-content | bulk | padding-left | `16px` | `16px` |
| admin-content | bulk | border-radius | `8px` | `8px` |
| admin-index | title | rect | `296 88 180 35` | `296 88 180 35` |
| admin-index | title | color | `#222330` | `#222330` |
| admin-index | title | font-size | `29px` | `29px` |
| admin-index | title | font-weight | `575` | `575` |
| admin-index | title | line-height | `normal` | `normal` |
| admin-index | list | rect | `296 194 952 1037` | `296 194 952 1037` |
| admin-index | list | background | `#ffffff` | `#ffffff` |
| admin-index | list | color | `#222330` | `#222330` |
| admin-index | list | font-size | `16px` | `16px` |
| admin-index | list | font-weight | `400` | `400` |
| admin-index | list | line-height | `24px` | `24px` |
| admin-index | list | padding-top | `12px` | `12px` |
| admin-index | list | border-bottom | `1px solid #000000/0.08` | `1px solid #000000/0.08` |
| admin-index | list | border-radius | `12px` | `12px` |
| admin-index | item | rect | `309 207 926 80` | `309 207 926 80` |
| admin-index | item | color | `#222330` | `#222330` |
| admin-index | item | font-size | `16px` | `16px` |
| admin-index | item | font-weight | `400` | `400` |
| admin-index | item | line-height | `24px` | `24px` |
| admin-index | item | padding-top | `12px` | `12px` |
| admin-index | item | padding-left | `24px` | `24px` |
| admin-index | item | border-radius | `0px` | `8px` * |
| admin-index | itemTitle | rect | `333 219 862 24` | `333 221 71 20` * |
| admin-index | itemTitle | color | `#222330` | `#222330` |
| admin-index | itemTitle | font-size | `16px` | `16px` |
| admin-index | itemTitle | font-weight | `525` | `525` |
| admin-index | itemTitle | line-height | `24px` | `24px` |
| admin-index | itemDesc | rect | `333 250 862 21` | `333 250 862 21` |
| admin-index | itemDesc | color | `#545560` | `#545560` |
| admin-index | itemDesc | font-size | `14px` | `14px` |
| admin-index | itemDesc | font-weight | `400` | `400` |
| admin-index | itemDesc | line-height | `21px` | `21px` |
| admin-config | panel | rect | `296 189 452 195` | `296 295 452 195` * |
| admin-config | panel | background | `#ffffff` | `#ffffff` |
| admin-config | panel | color | `#222330` | `#222330` |
| admin-config | panel | font-size | `16px` | `16px` |
| admin-config | panel | font-weight | `400` | `400` |
| admin-config | panel | line-height | `24px` | `24px` |
| admin-config | panel | border-bottom | `1px solid #000000/0.08` | `1px solid #000000/0.08` |
| admin-config | panel | border-radius | `12px` | `12px` |
| admin-config | panelTitle | rect | `309 202 426 56` | `309 308 426 56` * |
| admin-config | panelTitle | background | `#e1eafc` | `#e1eafc` |
| admin-config | panelTitle | color | `#1950d4` | `#1950d4` |
| admin-config | panelTitle | font-size | `18px` | `18px` |
| admin-config | panelTitle | font-weight | `575` | `575` |
| admin-config | panelTitle | line-height | `24px` | `24px` |
| admin-config | panelTitle | padding-top | `16px` | `16px` |
| admin-config | panelTitle | padding-left | `24px` | `24px` |
| admin-config | panelTitle | border-radius | `8px` | `8px` |
| admin-config | item | rect | `309 270 426 101` | `309 376 426 101` * |
| admin-config | item | color | `#222330` | `#222330` |
| admin-config | item | font-size | `16px` | `16px` |
| admin-config | item | font-weight | `400` | `400` |
| admin-config | item | line-height | `24px` | `24px` |
| admin-config | item | padding-top | `12px` | `12px` |
| admin-config | item | padding-left | `24px` | `24px` |
| admin-config | item | border-radius | `0px` | `8px` * |
| admin-config | itemTitle | rect | `333 282 362 24` | `333 390 129 20` * |
| admin-config | itemTitle | color | `#222330` | `#222330` |
| admin-config | itemTitle | font-size | `16px` | `16px` |
| admin-config | itemTitle | font-weight | `525` | `525` |
| admin-config | itemTitle | line-height | `24px` | `24px` |
| admin-config | itemDesc | rect | `333 313 362 42` | `333 419 362 42` * |
| admin-config | itemDesc | color | `#545560` | `#545560` |
| admin-config | itemDesc | font-size | `14px` | `14px` |
| admin-config | itemDesc | font-weight | `400` | `400` |
| admin-config | itemDesc | line-height | `21px` | `21px` |
| node-add-article | main | rect | `321 186 542 81` | `296 161 592 1993` * |
| node-add-article | main | background | `#000000/0.00` | `#ffffff` * |
| node-add-article | main | color | `#222330` | `#222330` |
| node-add-article | main | font-size | `16px` | `16px` |
| node-add-article | main | font-weight | `400` | `400` |
| node-add-article | main | line-height | `24px` | `24px` |
| node-add-article | main | padding-top | `0px` | `24px` * |
| node-add-article | main | padding-left | `0px` | `24px` * |
| node-add-article | main | border-bottom | `0px none #222330` | `1px solid #000000/0.08` * |
| node-add-article | main | border-radius | `0px` | `12px` * |
| node-add-article | meta | rect | `920 64 360 736` | `920 64 360 736` |
| node-add-article | meta | background | `#ffffff` | `#ffffff` |
| node-add-article | meta | color | `#222330` | `#222330` |
| node-add-article | meta | font-size | `16px` | `16px` |
| node-add-article | meta | font-weight | `400` | `400` |
| node-add-article | meta | line-height | `24px` | `24px` |
| node-add-article | meta | border-bottom | `0px none #222330` | `0px solid #000000/0.08` * |
| node-add-article | metaItem | rect | `945 84 311 21` | `945 84 311 21` |
| node-add-article | metaItem | color | `#222330` | `#222330` |
| node-add-article | metaItem | font-size | `14px` | `14px` |
| node-add-article | metaItem | font-weight | `400` | `400` |
| node-add-article | metaItem | line-height | `21px` | `21px` |
| node-add-article | metaSummary | rect | `921 364 359 88` | `921 368 359 64` * |
| node-add-article | metaSummary | background | `#ffffff` | `#000000/0.00` * |
| node-add-article | metaSummary | color | `#222330` | `#222330` |
| node-add-article | metaSummary | font-size | `14px` | `14px` |
| node-add-article | metaSummary | font-weight | `525` | `525` |
| node-add-article | metaSummary | line-height | `24px` | `24px` |
| node-add-article | metaSummary | padding-top | `20px` | `20px` |
| node-add-article | metaSummary | padding-left | `48px` | `48px` |
| node-add-article | toggle | rect | `945 319 40 24` | `945 323 40 24` * |
| node-add-article | toggle | background | `#26a769` | `#26a769` |
| node-add-article | toggle | color | `#222330` | `#222330` |
| node-add-article | toggle | font-size | `16px` | `16px` |
| node-add-article | toggle | font-weight | `400` | `400` |
| node-add-article | toggle | line-height | `24px` | `24px` |
| node-add-article | toggle | border-bottom | `3px solid #000000/0.00` | `3px solid #000000/0.00` |
| node-add-article | toggle | border-radius | `12px` | `12px` |
| node-add-article | primary | rect | `321 299 69 38` | `321 2083 69 38` * |
| node-add-article | primary | background | `#015efe` | `#015efe` |
| node-add-article | primary | color | `#ffffff` | `#ffffff` |
| node-add-article | primary | font-size | `14px` | `14px` |
| node-add-article | primary | font-weight | `525` | `525` |
| node-add-article | primary | line-height | `14px` | `14px` |
| node-add-article | primary | padding-top | `10px` | `10px` |
| node-add-article | primary | padding-left | `16px` | `16px` |
| node-add-article | primary | border-bottom | `2px solid #015efe` | `2px solid #015efe` |
| node-add-article | primary | border-radius | `8px` | `8px` |
| node-add-article | button | rect | `398 299 89 38` | `0 0 0 0` * |
| node-add-article | button | color | `#015efe` | `#015efe` |
| node-add-article | button | font-size | `14px` | `14px` |
| node-add-article | button | font-weight | `525` | `525` |
| node-add-article | button | line-height | `14px` | `14px` |
| node-add-article | button | padding-top | `10px` | `10px` |
| node-add-article | button | padding-left | `16px` | `16px` |
| node-add-article | button | border-bottom | `2px solid #015efe` | `2px solid #015efe` |
| node-add-article | button | border-radius | `8px` | `8px` |
| manage-fields | action | rect | `1114 17 150 29` | `1114 17 150 29` |
| manage-fields | action | background | `#015efe` | `#015efe` |
| manage-fields | action | color | `#ffffff` | `#ffffff` |
| manage-fields | action | font-size | `13px` | `13px` |
| manage-fields | action | font-weight | `575` | `575` |
| manage-fields | action | line-height | `13px` | `13px` |
| manage-fields | action | padding-top | `6px` | `6px` |
| manage-fields | action | padding-left | `12px` | `12px` |
| manage-fields | action | border-bottom | `2px solid #015efe` | `2px solid #015efe` |
| manage-fields | action | border-radius | `8px` | `8px` |
| manage-fields | tabActive | rect | `353 137 133 33` | `353 138 133 33` * |
| manage-fields | tabActive | background | `#005eff/0.15` | `#005eff/0.15` |
| manage-fields | tabActive | color | `#1950d4` | `#1950d4` |
| manage-fields | tabActive | font-size | `16px` | `16px` |
| manage-fields | tabActive | font-weight | `525` | `525` |
| manage-fields | tabActive | line-height | `19.2px` | `19.2px` |
| manage-fields | tabActive | padding-top | `6px` | `6px` |
| manage-fields | tabActive | padding-left | `12px` | `12px` |
| manage-fields | tabActive | border-bottom | `1px solid #000000/0.00` | `1px solid #000000/0.00` |
| manage-fields | tabActive | border-radius | `32px` | `32px` |
| manage-fields | tableCard | rect | `296 194 937 393` | `296 194 952 820` * |
| manage-fields | tableCard | background | `#ffffff` | `#ffffff` |
| manage-fields | tableCard | color | `#222330` | `#222330` |
| manage-fields | tableCard | font-size | `16px` | `16px` |
| manage-fields | tableCard | font-weight | `400` | `400` |
| manage-fields | tableCard | line-height | `24px` | `24px` |
| manage-fields | tableCard | padding-top | `24px` | `16px` * |
| manage-fields | tableCard | padding-left | `24px` | `24px` |
| manage-fields | tableCard | border-bottom | `1px solid #000000/0.08` | `1px solid #000000/0.08` |
| manage-fields | tableCard | border-radius | `12px` | `12px` |
| manage-fields | th | rect | `321 211 348 53` | `321 211 348 53` |
| manage-fields | th | background | `#ffffff` | `#ffffff` |
| manage-fields | th | color | `#222330` | `#222330` |
| manage-fields | th | font-size | `14px` | `14px` |
| manage-fields | th | font-weight | `575` | `575` |
| manage-fields | th | line-height | `20px` | `20px` |
| manage-fields | th | padding-top | `16px` | `16px` |
| manage-fields | th | padding-left | `16px` | `16px` |
| manage-fields | td | rect | `321 264 348 91` | `321 264 348 88` * |
| manage-fields | td | color | `#222330` | `#222330` |
| manage-fields | td | font-size | `16px` | `16px` |
| manage-fields | td | font-weight | `400` | `400` |
| manage-fields | td | line-height | `24px` | `24px` |
| manage-fields | td | padding-top | `16px` | `16px` |
| manage-fields | td | padding-left | `16px` | `16px` |
| manage-fields | badge | rect | `337 316 64 22` | `337 313 64 22` * |
| manage-fields | badge | background | `#ffffff` | `#ffffff` |
| manage-fields | badge | color | `#545560` | `#545560` |
| manage-fields | badge | font-size | `12px` | `12px` |
| manage-fields | badge | font-weight | `600` | `600` |
| manage-fields | badge | line-height | `12px` | `12px` |
| manage-fields | badge | padding-top | `4px` | `4px` |
| manage-fields | badge | padding-left | `12px` | `12px` |
| manage-fields | badge | border-bottom | `1px solid #d4d4d8` | `1px solid #d4d4d8` |
| manage-fields | badge | border-radius | `12px` | `12px` |
| manage-fields | dropbutton | rect | `1041 296 78 28` | `1058 294 79 29` * |
| manage-fields | dropbutton | color | `#222330` | `#222330` |
| manage-fields | dropbutton | font-size | `16px` | `16px` |
| manage-fields | dropbutton | font-weight | `400` | `400` |
| manage-fields | dropbutton | line-height | `24px` | `24px` |
| manage-fields | dropbutton | border-bottom | `2px solid #015efe` | `2px solid #015efe` |
| manage-fields | dropbutton | border-radius | `6px` | `6px` |
| site-information | form | rect | `296 161 952 1112` | `296 161 952 1096` * |
| site-information | form | background | `#ffffff` | `#ffffff` |
| site-information | form | color | `#222330` | `#222330` |
| site-information | form | font-size | `16px` | `16px` |
| site-information | form | font-weight | `400` | `400` |
| site-information | form | line-height | `24px` | `24px` |
| site-information | form | padding-top | `24px` | `24px` |
| site-information | form | padding-left | `24px` | `24px` |
| site-information | form | border-bottom | `1px solid #000000/0.08` | `1px solid #000000/0.08` |
| site-information | form | border-radius | `12px` | `12px` |
| site-information | details | rect | `321 202 902 407` | `321 202 902 407` |
| site-information | details | background | `#ffffff` | `#ffffff` |
| site-information | details | color | `#222330` | `#222330` |
| site-information | details | font-size | `16px` | `16px` |
| site-information | details | font-weight | `400` | `400` |
| site-information | details | line-height | `20.72px` | `20.72px` |
| site-information | details | border-bottom | `1px solid #dedfe4` | `1px solid #dedfe4` |
| site-information | details | border-radius | `8px` | `8px` |
| site-information | summary | rect | `322 203 900 56` | `322 203 900 56` |
| site-information | summary | color | `#222330` | `#222330` |
| site-information | summary | font-size | `16px` | `16px` |
| site-information | summary | font-weight | `525` | `525` |
| site-information | summary | line-height | `16px` | `16px` |
| site-information | summary | padding-top | `20px` | `20px` |
| site-information | summary | padding-left | `44px` | `44px` |
| site-information | summary | border-radius | `1px 1px 0px 0px` | `8px 8px 0px 0px` * |
| site-information | label | rect | `342 275 860 18` | `342 275 860 18` |
| site-information | label | color | `#222330` | `#222330` |
| site-information | label | font-size | `14px` | `14px` |
| site-information | label | font-weight | `525` | `525` |
| site-information | label | line-height | `18px` | `18px` |
| site-information | input | rect | `342 301 685 40` | `342 301 684 40` * |
| site-information | input | background | `#ffffff` | `#ffffff` |
| site-information | input | color | `#222330` | `#222330` |
| site-information | input | font-size | `16px` | `16px` |
| site-information | input | font-weight | `400` | `400` |
| site-information | input | line-height | `24px` | `24px` |
| site-information | input | padding-top | `7px` | `7px` |
| site-information | input | padding-left | `12px` | `12px` |
| site-information | input | border-bottom | `1px solid #8e929c` | `1px solid #8e929c` |
| site-information | input | border-radius | `8px` | `8px` |
| site-information | description | rect | `342 437 656 17` | `342 437 656 17` |
| site-information | description | color | `#545560` | `#545560` |
| site-information | description | font-size | `13px` | `13px` |
| site-information | description | font-weight | `400` | `400` |
| site-information | description | line-height | `17px` | `17px` |
| site-information | required | rect | `342 275 860 18` | `342 275 860 18` |
| site-information | required | color | `#cc3d3d` | `#cc3d3d` |
| site-information | required | font-size | `14px` | `14px` |
| site-information | required | font-weight | `525` | `525` |
| site-information | required | line-height | `14px` | `14px` |
| site-information | primary | rect | `321 1202 162 38` | `321 1186 162 38` * |
| site-information | primary | background | `#015efe` | `#015efe` |
| site-information | primary | color | `#ffffff` | `#ffffff` |
| site-information | primary | font-size | `14px` | `14px` |
| site-information | primary | font-weight | `525` | `525` |
| site-information | primary | line-height | `14px` | `14px` |
| site-information | primary | padding-top | `10px` | `10px` |
| site-information | primary | padding-left | `16px` | `16px` |
| site-information | primary | border-bottom | `2px solid #015efe` | `2px solid #015efe` |
| site-information | primary | border-radius | `8px` | `8px` |
| error-message | message | rect | `296 161 952 89` | `296 161 952 89` |
| error-message | message | background | `#583333` | `#583333` |
| error-message | message | color | `#f39b9d` | `#f39b9d` |
| error-message | message | font-size | `16px` | `16px` |
| error-message | message | font-weight | `400` | `400` |
| error-message | message | line-height | `24px` | `24px` |
| error-message | message | padding-top | `16px` | `16px` |
| error-message | message | padding-left | `16px` | `16px` |
| error-message | message | border-bottom | `2px solid #000000/0.00` | `2px solid #000000/0.00` |
| error-message | message | border-radius | `12px` | `12px` |
| error-message | messageTitle | rect | `348 179 106 21` | `348 179 106 21` |
| error-message | messageTitle | color | `#f39b9d` | `#f39b9d` |
| error-message | messageTitle | font-size | `16px` | `16px` |
| error-message | messageTitle | font-weight | `575` | `575` |
| error-message | messageTitle | line-height | `20.8px` | `20.8px` |
| error-message | inputError | rect | `342 414 687 42` | `342 414 686 42` * |
| error-message | inputError | background | `#ffffff` | `#ffffff` |
| error-message | inputError | color | `#222330` | `#222330` |
| error-message | inputError | font-size | `16px` | `16px` |
| error-message | inputError | font-weight | `400` | `400` |
| error-message | inputError | line-height | `24px` | `24px` |
| error-message | inputError | padding-top | `7px` | `7px` |
| error-message | inputError | padding-left | `12px` | `12px` |
| error-message | inputError | border-bottom | `2px solid #cc3d3d` | `2px solid #cc3d3d` |
| error-message | inputError | border-radius | `8px` | `8px` |
| table-pager | pagerNext | rect | `780 671 32 32` | `780 672 32 32` * |
| table-pager | pagerNext | color | `#222330` | `#222330` |
| table-pager | pagerNext | font-size | `16px` | `16px` |
| table-pager | pagerNext | font-weight | `700` | `700` |
| table-pager | pagerNext | line-height | `16px` | `16px` |
| table-pager | pagerNext | padding-left | `8px` | `8px` |
| table-pager | pagerNext | border-radius | `50%` | `50%` |
| table-pager | card | rect | `296 -4715 952 5370` | `296 -3498 952 4146` * |
| table-pager | card | background | `#ffffff` | `#ffffff` |
| table-pager | card | color | `#222330` | `#222330` |
| table-pager | card | font-size | `16px` | `16px` |
| table-pager | card | font-weight | `400` | `400` |
| table-pager | card | line-height | `24px` | `24px` |
| table-pager | card | padding-top | `24px` | `16px` * |
| table-pager | card | padding-left | `24px` | `24px` |
| table-pager | card | border-bottom | `1px solid #000000/0.08` | `1px solid #000000/0.08` |
| table-pager | card | border-radius | `12px` | `12px` |
| extend | title | rect | `296 88 92 35` | `296 88 92 35` |
| extend | title | color | `#222330` | `#222330` |
| extend | title | font-size | `29px` | `29px` |
| extend | title | font-weight | `575` | `575` |
| extend | title | line-height | `normal` | `normal` |
| extend | tab | rect | `353 138 90 32` | `353 138 90 32` |
| extend | tab | color | `#222330` | `#222330` |
| extend | tab | font-size | `16px` | `16px` |
| extend | tab | font-weight | `525` | `525` |
| extend | tab | line-height | `19.2px` | `19.2px` |
| extend | tab | padding-top | `6px` | `6px` |
| extend | tab | padding-left | `12px` | `12px` |
| extend | tab | border-radius | `32px` | `32px` |
| extend | filterText | rect | `321 342 902 58` | `321 323 902 58` * |
| extend | filterText | background | `#ffffff` | `#ffffff` |
| extend | filterText | color | `#222330` | `#222330` |
| extend | filterText | font-size | `16px` | `16px` |
| extend | filterText | font-weight | `400` | `400` |
| extend | filterText | line-height | `24px` | `24px` |
| extend | filterText | padding-top | `16px` | `16px` |
| extend | filterText | padding-left | `16px` | `16px` |
| extend | filterText | border-bottom | `1px solid #8e929c` | `1px solid #8e929c` |
| extend | filterText | border-radius | `8px` | `8px` |
| extend | packageSummary | rect | `322 425 900 56` | `322 429 900 56` * |
| extend | packageSummary | color | `#222330` | `#222330` |
| extend | packageSummary | font-size | `16px` | `16px` |
| extend | packageSummary | font-weight | `525` | `525` |
| extend | packageSummary | line-height | `16px` | `16px` |
| extend | packageSummary | padding-top | `20px` | `20px` |
| extend | packageSummary | padding-left | `44px` | `44px` |
| extend | packageSummary | border-radius | `1px 1px 0px 0px` | `8px 8px 0px 0px` * |
| extend | moduleRow | rect | `342 498 860 88` | `342 501 860 87` * |
| extend | moduleRow | color | `#222330` | `#222330` |
| extend | moduleRow | font-size | `16px` | `16px` |
| extend | moduleRow | font-weight | `400` | `400` |
| extend | moduleRow | line-height | `20.72px` | `20.72px` |
| extend | moduleRow | border-bottom | `1px solid #d4d4d8` | `1px solid #d4d4d8` |
| extend | moduleName | rect | `405 515 129 20` | `407 517 191 21` * |
| extend | moduleName | color | `#222330` | `#222330` |
| extend | moduleName | font-size | `16px` | `16px` |
| extend | moduleName | font-weight | `700` | `700` |
| extend | moduleName | line-height | `20.72px` | `20.72px` |
| extend | moduleDetails | rect | `620 515 584 55` | `622 517 568 55` * |
| extend | moduleDetails | background | `#ffffff` | `#ffffff` |
| extend | moduleDetails | color | `#222330` | `#222330` |
| extend | moduleDetails | font-size | `16px` | `16px` |
| extend | moduleDetails | font-weight | `400` | `400` |
| extend | moduleDetails | line-height | `20.72px` | `20.72px` |
| extend | moduleDetails | border-bottom | `1px solid #d4d4d8` | `1px solid #d4d4d8` |
| extend | moduleDetails | border-radius | `8px` | `8px` |
| extend | moduleSummary | rect | `621 516 582 53` | `623 518 566 53` * |
| extend | moduleSummary | color | `#222330` | `#222330` |
| extend | moduleSummary | font-size | `16px` | `16px` |
| extend | moduleSummary | font-weight | `400` | `400` |
| extend | moduleSummary | line-height | `20.72px` | `20.72px` |
| extend | moduleSummary | padding-top | `16px` | `16px` |
| extend | moduleSummary | padding-left | `44px` | `44px` |
| extend | moduleSummary | border-radius | `1px` | `2px` * |
| extend | checkbox | rect | `356 515 21 21` | `358 519 21 21` * |
| extend | checkbox | background | `#eaeaea` | `#eaeaea` |
| extend | checkbox | color | `#545454` | `#545454` |
| extend | checkbox | font-size | `16px` | `16px` |
| extend | checkbox | font-weight | `400` | `400` |
| extend | checkbox | line-height | `24px` | `24px` |
| extend | checkbox | border-bottom | `1px solid #c2c2c2` | `1px solid #c2c2c2` |
| extend | checkbox | border-radius | `4px` | `4px` |
| uninstall | filterText | rect | `321 264 902 58` | `321 259 902 58` * |
| uninstall | filterText | background | `#ffffff` | `#ffffff` |
| uninstall | filterText | color | `#222330` | `#222330` |
| uninstall | filterText | font-size | `16px` | `16px` |
| uninstall | filterText | font-weight | `400` | `400` |
| uninstall | filterText | line-height | `24px` | `24px` |
| uninstall | filterText | padding-top | `16px` | `16px` |
| uninstall | filterText | padding-left | `16px` | `16px` |
| uninstall | filterText | border-bottom | `1px solid #8e929c` | `1px solid #8e929c` |
| uninstall | filterText | border-radius | `8px` | `8px` |
| uninstall | th | rect | `321 369 91 53` | `321 364 91 53` * |
| uninstall | th | background | `#ffffff` | `#ffffff` |
| uninstall | th | color | `#222330` | `#222330` |
| uninstall | th | font-size | `14px` | `14px` |
| uninstall | th | font-weight | `575` | `575` |
| uninstall | th | line-height | `20px` | `20px` |
| uninstall | th | padding-top | `16px` | `16px` |
| uninstall | th | padding-left | `16px` | `16px` |
| uninstall | moduleRow | rect | `-` | `321 417 902 57` * |
| uninstall | moduleRow | background | `-` | `#000000/0.00` * |
| uninstall | moduleRow | color | `-` | `#222330` * |
| uninstall | moduleRow | font-size | `-` | `16px` * |
| uninstall | moduleRow | font-weight | `-` | `400` * |
| uninstall | moduleRow | line-height | `-` | `20.72px` * |
| uninstall | moduleRow | border-bottom | `-` | `1px solid #d4d4d8` * |
| uninstall | moduleName | rect | `-` | `424 435 202 21` * |
| uninstall | moduleName | background | `-` | `#000000/0.00` * |
| uninstall | moduleName | color | `-` | `#222330` * |
| uninstall | moduleName | font-size | `-` | `16px` * |
| uninstall | moduleName | font-weight | `-` | `400` * |
| uninstall | moduleName | line-height | `-` | `20.72px` * |
| uninstall | checkbox | rect | `337 441 21 21` | `337 436 21 21` * |
| uninstall | checkbox | background | `#ffffff` | `#ffffff` |
| uninstall | checkbox | color | `#000000` | `#222330` * |
| uninstall | checkbox | font-size | `16px` | `16px` |
| uninstall | checkbox | font-weight | `400` | `400` |
| uninstall | checkbox | line-height | `24px` | `24px` |
| uninstall | checkbox | border-bottom | `1px solid #8e929c` | `1px solid #8e929c` |
| uninstall | checkbox | border-radius | `4px` | `4px` |
| views-list | action | rect | `1169 17 95 29` | `1169 17 95 29` |
| views-list | action | background | `#015efe` | `#015efe` |
| views-list | action | color | `#ffffff` | `#ffffff` |
| views-list | action | font-size | `13px` | `13px` |
| views-list | action | font-weight | `575` | `575` |
| views-list | action | line-height | `13px` | `13px` |
| views-list | action | padding-top | `6px` | `6px` |
| views-list | action | padding-left | `12px` | `12px` |
| views-list | action | border-bottom | `2px solid #015efe` | `2px solid #015efe` |
| views-list | action | border-radius | `8px` | `8px` |
| views-list | viewsCard | rect | `296 194 952 1070` | `296 194 952 1272` * |
| views-list | viewsCard | background | `#ffffff` | `#ffffff` |
| views-list | viewsCard | color | `#222330` | `#222330` |
| views-list | viewsCard | font-size | `16px` | `16px` |
| views-list | viewsCard | font-weight | `400` | `400` |
| views-list | viewsCard | line-height | `24px` | `24px` |
| views-list | viewsCard | padding-top | `24px` | `24px` |
| views-list | viewsCard | padding-left | `24px` | `24px` |
| views-list | viewsCard | border-bottom | `1px solid #000000/0.08` | `1px solid #000000/0.08` |
| views-list | viewsCard | border-radius | `12px` | `12px` |
| views-list | viewsFilter | rect | `321 243 685 40` | `321 243 685 40` |
| views-list | viewsFilter | background | `#ffffff` | `#ffffff` |
| views-list | viewsFilter | color | `#222330` | `#222330` |
| views-list | viewsFilter | font-size | `16px` | `16px` |
| views-list | viewsFilter | font-weight | `400` | `400` |
| views-list | viewsFilter | line-height | `24px` | `24px` |
| views-list | viewsFilter | padding-top | `7px` | `7px` |
| views-list | viewsFilter | padding-left | `12px` | `12px` |
| views-list | viewsFilter | border-bottom | `1px solid #8e929c` | `1px solid #8e929c` |
| views-list | viewsFilter | border-radius | `8px` | `8px` |
| views-list | th | rect | `321 368 150 53` | `321 367 128 53` * |
| views-list | th | background | `#ffffff` | `#ffffff` |
| views-list | th | color | `#222330` | `#222330` |
| views-list | th | font-size | `14px` | `14px` |
| views-list | th | font-weight | `575` | `575` |
| views-list | th | line-height | `20px` | `20px` |
| views-list | th | padding-top | `16px` | `16px` |
| views-list | th | padding-left | `16px` | `16px` |
| views-list | viewsName | rect | `337 452 62 20` | `337 463 85 20` * |
| views-list | viewsName | color | `#222330` | `#222330` |
| views-list | viewsName | font-size | `16px` | `16px` |
| views-list | viewsName | font-weight | `700` | `700` |
| views-list | viewsName | line-height | `24px` | `24px` |
| views-list | td | rect | `321 421 150 82` | `321 420 128 106` * |
| views-list | td | color | `#222330` | `#222330` |
| views-list | td | font-size | `16px` | `16px` |
| views-list | td | font-weight | `400` | `400` |
| views-list | td | line-height | `24px` | `24px` |
| views-list | td | padding-top | `16px` | `16px` |
| views-list | td | padding-left | `16px` | `16px` |
| views-list | dropbutton | rect | `1129 448 78 28` | `1128 459 79 29` * |
| views-list | dropbutton | color | `#222330` | `#222330` |
| views-list | dropbutton | font-size | `16px` | `16px` |
| views-list | dropbutton | font-weight | `400` | `400` |
| views-list | dropbutton | line-height | `24px` | `24px` |
| views-list | dropbutton | border-bottom | `2px solid #015efe` | `2px solid #015efe` |
| views-list | dropbutton | border-radius | `6px` | `6px` |
| views-edit | displayTop | rect | `322 248 885 66` | `321 238 902 78` * |
| views-edit | displayTop | background | `#e1eafc` | `#e1eafc` |
| views-edit | displayTop | color | `#222330` | `#222330` |
| views-edit | displayTop | font-size | `16px` | `16px` |
| views-edit | displayTop | font-weight | `400` | `400` |
| views-edit | displayTop | line-height | `24px` | `24px` |
| views-edit | displayTop | padding-top | `16px` | `12px` * |
| views-edit | displayTop | padding-left | `12px` | `12px` |
| views-edit | displayTop | border-radius | `12px 12px 0px 0px` | `12px 12px 0px 0px` |
| views-edit | displayTab | rect | `340 264 68 37` | `334 260 68 37` * |
| views-edit | displayTab | background | `#015efe` | `#015efe` |
| views-edit | displayTab | color | `#fafaff` | `#ffffff` * |
| views-edit | displayTab | font-size | `13px` | `13px` |
| views-edit | displayTab | font-weight | `625` | `625` |
| views-edit | displayTab | line-height | `17.3329px` | `17px` * |
| views-edit | displayTab | padding-top | `8px` | `8px` |
| views-edit | displayTab | padding-left | `16px` | `16px` |
| views-edit | displayTab | border-bottom | `2px solid #000000/0.00` | `2px solid #000000/0.00` |
| views-edit | displayTab | border-radius | `4px` | `4px` |
| views-edit | displayAdd | rect | `419 264 62 37` | `414 259 62 37` * |
| views-edit | displayAdd | color | `#015efe` | `#015efe` |
| views-edit | displayAdd | font-size | `13px` | `13px` |
| views-edit | displayAdd | font-weight | `625` | `625` |
| views-edit | displayAdd | line-height | `17.3329px` | `17px` * |
| views-edit | displayAdd | padding-top | `8px` | `8px` |
| views-edit | displayAdd | padding-left | `16px` | `16px` |
| views-edit | displayAdd | border-bottom | `2px solid #015efe` | `2px solid #015efe` |
| views-edit | displayAdd | border-radius | `4px` | `4px` |
| views-edit | displayActions | rect | `979 339 204 28` | `999 340 205 29` * |
| views-edit | displayActions | color | `#222330` | `#222330` |
| views-edit | displayActions | font-size | `16px` | `16px` |
| views-edit | displayActions | font-weight | `400` | `400` |
| views-edit | displayActions | line-height | `20px` | `24px` * |
| views-edit | displayActions | border-bottom | `0px none #222330` | `2px solid #015efe` * |
| views-edit | displayActions | border-radius | `2px` | `6px` * |

## Not like Claro (by design or not ported)

| Item | Drupal 12 (Claro) | Rupal |
|---|---|---|
| Messages | dismiss button (JS) | no dismiss button |
| Node form details | summaries under the title ("Not in menu", "No alias", Drupal's JS) | title only |
| Node form | "Show/hide sidebar" button in the top bar; Menu settings shown | no toggle; the Menu settings details is hidden in Rupal's markup (`hidden`) on this site |
| Tables | sticky header, responsive priority columns | plain header; the table scrolls in its card on narrow screens |
| dblog | severity icons per row | none |
| Fonts | Inter with metric-adjusted fallbacks; `font-variation-settings` | Inter 4.1 (same file as the sidebar), `system-ui` fallback |
| Top bar | fixed, full width under the sidebar | sticky inside the page column (same position and look) |
| Active sidebar item on a sub page | e.g. Configuration on its pages | the sidebar is not part of this work |

axe-core (WCAG 2.x A/AA): 0 violations on the 13 pages and on the status message page, light and
dark, 1280 and 390 wide; and on the 36 pages of `scripts/screenshots-rupal.js`
([README](../README.md)). Keyboard focus: a 3px `#0376e9` ring with a 1px gap, as measured on
Claro's inputs and buttons.
