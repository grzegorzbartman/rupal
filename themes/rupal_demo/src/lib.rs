//! Rupal's demo theme `rupal_demo`: the public site of the demo profile `demo_umami`, a food
//! magazine with recipes, articles and pages in two languages, on top of
//! `rupal_base`. Its own look (cream paper, deep green and terracotta,
//! serif headings; light and dark schemes; one column on phones): a banner
//! on the front page, recipe cards, recipe pages with a facts row,
//! ingredients and numbered steps, article pages with a reading column, the
//! language switcher next to the account menu, a footer band. Nothing of
//! Drupal's Umami theme (templates, CSS, pictures) was read or copied.
//!
//! The blocks that show demo content (the banner, the disclaimer, related
//! recipes, the articles aside) are the profile's optional config
//! (`modules/demo_umami/default_config/demo_umami.yml`), not the theme's.
//!
//! After adding or removing a file below `files/`, run
//! `scripts/theme-files.py` (it rewrites [`FILES`]).

/// Machine name.
pub const NAME: &str = "rupal_demo";
/// Label.
pub const LABEL: &str = "Rupal Demo";
/// Description.
pub const DESCRIPTION: &str =
    "Rupal's theme of the demo profile: a food magazine with recipes, articles and two languages.";
/// The base theme.
pub const BASE_THEME: Option<&str> = Some("rupal_base");

/// Regions (machine name, label).
pub const REGIONS: &[(&str, &str)] = &[
    ("header", "Header"),
    ("primary_menu", "Primary menu"),
    ("secondary_menu", "Secondary menu"),
    ("banner", "Banner"),
    ("breadcrumb", "Breadcrumb"),
    ("highlighted", "Highlighted"),
    ("content_above", "Content above"),
    ("help", "Help"),
    ("content", "Content"),
    ("content_below", "Content below"),
    ("sidebar", "Sidebar"),
    ("footer_top", "Footer top"),
    ("footer", "Footer"),
    ("page_top", "Page top"),
    ("page_bottom", "Page bottom"),
];

/// Stylesheets (below `files/`), after the base theme's.
pub const STYLESHEETS: &[&str] = &["css/demo.css"];
/// Scripts (below `files/`), after the base theme's.
pub const SCRIPTS: &[&str] = &["js/demo.js"];
/// Scripts loaded with `async` (none).
pub const ASYNC_SCRIPTS: &[&str] = &[];
/// More libraries besides `global`. None.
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
        "language_switcher",
        "language_block:language_interface",
        "language",
        "secondary_menu",
        -10,
        "Language switcher",
        false,
        &[],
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
];

/// Request path visibility of blocks: (block id, pages, negate). The page
/// title is hidden on the front page (the banner names the site).
pub const BLOCK_VISIBILITY: &[(&str, &str, bool)] = &[("page_title", "<front>", true)];

/// The embedded files: path below `files/` => bytes (written by
/// `scripts/theme-files.py`).
pub static FILES: &[(&str, &[u8])] = &[
    ("css/demo.css", include_bytes!("../files/css/demo.css")),
    ("js/demo.js", include_bytes!("../files/js/demo.js")),
    (
        "templates/block--block-content.html.jinja",
        include_bytes!("../files/templates/block--block-content.html.jinja"),
    ),
    (
        "templates/field--block-content--field-summary.html.jinja",
        include_bytes!("../files/templates/field--block-content--field-summary.html.jinja"),
    ),
    (
        "templates/field--field-title.html.jinja",
        include_bytes!("../files/templates/field--field-title.html.jinja"),
    ),
    (
        "templates/node--article--full.html.jinja",
        include_bytes!("../files/templates/node--article--full.html.jinja"),
    ),
    (
        "templates/node--recipe--full.html.jinja",
        include_bytes!("../files/templates/node--recipe--full.html.jinja"),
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
];
