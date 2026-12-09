//! `rest.install` / `rest.post_update.php` update registrations.
//!
//! The installer takes the installed schema version and the existing post
//! updates from them. The bodies are not ported: running one fails.

rupal_update::update_last_removed!("rest", 8401);
rupal_update::removed_post_updates!(
    "rest",
    [
        (
            "rest_post_update_create_rest_resource_config_entities",
            "9.0.0"
        ),
        ("rest_post_update_resource_granularity", "9.0.0"),
        ("rest_post_update_161923", "9.0.0"),
        ("rest_post_update_delete_settings", "10.0.0"),
    ]
);
