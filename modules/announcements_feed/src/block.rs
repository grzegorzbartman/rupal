//! `AnnounceBlock` (`announce_block`): the feed in a block, rendered with the
//! `announcements_feed` theme hook (`AnnounceRenderer::render()`).

use std::borrow::Cow;

use rupal_page::blocks::{
    Block, BlockBuildContext, BlockDefinition, BlockKind, BlockPlugin, DeferredBlockBuild,
};
use rupal_page::{PageContext, PageError};
use rupal_plugin::{CreateArgs, CreatePlugin, PluginError, plugin};
use rupal_render::Element;

/// `AnnounceBlock`.
#[plugin(Block, id = "announce_block", definition = BlockDefinition {
    admin_label: Cow::Borrowed("Announcements Feed"),
    provider: Cow::Borrowed("announcements_feed"),
    kind: BlockKind::Normal,
})]
#[derive(Debug)]
pub struct AnnounceBlock;

impl CreatePlugin<Block> for AnnounceBlock {
    fn create(_args: CreateArgs<'_, Block>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

impl BlockPlugin for AnnounceBlock {
    /// `blockAccess()`: `allowedIfHasPermission('access announcements')`.
    fn access(&self, ctx: &PageContext) -> bool {
        ctx.account.has_permission("access announcements")
    }

    fn access_cache_contexts(&self, _ctx: &PageContext) -> Vec<String> {
        vec!["user.permissions".into()]
    }

    /// `build()` needs the database and the HTTP client: see
    /// [`BlockPlugin::deferred_build`].
    fn build(&self, _ctx: &mut BlockBuildContext<'_>) -> Result<Element, PageError> {
        Err(PageError::NotImplemented(
            "announce_block outside the block page variant".into(),
        ))
    }

    fn deferred_build(&self, _ctx: &PageContext) -> Option<DeferredBlockBuild> {
        Some(Box::new(move |page, request| {
            Box::pin(async move {
                let fetcher = crate::controller::request_fetcher(&page, &request)?;
                Ok(Element::from_php(
                    &crate::controller::render(&fetcher).await,
                )?)
            })
        }))
    }
}
