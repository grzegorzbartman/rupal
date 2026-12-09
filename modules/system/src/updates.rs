//! `system.install` update functions and `system.post_update.php`.

use rupal_php_compat::Value;
use rupal_update::{UpdateContext, UpdateFuture};

rupal_update::update_last_removed!("system", 11300);
rupal_update::hook_update_n!(
    "system",
    11400,
    "Moved to search_update_11401().",
    system_update_noop
);
rupal_update::hook_update_n!(
    "system",
    11401,
    "Moved to search_update_11402().",
    system_update_noop
);
rupal_update::hook_update_n!(
    "system",
    12000,
    "Remove the deprecated sequences table.",
    system_update_12000
);
rupal_update::hook_update_n!(
    "system",
    12001,
    "Equivalent update to 11102.",
    system_update_12001
);
rupal_update::hook_update_n!(
    "system",
    12002,
    "Install new design token entity type.",
    system_update_12002
);

/// `system_update_11400()`, `system_update_11401()`: empty (moved to search).
fn system_update_noop<'a>(_ctx: &'a mut UpdateContext<'_>) -> UpdateFuture<'a> {
    Box::pin(async { Ok(None) })
}

/// `system_update_12000()`: drops the `sequences` table.
fn system_update_12000<'a>(ctx: &'a mut UpdateContext<'_>) -> UpdateFuture<'a> {
    Box::pin(async move {
        if ctx.conn.table_exists("sequences").await? {
            ctx.conn.drop_table("sequences").await?;
        }
        Ok(None)
    })
}

/// `system_update_12001()`: a no-op that keeps 11.4+ sites from "updating"
/// to 12.0 (a downgrade); it prints the skip message of an equivalent update.
fn system_update_12001<'a>(ctx: &'a mut UpdateContext<'_>) -> UpdateFuture<'a> {
    Box::pin(async move {
        let Some((module, number)) = ctx.current_update.clone() else {
            return Ok(None);
        };
        Ok(ctx
            .schema
            .equivalent_update(&module, number)
            .await?
            .map(|e| e.to_skip_message()))
    })
}

/// `system_update_12002()`: PHP installs the `design_token` config entity
/// type into the last installed entity definitions when the change list says
/// it is new. Rupal keeps no installed entity definitions
/// (`entity.definitions.installed`) and a config entity type has
/// no table, so there is nothing to write.
fn system_update_12002<'a>(_ctx: &'a mut UpdateContext<'_>) -> UpdateFuture<'a> {
    Box::pin(async { Ok(None) })
}

rupal_update::post_update!(
    "system",
    "migrate_compress_setting",
    "Migrate to new compress setting.",
    system_post_update_migrate_compress_setting
);
rupal_update::post_update!(
    "system",
    "remove_non_admin_routes_state",
    "Remove non-admin routes state key.",
    system_post_update_remove_non_admin_routes_state
);
rupal_update::post_update!(
    "system",
    "clear_admin_compact_mode_config",
    "Remove the admin_compact_mode config.",
    system_post_update_clear_admin_compact_mode_config
);
rupal_update::post_update!(
    "system",
    "mark_installation_finished",
    "Mark the installation as finished on sites with incomplete install state.",
    system_post_update_mark_installation_finished
);

/// PHP `(bool)` of a config value.
fn php_bool(v: Option<&Value>) -> bool {
    match v {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(Value::Int(n)) => *n != 0,
        Some(Value::Float(f)) => *f != 0.0,
        Some(Value::String(s)) => !(s.is_empty() || s.as_slice() == b"0"),
        Some(Value::Array(a)) => !a.is_empty(),
        Some(_) => true,
    }
}

/// `system_post_update_migrate_compress_setting()`: `compress` becomes
/// `(bool) gzip` (FALSE when `gzip` is gone, as on a new 12.x site).
fn system_post_update_migrate_compress_setting<'a>(
    ctx: &'a mut UpdateContext<'_>,
) -> UpdateFuture<'a> {
    Box::pin(async move {
        let mut config = ctx.config.get_editable("system.performance").await?;
        let css = php_bool(config.get("css.gzip"));
        let js = php_bool(config.get("js.gzip"));
        config.set("css.compress", Value::Bool(css))?;
        config.set("js.compress", Value::Bool(js))?;
        config.clear("css.gzip");
        config.clear("js.gzip");
        config.save().await?;
        Ok(None)
    })
}

/// `system_post_update_remove_non_admin_routes_state()`.
fn system_post_update_remove_non_admin_routes_state<'a>(
    ctx: &'a mut UpdateContext<'_>,
) -> UpdateFuture<'a> {
    Box::pin(async move {
        ctx.php_state.delete("routing.non_admin_routes").await?;
        Ok(None)
    })
}

/// `system_post_update_clear_admin_compact_mode_config()`.
fn system_post_update_clear_admin_compact_mode_config<'a>(
    ctx: &'a mut UpdateContext<'_>,
) -> UpdateFuture<'a> {
    Box::pin(async move {
        let mut config = ctx.config.get_editable("system.site").await?;
        config.clear("admin_compact_mode");
        config.save().await?;
        Ok(None)
    })
}

/// `system_post_update_mark_installation_finished()`. `install_task` and
/// `install_time` are read by PHP at boot: written in PHP format.
fn system_post_update_mark_installation_finished<'a>(
    ctx: &'a mut UpdateContext<'_>,
) -> UpdateFuture<'a> {
    Box::pin(async move {
        let task = ctx.php_state.get("install_task").await?;
        if task.as_ref().and_then(Value::as_str) != Some("done") {
            ctx.php_state
                .set("install_task", &Value::str("done"))
                .await?;
        }
        let time = ctx.php_state.get("install_time").await?;
        if !php_bool(time.as_ref()) {
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_secs());
            ctx.php_state
                .set("install_time", &Value::Int(i64::try_from(now).unwrap_or(0)))
                .await?;
        }
        Ok(None)
    })
}

rupal_update::removed_post_updates!(
    "system",
    [
        (
            "system_post_update_recalculate_configuration_entity_dependencies",
            "9.0.0"
        ),
        ("system_post_update_add_region_to_entity_displays", "9.0.0"),
        ("system_post_update_hashes_clear_cache", "9.0.0"),
        ("system_post_update_timestamp_plugins", "9.0.0"),
        ("system_post_update_classy_message_library", "9.0.0"),
        ("system_post_update_field_type_plugins", "9.0.0"),
        ("system_post_update_field_formatter_entity_schema", "9.0.0"),
        ("system_post_update_fix_jquery_extend", "9.0.0"),
        ("system_post_update_change_action_plugins", "9.0.0"),
        ("system_post_update_change_delete_action_plugins", "9.0.0"),
        ("system_post_update_language_item_callback", "9.0.0"),
        ("system_post_update_extra_fields", "9.0.0"),
        ("system_post_update_states_clear_cache", "9.0.0"),
        (
            "system_post_update_add_expand_all_items_key_in_system_menu_block",
            "9.0.0"
        ),
        ("system_post_update_clear_menu_cache", "9.0.0"),
        ("system_post_update_layout_plugin_schema_change", "9.0.0"),
        (
            "system_post_update_entity_reference_autocomplete_match_limit",
            "9.0.0"
        ),
        ("system_post_update_extra_fields_form_display", "10.0.0"),
        ("system_post_update_uninstall_simpletest", "10.0.0"),
        (
            "system_post_update_uninstall_entity_reference_module",
            "10.0.0"
        ),
        (
            "system_post_update_entity_revision_metadata_bc_cleanup",
            "10.0.0"
        ),
        ("system_post_update_uninstall_classy", "10.0.0"),
        ("system_post_update_uninstall_stable", "10.0.0"),
        ("system_post_update_claro_dropbutton_variants", "10.0.0"),
        ("system_post_update_schema_version_int", "10.0.0"),
        ("system_post_update_delete_rss_settings", "10.0.0"),
        (
            "system_post_update_remove_key_value_expire_all_index",
            "10.0.0"
        ),
        ("system_post_update_service_advisory_settings", "10.0.0"),
        ("system_post_update_delete_authorize_settings", "10.0.0"),
        ("system_post_update_sort_all_config", "10.0.0"),
        (
            "system_post_update_enable_provider_database_driver",
            "10.0.0"
        ),
        ("system_post_update_linkset_settings", "11.0.0"),
        ("system_post_update_enable_password_compatibility", "11.0.0"),
        ("system_post_update_remove_asset_entries", "11.0.0"),
        ("system_post_update_remove_asset_query_string", "11.0.0"),
        (
            "system_post_update_add_description_to_entity_view_mode",
            "11.0.0"
        ),
        (
            "system_post_update_add_description_to_entity_form_mode",
            "11.0.0"
        ),
        ("system_post_update_set_blank_log_url_to_null", "11.0.0"),
        ("system_post_update_mailer_dsn_settings", "11.0.0"),
        (
            "system_post_update_mailer_structured_dsn_settings",
            "11.0.0"
        ),
        ("system_post_update_amend_config_sync_readme_url", "11.0.0"),
        ("system_post_update_mail_notification_setting", "11.0.0"),
        (
            "system_post_update_set_cron_logging_setting_to_boolean",
            "11.0.0"
        ),
        (
            "system_post_update_move_development_settings_to_keyvalue",
            "11.0.0"
        ),
        (
            "system_post_update_add_langcode_to_all_translatable_config",
            "11.0.0"
        ),
        (
            "system_post_update_convert_empty_country_and_timezone_settings_to_null",
            "12.0.0"
        ),
        ("system_post_update_sdc_uninstall", "12.0.0"),
        ("system_post_update_remove_rss_cdata_subscriber", "12.0.0"),
        ("system_post_update_remove_path_key", "12.0.0"),
        (
            "system_post_update_convert_empty_description_entity_form_modes_to_null",
            "12.0.0"
        ),
        ("system_post_update_delete_rss_config", "12.0.0"),
    ]
);
