//! `block.install` / `block.post_update.php` update registrations.

use rupal_config::entity::{ConfigEntityStorage, core_config_entity_type};
use rupal_php_compat::Value;
use rupal_update::{UpdateContext, UpdateFuture};

rupal_update::update_last_removed!("block", 8003);
rupal_update::post_update!(
    "block",
    "remove_syndicate_blocks",
    "Delete blocks placed using the removed Syndicate block plugin.",
    block_post_update_remove_syndicate_blocks
);
rupal_update::removed_post_updates!(
    "block",
    [
        (
            "block_post_update_disable_blocks_with_missing_contexts",
            "9.0.0"
        ),
        ("block_post_update_disabled_region_update", "9.0.0"),
        ("block_post_update_fix_negate_in_conditions", "9.0.0"),
        ("block_post_update_replace_node_type_condition", "10.0.0"),
        ("block_post_update_make_weight_integer", "12.0.0"),
        (
            "block_post_update_set_menu_block_depth_to_null_if_zero",
            "12.0.0"
        ),
    ]
);

/// `block_post_update_remove_syndicate_blocks()`: deletes blocks with plugin
/// `node_syndicate_block` and `settings.provider` `node`
/// (`loadByProperties()`).
fn block_post_update_remove_syndicate_blocks<'a>(
    ctx: &'a mut UpdateContext<'_>,
) -> UpdateFuture<'a> {
    Box::pin(async move {
        let Some(t) = core_config_entity_type("block") else {
            return Ok(None);
        };
        let storage = ConfigEntityStorage::new(t, ctx.config);
        let blocks: Vec<_> = storage
            .load_multiple(None)
            .await?
            .into_iter()
            .filter(|b| {
                b.get("plugin").and_then(Value::as_str) == Some("node_syndicate_block")
                    && b.get("settings")
                        .and_then(|s| s.get("provider"))
                        .and_then(Value::as_str)
                        == Some("node")
            })
            .collect();
        if !blocks.is_empty() {
            storage.delete(&blocks).await?;
        }
        Ok(None)
    })
}
