# Rupal Admin sidebar next to Drupal 12's Navigation sidebar

The owner asked (2026-12-03) that the sidebar of Rupal's admin theme `rupal_admin` looks very much
like Drupal 12's administration sidebar (the Navigation module on Claro) in the browser. Rupal's
sidebar is written for Rupal: its own Jinja2 templates (`menu--content`, `menu--admin`,
`menu--account`, `navigation-macros`, `page.html.jinja`), CSS (`css/admin.css`), plain JS
(`js/admin.js`) and icons (`scripts/rupal-ui/admin-icons.py`, own drawings as CSS masks). No
Drupal template, CSS, JS, SVG or font file is copied. The values below were measured with
`getComputedStyle` on the PHP reference site and written as Rupal's own CSS.

- **Font:** Inter 4.1 from its upstream release (github.com/rsms/inter, `web/InterVariable.woff2`,
  SIL Open Font License 1.1; license and checksum in `themes/rupal_admin/files/fonts/InterVariable.LICENSE.txt`,
  noted). Drupal's sidebar uses Inter too.
- **Logo:** Rupal's "R" mark (the favicon's glyph) in a 40px blue square, not Drupal's drop.
- **Dark mode:** Rupal's own colors (Drupal's light values are used in light mode only).

`*-drupal-reference.png` are screenshots of the PHP reference site (admin logged in, read-only;
the collapsed state lives in the browser only), for visual reference only. `*-rupal.png` are Rupal
on the scratch site of `scripts/rupal-ui/site.sh` (`standard` on SQLite, the Rupal themes, the
embedded theme files). `*-diff.png`: the pixels that differ (red) over the faded Rupal image.
Viewport 1280x800 (mobile 390x844), device scale factor 2, page `/admin/content`.

Made by:

```
node scripts/rupal-ui/sidebar-compare.js --drupal http://rupal-ref.ddev.site --rupal http://127.0.0.1:<port>
python3 scripts/rupal-ui/sidebar-diff.py      # both tables below, *-diff.png
```

## Pairs

| # | State | Drupal 12 (reference) | Rupal | Diff |
|---|---|---|---|---|
| 01 | Expanded, `/admin/content` (Content active) | [png](01-expanded-drupal-reference.png) | [png](01-expanded-rupal.png) | [png](01-expanded-diff.png) |
| 02 | Submenu open: "Structure" flyout | [png](02-submenu-structure-drupal-reference.png) | [png](02-submenu-structure-rupal.png) | [png](02-submenu-structure-diff.png) |
| 03 | Collapsed to icons | [png](03-collapsed-drupal-reference.png) | [png](03-collapsed-rupal.png) | [png](03-collapsed-diff.png) |
| 04 | Hover on "Blocks", "Content" active | [png](04-hover-active-drupal-reference.png) | [png](04-hover-active-rupal.png) | [png](04-hover-active-diff.png) |
| 05 | Mobile drawer open (390 wide) | [png](05-mobile-drawer-drupal-reference.png) | [png](05-mobile-drawer-rupal.png) | [png](05-mobile-drawer-diff.png) |
| 06 | Collapsed, tooltip on hover | [png](06-collapsed-tooltip-drupal-reference.png) | [png](06-collapsed-tooltip-rupal.png) | [png](06-collapsed-tooltip-diff.png) |
| 07 | Collapsed, "Structure" flyout | [png](07-collapsed-flyout-drupal-reference.png) | [png](07-collapsed-flyout-rupal.png) | [png](07-collapsed-flyout-diff.png) |
| 08 | Keyboard focus on "Blocks" | [png](08-focus-drupal-reference.png) | [png](08-focus-rupal.png) | [png](08-focus-diff.png) |

## Pixel difference (sidebar region only)

A pixel counts when its largest channel difference is above 48 of 255. What differs: the icons
(Rupal's own drawings), the logo, the account item's label ("My account" instead of the user
name), and in 05 the page behind the overlay (x 313–390). In 06 the region is the collapsed
sidebar and the tooltip; the page around the tooltip is not counted (`PAGE` in `sidebar-diff.py`).
The narrow collapsed states (03, 06) have a higher share because icons fill most of a 73px column.

| Pair | Region (CSS px) | Pixels differing |
|---|---|---|
| 01-expanded | 265x800 | 1.59% |
| 02-submenu-structure | 521x800 | 1.02% |
| 03-collapsed | 73x800 | 5.32% |
| 04-hover-active | 265x800 | 1.71% |
| 05-mobile-drawer | 390x844 | 1.74% |
| 06-collapsed-tooltip | 130x800 | 5.15% |
| 07-collapsed-flyout | 329x800 | 1.41% |
| 08-focus | 265x800 | 1.59% |

## Measured values

`getComputedStyle` and `getBoundingClientRect` (CSS px: x y width height), `measure.json`. `*` marks a value that differs.

| State | Element | Property | Drupal (reference) | Rupal |
|---|---|---|---|---|
| expanded | sidebar | rect | `0 0 265 800` | `0 0 265 800` |
| expanded | sidebar | bgHex | `#ffffff` | `#ffffff` |
| expanded | sidebar | font-family | `inter, "Inter Fallback Helvetica Neue", "Inter Fallback Arial", sans-serif` | `Inter, system-ui, -apple-system, "Segoe UI", Roboto, "Helvetica Neue", Arial, sans-serif` * |
| expanded | sidebar | transition | `width 0.15s ease-out` | `all` * |
| expanded | edge | border-right | `1px solid lch(0 0 none / 0.08)` | `1px solid rgba(0, 0, 0, 0.08)` * |
| expanded | logo | rect | `16 16 40 40` | `16 16 40 40` |
| expanded | logo | border-radius | `8px` | `8px` |
| expanded | item | rect | `16 116 232 40` | `16 116 232 40` |
| expanded | item | colorHex | `#222330` | `#222330` |
| expanded | item | font-size | `14px` | `14px` |
| expanded | item | font-weight | `400` | `700` * |
| expanded | item | font-variation-settings | `"wght" 700` | `normal` * |
| expanded | item | line-height | `16px` | `16px` |
| expanded | item | padding-top | `10px` | `10px` |
| expanded | item | padding-left | `10px` | `10px` |
| expanded | item | gap | `8px` | `8px` |
| expanded | item | border-radius | `8px` | `8px` |
| expanded | icon | rect | `26 126 20 20` | `26 126 20 20` |
| expanded | active | bgHex | `#edeff5` | `#edeff5` |
| expanded | active | colorHex | `#015efe` | `#015efe` |
| expanded | chevron | rect | `222 325 16 16` | `222 325 16 16` |
| expanded | footer | rect | `0 631 265 169` | `0 631 264 57` * |
| expanded | footer | border-top | `1px solid rgb(212, 212, 216)` | `1px solid rgb(212, 212, 216)` |
| expanded | collapse | rect | `18 748 36 36` | `18 748 36 36` |
| expanded | collapse | border-top | `1px solid rgb(184, 193, 208)` | `1px solid rgb(184, 193, 208)` |
| expanded | collapse | border-radius | `50%` | `50%` |
| hover | item | bgHex | `#edeff5` | `#edeff5` |
| hover | item | colorHex | `#1950d4` | `#1950d4` |
| hover | item | outline | `rgb(148, 187, 255) solid 2px` | `rgb(148, 187, 255) solid 2px` |
| focus | item | bgHex | `#000000/0.00` | `#000000/0.00` |
| focus | item | colorHex | `#015efe` | `#015efe` |
| focus | item | outline | `rgb(0, 125, 250) solid 2px` | `rgb(0, 125, 250) solid 2px` |
| submenu | parent | colorHex | `#015efe` | `#015efe` |
| submenu | parent | outline | `rgb(0, 125, 250) solid 2px` | `rgb(0, 125, 250) solid 2px` |
| submenu | flyout | rect | `265 64 256 736` | `265 64 256 736` |
| submenu | flyout | bgHex | `#ffffff` | `#ffffff` |
| submenu | flyout | padding-top | `16px` | `16px` |
| submenu | flyout | box-shadow | `rgba(0, 0, 0, 0.2) 0px 0px 72px 0px, rgba(0, 0, 0, 0.04) 0px 0px 8px 0px, rgba(0, 0, 0, 0.06) 0px 0px 40px 0px` | `rgba(0, 0, 0, 0.2) 0px 0px 72px 0px, rgba(0, 0, 0, 0.04) 0px 0px 8px 0px, rgba(0, 0, 0, 0.06) 0px 0px 40px 0px` |
| submenu | flyoutTitle | rect | `282 81 222 40` | `282 81 222 40` |
| submenu | flyoutTitle | colorHex | `#1950d4` | `#1950d4` |
| submenu | flyoutTitle | font-size | `18px` | `18px` |
| submenu | flyoutTitle | line-height | `24px` | `24px` |
| submenu | flyoutTitle | padding-left | `16px` | `16px` |
| submenu | subItem | rect | `282 129 222 40` | `282 129 222 40` |
| submenu | subItem | font-size | `14px` | `14px` |
| submenu | subItem | padding-left | `16px` | `16px` |
| collapsed | sidebar | rect | `0 0 73 800` | `0 0 73 800` |
| collapsed | item | rect | `16 116 40 40` | `16 116 40 40` |
| collapsedHover | tooltip | rect | `62 119 64.4 34` | `62 119 64.4 34` |
| collapsedHover | tooltip | bgHex | `#222330` | `#222330` |
| collapsedHover | tooltip | colorHex | `#ffffff` | `#ffffff` |
| collapsedHover | tooltip | font-size | `12px` | `12px` |
| collapsedHover | tooltip | font-weight | `525` | `525` |
| collapsedHover | tooltip | padding-left | `12px` | `12px` |
| collapsedHover | tooltip | border-radius | `6px` | `6px` |
| mobileClosed | bar | rect | `0 0 390 49` | `0 0 390 49` |
| mobileClosed | bar | bgHex | `#edeff5` | `#edeff5` |
| mobileOpen | sidebar | rect | `0 0 313 844` | `0 0 313 844` |
| mobileOpen | sidebar | transition | `visibility 0.15s ease-out, transform 0.15s ease-out` | `all` * |
| mobileOpen | overlay | rect | `0 0 390 844` | `0 0 390 844` |
| mobileOpen | overlay | bgHex | `#000000/0.14` | `#000000/0.14` |

Differences that remain (by design or not ported):

| Item | Drupal 12 | Rupal |
|---|---|---|
| Item weight | `font-weight: 400` + `font-variation-settings: "wght" 700` | `font-weight: 700` (the same instance of the variable font) |
| Font stack after Inter | Drupal's metric-adjusted fallbacks | `system-ui` stack |
| Transitions | always declared | declared only while a toggle runs (`html.r-sidebar-anim`); same durations (0.15s ease-out) |
| Footer box | one element: Help, user, collapse button | Help is the sticky end of the administration menu; account and collapse button are the footer (same positions: Help y=648, account y=692, button y=748) |
| Account item | the user name, flyout "View profile / Edit profile / Log out" (navigation-user-links) | "My account", flyout with the account menu ("My account", "Log out"); templates get no user name |
| Logo, icons | Drupal's | Rupal's own |
| Top bar | "Back to site / Administration" and page actions | Rupal's header (site name); not part of this work |

Behavior: an item with children is a `details` element (works without JS); with JS one flyout is
open at a time, Escape closes it and returns focus, a click outside closes it. Collapse/expand is
remembered in `localStorage` (`rupal.admin.sidebar`) and applied before the first paint. Below
64rem the sidebar is a drawer (top bar button "Expand sidebar", close button, overlay, Escape;
page scroll locked; children open below their item). axe-core (WCAG 2.x A/AA) reports 0
violations in the states expanded, flyout with accordion, collapsed, mobile closed and mobile
open, light and dark.
