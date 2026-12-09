//! `ckeditor5.install` / `ckeditor5.post_update.php` update registrations.
//!
//! The installer takes the installed schema version and the existing post
//! updates from them. The bodies are not ported: running one fails.

rupal_update::removed_post_updates!(
    "ckeditor5",
    [
        ("ckeditor5_post_update_alignment_buttons", "10.0.0"),
        ("ckeditor5_post_update_image_toolbar_item", "11.0.0"),
        (
            "ckeditor5_post_update_plugins_settings_export_order",
            "11.0.0"
        ),
        ("ckeditor5_post_update_code_block", "11.0.0"),
        ("ckeditor5_post_update_list_multiblock", "11.0.0"),
        ("ckeditor5_post_update_list_start_reversed", "11.0.0"),
        ("ckeditor5_post_update_list_type", "12.0.0"),
        ("ckeditor5_post_update_list_type_again", "12.0.0"),
    ]
);
