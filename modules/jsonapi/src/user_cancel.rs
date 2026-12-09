//! The DELETE of a user over the API.
//!
//! JSON:API's `EntityResource::deleteIndividual()` cancels the account with
//! `user.settings:cancel_method` through `AccountCancellation::cancel()` and
//! a non-progressive batch (`batch_process()` runs its operations in the
//! request): `hook_user_cancel()` (node's mass update), then
//! `cancelAccount()` (block or delete, the `user` log entry, the status
//! message). No notification mail (`$edit` is empty). REST's
//! `EntityResource::delete()` calls `$entity->delete()` instead (node's
//! `hook_user_predelete()`, the user's rows).

use std::sync::Arc;

use rupal_module_user::cancel::AccountCancellation;
use rupal_module_user::log::LogRequest;
use rupal_module_user::mail::{MailRequest, UserMailer};
use rupal_page::PageError;
use rupal_page::api::ApiRequest;
use rupal_php_compat::Value;
use rupal_routing::UrlContext;
use rupal_session::AccountInterface;

use crate::document::JsonApiError;

/// A [`PageError`] as a JSON:API error: 501 for an unported part.
#[must_use]
pub fn page_error(e: PageError) -> JsonApiError {
    match e {
        PageError::NotImplemented(what) => {
            JsonApiError::new(501, format!("not implemented: {what}"))
        }
        e => JsonApiError::new(500, e.to_string()),
    }
}

/// The cancellation services of an API request.
#[must_use]
pub fn cancellation(req: &ApiRequest) -> AccountCancellation {
    let services = req.request.services.clone();
    let host = req
        .scheme_and_http_host
        .split_once("://")
        .map_or(req.scheme_and_http_host.as_str(), |(_, h)| h)
        .to_owned();
    let log = LogRequest {
        location: format!("{}{}", req.scheme_and_http_host, req.request.request_uri),
        ip: req.request.client_ip.clone(),
    };
    let modules: Vec<String> = rupal_kernel::RequestContext::with(|c| {
        c.snapshot
            .module_list()
            .iter()
            .map(|m| m.as_str().to_owned())
            .collect()
    })
    .unwrap_or_default();
    let has = |m: &str| modules.iter().any(|x| x == m);
    let current_uid = req.account.id();
    AccountCancellation {
        mailer: UserMailer {
            conn: Arc::clone(&services.conn),
            request: MailRequest {
                routes: Some(Arc::clone(&services.routes)),
                url_context: UrlContext::root("http", &host),
                request_time: services.time.request_time(),
                hash_salt: services.settings.hash_salt.clone(),
                current_uid,
            },
            modules: modules.clone(),
            log: Some((services.clone(), log.clone())),
        },
        node: has("node"),
        comment: has("comment"),
        base: format!("http://{host}"),
        current_uid,
        log,
        services,
    }
}

/// `user.settings:cancel_method` (default `user_cancel_block`).
async fn cancel_method(req: &ApiRequest) -> Result<String, JsonApiError> {
    let storage = rupal_config::DatabaseStorage::cached(&req.request.services.conn);
    let data = storage
        .read("", "user.settings")
        .await
        .map_err(|e| JsonApiError::new(500, e.to_string()))?;
    Ok(data
        .as_ref()
        .and_then(|d| d.get("cancel_method"))
        .and_then(Value::as_str)
        .filter(|m| !m.is_empty())
        .unwrap_or("user_cancel_block")
        .to_owned())
}

/// `deleteIndividual()` of a user: `cancel([], $uid, $cancel_method)` and the
/// batch's `cancelAccount()` in the request. The status messages go to the
/// session, as PHP's messenger does.
///
/// # Errors
///
/// 501 for the parts that are not ported; 500 for
/// a database error.
pub async fn cancel(req: &ApiRequest, uid: u64) -> Result<(), JsonApiError> {
    let method = cancel_method(req).await?;
    let cancellation = cancellation(req);
    let messenger = rupal_form::SessionMessenger(Arc::clone(&req.request.services.session));
    let mut operations = Vec::new();
    cancellation
        .cancel(&messenger, &mut operations, false, uid, &method)
        .await
        .map_err(page_error)?;
    // `$batch['progressive'] = FALSE; batch_process()`: every set (node's
    // bulk update above ten nodes too) and the finish callbacks now.
    cancellation
        .process_operations(&messenger, &operations)
        .await
        .map_err(page_error)?;
    rupal_module_user::cancel::finish_operations(&messenger, &operations);
    Ok(())
}
