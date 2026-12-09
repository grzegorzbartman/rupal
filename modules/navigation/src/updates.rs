//! `navigation.install` / `navigation.post_update.php` update registrations.
//!
//! The installer takes the installed schema version and the existing post
//! updates from them. The bodies are not ported: running one fails.

rupal_update::update_last_removed!("navigation", 11002);
rupal_update::post_update!(
    "navigation",
    "remove_shortcut_block",
    "Remove navigation_shortcuts block if Shortcut module is not installed.",
    not_implemented
);
rupal_update::removed_post_updates!(
    "navigation",
    [
        ("navigation_post_update_update_permissions", "12.0.0"),
        (
            "navigation_post_update_set_logo_dimensions_default",
            "12.0.0"
        ),
        (
            "navigation_post_update_navigation_user_links_menu",
            "12.0.0"
        ),
        (
            "navigation_post_update_uninstall_navigation_top_bar",
            "12.0.0"
        ),
        (
            "navigation_post_update_refresh_tempstore_repository",
            "12.0.0"
        ),
    ]
);
