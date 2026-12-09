//! `layout_discovery.install` / `layout_discovery.post_update.php` update registrations.
//!
//! The installer takes the installed schema version and the existing post
//! updates from them. The bodies are not ported: running one fails.

rupal_update::removed_post_updates!(
    "layout_discovery",
    [
        (
            "layout_discovery_post_update_recalculate_entity_form_display_dependencies",
            "9.0.0"
        ),
        (
            "layout_discovery_post_update_recalculate_entity_view_display_dependencies",
            "9.0.0"
        ),
    ]
);
