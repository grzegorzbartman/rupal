//! `EntityRevisionViewController` of terms (`entity.taxonomy_term.revision`; media items: `rupal_module_media::revision`): the revision of
//! `{taxonomy_term_revision}` through the term view builder in `full`, with
//! the title of `EntityRevisionViewController::title()` ("Revision of
//! %title from %date").

use rupal_database::Value as DbValue;
use rupal_form::php::t;
use rupal_page::controller::{ControllerRequest, ControllerResponse, MainContent};
use rupal_page::{PageContext, PageError};
use rupal_php_compat::Value;
use rupal_render::Element;

use crate::style;

async fn revision_view(
    ctx: &PageContext,
    request: &ControllerRequest,
) -> Result<ControllerResponse, PageError> {
    if ctx.request.route == "entity.media.revision" {
        return rupal_module_media::revision::revision_view(ctx, request).await;
    }
    if ctx.request.route != "entity.taxonomy_term.revision" {
        return Err(PageError::NotImplemented(format!(
            "EntityRevisionViewController of {}",
            ctx.request.route
        )));
    }
    let vid = ctx
        .request
        .raw_parameter("taxonomy_term_revision")
        .and_then(|v| v.parse::<i64>().ok())
        .ok_or(PageError::NotFound)?;
    let mut term = style::load_term_revision(&request.services.conn, ctx, vid)
        .await?
        .ok_or(PageError::NotFound)?;
    let content = ctx.request.language.content.clone();
    if term.entity.has_translation(&content) {
        term.entity.switch_translation(&content);
    }
    let mut build = style::term_view(ctx, &term, "full")?;
    build.insert("#entity_type", Value::str("taxonomy_term"));
    let created = term
        .entity
        .get_value("revision_created", "value")
        .and_then(DbValue::to_php_string)
        .and_then(|s| s.parse::<i64>().ok())
        .unwrap_or(0);
    let date = rupal_page::context::format_date(&ctx.config, created, "medium", "", "");
    let title = t(
        "Revision of %title from %date",
        &[
            ("%title", Value::str(&term.label())),
            ("%date", Value::str(&date)),
        ],
    );
    Ok(ControllerResponse::Page(Box::new(MainContent {
        element: Element::from_php(&build)?,
        title: Some(title),
        parameters: Vec::new(),
    })))
}

/// The latest version page of a moderated term
/// (`entity.taxonomy_term.latest_version`): the latest revision through the term view builder in `full` with
/// the moderation control. The canonical route is the `taxonomy_term` view.
async fn latest_version(
    ctx: &PageContext,
    request: &ControllerRequest,
) -> Result<ControllerResponse, PageError> {
    if ctx.request.route != "entity.taxonomy_term.latest_version" {
        return Err(PageError::NotImplemented(format!(
            "entity view of taxonomy_term on {}",
            ctx.request.route
        )));
    }
    let tid = ctx
        .request
        .raw_parameter("taxonomy_term")
        .and_then(|v| v.parse::<i64>().ok())
        .ok_or(PageError::NotFound)?;
    let fields = style::load_term(&request.services.conn, ctx, tid)
        .await?
        .ok_or(PageError::NotFound)?
        .fields;
    let entity =
        rupal_entity_form::moderation::latest_version_entity(ctx, request, "taxonomy_term").await?;
    let term = style::Term::new(&request.services.conn, entity.clone(), fields).await?;
    let build = style::term_view(ctx, &term, "full")?;
    rupal_entity_form::moderation::latest_version_page(ctx, request, &entity, build).await
}

rupal_page::request_controller!(
    /// `EntityViewController::view()` of terms (`_entity_view`
    /// `taxonomy_term.full`): the latest version page.
    TermViewController,
    "entity_view.taxonomy_term",
    |ctx, request| { latest_version(ctx, request).await }
);

rupal_page::request_controller!(
    /// `EntityRevisionViewController` (the `revision` link template).
    EntityRevisionViewController,
    "Drupal\\Core\\Entity\\Controller\\EntityRevisionViewController",
    |ctx, request| { revision_view(ctx, request).await }
);
