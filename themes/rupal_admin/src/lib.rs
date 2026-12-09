//! Rupal's admin theme `rupal_admin`: the
//! administration layout (sidebar navigation, header, content) on top of
//! `rupal_base`, whose templates, CSS and JS it inherits. Data only:
//! `rupal-template` reads these constants. Every file below `files/` is
//! Rupal's own.
//!
//! The sidebar (regions `sidebar` and `sidebar_footer`, [`NAVIGATION_REGIONS`])
//! looks like Drupal 12's Navigation sidebar on Claro; its templates, CSS,
//! JS, icons and font are in `rupal_base` (shared with `rupal_front`; `docs/screenshots/rupal/sidebar/README.md`).
//!
//! After adding or removing a file below `files/`, run
//! `scripts/theme-files.py` (it rewrites [`FILES`]).

/// Machine name.
pub const NAME: &str = "rupal_admin";
/// Label.
pub const LABEL: &str = "Rupal Admin";
/// Description.
pub const DESCRIPTION: &str = "Rupal's administration theme.";
/// The base theme.
pub const BASE_THEME: Option<&str> = Some("rupal_base");

/// Regions (machine name, label).
pub const REGIONS: &[(&str, &str)] = &[
    ("header", "Header"),
    ("sidebar", "Sidebar navigation"),
    ("sidebar_footer", "Sidebar footer"),
    ("breadcrumb", "Breadcrumb"),
    ("content_above", "Content above"),
    ("highlighted", "Highlighted"),
    ("help", "Help"),
    ("content", "Content"),
    ("page_top", "Page top"),
    ("page_bottom", "Page bottom"),
];

/// The regions of the Navigation sidebar: their menu blocks render with the
/// `menu--<menu>--navigation` templates of `rupal_base`.
pub const NAVIGATION_REGIONS: &[&str] = &["sidebar", "sidebar_footer"];

/// Stylesheets (below `files/`), after the base theme's (the sidebar's
/// `css/sidebar.css` is one of them).
pub const STYLESHEETS: &[&str] = &[
    "css/content.css",
    "css/structure.css",
    "css/status-report.css",
    "css/pages.css",
];
/// Scripts (below `files/`), after the base theme's (the sidebar's
/// `js/sidebar.js` is one of them). None.
pub const SCRIPTS: &[&str] = &[];
/// Scripts loaded with `async` (none).
pub const ASYNC_SCRIPTS: &[&str] = &[];
/// More libraries: (name, stylesheets, scripts).
/// `views-ui`: the Views UI edit page's client (the Drupal libraries
/// `views_ui/views_ui.admin` and `views_ui/admin.styling` map to it).
pub const LIBRARIES: &[(&str, &[&str], &[&str])] = &[("views-ui", &[], &["js/views-ui.js"])];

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
            ("use_site_slogan", "false"),
        ],
    ),
    (
        "account_menu",
        "system_menu_block:account",
        "system",
        "sidebar_footer",
        10,
        "User account menu",
        false,
        &[
            ("level", "1"),
            ("depth", "1"),
            ("expand_all_items", "false"),
        ],
    ),
    // The `content` menu ("Create", "Blocks", "Content", "Files") exists when
    // the navigation module is installed; without it the block is empty.
    (
        "content_menu",
        "system_menu_block:content",
        "system",
        "sidebar",
        -10,
        "Content",
        false,
        &[("level", "1"), ("depth", "3"), ("expand_all_items", "true")],
    ),
    (
        "admin_menu",
        "system_menu_block:admin",
        "system",
        "sidebar",
        0,
        "Administration",
        false,
        // Administration, its children (the sidebar items) and two levels
        // below them (the flyout and its accordion).
        &[("level", "1"), ("depth", "4"), ("expand_all_items", "true")],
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
        "local_actions",
        "local_actions_block",
        "core",
        "content_above",
        10,
        "Primary admin actions",
        false,
        &[],
    ),
    (
        "local_tasks",
        "local_tasks_block",
        "core",
        "content_above",
        20,
        "Tabs",
        false,
        &[("primary", "true"), ("secondary", "true")],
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
];

/// The embedded files: path below `files/` => bytes (written by
/// `scripts/theme-files.py`).
pub static FILES: &[(&str, &[u8])] = &[
    (
        "css/content.css",
        include_bytes!("../files/css/content.css"),
    ),
    ("css/pages.css", include_bytes!("../files/css/pages.css")),
    (
        "css/status-report.css",
        include_bytes!("../files/css/status-report.css"),
    ),
    (
        "css/structure.css",
        include_bytes!("../files/css/structure.css"),
    ),
    ("js/views-ui.js", include_bytes!("../files/js/views-ui.js")),
    (
        "templates/breadcrumb.html.jinja",
        include_bytes!("../files/templates/breadcrumb.html.jinja"),
    ),
    (
        "templates/node-edit-form.html.jinja",
        include_bytes!("../files/templates/node-edit-form.html.jinja"),
    ),
    (
        "templates/page.html.jinja",
        include_bytes!("../files/templates/page.html.jinja"),
    ),
    (
        "templates/status-messages.html.jinja",
        include_bytes!("../files/templates/status-messages.html.jinja"),
    ),
    (
        "templates/status-report-counter.html.jinja",
        include_bytes!("../files/templates/status-report-counter.html.jinja"),
    ),
    (
        "templates/status-report-general-info.html.jinja",
        include_bytes!("../files/templates/status-report-general-info.html.jinja"),
    ),
    (
        "templates/status-report-grouped.html.jinja",
        include_bytes!("../files/templates/status-report-grouped.html.jinja"),
    ),
    (
        "templates/status-report-page.html.jinja",
        include_bytes!("../files/templates/status-report-page.html.jinja"),
    ),
    (
        "templates/views-mini-pager.html.jinja",
        include_bytes!("../files/templates/views-mini-pager.html.jinja"),
    ),
    (
        "templates/views-ui-container.html.jinja",
        include_bytes!("../files/templates/views-ui-container.html.jinja"),
    ),
    (
        "templates/views-ui-display-tab-bucket.html.jinja",
        include_bytes!("../files/templates/views-ui-display-tab-bucket.html.jinja"),
    ),
    (
        "templates/views-ui-display-tab-setting.html.jinja",
        include_bytes!("../files/templates/views-ui-display-tab-setting.html.jinja"),
    ),
    (
        "templates/views-view-field--content--status.html.jinja",
        include_bytes!("../files/templates/views-view-field--content--status.html.jinja"),
    ),
    (
        "templates/views-view-field--user-admin-people--status.html.jinja",
        include_bytes!("../files/templates/views-view-field--user-admin-people--status.html.jinja"),
    ),
];
