//! `block_content.install` / `block_content.post_update.php` update registrations.
//!
//! The installer takes the installed schema version and the existing post
//! updates from them. The bodies are not ported: running one fails.

rupal_update::update_last_removed!("block_content", 10300);
rupal_update::removed_post_updates!(
    "block_content",
    [
        (
            "block_content_post_update_add_views_reusable_filter",
            "9.0.0"
        ),
        (
            "block_content_post_update_entity_changed_constraint",
            "11.0.0"
        ),
        (
            "block_content_post_update_move_custom_block_library",
            "11.0.0"
        ),
        (
            "block_content_post_update_block_library_view_permission",
            "11.0.0"
        ),
        ("block_content_post_update_sort_permissions", "11.0.0"),
        ("block_content_post_update_revision_type", "11.0.0"),
        (
            "block_content_post_update_remove_block_content_status_info_keys",
            "12.0.0"
        ),
        (
            "block_content_post_update_remove_block_content_listing_empty",
            "12.0.0"
        ),
    ]
);
