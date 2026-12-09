//! `menu_link_content.install` / `menu_link_content.post_update.php` update registrations.
//!
//! The installer takes the installed schema version and the existing post
//! updates from them. The bodies are not ported: running one fails.

rupal_update::update_last_removed!("menu_link_content", 8601);
rupal_update::removed_post_updates!(
    "menu_link_content",
    [(
        "menu_link_content_post_update_make_menu_link_content_revisionable",
        "9.0.0"
    ),]
);
