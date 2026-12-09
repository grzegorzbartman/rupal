//! Update registrations of the core extensions that have no crate yet (dblog,
//! field, text, update, path_alias; pgsql, path, datetime_range and
//! the default_admin theme), and of syslog, whose crate keeps it here
//! so that binaries without the crate still know it. Move each block to the module's crate when
//! it gets one. Descriptions are what
//! PHP computes from the doc comments (checked by
//! `crates/rupal-cli/tests/update_registry.rs` against the Drupal source).

use rupal_php_compat::Value;

use crate::config_entity_updater;
use crate::context::UpdateContext;
use crate::registry::UpdateFuture;

// ---- dblog
crate::update_last_removed!("dblog", 10101);
crate::removed_post_updates!(
    "dblog",
    [("dblog_post_update_convert_recent_messages_to_view", "9.0.0")]
);

// ---- field
crate::update_last_removed!("field", 8500);
crate::post_update!(
    "field",
    "clear_purge_batch_size",
    "Removes the purge_batch_size config.",
    field_post_update_clear_purge_batch_size
);
crate::removed_post_updates!(
    "field",
    [
        ("field_post_update_save_custom_storage_property", "9.0.0"),
        (
            "field_post_update_entity_reference_handler_setting",
            "9.0.0"
        ),
        ("field_post_update_email_widget_size_setting", "9.0.0"),
        ("field_post_update_remove_handler_submit_setting", "9.0.0"),
    ]
);

/// `field_post_update_clear_purge_batch_size()`.
fn field_post_update_clear_purge_batch_size<'a>(
    ctx: &'a mut UpdateContext<'_>,
) -> UpdateFuture<'a> {
    Box::pin(async move {
        let mut config = ctx.config.get_editable("field.settings").await?;
        if config.is_new() {
            return Ok(None);
        }
        // Settings::get('field_purge_batch_size', 50): Rupal's settings have
        // no such key yet, so the default applies.
        let setting = 50;
        match config.get("purge_batch_size") {
            Some(Value::Int(n)) if *n == setting => {
                config.delete().await?;
                Ok(None)
            }
            other => {
                let shown = match other {
                    Some(Value::Int(n)) => n.to_string(),
                    Some(Value::String(s)) => String::from_utf8_lossy(s).into_owned(),
                    _ => String::new(),
                };
                Ok(Some(format!(
                    "The configuration field.settings:purge_batch_size is deprecated and is set to non-default value {shown}. Support for setting this through configuration will be removed in Drupal 13.0.0 and must set in settings.php: $settings['field_purge_batch_size'] = '{shown}';, see https://www.drupal.org/node/3494023."
                )))
            }
        }
    })
}

// ---- text
crate::hook_update_n!(
    "text",
    11001,
    "Install text_with_summary module.",
    text_update_11001
);
crate::post_update!(
    "text",
    "update_field_storage_dependencies",
    "Update field storage dependencies after text_with_summary install.",
    text_post_update_update_field_storage_dependencies
);
crate::post_update!(
    "text",
    "update_field_dependencies",
    "Update field dependencies after text_with_summary install.",
    text_post_update_update_field_dependencies
);
crate::post_update!(
    "text",
    "update_form_display_dependencies",
    "Update form display dependencies after text_with_summary install.",
    text_post_update_update_form_display_dependencies
);
crate::post_update!(
    "text",
    "update_view_display_dependencies",
    "Update view display dependencies after text_with_summary install.",
    text_post_update_update_view_display_dependencies
);
crate::post_update!(
    "text",
    "update_view_dependencies",
    "Update view dependencies after text_with_summary install.",
    text_post_update_update_view_dependencies
);
crate::removed_post_updates!(
    "text",
    [
        ("text_post_update_add_required_summary_flag", "9.0.0"),
        (
            "text_post_update_add_required_summary_flag_form_display",
            "10.0.0"
        ),
        ("text_post_update_allowed_formats", "11.0.0"),
    ]
);

/// `text_update_11001()`: installs `text_with_summary` when a field storage
/// uses the type. Rupal cannot install modules from an update yet: that case
/// fails; the usual case (no such storage) does nothing, like PHP.
fn text_update_11001<'a>(ctx: &'a mut UpdateContext<'_>) -> UpdateFuture<'a> {
    Box::pin(async move {
        if ctx.module_exists("text_with_summary") {
            return Ok(None);
        }
        for name in ctx.config.list_all("field.storage.").await? {
            let config = ctx.config.get(&name).await?;
            if config.get("type").and_then(Value::as_str) == Some("text_with_summary") {
                return Err(crate::UpdateError::NotImplemented(format!(
                    "text_update_11001(): {name} uses text_with_summary; installing the text_with_summary module from an update"
                )));
            }
        }
        Ok(None)
    })
}

fn text_post_update_update_field_storage_dependencies<'a>(
    ctx: &'a mut UpdateContext<'_>,
) -> UpdateFuture<'a> {
    Box::pin(async move {
        // The callback changes `module` of text_with_summary storages provided
        // by text; Rupal's config entities have no type provider lookup, so
        // such a storage fails (none exist in core 12 sites without the
        // contrib module).
        let mut found = false;
        let mut cb = |e: &rupal_config::entity::ConfigEntity| {
            if e.get("type").and_then(Value::as_str) == Some("text_with_summary")
                && e.get("module").and_then(Value::as_str) == Some("text")
            {
                found = true;
            }
            false
        };
        let r = config_entity_updater::update(ctx, "field_storage_config", Some(&mut cb), false)
            .await?;
        if found {
            return Err(crate::UpdateError::NotImplemented(
                "text_post_update_update_field_storage_dependencies(): a text_with_summary storage of the text module".into(),
            ));
        }
        Ok(r)
    })
}

fn text_post_update_update_field_dependencies<'a>(
    ctx: &'a mut UpdateContext<'_>,
) -> UpdateFuture<'a> {
    Box::pin(config_entity_updater::update(
        ctx,
        "field_config",
        None,
        false,
    ))
}

fn text_post_update_update_form_display_dependencies<'a>(
    ctx: &'a mut UpdateContext<'_>,
) -> UpdateFuture<'a> {
    Box::pin(config_entity_updater::update(
        ctx,
        "entity_form_display",
        None,
        false,
    ))
}

fn text_post_update_update_view_display_dependencies<'a>(
    ctx: &'a mut UpdateContext<'_>,
) -> UpdateFuture<'a> {
    Box::pin(config_entity_updater::update(
        ctx,
        "entity_view_display",
        None,
        false,
    ))
}

fn text_post_update_update_view_dependencies<'a>(
    ctx: &'a mut UpdateContext<'_>,
) -> UpdateFuture<'a> {
    Box::pin(async move {
        if !ctx.module_exists("views") {
            return Ok(None);
        }
        config_entity_updater::update(ctx, "view", None, false).await
    })
}

// ---- update
crate::update_last_removed!("update", 8001);
crate::post_update!(
    "update",
    "clear_disk_cache_again",
    "Removes the legacy 'Update Manager' disk cache (again).",
    update_post_update_clear_disk_cache_again
);
// update.post_update.php names its list `update_remove_post_updates()`, not
// `update_removed_post_updates()`: it is not a hook implementation, and PHP
// ignores it. Rupal registers no removed post updates for `update` either.

/// `update_post_update_clear_disk_cache_again()`: deletes
/// `temporary://update-cache-<id>` and `temporary://update-extraction-<id>`.
fn update_post_update_clear_disk_cache_again<'a>(
    ctx: &'a mut UpdateContext<'_>,
) -> UpdateFuture<'a> {
    Box::pin(async move {
        use sha2::Digest;
        let hash = sha2::Sha256::digest(ctx.settings.hash_salt.as_bytes());
        let id: String =
            hash.iter().map(|b| format!("{b:02x}")).collect::<String>()[..8].to_owned();
        let temp = ctx
            .settings
            .file_temp_path
            .clone()
            .unwrap_or_else(std::env::temp_dir);
        for dir in [
            temp.join(format!("update-cache-{id}")),
            temp.join(format!("update-extraction-{id}")),
        ] {
            if dir.is_dir() {
                std::fs::remove_dir_all(&dir)
                    .map_err(|e| crate::UpdateError::Failed(format!("{}: {e}", dir.display())))?;
            }
        }
        Ok(None)
    })
}

// ---- path_alias
crate::removed_post_updates!(
    "path_alias",
    [
        (
            "path_alias_post_update_drop_path_alias_status_index",
            "11.0.0"
        ),
        (
            "path_alias_post_update_update_path_alias_revision_indexes",
            "12.0.0"
        ),
    ]
);

// ---- syslog
crate::update_last_removed!("syslog", 8400);

// ---- pgsql
crate::update_last_removed!("pgsql", 10101);

// ---- path
crate::update_last_removed!("path", 8200);
crate::removed_post_updates!(
    "path",
    [("path_post_update_create_language_content_settings", "9.0.0")]
);

// ---- datetime_range
crate::removed_post_updates!(
    "datetime_range",
    [
        ("datetime_range_post_update_translatable_separator", "9.0.0"),
        ("datetime_range_post_update_views_string_plugin_id", "9.0.0"),
        ("datetime_range_post_update_from_to_configuration", "11.0.0"),
    ]
);

// ---- default_admin
crate::post_update!(
    "default_admin",
    "rename_focus_color_presets",
    "Renames legacy focus color preset values in theme and user settings.",
    not_implemented
);
