//! `LayoutBuilderHooks::cron()`.

use rupal_cron::{CronContext, CronError, CronFuture};

/// With block_content, `InlineBlockEntityOperations::removeUnused()`
/// deletes up to 100 inline blocks whose layout entity is gone. Rupal finds
/// them like PHP (`InlineBlockUsage::getUnused()`); deleting them is not
/// ported.
fn layout_builder_cron(ctx: &CronContext) -> CronFuture<'_> {
    Box::pin(async move {
        if !ctx.module_exists("block_content") {
            return Ok(());
        }
        let rows = ctx
            .conn
            .fetch_all(
                "SELECT [t].[block_content_id] AS [block_content_id] FROM {inline_block_usage} [t] WHERE [t].[layout_entity_id] IS NULL AND [t].[layout_entity_type] IS NULL LIMIT 100 OFFSET 0",
                &rupal_database::Args::new(),
            )
            .await?;
        if rows.is_empty() {
            return Ok(());
        }
        Err(CronError::NotImplemented(format!(
            "InlineBlockEntityOperations::removeUnused() ({} unused inline blocks)",
            rows.len()
        )))
    })
}

rupal_cron::hook_cron!("layout_builder", layout_builder_cron);
