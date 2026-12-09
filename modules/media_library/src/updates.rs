//! `media_library.install` / `media_library.post_update.php` update registrations.
//!
//! The installer takes the installed schema version and the existing post
//! updates from them. The bodies are not ported: running one fails.

rupal_update::update_last_removed!("media_library", 8704);
rupal_update::removed_post_updates!(
    "media_library",
    [
        ("media_library_post_update_display_modes", "9.0.0"),
        ("media_library_post_update_table_display", "9.0.0"),
        (
            "media_library_post_update_add_media_library_image_style",
            "9.0.0"
        ),
        ("media_library_post_update_add_status_extra_filter", "9.0.0"),
        (
            "media_library_post_update_add_buttons_to_page_view",
            "9.0.0"
        ),
        (
            "media_library_post_update_update_8001_checkbox_classes",
            "9.0.0"
        ),
        (
            "media_library_post_update_default_administrative_list_to_table_display",
            "9.0.0"
        ),
        ("media_library_post_update_add_langcode_filters", "9.0.0"),
    ]
);
