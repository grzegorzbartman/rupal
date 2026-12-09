//! Deleting files:
//!
//! - the [`rupal_page::entity_delete::EntityDelete`] registration of `file`
//!   (the "Delete all files" batch of the uninstall page): `File::delete()`
//!   through [`crate::delete`];
//! - `entity.file.delete_form` (`/file/{file}/delete`, `_entity_access:
//!   file.delete`): PHP's `ContentEntityDeleteForm` of a file cannot build:
//!   `getCancelUrl()` asks for the `canonical` link template, which the file
//!   entity type does not have (`UndefinedLinkTemplateException`, a 500).
//!   Rupal answers the same 500 and deletes nothing; the access check
//!   (`FileAccessControlHandler`: `delete any file`, or `delete own files`
//!   for the owner) is rupal-http's.

use std::sync::Arc;

use rupal_file::file_system::FileSystem;
use rupal_file::stream_wrapper::StreamWrapperManager;
use rupal_page::controller::{ControllerRequest, ControllerResponse};
use rupal_page::{PageContext, PageError};

/// PHP's message of `EntityBase::toUrl('canonical')` for a file.
pub const NO_CANONICAL: &str =
    "The \"file\" entity type did not specify a \"canonical\" link template.";

fn delete_registered<'a>(
    ctx: &'a PageContext,
    request: &'a ControllerRequest,
    fid: i64,
) -> rupal_page::entity_delete::DeleteFuture<'a> {
    Box::pin(async move {
        let conn = &request.services.conn;
        let Some(file) = crate::load(conn, fid).await.map_err(|e| e.to_string())? else {
            return Ok(());
        };
        let wrappers = Arc::new(StreamWrapperManager::from_settings(
            &request.services.settings,
            ctx.site_root.clone(),
        ));
        let fs = FileSystem::new(wrappers, &request.services.settings);
        crate::delete(conn, &fs, &file)
            .await
            .map_err(|e| e.to_string())
    })
}

inventory::submit! {
    rupal_page::entity_delete::EntityDelete {
        entity_type: "file",
        delete: delete_registered,
    }
}

/// `entity_form.file.delete`: PHP's form throws while it builds (see the
/// module documentation).
fn delete_form(_ctx: &PageContext) -> Result<ControllerResponse, PageError> {
    Err(PageError::Setup(NO_CANONICAL.into()))
}

rupal_page::request_controller!(
    /// `ContentEntityDeleteForm` of a file (`entity.file.delete_form`).
    FileDeleteFormController,
    "entity_form.file.delete",
    |ctx, _request| { delete_form(ctx) }
);
