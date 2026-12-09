//! `comment.install` / `comment.post_update.php` update registrations.
//!
//! The installer takes the installed schema version and the existing post
//! updates from them. The bodies are not ported: running one fails.

rupal_update::update_last_removed!("comment", 10100);
rupal_update::removed_post_updates!(
    "comment",
    [
        ("comment_post_update_enable_comment_admin_view", "9.0.0"),
        ("comment_post_update_add_ip_address_setting", "9.0.0"),
    ]
);
