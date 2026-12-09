//! `workspaces.install` / `workspaces.post_update.php` update registrations.
//!
//! The installer takes the installed schema version and the existing post
//! updates from them. The bodies are not ported: running one fails.

rupal_update::update_last_removed!("workspaces", 11303);
rupal_update::removed_post_updates!(
    "workspaces",
    [
        ("workspaces_post_update_access_clear_caches", "9.0.0"),
        ("workspaces_post_update_remove_default_workspace", "9.0.0"),
        ("workspaces_post_update_move_association_data", "9.0.0"),
        ("workspaces_post_update_update_deploy_form_display", "9.0.0"),
        (
            "workspaces_post_update_remove_association_schema_data",
            "10.0.0"
        ),
        (
            "workspaces_post_update_modify_base_field_author_override",
            "10.0.0"
        ),
    ]
);
rupal_update::update_dependencies!("workspaces", [("workspaces", 11102, "system", 11201),]);
