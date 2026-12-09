//! `responsive_image.install` / `responsive_image.post_update.php` update registrations.
//!
//! The installer takes the installed schema version and the existing post
//! updates from them. The bodies are not ported: running one fails.

rupal_update::removed_post_updates!(
    "responsive_image",
    [
        (
            "responsive_image_post_update_recreate_dependencies",
            "9.0.0"
        ),
        (
            "responsive_image_post_update_order_multiplier_numerically",
            "11.0.0"
        ),
        (
            "responsive_image_post_update_image_loading_attribute",
            "11.0.0"
        ),
    ]
);
