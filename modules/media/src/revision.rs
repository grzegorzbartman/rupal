//! `EntityRevisionViewController` of media items (`entity.media.revision`): the revision of `{media_revision}`
//! through the media view builder in `full`, with the title of
//! `EntityRevisionViewController::title()` ("Revision of %title from
//! %date"). The plugin is registered by the views crate
//! (`rupal_module_views::term_revision`), which dispatches on the route.

use rupal_database::Value as DbValue;
use rupal_form::php::t;
use rupal_page::controller::{ControllerRequest, ControllerResponse, MainContent};
use rupal_page::{PageContext, PageError};
use rupal_php_compat::Value;
use rupal_render::Element;

/// The revision page of a media item.
///
/// # Errors
///
/// [`PageError::NotFound`] for a revision that does not exist or that is
/// not a revision of `{media}`; database errors and unported formatters.
pub async fn revision_view(
    ctx: &PageContext,
    request: &ControllerRequest,
) -> Result<ControllerResponse, PageError> {
    let param = |name: &str| {
        ctx.request
            .raw_parameter(name)
            .and_then(|v| v.parse::<i64>().ok())
            .ok_or(PageError::NotFound)
    };
    let id = param("media")?;
    let vid = param("media_revision")?;
    let page = rupal_module_node::view::load_revision(
        &request.services.conn,
        &ctx.config,
        "media",
        vid,
        &ctx.request.language.content,
    )
    .await?
    .ok_or(PageError::NotFound)?;
    if page.node.id() != Some(id) {
        return Err(PageError::NotFound);
    }
    let mut build = crate::view::view(ctx, &page, "full")?;
    build.insert("#entity_type", Value::str("media"));
    let created = page
        .node
        .get_value("revision_created", "value")
        .and_then(DbValue::to_php_string)
        .and_then(|s| s.parse::<i64>().ok())
        .unwrap_or(0);
    let date = rupal_page::context::format_date(&ctx.config, created, "medium", "", "");
    let title = t(
        "Revision of %title from %date",
        &[
            ("%title", Value::str(&crate::form::label_of(&page.node))),
            ("%date", Value::str(&date)),
        ],
    );
    Ok(ControllerResponse::Page(Box::new(MainContent {
        element: Element::from_php(&build)?,
        title: Some(title),
        parameters: Vec::new(),
    })))
}

/// The latest version page of a moderated media item
/// (`entity.media.latest_version`): the
/// latest revision through the media view builder in `full` with the
/// moderation control.
async fn latest_version(
    ctx: &PageContext,
    request: &ControllerRequest,
) -> Result<ControllerResponse, PageError> {
    if ctx.request.route != "entity.media.latest_version" {
        return Err(PageError::NotImplemented(format!(
            "entity view of media on {}",
            ctx.request.route
        )));
    }
    let entity =
        rupal_entity_form::moderation::latest_version_entity(ctx, request, "media").await?;
    let vid = entity.revision_id().ok_or(PageError::NotFound)?;
    let page = rupal_module_node::view::load_revision(
        &request.services.conn,
        &ctx.config,
        "media",
        vid,
        &ctx.request.language.content,
    )
    .await?
    .ok_or(PageError::NotFound)?;
    let build = crate::view::view(ctx, &page, "full")?;
    rupal_entity_form::moderation::latest_version_page(ctx, request, &page.node, build).await
}

rupal_page::request_controller!(
    /// `EntityViewController::view()` of media items (`_entity_view`
    /// `media.full`): the latest version page.
    MediaViewController,
    "entity_view.media",
    |ctx, request| { latest_version(ctx, request).await }
);
