//! Content block revisions: the
//! `revision-revert`/`revision-delete` entity forms (`RevisionRevertForm`,
//! `RevisionDeleteForm`; `rupal_entity_form::revision` with
//! [`Flavor::Generic`]). The version history
//! (`entity.block_content.version_history`) is the generic
//! `VersionHistoryController` of the taxonomy crate
//! (`rupal_module_taxonomy::revisions`).

use rupal_database::Value as DbValue;
use rupal_entity_form::revision::{self, Flavor, Operation, RevisionForm};
use rupal_page::config_entity::LogContext;
use rupal_page::controller::{ControllerRequest, ControllerResponse};
use rupal_page::{PageContext, PageError};

/// A content block revision form page.
async fn revision_form_page(
    ctx: &PageContext,
    request: &ControllerRequest,
    operation: Operation,
) -> Result<ControllerResponse, PageError> {
    let conn = &request.services.conn;
    let vid = ctx
        .request
        .raw_parameter("block_content_revision")
        .and_then(|n| n.parse::<i64>().ok())
        .ok_or(PageError::NotFound)?;
    let rev = revision::load_revision(conn, "block_content", vid).await?;
    let default = revision::load_default(conn, &rev).await?;
    let history_access = revision::entity_access(ctx, conn, &default, "view all revisions").await?;
    // `toUrl()` is `entity.block_content.canonical`: `_entity_access`
    // `block_content.update` (the handler forbids non-reusable blocks, as
    // `_block_content_reusable` does).
    let canonical_access = revision::entity_access(ctx, conn, &default, "update").await?;
    let bundle = rev.bundle();
    // `EntityTypeBundleInfo`: the block type label.
    let bundle_label = ctx
        .config
        .string(&format!("block_content.type.{bundle}"), &["label"])
        .unwrap_or_else(|| bundle.clone());
    let created = rev
        .get_value("revision_created", "value")
        .and_then(DbValue::to_php_string)
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);
    let revision_date = rupal_page::context::format_date(&ctx.config, created, "medium", "", "");
    let form = RevisionForm {
        flavor: Flavor::Generic,
        operation,
        revision: rev,
        bundle_label,
        revision_date,
        history_access,
        canonical_access,
        translation: None,
        services: request.services.clone(),
        uid: ctx.account.uid,
        default_langcode: ctx
            .config
            .string("system.site", &["default_langcode"])
            .unwrap_or_else(|| "en".into()),
        log: LogContext::of(ctx, request),
    };
    rupal_page::admin_list::form(&form, ctx, request).await
}

rupal_page::request_controller!(
    /// `RevisionRevertForm` of content blocks
    /// (`entity.block_content.revision_revert_form`).
    BlockContentRevisionRevertController,
    "entity_form.block_content.revision-revert",
    |ctx, request| { revision_form_page(ctx, request, Operation::Revert).await }
);

rupal_page::request_controller!(
    /// `RevisionDeleteForm` of content blocks
    /// (`entity.block_content.revision_delete_form`).
    BlockContentRevisionDeleteController,
    "entity_form.block_content.revision-delete",
    |ctx, request| { revision_form_page(ctx, request, Operation::Delete).await }
);
