//! `media.install` / `media.post_update.php` update registrations.
//!
//! The installer takes the installed schema version and the existing post
//! updates from them. The bodies are not ported: running one fails.

rupal_update::update_last_removed!("media", 8700);
rupal_update::removed_post_updates!(
    "media",
    [
        ("media_post_update_collection_route", "9.0.0"),
        ("media_post_update_storage_handler", "9.0.0"),
        ("media_post_update_enable_standalone_url", "9.0.0"),
        ("media_post_update_add_status_extra_filter", "9.0.0"),
        (
            "media_post_update_modify_base_field_author_override",
            "10.0.0"
        ),
        ("media_post_update_oembed_loading_attribute", "11.0.0"),
        (
            "media_post_update_set_blank_iframe_domain_to_null",
            "11.0.0"
        ),
        (
            "media_post_update_remove_mappings_targeting_source_field",
            "11.0.0"
        ),
        (
            "media_post_update_media_author_views_filter_update",
            "12.0.0"
        ),
    ]
);
