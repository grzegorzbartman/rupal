//! `file.install` / `file.post_update.php` update registrations.
//!
//! The installer takes the installed schema version and the existing post
//! updates from them. The bodies are not ported: running one fails.

rupal_update::update_last_removed!("file", 8700);
rupal_update::removed_post_updates!(
    "file",
    [
        (
            "file_post_update_add_txt_if_allows_insecure_extensions",
            "10.0.0"
        ),
        ("file_post_update_add_permissions_to_roles", "11.0.0"),
        (
            "file_post_update_add_default_filename_sanitization_configuration",
            "11.0.0"
        ),
        ("file_post_update_add_playsinline", "12.0.0"),
    ]
);
