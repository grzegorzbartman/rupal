//! `content_translation.install` / `content_translation.post_update.php` update registrations.
//!
//! The installer takes the installed schema version and the existing post
//! updates from them. The bodies are not ported: running one fails.

rupal_update::update_last_removed!("content_translation", 8400);
rupal_update::post_update!(
    "content_translation",
    "resave_base_field_overrides",
    "Update content_translated configuration for base_field_override entities.",
    not_implemented
);
