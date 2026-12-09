//! `language.install` / `language.post_update.php` update registrations.
//!
//! The installer takes the installed schema version and the existing post
//! updates from them. The bodies are not ported: running one fails.

rupal_update::update_last_removed!("language", 8001);
rupal_update::removed_post_updates!(
    "language",
    [("language_post_update_language_select_widget", "9.0.0")]
);
