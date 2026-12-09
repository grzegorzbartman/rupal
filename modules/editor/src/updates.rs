//! `editor.install` / `editor.post_update.php` update registrations.
//!
//! The installer takes the installed schema version and the existing post
//! updates from them. The bodies are not ported: running one fails.

rupal_update::update_last_removed!("editor", 8001);
rupal_update::removed_post_updates!(
    "editor",
    [
        (
            "editor_post_update_clear_cache_for_file_reference_filter",
            "9.0.0"
        ),
        ("editor_post_update_image_lazy_load", "11.0.0"),
        (
            "editor_post_update_sanitize_image_upload_settings",
            "11.0.0"
        ),
    ]
);
