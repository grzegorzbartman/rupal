//! `serialization.install` / `serialization.post_update.php` update registrations.
//!
//! The installer takes the installed schema version and the existing post
//! updates from them. The bodies are not ported: running one fails.

rupal_update::update_last_removed!("serialization", 8401);
rupal_update::removed_post_updates!(
    "serialization",
    [("serialization_post_update_delete_settings", "10.0.0")]
);
