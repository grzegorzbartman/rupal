//! Rupal's front-end theme `rupal_front`: the public site of the `standard` profile on top of
//! `rupal_base`, whose templates, CSS and JS it inherits. It has its own
//! page layout (header with the main and account menus and a mobile menu,
//! breadcrumb, content with an optional sidebar, footer), node teasers and
//! full pages, field, comment, taxonomy term and view templates, and its own
//! CSS and plain JS. For users with "access navigation" its pages have the
//! Navigation sidebar of the admin theme (regions `navigation` and
//! `navigation_footer`, the shared sidebar of `rupal_base`). Data only: `rupal-template` reads these constants.
//! Every file below `files/` is Rupal's own (nothing is copied from Drupal
//! or from one of its themes).
//!
//! After adding or removing a file below `files/`, run
//! `scripts/theme-files.py` (it rewrites [`FILES`]).

/// Machine name.
pub const NAME: &str = "rupal_front";
/// Label.
pub const LABEL: &str = "Rupal Front";
/// Description.
pub const DESCRIPTION: &str = "Rupal's front-end theme for the standard profile: articles, pages, comments, tags and the front page.";
/// The base theme.
pub const BASE_THEME: Option<&str> = Some("rupal_base");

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
    ("navigation", "Navigation sidebar"),
    ("navigation_footer", "Navigation sidebar footer"),
    ("page_top", "Page top"),
    ("page_bottom", "Page bottom"),
];

/// The regions of the Navigation sidebar: their menu blocks render with the
/// `menu--<menu>--navigation` templates of `rupal_base`. The page template
/// prints them only for users with "access navigation".
pub const NAVIGATION_REGIONS: &[&str] = &["navigation", "navigation_footer"];

/// Stylesheets (below `files/`), after the base theme's.
pub const STYLESHEETS: &[&str] = &["css/front.css"];
/// Scripts (below `files/`), after the base theme's.
pub const SCRIPTS: &[&str] = &["js/front.js"];
/// Scripts loaded with `async` (none).
pub const ASYNC_SCRIPTS: &[&str] = &[];
/// More libraries besides `global`: (name,
/// stylesheets, scripts). None.
pub const LIBRARIES: &[(&str, &[&str], &[&str])] = &[];

/// Block placements: (id, plugin, provider, region, weight, label, label
/// visible, settings). The blocks of `standard` (its `default_admin_*`
/// placements) map to these regions: breadcrumbs → `breadcrumb`, messages →
/// `highlighted`, page title, tabs and actions → `content_above`, help →
/// `help`, main content → `content`, user login → `sidebar`
/// (revision 3). The
/// Navigation sidebar has the menus of `rupal_admin`'s sidebar with the same
/// settings (revision 20).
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
            ("depth", "2"),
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
        "login",
        "user_login_block",
        "user",
        "sidebar",
        0,
        "Log in",
        true,
        &[],
    ),
    (
        "footer_menu",
        "system_menu_block:footer",
        "system",
        "footer",
        0,
        "Footer",
        false,
        &[
            ("level", "1"),
            ("depth", "1"),
            ("expand_all_items", "false"),
        ],
    ),
    (
        "powered",
        "system_powered_by_block",
        "system",
        "footer",
        10,
        "Powered by",
        false,
        &[],
    ),
    // The Navigation sidebar (the page template prints it for users with
    // "access navigation"). The `content` menu exists when the navigation
    // module is installed; without it the block is empty.
    (
        "navigation_content",
        "system_menu_block:content",
        "system",
        "navigation",
        -10,
        "Content",
        false,
        &[("level", "1"), ("depth", "3"), ("expand_all_items", "true")],
    ),
    (
        "navigation_admin",
        "system_menu_block:admin",
        "system",
        "navigation",
        0,
        "Administration",
        false,
        &[("level", "1"), ("depth", "4"), ("expand_all_items", "true")],
    ),
    (
        "navigation_account",
        "system_menu_block:account",
        "system",
        "navigation_footer",
        10,
        "User account menu",
        false,
        &[
            ("level", "1"),
            ("depth", "1"),
            ("expand_all_items", "false"),
        ],
    ),
];

/// Request path visibility of blocks: (block id, pages, negate). The login
/// block is hidden on `/user` and `/user/*` (the login page has the form).
pub const BLOCK_VISIBILITY: &[(&str, &str, bool)] = &[("login", "/user\r\n/user/*", true)];

/// The embedded files: path below `files/` => bytes (written by
/// `scripts/theme-files.py`).
pub static FILES: &[(&str, &[u8])] = &[
    ("css/front.css", include_bytes!("../files/css/front.css")),
    ("js/front.js", include_bytes!("../files/js/front.js")),
    (
        "templates/comment.html.jinja",
        include_bytes!("../files/templates/comment.html.jinja"),
    ),
    (
        "templates/field--comment.html.jinja",
        include_bytes!("../files/templates/field--comment.html.jinja"),
    ),
    (
        "templates/node.html.jinja",
        include_bytes!("../files/templates/node.html.jinja"),
    ),
    (
        "templates/page.html.jinja",
        include_bytes!("../files/templates/page.html.jinja"),
    ),
    (
        "templates/taxonomy-term.html.jinja",
        include_bytes!("../files/templates/taxonomy-term.html.jinja"),
    ),
    (
        "templates/user.html.jinja",
        include_bytes!("../files/templates/user.html.jinja"),
    ),
    (
        "templates/views-view-unformatted.html.jinja",
        include_bytes!("../files/templates/views-view-unformatted.html.jinja"),
    ),
];
