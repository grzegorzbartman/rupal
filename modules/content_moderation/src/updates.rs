//! `content_moderation.install` / `content_moderation.post_update.php` update registrations.
//!
//! The installer takes the installed schema version and the existing post
//! updates from them. The bodies are not ported: running one fails.

rupal_update::update_last_removed!("content_moderation", 8700);
rupal_update::removed_post_updates!(
    "content_moderation",
    [
        (
            "content_moderation_post_update_update_cms_default_revisions",
            "9.0.0"
        ),
        (
            "content_moderation_post_update_set_default_moderation_state",
            "9.0.0"
        ),
        (
            "content_moderation_post_update_set_views_filter_latest_translation_affected_revision",
            "9.0.0"
        ),
        (
            "content_moderation_post_update_entity_display_dependencies",
            "9.0.0"
        ),
        (
            "content_moderation_post_update_views_field_plugin_id",
            "9.0.0"
        ),
        (
            "content_moderation_post_update_add_index_content_moderation_state_field_revision_moderation_state",
            "12.0.0"
        ),
    ]
);
