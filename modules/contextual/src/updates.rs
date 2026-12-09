//! `contextual.install` / `contextual.post_update.php` update registrations.
//!
//! The installer takes the installed schema version and the existing post
//! updates from them. The bodies are not ported: running one fails.

rupal_update::removed_post_updates!(
    "contextual",
    [("contextual_post_update_fixed_endpoint_and_markup", "9.0.0")]
);
