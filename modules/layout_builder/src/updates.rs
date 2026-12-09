//! `layout_builder.install` / `layout_builder.post_update.php` update registrations.
//!
//! The installer takes the installed schema version and the existing post
//! updates from them. The bodies are not ported: running one fails.

rupal_update::hook_update_n!(
    "layout_builder",
    12001,
    "Uninstall the layout_builder_expose_all_field_blocks module.",
    not_implemented
);
rupal_update::update_last_removed!("layout_builder", 8602);
rupal_update::removed_post_updates!(
    "layout_builder",
    [
        (
            "layout_builder_post_update_rebuild_plugin_dependencies",
            "9.0.0"
        ),
        ("layout_builder_post_update_add_extra_fields", "9.0.0"),
        (
            "layout_builder_post_update_section_storage_context_definitions",
            "9.0.0"
        ),
        (
            "layout_builder_post_update_overrides_view_mode_annotation",
            "9.0.0"
        ),
        (
            "layout_builder_post_update_cancel_link_to_discard_changes_form",
            "9.0.0"
        ),
        (
            "layout_builder_post_update_remove_layout_is_rebuilding",
            "9.0.0"
        ),
        ("layout_builder_post_update_routing_entity_form", "9.0.0"),
        (
            "layout_builder_post_update_discover_blank_layout_plugin",
            "9.0.0"
        ),
        ("layout_builder_post_update_routing_defaults", "9.0.0"),
        (
            "layout_builder_post_update_discover_new_contextual_links",
            "9.0.0"
        ),
        ("layout_builder_post_update_fix_tempstore_keys", "9.0.0"),
        (
            "layout_builder_post_update_section_third_party_settings_schema",
            "9.0.0"
        ),
        (
            "layout_builder_post_update_layout_builder_dependency_change",
            "9.0.0"
        ),
        ("layout_builder_post_update_update_permissions", "9.0.0"),
        (
            "layout_builder_post_update_make_layout_untranslatable",
            "9.0.0"
        ),
        (
            "layout_builder_post_update_override_entity_form_controller",
            "10.0.0"
        ),
        (
            "layout_builder_post_update_section_storage_context_mapping",
            "10.0.0"
        ),
        (
            "layout_builder_post_update_tempstore_route_enhancer",
            "10.0.0"
        ),
        ("layout_builder_post_update_timestamp_formatter", "11.0.0"),
        (
            "layout_builder_post_update_enable_expose_field_block_feature_flag",
            "11.0.0"
        ),
    ]
);
