//! `help.install` / `help.post_update.php` update registrations.
//!
//! The installer takes the installed schema version and the existing post
//! updates from them. The bodies are not ported: running one fails.

rupal_update::hook_update_n!(
    "help",
    11400,
    "Remove the help_search_items table.",
    not_implemented
);
rupal_update::update_last_removed!("help", 10200);
rupal_update::post_update!(
    "help",
    "search_help_dependencies",
    "Moved to search_post_update_search_help_dependencies().",
    not_implemented
);
rupal_update::removed_post_updates!(
    "help",
    [
        ("help_post_update_help_topics_search", "11.0.0"),
        ("help_post_update_help_topics_uninstall", "11.0.0"),
        ("help_post_update_add_permissions_to_roles", "11.0.0"),
    ]
);
