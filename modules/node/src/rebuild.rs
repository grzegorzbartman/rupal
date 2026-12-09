//! `RebuildPermissionsForm` (`node.configure_rebuild_confirm`,
//! `/admin/reports/status/rebuild`, `access administration pages`): the confirm form of the "Rebuild permissions"
//! link of the status report. The submit is `NodeAccessRebuild::rebuild(TRUE)`
//! ([`crate::updates::node_access_rebuild`]) and returns to the status
//! report.
//!
//! PHP runs a batch only when a module implements `hook_node_grants()` (no
//! core module does); Rupal rebuilds at once in both cases, with the batch's
//! closing message ("The content access permissions have been rebuilt.")
//! when grants were written.

use std::sync::Arc;

use async_trait::async_trait;
use rupal_form::php::t;
use rupal_form::{FormContext, FormInterface, FormState};
use rupal_page::controller::{ControllerRequest, ControllerResponse};
use rupal_page::{PageContext, PageError};
use rupal_php_compat::{PhpArray, Value};
use rupal_routing::Url;

/// The form.
#[derive(Debug, Clone)]
pub struct RebuildPermissionsForm {
    conn: Arc<rupal_database::Connection>,
}

#[async_trait]
impl FormInterface for RebuildPermissionsForm {
    fn form_id(&self) -> String {
        "node_configure_rebuild_confirm".into()
    }

    async fn build_form(
        &self,
        form: PhpArray,
        _state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<PhpArray> {
        let cancel = Url::from_route("system.status", PhpArray::new(), PhpArray::new());
        let mut form = rupal_page::config_entity::confirm_form(
            form,
            t(
                "Are you sure you want to rebuild the permissions on site content?",
                &[],
            ),
            t("Rebuild permissions", &[]),
            &cancel,
        );
        let mut description = PhpArray::new();
        description.insert(
            "#markup",
            t(
                "This action rebuilds all permissions on site content, and may be a lengthy process. This action cannot be undone.",
                &[],
            ),
        );
        form.insert("description", Value::Array(description));
        Ok(form)
    }

    async fn submit_form(
        &self,
        _form: &mut PhpArray,
        state: &mut FormState,
        ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        let snapshot = rupal_kernel::RequestContext::with(|c| Arc::clone(&c.snapshot));
        let written =
            crate::updates::node_access_rebuild(&self.conn, snapshot.as_ref().map(|s| s.hooks()))
                .await
                .map_err(|e| rupal_form::FormError::Database(e.to_string()))?;
        let grants =
            rupal_entity::access::has_node_grants(&rupal_entity::access::EntityAccessContext {
                conn: &self.conn,
                hooks: snapshot.as_ref().map(|s| s.hooks()),
                multilingual: false,
                content_moderation: false,
            });
        let message = if grants || written > 0 {
            t("The content access permissions have been rebuilt.", &[])
        } else {
            t("Content permissions have been rebuilt.", &[])
        };
        ctx.messenger.add_message(message, "status");
        state.set_redirect("system.status", PhpArray::new());
        Ok(())
    }
}

async fn page(
    ctx: &PageContext,
    request: &Arc<ControllerRequest>,
) -> Result<ControllerResponse, PageError> {
    let form = RebuildPermissionsForm {
        conn: Arc::clone(&request.services.conn),
    };
    let title = t(
        "Are you sure you want to rebuild the permissions on site content?",
        &[],
    );
    rupal_page::form::form_page(&form, ctx, request, Some(title)).await
}

rupal_page::request_controller!(
    /// `node.configure_rebuild_confirm`.
    RebuildPermissionsController,
    "Drupal\\node\\Form\\RebuildPermissionsForm",
    |ctx, request| { page(ctx, request).await }
);
