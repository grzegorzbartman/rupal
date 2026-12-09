//! Rupal's base and front-end theme `rupal_base`: Jinja2 templates for the render elements and theme hooks, the
//! design tokens and base CSS, htmx and Rupal's small plain JS modules.
//! Data only: `rupal-template` reads these constants. Every file below
//! `files/` is Rupal's own (none is copied from Drupal); `htmx.min.js` is
//! the htmx 2 release (Zero-Clause BSD, `files/js/htmx.LICENSE.txt`);
//! `prosemirror.min.js` is the ProseMirror bundle of Rupal's rich text
//! editor (MIT, `files/js/prosemirror.LICENSE.txt`),
//! loaded on demand by `js/editor.js`, not listed in [`SCRIPTS`].
//!
//! The Navigation sidebar of `rupal_admin` and `rupal_front`
//! (`templates/navigation-sidebar.html.jinja`, the `menu--*--navigation`
//! templates, `css/sidebar.css`, `js/sidebar.js`) is here so both themes use one copy. Its font
//! `fonts/InterVariable.woff2` is Inter 4.1 from its upstream release (SIL
//! OFL 1.1, `fonts/InterVariable.LICENSE.txt`).
//!
//! After adding or removing a file below `files/`, run
//! `scripts/theme-files.py` (it rewrites [`FILES`]).

/// Machine name.
pub const NAME: &str = "rupal_base";
/// Label.
pub const LABEL: &str = "Rupal Base";
/// Description.
pub const DESCRIPTION: &str =
    "Rupal's base theme: templates for all render elements, design tokens, forms and tables.";
/// No base theme.
pub const BASE_THEME: Option<&str> = None;

/// Regions (machine name, label).
pub const REGIONS: &[(&str, &str)] = &[
    ("header", "Header"),
    ("primary_menu", "Primary menu"),
    ("secondary_menu", "Secondary menu"),
    ("breadcrumb", "Breadcrumb"),
    ("highlighted", "Highlighted"),
    ("content_above", "Content above"),
    ("help", "Help"),
    ("content", "Content"),
    ("sidebar", "Sidebar"),
    ("footer", "Footer"),
    ("page_top", "Page top"),
    ("page_bottom", "Page bottom"),
];

/// Stylesheets (below `files/`).
pub const STYLESHEETS: &[&str] = &["css/base.css", "css/editor.css", "css/sidebar.css"];
/// Scripts (below `files/`), `defer`, in this order: htmx, the module
/// loader `rupal.js`, then one small module per client behavior.
pub const SCRIPTS: &[&str] = &[
    "js/htmx.min.js",
    "js/rupal.js",
    "js/ajax.js",
    "js/states.js",
    "js/tabledrag.js",
    "js/machine-name.js",
    "js/autocomplete.js",
    "js/vertical-tabs.js",
    "js/password.js",
    "js/table-filter.js",
    "js/editor.js",
    "js/sidebar.js",
];
/// Scripts (below `files/`) loaded with `async`: they run while the page
/// streams (BigPipe placeholders).
pub const ASYNC_SCRIPTS: &[&str] = &["js/bigpipe.js"];
/// More libraries besides `global`: (name,
/// stylesheets, scripts). None.
pub const LIBRARIES: &[(&str, &[&str], &[&str])] = &[];

/// Block placements: (id, plugin, provider, region, weight, label, label
/// visible, settings).
#[allow(clippy::type_complexity)]
pub const BLOCKS: &[(&str, &str, &str, &str, i64, &str, bool, &[(&str, &str)])] = &[
    (
        "branding",
        "system_branding_block",
        "system",
        "header",
        0,
        "Site branding",
        false,
        &[
            ("use_site_logo", "false"),
            ("use_site_name", "true"),
            ("use_site_slogan", "true"),
        ],
    ),
    (
        "main_menu",
        "system_menu_block:main",
        "system",
        "primary_menu",
        0,
        "Main navigation",
        false,
        &[
            ("level", "1"),
            ("depth", "1"),
            ("expand_all_items", "false"),
        ],
    ),
    (
        "account_menu",
        "system_menu_block:account",
        "system",
        "secondary_menu",
        0,
        "User account menu",
        false,
        &[
            ("level", "1"),
            ("depth", "1"),
            ("expand_all_items", "false"),
        ],
    ),
    (
        "breadcrumbs",
        "system_breadcrumb_block",
        "system",
        "breadcrumb",
        0,
        "Breadcrumbs",
        false,
        &[],
    ),
    (
        "messages",
        "system_messages_block",
        "system",
        "highlighted",
        0,
        "Status messages",
        false,
        &[],
    ),
    (
        "page_title",
        "page_title_block",
        "core",
        "content_above",
        0,
        "Page title",
        false,
        &[],
    ),
    (
        "local_tasks",
        "local_tasks_block",
        "core",
        "content_above",
        10,
        "Tabs",
        false,
        &[("primary", "true"), ("secondary", "true")],
    ),
    (
        "local_actions",
        "local_actions_block",
        "core",
        "content_above",
        20,
        "Primary admin actions",
        false,
        &[],
    ),
    ("help", "help_block", "help", "help", 0, "Help", false, &[]),
    (
        "content",
        "system_main_block",
        "system",
        "content",
        0,
        "Main page content",
        false,
        &[],
    ),
    (
        "powered",
        "system_powered_by_block",
        "system",
        "footer",
        0,
        "Powered by",
        false,
        &[],
    ),
];

/// The embedded files: path below `files/` => bytes (written by
/// `scripts/theme-files.py`).
pub static FILES: &[(&str, &[u8])] = &[
    ("css/base.css", include_bytes!("../files/css/base.css")),
    ("css/editor.css", include_bytes!("../files/css/editor.css")),
    (
        "css/sidebar.css",
        include_bytes!("../files/css/sidebar.css"),
    ),
    (
        "fonts/InterVariable.LICENSE.txt",
        include_bytes!("../files/fonts/InterVariable.LICENSE.txt"),
    ),
    (
        "fonts/InterVariable.woff2",
        include_bytes!("../files/fonts/InterVariable.woff2"),
    ),
    (
        "images/favicon.ico",
        include_bytes!("../files/images/favicon.ico"),
    ),
    (
        "images/favicon.svg",
        include_bytes!("../files/images/favicon.svg"),
    ),
    (
        "images/image-removed.svg",
        include_bytes!("../files/images/image-removed.svg"),
    ),
    ("js/ajax.js", include_bytes!("../files/js/ajax.js")),
    (
        "js/autocomplete.js",
        include_bytes!("../files/js/autocomplete.js"),
    ),
    ("js/bigpipe.js", include_bytes!("../files/js/bigpipe.js")),
    ("js/editor.js", include_bytes!("../files/js/editor.js")),
    (
        "js/htmx.LICENSE.txt",
        include_bytes!("../files/js/htmx.LICENSE.txt"),
    ),
    ("js/htmx.min.js", include_bytes!("../files/js/htmx.min.js")),
    (
        "js/machine-name.js",
        include_bytes!("../files/js/machine-name.js"),
    ),
    ("js/password.js", include_bytes!("../files/js/password.js")),
    (
        "js/prosemirror.LICENSE.txt",
        include_bytes!("../files/js/prosemirror.LICENSE.txt"),
    ),
    (
        "js/prosemirror.min.js",
        include_bytes!("../files/js/prosemirror.min.js"),
    ),
    ("js/rupal.js", include_bytes!("../files/js/rupal.js")),
    ("js/sidebar.js", include_bytes!("../files/js/sidebar.js")),
    ("js/states.js", include_bytes!("../files/js/states.js")),
    (
        "js/table-filter.js",
        include_bytes!("../files/js/table-filter.js"),
    ),
    (
        "js/tabledrag.js",
        include_bytes!("../files/js/tabledrag.js"),
    ),
    (
        "js/vertical-tabs.js",
        include_bytes!("../files/js/vertical-tabs.js"),
    ),
    (
        "templates/admin-block-content.html.jinja",
        include_bytes!("../files/templates/admin-block-content.html.jinja"),
    ),
    (
        "templates/admin-block.html.jinja",
        include_bytes!("../files/templates/admin-block.html.jinja"),
    ),
    (
        "templates/admin-page.html.jinja",
        include_bytes!("../files/templates/admin-page.html.jinja"),
    ),
    (
        "templates/announcements-feed-admin.html.jinja",
        include_bytes!("../files/templates/announcements-feed-admin.html.jinja"),
    ),
    (
        "templates/announcements-feed.html.jinja",
        include_bytes!("../files/templates/announcements-feed.html.jinja"),
    ),
    (
        "templates/big-pipe-interface-preview.html.jinja",
        include_bytes!("../files/templates/big-pipe-interface-preview.html.jinja"),
    ),
    (
        "templates/block--help-block.html.jinja",
        include_bytes!("../files/templates/block--help-block.html.jinja"),
    ),
    (
        "templates/block--local-actions-block.html.jinja",
        include_bytes!("../files/templates/block--local-actions-block.html.jinja"),
    ),
    (
        "templates/block--local-tasks-block.html.jinja",
        include_bytes!("../files/templates/block--local-tasks-block.html.jinja"),
    ),
    (
        "templates/block--page-title-block.html.jinja",
        include_bytes!("../files/templates/block--page-title-block.html.jinja"),
    ),
    (
        "templates/block--system-branding-block.html.jinja",
        include_bytes!("../files/templates/block--system-branding-block.html.jinja"),
    ),
    (
        "templates/block--system-breadcrumb-block.html.jinja",
        include_bytes!("../files/templates/block--system-breadcrumb-block.html.jinja"),
    ),
    (
        "templates/block--system-main-block.html.jinja",
        include_bytes!("../files/templates/block--system-main-block.html.jinja"),
    ),
    (
        "templates/block--system-menu-block.html.jinja",
        include_bytes!("../files/templates/block--system-menu-block.html.jinja"),
    ),
    (
        "templates/block--system-messages-block.html.jinja",
        include_bytes!("../files/templates/block--system-messages-block.html.jinja"),
    ),
    (
        "templates/block--system-powered-by-block.html.jinja",
        include_bytes!("../files/templates/block--system-powered-by-block.html.jinja"),
    ),
    (
        "templates/block.html.jinja",
        include_bytes!("../files/templates/block.html.jinja"),
    ),
    (
        "templates/breadcrumb.html.jinja",
        include_bytes!("../files/templates/breadcrumb.html.jinja"),
    ),
    (
        "templates/checkboxes.html.jinja",
        include_bytes!("../files/templates/checkboxes.html.jinja"),
    ),
    (
        "templates/config-translation-manage-form-element.html.jinja",
        include_bytes!("../files/templates/config-translation-manage-form-element.html.jinja"),
    ),
    (
        "templates/confirm-form.html.jinja",
        include_bytes!("../files/templates/confirm-form.html.jinja"),
    ),
    (
        "templates/container.html.jinja",
        include_bytes!("../files/templates/container.html.jinja"),
    ),
    (
        "templates/datetime-form.html.jinja",
        include_bytes!("../files/templates/datetime-form.html.jinja"),
    ),
    (
        "templates/datetime-wrapper.html.jinja",
        include_bytes!("../files/templates/datetime-wrapper.html.jinja"),
    ),
    (
        "templates/details.html.jinja",
        include_bytes!("../files/templates/details.html.jinja"),
    ),
    (
        "templates/dropbutton-wrapper.html.jinja",
        include_bytes!("../files/templates/dropbutton-wrapper.html.jinja"),
    ),
    (
        "templates/entity-add-list.html.jinja",
        include_bytes!("../files/templates/entity-add-list.html.jinja"),
    ),
    (
        "templates/entity-moderation-form.html.jinja",
        include_bytes!("../files/templates/entity-moderation-form.html.jinja"),
    ),
    (
        "templates/feed-icon.html.jinja",
        include_bytes!("../files/templates/feed-icon.html.jinja"),
    ),
    (
        "templates/field--node--changed.html.jinja",
        include_bytes!("../files/templates/field--node--changed.html.jinja"),
    ),
    (
        "templates/field--node--created.html.jinja",
        include_bytes!("../files/templates/field--node--created.html.jinja"),
    ),
    (
        "templates/field--node--title.html.jinja",
        include_bytes!("../files/templates/field--node--title.html.jinja"),
    ),
    (
        "templates/field--node--uid.html.jinja",
        include_bytes!("../files/templates/field--node--uid.html.jinja"),
    ),
    (
        "templates/field-multiple-value-form.html.jinja",
        include_bytes!("../files/templates/field-multiple-value-form.html.jinja"),
    ),
    (
        "templates/field-ui-table.html.jinja",
        include_bytes!("../files/templates/field-ui-table.html.jinja"),
    ),
    (
        "templates/field.html.jinja",
        include_bytes!("../files/templates/field.html.jinja"),
    ),
    (
        "templates/fieldset.html.jinja",
        include_bytes!("../files/templates/fieldset.html.jinja"),
    ),
    (
        "templates/file-managed-file.html.jinja",
        include_bytes!("../files/templates/file-managed-file.html.jinja"),
    ),
    (
        "templates/file-upload-help.html.jinja",
        include_bytes!("../files/templates/file-upload-help.html.jinja"),
    ),
    (
        "templates/filter-guidelines.html.jinja",
        include_bytes!("../files/templates/filter-guidelines.html.jinja"),
    ),
    (
        "templates/filter-tips.html.jinja",
        include_bytes!("../files/templates/filter-tips.html.jinja"),
    ),
    (
        "templates/form-element-label.html.jinja",
        include_bytes!("../files/templates/form-element-label.html.jinja"),
    ),
    (
        "templates/form-element.html.jinja",
        include_bytes!("../files/templates/form-element.html.jinja"),
    ),
    (
        "templates/form.html.jinja",
        include_bytes!("../files/templates/form.html.jinja"),
    ),
    (
        "templates/help-section.html.jinja",
        include_bytes!("../files/templates/help-section.html.jinja"),
    ),
    (
        "templates/help-topic.html.jinja",
        include_bytes!("../files/templates/help-topic.html.jinja"),
    ),
    (
        "templates/html.html.jinja",
        include_bytes!("../files/templates/html.html.jinja"),
    ),
    (
        "templates/image-formatter.html.jinja",
        include_bytes!("../files/templates/image-formatter.html.jinja"),
    ),
    (
        "templates/image-style.html.jinja",
        include_bytes!("../files/templates/image-style.html.jinja"),
    ),
    (
        "templates/image-widget.html.jinja",
        include_bytes!("../files/templates/image-widget.html.jinja"),
    ),
    (
        "templates/image.html.jinja",
        include_bytes!("../files/templates/image.html.jinja"),
    ),
    (
        "templates/indentation.html.jinja",
        include_bytes!("../files/templates/indentation.html.jinja"),
    ),
    (
        "templates/input.html.jinja",
        include_bytes!("../files/templates/input.html.jinja"),
    ),
    (
        "templates/item-list.html.jinja",
        include_bytes!("../files/templates/item-list.html.jinja"),
    ),
    (
        "templates/language-content-settings-table.html.jinja",
        include_bytes!("../files/templates/language-content-settings-table.html.jinja"),
    ),
    (
        "templates/language-negotiation-configure-form.html.jinja",
        include_bytes!("../files/templates/language-negotiation-configure-form.html.jinja"),
    ),
    (
        "templates/links--dropbutton.html.jinja",
        include_bytes!("../files/templates/links--dropbutton.html.jinja"),
    ),
    (
        "templates/links.html.jinja",
        include_bytes!("../files/templates/links.html.jinja"),
    ),
    (
        "templates/locale-translation-last-check.html.jinja",
        include_bytes!("../files/templates/locale-translation-last-check.html.jinja"),
    ),
    (
        "templates/locale-translation-update-info.html.jinja",
        include_bytes!("../files/templates/locale-translation-update-info.html.jinja"),
    ),
    (
        "templates/mark.html.jinja",
        include_bytes!("../files/templates/mark.html.jinja"),
    ),
    (
        "templates/media-library-item.html.jinja",
        include_bytes!("../files/templates/media-library-item.html.jinja"),
    ),
    (
        "templates/media.html.jinja",
        include_bytes!("../files/templates/media.html.jinja"),
    ),
    (
        "templates/menu--account--navigation.html.jinja",
        include_bytes!("../files/templates/menu--account--navigation.html.jinja"),
    ),
    (
        "templates/menu--admin--navigation.html.jinja",
        include_bytes!("../files/templates/menu--admin--navigation.html.jinja"),
    ),
    (
        "templates/menu--content--navigation.html.jinja",
        include_bytes!("../files/templates/menu--content--navigation.html.jinja"),
    ),
    (
        "templates/menu-local-action.html.jinja",
        include_bytes!("../files/templates/menu-local-action.html.jinja"),
    ),
    (
        "templates/menu-local-task.html.jinja",
        include_bytes!("../files/templates/menu-local-task.html.jinja"),
    ),
    (
        "templates/menu-local-tasks.html.jinja",
        include_bytes!("../files/templates/menu-local-tasks.html.jinja"),
    ),
    (
        "templates/menu.html.jinja",
        include_bytes!("../files/templates/menu.html.jinja"),
    ),
    (
        "templates/navigation-macros.html.jinja",
        include_bytes!("../files/templates/navigation-macros.html.jinja"),
    ),
    (
        "templates/navigation-sidebar.html.jinja",
        include_bytes!("../files/templates/navigation-sidebar.html.jinja"),
    ),
    (
        "templates/node-add-list.html.jinja",
        include_bytes!("../files/templates/node-add-list.html.jinja"),
    ),
    (
        "templates/node-edit-form.html.jinja",
        include_bytes!("../files/templates/node-edit-form.html.jinja"),
    ),
    (
        "templates/node.html.jinja",
        include_bytes!("../files/templates/node.html.jinja"),
    ),
    (
        "templates/off-canvas-page-wrapper.html.jinja",
        include_bytes!("../files/templates/off-canvas-page-wrapper.html.jinja"),
    ),
    (
        "templates/page-title.html.jinja",
        include_bytes!("../files/templates/page-title.html.jinja"),
    ),
    (
        "templates/page.html.jinja",
        include_bytes!("../files/templates/page.html.jinja"),
    ),
    (
        "templates/pager.html.jinja",
        include_bytes!("../files/templates/pager.html.jinja"),
    ),
    (
        "templates/progress-bar.html.jinja",
        include_bytes!("../files/templates/progress-bar.html.jinja"),
    ),
    (
        "templates/radios.html.jinja",
        include_bytes!("../files/templates/radios.html.jinja"),
    ),
    (
        "templates/region.html.jinja",
        include_bytes!("../files/templates/region.html.jinja"),
    ),
    (
        "templates/responsive-image-formatter.html.jinja",
        include_bytes!("../files/templates/responsive-image-formatter.html.jinja"),
    ),
    (
        "templates/responsive-image.html.jinja",
        include_bytes!("../files/templates/responsive-image.html.jinja"),
    ),
    (
        "templates/select.html.jinja",
        include_bytes!("../files/templates/select.html.jinja"),
    ),
    (
        "templates/standard-welcome-page.html.jinja",
        include_bytes!("../files/templates/standard-welcome-page.html.jinja"),
    ),
    (
        "templates/status-messages.html.jinja",
        include_bytes!("../files/templates/status-messages.html.jinja"),
    ),
    (
        "templates/system-admin-index.html.jinja",
        include_bytes!("../files/templates/system-admin-index.html.jinja"),
    ),
    (
        "templates/system-config-form.html.jinja",
        include_bytes!("../files/templates/system-config-form.html.jinja"),
    ),
    (
        "templates/system-modules-details.html.jinja",
        include_bytes!("../files/templates/system-modules-details.html.jinja"),
    ),
    (
        "templates/system-modules-uninstall.html.jinja",
        include_bytes!("../files/templates/system-modules-uninstall.html.jinja"),
    ),
    (
        "templates/system-themes-page.html.jinja",
        include_bytes!("../files/templates/system-themes-page.html.jinja"),
    ),
    (
        "templates/table.html.jinja",
        include_bytes!("../files/templates/table.html.jinja"),
    ),
    (
        "templates/tablesort-indicator.html.jinja",
        include_bytes!("../files/templates/tablesort-indicator.html.jinja"),
    ),
    (
        "templates/text-format-wrapper.html.jinja",
        include_bytes!("../files/templates/text-format-wrapper.html.jinja"),
    ),
    (
        "templates/textarea.html.jinja",
        include_bytes!("../files/templates/textarea.html.jinja"),
    ),
    (
        "templates/time.html.jinja",
        include_bytes!("../files/templates/time.html.jinja"),
    ),
    (
        "templates/update-fetch-error-message.html.jinja",
        include_bytes!("../files/templates/update-fetch-error-message.html.jinja"),
    ),
    (
        "templates/update-last-check.html.jinja",
        include_bytes!("../files/templates/update-last-check.html.jinja"),
    ),
    (
        "templates/update-project-status.html.jinja",
        include_bytes!("../files/templates/update-project-status.html.jinja"),
    ),
    (
        "templates/update-report.html.jinja",
        include_bytes!("../files/templates/update-report.html.jinja"),
    ),
    (
        "templates/update-version.html.jinja",
        include_bytes!("../files/templates/update-version.html.jinja"),
    ),
    (
        "templates/user.html.jinja",
        include_bytes!("../files/templates/user.html.jinja"),
    ),
    (
        "templates/username.html.jinja",
        include_bytes!("../files/templates/username.html.jinja"),
    ),
    (
        "templates/vertical-tabs.html.jinja",
        include_bytes!("../files/templates/vertical-tabs.html.jinja"),
    ),
    (
        "templates/views-exposed-form.html.jinja",
        include_bytes!("../files/templates/views-exposed-form.html.jinja"),
    ),
    (
        "templates/views-mini-pager.html.jinja",
        include_bytes!("../files/templates/views-mini-pager.html.jinja"),
    ),
    (
        "templates/views-ui-build-group-filter-form.html.jinja",
        include_bytes!("../files/templates/views-ui-build-group-filter-form.html.jinja"),
    ),
    (
        "templates/views-ui-expose-filter-form.html.jinja",
        include_bytes!("../files/templates/views-ui-expose-filter-form.html.jinja"),
    ),
    (
        "templates/views-ui-rearrange-filter-form.html.jinja",
        include_bytes!("../files/templates/views-ui-rearrange-filter-form.html.jinja"),
    ),
    (
        "templates/views-ui-view-displays-list.html.jinja",
        include_bytes!("../files/templates/views-ui-view-displays-list.html.jinja"),
    ),
    (
        "templates/views-ui-views-listing-table.html.jinja",
        include_bytes!("../files/templates/views-ui-views-listing-table.html.jinja"),
    ),
    (
        "templates/views-view-field.html.jinja",
        include_bytes!("../files/templates/views-view-field.html.jinja"),
    ),
    (
        "templates/views-view-fields.html.jinja",
        include_bytes!("../files/templates/views-view-fields.html.jinja"),
    ),
    (
        "templates/views-view-grid-responsive.html.jinja",
        include_bytes!("../files/templates/views-view-grid-responsive.html.jinja"),
    ),
    (
        "templates/views-view-grid.html.jinja",
        include_bytes!("../files/templates/views-view-grid.html.jinja"),
    ),
    (
        "templates/views-view-row-rss.html.jinja",
        include_bytes!("../files/templates/views-view-row-rss.html.jinja"),
    ),
    (
        "templates/views-view-rss.html.jinja",
        include_bytes!("../files/templates/views-view-rss.html.jinja"),
    ),
    (
        "templates/views-view-summary-unformatted.html.jinja",
        include_bytes!("../files/templates/views-view-summary-unformatted.html.jinja"),
    ),
    (
        "templates/views-view-summary.html.jinja",
        include_bytes!("../files/templates/views-view-summary.html.jinja"),
    ),
    (
        "templates/views-view-table.html.jinja",
        include_bytes!("../files/templates/views-view-table.html.jinja"),
    ),
    (
        "templates/views-view-unformatted.html.jinja",
        include_bytes!("../files/templates/views-view-unformatted.html.jinja"),
    ),
    (
        "templates/views-view.html.jinja",
        include_bytes!("../files/templates/views-view.html.jinja"),
    ),
];
