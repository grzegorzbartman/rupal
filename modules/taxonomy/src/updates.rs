//! `taxonomy.install` / `taxonomy.post_update.php` update registrations.
//!
//! The installer takes the installed schema version and the existing post
//! updates from them. The bodies are not ported: running one fails.

rupal_update::update_last_removed!("taxonomy", 10100);
rupal_update::removed_post_updates!(
    "taxonomy",
    [
        ("taxonomy_post_update_clear_views_data_cache", "9.0.0"),
        (
            "taxonomy_post_update_clear_entity_bundle_field_definitions_cache",
            "9.0.0"
        ),
        (
            "taxonomy_post_update_handle_publishing_status_addition_in_views",
            "9.0.0"
        ),
        (
            "taxonomy_post_update_remove_hierarchy_from_vocabularies",
            "9.0.0"
        ),
        (
            "taxonomy_post_update_make_taxonomy_term_revisionable",
            "9.0.0"
        ),
        (
            "taxonomy_post_update_configure_status_field_widget",
            "9.0.0"
        ),
        (
            "taxonomy_post_update_clear_views_argument_validator_plugins_cache",
            "10.0.0"
        ),
        ("taxonomy_post_update_set_new_revision", "11.0.0"),
        (
            "taxonomy_post_update_set_vocabulary_description_to_null",
            "11.0.0"
        ),
    ]
);
