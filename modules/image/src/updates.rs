//! `image.install` / `image.post_update.php` update registrations.
//!
//! The installer takes the installed schema version and the existing post
//! updates from them. The bodies are not ported: running one fails.

rupal_update::update_last_removed!("image", 8201);
rupal_update::removed_post_updates!(
    "image",
    [
        ("image_post_update_image_style_dependencies", "9.0.0"),
        (
            "image_post_update_scale_and_crop_effect_add_anchor",
            "9.0.0"
        ),
        ("image_post_update_image_loading_attribute", "10.0.0"),
    ]
);
