//! The block plugin definitions that the block library lists, in PHP's
//! definition order (`plugin.manager.block->getDefinitions()` of the
//! standard reference site): `(id, admin_label, category, provider)`.
//! Rupal's declaration: drafted once from PHP Drupal
//! 12.0.0-rc1 and maintained here.

/// `(id, admin_label, category, provider)` of each block plugin.
pub(crate) static BLOCK_DEFINITIONS: &[(&str, &str, &str, &str)] = &[
    (
        "announce_block",
        "Announcements Feed",
        "Announcements",
        "announcements_feed",
    ),
    ("help_block", "Help", "Help", "help"),
    (
        "inline_block:basic",
        "Basic block",
        "Inline blocks",
        "layout_builder",
    ),
    ("navigation_user", "User", "Navigation", "navigation"),
    ("navigation_link", "Link", "Navigation", "navigation"),
    (
        "navigation_menu:account",
        "User account menu",
        "Menus (Navigation)",
        "navigation",
    ),
    (
        "navigation_menu:admin",
        "Administration",
        "Menus (Navigation)",
        "navigation",
    ),
    (
        "navigation_menu:content",
        "Content",
        "Menus (Navigation)",
        "navigation",
    ),
    (
        "navigation_menu:footer",
        "Footer",
        "Menus (Navigation)",
        "navigation",
    ),
    (
        "navigation_menu:main",
        "Main navigation",
        "Menus (Navigation)",
        "navigation",
    ),
    (
        "navigation_menu:navigation-user-links",
        "Navigation user links",
        "Menus (Navigation)",
        "navigation",
    ),
    (
        "navigation_menu:tools",
        "Tools",
        "Menus (Navigation)",
        "navigation",
    ),
    (
        "system_clear_cache_block",
        "Clear cache",
        "System",
        "system",
    ),
    ("system_messages_block", "Messages", "System", "system"),
    ("system_breadcrumb_block", "Breadcrumbs", "System", "system"),
    ("system_branding_block", "Site branding", "System", "system"),
    (
        "system_menu_block:account",
        "User account menu",
        "Menus",
        "system",
    ),
    (
        "system_menu_block:admin",
        "Administration",
        "Menus",
        "system",
    ),
    ("system_menu_block:content", "Content", "Menus", "system"),
    ("system_menu_block:footer", "Footer", "Menus", "system"),
    (
        "system_menu_block:main",
        "Main navigation",
        "Menus",
        "system",
    ),
    (
        "system_menu_block:navigation-user-links",
        "Navigation user links",
        "Menus",
        "system",
    ),
    ("system_menu_block:tools", "Tools", "Menus", "system"),
    (
        "system_powered_by_block",
        "Powered by Drupal",
        "System",
        "system",
    ),
    ("system_main_block", "Main page content", "System", "system"),
    ("user_login_block", "User login", "Forms", "user"),
    ("local_tasks_block", "Tabs", "core", "core"),
    (
        "local_actions_block",
        "Primary admin actions",
        "core",
        "core",
    ),
    ("page_title_block", "Page title", "core", "core"),
    ("broken", "Broken/Missing", "Block", "core"),
    (
        "language_block:language_interface",
        "Language switcher",
        "System",
        "language",
    ),
];
