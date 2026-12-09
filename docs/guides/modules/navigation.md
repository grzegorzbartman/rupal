# navigation (render part)

Crate `modules/navigation` (`rupal-module-navigation`). It renders the left sidebar and the top
bar of logged-in pages for users with `access navigation`, as PHP does on default_admin.

## Flow

1. `page_top()` (`hook_page_top()`) adds two placeholders: `navigation.renderer:doBuildNavigation`
   (cache keys `navigation`, `navigation`) and `navigation.renderer:doBuildTopBar` (keys
   `navigation`, `top_bar`; the element bubbles `user.permissions`). Both deny BigPipe.
2. `request_callbacks()` registers the lazy builders for the request.
3. The sidebar (`build_navigation()`): section 0 of config `navigation.block_layout`, read as
   layout_builder `Section`s (components by region `content`, `footer`, by weight), built as
   PHP's render array: the `navigation` layout (`#theme navigation`, `#settings`, the
   `navigation/navigation.layout` library, `content_top`), one `block__navigation` element per
   block (`BlockComponentRenderArray` + `NavigationLayout::build()`), and the block content:
   `navigation_menu:<menu>` (`level`, `depth`; tree load, access, `addSecondLevelOverviewLinks()`,
   index and sort, `navigationMenuLinkTreeAlter()`; `#theme navigation_menu__<menu>` with the
   `#items` of `NavigationMenuLinkTree::build()`: `url` objects, `original_link.pluginId`,
   `icon`), `navigation_link` (an `internal:` path), `navigation_user` (a nested placeholder
   `NavigationUserBlock::buildLinks`, cache key `navigation_user_block`, contexts
   `user.roles:authenticated`, `user`).
4. The top bar (`top_bar::build()`): `#theme top_bar` with the regions of
   `TopBar::preRenderTopBar()`: `context.page_context` (`PageContext::build()`: the
   `navigation:title` and `navigation:badge` components of the route's content entity) and
   `actions.page_actions` (`PageActions::build()`: `#theme top_bar_page_actions`, the featured edit
   task). default_admin's `preprocessTopBar()` is ported as `preprocess_top_bar_default_admin()`:
   PHP renders the local actions block and the breadcrumb block inside the preprocess; Rupal's
   lazy builder computes them (local actions render array, form actions of content forms, the
   breadcrumb of default_admin `preprocessBreadcrumb()` printed by
   `@default_admin/navigation/breadcrumb.html.twig`) and passes them in `#rupal_default_admin_*`
   element properties; the template prints them.
5. Preprocess callbacks registered by the crate (`render_setup()`, a `RenderSetup` hook):
   `default_admin_preprocess_navigation`, `NavigationThemeHooks:preprocessTopBar`,
   `default_admin_preprocess_top_bar`. `preprocessLayout` is layout_discovery's.

## Templates

PHP's own files render the markup: `layouts/navigation.html.twig`,
`block--navigation.html.twig`, `navigation-menu.html.twig`, `top-bar-page-actions.html.twig`,
`top-bar-page-action.html.twig`, `logo.svg.twig`, default_admin's `navigation/top-bar.html.twig`
and `navigation/breadcrumb.html.twig`, the components `navigation:toolbar-button`,
`navigation:title`, `navigation:badge` (rupal-twig's component loader) and the `navigation` icon
pack (`icon()`, `#type icon`). Theme overrides of these templates work like any template. Twig
`random()` IDs are masked by the harness.

The cacheability of the two lazy builders is still set on their root element (the values PHP
bubbles), not bubbled from the parts.

## Check

`scripts/parity-html-admin.sh` (docs/guides/page.md): 49/49 pages equal (HTML and asset tags,
two runs, 2026-12-03). Render cache items: `reference/render-cache-dump.php` and
`scripts/render-cache-cids.py` (not re-run).

## Not ported

Custom logos (`navigation.settings:logo`), the layout form, the shortcuts block.
`hook_navigation_content_top()` has the two core implementations only: the workspaces item and
demo_umami's "intended for demonstration purposes" warning (`DemoUmamiHooks::navigationContentTop()`,
`navigation__messages` with the `navigation:message` component). The workspaces entry of the sidebar (`WorkspacesLazyBuilder::renderNavigationLinks`) is
ported (`src/lib.rs`).
