//! `big_pipe.install` / `big_pipe.post_update.php` update registrations.
//!
//! The installer takes the installed schema version and the existing post
//! updates from them. The bodies are not ported: running one fails.

rupal_update::removed_post_updates!(
    "big_pipe",
    [("big_pipe_post_update_html5_placeholders", "11.0.0")]
);
