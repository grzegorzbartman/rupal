//! Account cancellation:
//! `AccountCancellation` (`cancel()`, `cancelAccount()`, `cancelMethods()`),
//! `UserCancelForm` (`entity.user.cancel_form`), `UserController::
//! confirmCancel()` (`user.cancel_confirm`, the link of the
//! `cancel_confirm` mail) and `UserMultipleCancelConfirm`
//! (`user.multiple_cancel_confirm`, the confirm form of the
//! `user_cancel_user_action` bulk action).
//!
//! Like PHP, `cancel()` runs the `hook_user_cancel()` implementations at
//! once (comment's `userCancel()`, node's `NodeBulkUpdate` for at most ten
//! nodes; more nodes are a batch set before the account's) and leaves the account itself to a batch (`/batch`,
//! `rupal_module_system::batch`): block, or delete with comment's and node's
//! `hook_user_predelete()`, the notification mails, the messages and the
//! `user` log entries.

use std::sync::Arc;

use async_trait::async_trait;
use rupal_database::Value as DbValue;
use rupal_entity::save::SaveContext;
use rupal_entity::sql::SqlContentEntityStorage;
use rupal_form::php::{self, t};
use rupal_form::{FormContext, FormInterface, FormState, Messenger};
use rupal_page::admin_list::arr;
use rupal_page::controller::{ControllerRequest, ControllerResponse};
use rupal_page::{PageContext, PageError, RequestServices};
use rupal_php_compat::{PhpArray, Value};
use rupal_routing::UrlContext;
use serde_json::{Value as Json, json};

use rupal_module_node::actions::BulkUpdate;

use crate::log::LogRequest;
use crate::mail::{MailRequest, UserMailer};

/// The private tempstore collection of the cancel bulk action.
pub const CANCEL_COLLECTION: &str = "user_user_operations_cancel";

/// The batch kind of the account cancellation.
const BATCH_KIND: &str = "user_cancel";

fn setup(e: impl std::fmt::Display) -> PageError {
    PageError::Setup(e.to_string())
}

fn form_err(e: PageError) -> rupal_form::FormError {
    match e {
        PageError::NotImplemented(what) => rupal_form::FormError::NotImplemented(what),
        e => rupal_form::FormError::Database(e.to_string()),
    }
}

/// The facts of an account that the cancellation reads.
#[derive(Debug, Clone)]
pub struct CancelAccount {
    /// `id()`.
    pub uid: u64,
    /// `getAccountName()` (also `getDisplayName()`/`label()`).
    pub name: String,
    /// `getEmail()`.
    pub mail: String,
}

/// Loads the account `uid`; `None`: no such user.
///
/// # Errors
///
/// A database error.
pub async fn load_account(
    conn: &rupal_database::Connection,
    uid: u64,
) -> Result<Option<CancelAccount>, PageError> {
    let rows = conn
        .fetch_all(
            "SELECT [name], [mail] FROM {users_field_data} WHERE [uid] = :uid AND [default_langcode] = 1",
            &rupal_database::args![":uid" => i64::try_from(uid).unwrap_or(i64::MAX)],
        )
        .await
        .map_err(setup)?;
    Ok(rows.first().map(|r| {
        let text = |c: &str| {
            r.get(c)
                .and_then(DbValue::to_php_string)
                .unwrap_or_default()
        };
        CancelAccount {
            uid,
            name: text("name"),
            mail: text("mail"),
        }
    }))
}

/// The services of a cancellation: the request's services, log data,
/// mailer and the current user.
#[derive(Debug, Clone)]
pub struct AccountCancellation {
    /// The request's services.
    pub services: RequestServices,
    /// The `watchdog` data of the request.
    pub log: LogRequest,
    /// The user mails.
    pub mailer: UserMailer,
    /// The current user.
    pub current_uid: u64,
    /// The node module is enabled (its `hook_user_cancel()` and
    /// `hook_user_predelete()`).
    pub node: bool,
    /// The comment module is enabled (its `hook_user_cancel()` and
    /// `hook_user_predelete()`).
    pub comment: bool,
    /// `http://<host>` of the request (absolute redirects).
    pub base: String,
}

impl AccountCancellation {
    /// The cancellation services of a page request.
    #[must_use]
    pub fn of(ctx: &PageContext, request: &ControllerRequest) -> Self {
        let host = rupal_page::form::http_host(ctx).to_owned();
        Self {
            services: request.services.clone(),
            log: LogRequest::of(ctx, request),
            mailer: UserMailer {
                conn: Arc::clone(&request.services.conn),
                request: MailRequest {
                    routes: Some(Arc::clone(&request.services.routes)),
                    url_context: UrlContext::root("http", &host),
                    request_time: request.services.time.request_time(),
                    hash_salt: ctx.config.hash_salt.clone(),
                    current_uid: ctx.account.uid,
                },
                modules: ctx.modules.clone(),
                log: Some((request.services.clone(), LogRequest::of(ctx, request))),
            },
            current_uid: ctx.account.uid,
            node: ctx.module_exists("node"),
            comment: ctx.module_exists("comment"),
            base: format!("http://{host}"),
        }
    }

    /// The absolute URL of a route.
    fn absolute(&self, url: &rupal_routing::Url) -> Result<String, PageError> {
        let host = self.base.trim_start_matches("http://");
        let mut url = url.clone();
        url.options.insert("absolute", Value::Bool(true));
        rupal_routing::UrlGenerator::new(&self.services.routes, UrlContext::root("http", host))
            .to_string(&url)
            .map(|g| g.url)
            .map_err(setup)
    }

    /// `AccountCancellation::cancel()` up to the batch: the error for an
    /// unknown account, `hook_user_cancel()` (not for `user_cancel_delete`),
    /// and the operation the batch runs (pushed to `operations`).
    ///
    /// # Errors
    ///
    /// [`PageError::NotImplemented`] for the parts that are not ported; a
    /// database error.
    pub async fn cancel(
        &self,
        messenger: &dyn Messenger,
        operations: &mut Vec<Json>,
        notify: bool,
        uid: u64,
        method: &str,
    ) -> Result<(), PageError> {
        let Some(account) = load_account(&self.services.conn, uid).await? else {
            messenger.add_message(
                t(
                    "The user account %id does not exist.",
                    &[("%id", Value::Int(i64::try_from(uid).unwrap_or(0)))],
                ),
                "error",
            );
            self.log_entry(
                rupal_logger::RfcLogLevel::Error,
                "Attempted to cancel non-existing user account: %id.",
                &[("%id", uid.to_string())],
            )
            .await;
            return Ok(());
        };
        // hook_user_cancel() in module order: comment, then node.
        if method != "user_cancel_delete" && self.comment {
            let anonymous = rupal_config::DatabaseStorage::cached(&self.services.conn)
                .read("", "user.settings")
                .await
                .map_err(setup)?
                .as_ref()
                .and_then(|c| c.get("anonymous"))
                .map_or_else(|| "Anonymous".to_owned(), php::to_str);
            rupal_module_comment::user_cancel::user_cancel(
                &self.services,
                self.current_uid,
                &anonymous,
                uid,
                method,
            )
            .await?;
        }
        if method != "user_cancel_delete" && self.node {
            // NodeUserHooks::userCancelBlockUnpublish() / userCancelReassign().
            let update = if method == "user_cancel_block_unpublish" {
                let nids = self
                    .ids(
                        "SELECT DISTINCT [nid] FROM {node_field_data} WHERE [uid] = :uid ORDER BY [nid]",
                        "nid",
                        uid,
                    )
                    .await?;
                Some(BulkUpdate::new(nids, &[("status", "value", 0)], false))
            } else if method == "user_cancel_reassign" {
                let vids = self
                    .ids(
                        "SELECT DISTINCT [vid] FROM {node_field_revision} WHERE [uid] = :uid ORDER BY [vid]",
                        "vid",
                        uid,
                    )
                    .await?;
                Some(BulkUpdate::new(
                    vids,
                    &[("uid", "target_id", 0), ("revision_uid", "target_id", 0)],
                    true,
                ))
            } else {
                None
            };
            match update {
                // NodeBulkUpdate::process() above ten items: a batch set
                // before the account's (`batch_set()` in hook order).
                Some(update) if update.is_batch() => {
                    operations.push(json!({ "node_bulk_update": update.to_json() }));
                }
                Some(update) => {
                    update
                        .process_items(&self.services, self.current_uid)
                        .await?;
                    rupal_module_node::actions::bulk_update_finished(messenger);
                }
                None => {}
            }
        }
        operations.push(json!({
            "uid": account.uid,
            "method": method,
            "notify": notify,
        }));
        Ok(())
    }

    async fn ids(&self, sql: &str, column: &str, uid: u64) -> Result<Vec<i64>, PageError> {
        Ok(self
            .services
            .conn
            .fetch_all(
                sql,
                &rupal_database::args![":uid" => i64::try_from(uid).unwrap_or(i64::MAX)],
            )
            .await
            .map_err(setup)?
            .iter()
            .filter_map(|r| r.get(column).and_then(DbValue::as_i64))
            .collect())
    }

    async fn log_entry(
        &self,
        level: rupal_logger::RfcLogLevel,
        message: &str,
        placeholders: &[(&str, String)],
    ) {
        crate::log::entry(
            &self.services,
            &self.log,
            self.current_uid,
            level,
            message,
            placeholders,
        )
        .await;
    }

    /// `AccountCancellation::cancelAccount()`: one operation of the batch.
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn cancel_account(
        &self,
        messenger: &dyn Messenger,
        uid: u64,
        method: &str,
        notify: bool,
    ) -> Result<(), PageError> {
        let Some(account) = load_account(&self.services.conn, uid).await? else {
            return Ok(());
        };
        let email = format!("<{}>", account.mail);
        match method {
            "user_cancel_reassign" | "user_cancel_delete" => {
                if notify {
                    self.mailer
                        .send("status_canceled", uid)
                        .await
                        .map_err(setup)?;
                }
                self.delete_user(uid).await?;
                messenger.add_message(
                    t(
                        "Account %name has been deleted.",
                        &[("%name", Value::str(&account.name))],
                    ),
                    "status",
                );
                self.log_entry(
                    rupal_logger::RfcLogLevel::Notice,
                    "Deleted user: %name %email.",
                    &[("%name", account.name.clone()), ("%email", email)],
                )
                .await;
            }
            _ => {
                if notify {
                    self.mailer
                        .send("status_blocked", uid)
                        .await
                        .map_err(setup)?;
                }
                self.block_user(uid).await?;
                messenger.add_message(
                    t(
                        "Account %name has been disabled.",
                        &[("%name", Value::str(&account.name))],
                    ),
                    "status",
                );
                self.log_entry(
                    rupal_logger::RfcLogLevel::Notice,
                    "Blocked user: %name %email.",
                    &[("%name", account.name.clone()), ("%email", email)],
                )
                .await;
            }
        }
        Ok(())
    }

    /// `$account->block(); $account->save();` with `User::postSave()`: the
    /// user's sessions end and the `status_blocked` mail goes out when
    /// `user.settings:notify.status_blocked` is on.
    async fn block_user(&self, uid: u64) -> Result<(), PageError> {
        let t = rupal_entity::entity_type::entity_type("user")
            .ok_or_else(|| setup("no user entity type"))?;
        let storage = SqlContentEntityStorage::new(&self.services.conn, t)
            .await
            .map_err(setup)?;
        let Some(mut user) = storage
            .load_entity(i64::try_from(uid).unwrap_or(i64::MAX))
            .await
            .map_err(setup)?
        else {
            return Ok(());
        };
        let was_active = user
            .get_value("status", "value")
            .and_then(DbValue::to_php_string)
            .is_some_and(|s| s == "1");
        user.set("status", vec![vec![("value".into(), DbValue::Int(0))]]);
        let ctx = SaveContext {
            time: self.services.time.as_ref(),
            current_user: i64::try_from(self.current_uid).unwrap_or(0),
            default_langcode: "en",
        };
        storage.save(&mut user, &ctx).await.map_err(setup)?;
        if was_active {
            self.services.sessions.delete_all(uid).await;
            self.mailer
                .send("status_blocked", uid)
                .await
                .map_err(setup)?;
        }
        rupal_entity_form::invalidate_tags(
            &self.services,
            &[format!("user:{uid}"), "user_list".into()],
        )
        .await;
        Ok(())
    }

    /// `$account->delete()`: comment's `hook_user_predelete()` (the user's
    /// comments and their replies), node's (the user's nodes, then the
    /// other revisions the user owns), the user's rows,
    /// its `users_data` rows (`User::postDelete()`) and the file usages of
    /// its picture. REST's `EntityResource::delete()` of a user calls it
    /// directly.
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn delete_user(&self, uid: u64) -> Result<(), PageError> {
        let conn = &self.services.conn;
        if self.comment {
            rupal_module_comment::user_cancel::user_predelete(&self.services, uid).await?;
        }
        if self.node {
            let nids = self
                .ids(
                    "SELECT DISTINCT [nid] FROM {node_field_data} WHERE [uid] = :uid ORDER BY [nid]",
                    "nid",
                    uid,
                )
                .await?;
            for nid in nids {
                rupal_module_node::form::delete_node(&self.services, nid)
                    .await
                    .map_err(setup)?;
            }
            let vids = self
                .ids(
                    "SELECT DISTINCT [vid] FROM {node_field_revision} WHERE [uid] = :uid ORDER BY [vid]",
                    "vid",
                    uid,
                )
                .await?;
            let t = rupal_entity::entity_type::entity_type("node")
                .ok_or_else(|| setup("no node entity type"))?;
            let storage = SqlContentEntityStorage::new(conn, t).await.map_err(setup)?;
            for vid in vids {
                storage.delete_revision(vid).await.map_err(setup)?;
            }
        }
        let id = i64::try_from(uid).unwrap_or(i64::MAX);
        conn.query(
            "DELETE FROM {file_usage} WHERE [module] = 'file' AND [type] = 'user' AND [id] = :id",
            &rupal_database::args![":id" => id.to_string()],
        )
        .await
        .map_err(setup)?;
        rupal_entity_form::delete_entity(conn, "user", id)
            .await
            .map_err(setup)?;
        conn.query(
            "DELETE FROM {users_data} WHERE [uid] = :uid",
            &rupal_database::args![":uid" => id],
        )
        .await
        .map_err(setup)?;
        rupal_entity_form::invalidate_tags(
            &self.services,
            &[format!("user:{uid}"), "user_list".into()],
        )
        .await;
        Ok(())
    }

    /// The operations of the batch sets of [`AccountCancellation::cancel`]
    /// in order: `NodeBulkUpdate::batchProcess()` of a node set (above ten
    /// nodes) and `cancelAccount()` of each account. A batch runs them in
    /// its `do_nojs` request; JSON:API's non-progressive batch in the
    /// request itself, then [`finish_operations`].
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn process_operations(
        &self,
        messenger: &dyn Messenger,
        operations: &[Json],
    ) -> Result<(), PageError> {
        for op in operations {
            if let Some(update) = op.get("node_bulk_update") {
                if let Some(update) = BulkUpdate::from_json(update) {
                    update
                        .process_items(&self.services, self.current_uid)
                        .await?;
                }
                continue;
            }
            self.cancel_account(
                messenger,
                op["uid"].as_u64().unwrap_or(0),
                op["method"].as_str().unwrap_or("user_cancel_block"),
                op["notify"].as_bool().unwrap_or(false),
            )
            .await?;
        }
        Ok(())
    }

    /// `batch_set()` of the cancellation and `batch_process()`: the batch
    /// page URL (absolute), or `None` when nothing is to be done.
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn start_batch(
        &self,
        operations: Vec<Json>,
        redirect: &str,
        redirect_parameters: Vec<(String, String)>,
    ) -> Result<Option<String>, PageError> {
        if operations.is_empty() {
            return Ok(None);
        }
        let own = operations
            .iter()
            .any(|o| o["uid"].as_u64() == Some(self.current_uid));
        let url = rupal_module_system::batch::start(
            &self.services,
            rupal_module_system::batch::BatchJob {
                kind: BATCH_KIND,
                title: php::to_str(&t("Cancelling account", &[])),
                init_message: php::to_str(&t("Initializing.", &[])),
                data: json!({ "operations": operations, "own": own }),
                redirect: redirect.to_owned(),
                redirect_parameters,
            },
        )
        .await?;
        self.absolute(&url).map(Some)
    }
}

/// The finish callbacks of the operations' sets that report:
/// `NodeBulkUpdate::batchFinished()` of each node set ("The update has been
/// performed.").
pub fn finish_operations(messenger: &dyn Messenger, operations: &[Json]) {
    for op in operations {
        if op.get("node_bulk_update").is_some() {
            rupal_module_node::actions::bulk_update_finished(messenger);
        }
    }
}

/// The batch operations: `NodeBulkUpdate::batchProcess()` of a node set
/// and `cancelAccount()` of each account, in the order of their sets.
fn batch_process<'a>(
    ctx: &'a PageContext,
    request: &'a ControllerRequest,
    data: &'a Json,
) -> rupal_module_system::batch::BatchFuture<'a> {
    Box::pin(async move {
        let cancellation = AccountCancellation::of(ctx, request);
        let messenger = rupal_page::form::form_context(ctx, request).messenger;
        let operations = data["operations"].as_array().cloned().unwrap_or_default();
        cancellation
            .process_operations(messenger.as_ref(), &operations)
            .await
    })
}

/// The finish callbacks in the order of their sets:
/// `NodeBulkUpdate::batchFinished()` of each node set ("The update has been
/// performed.") and `AccountCancellation::regenerateSession()` (when the
/// current user cancelled the own account): a new session ID that keeps the
/// session's data, as `$session->migrate()`. The session still names the
/// account, like PHP's: the cookie authentication (`getUserFromSession()`)
/// treats a blocked or deleted account as anonymous.
fn batch_finished<'a>(
    ctx: &'a PageContext,
    request: &'a ControllerRequest,
    data: &'a Json,
) -> rupal_module_system::batch::BatchFuture<'a> {
    Box::pin(async move {
        if let Some(operations) = data["operations"].as_array()
            && operations
                .iter()
                .any(|o| o.get("node_bulk_update").is_some())
        {
            let messenger = rupal_page::form::form_context(ctx, request).messenger;
            finish_operations(messenger.as_ref(), operations);
        }
        if data["own"].as_bool() == Some(true) {
            request
                .services
                .sessions
                .regenerate(&request.services.session)
                .await;
        }
        Ok(())
    })
}

inventory::submit! {
    rupal_module_system::batch::BatchKind {
        kind: BATCH_KIND,
        process: batch_process,
        finished: Some(batch_finished),
    }
}

/// `AccountCancellation::cancelMethods()`: the radios' options, default
/// value and the `#confirm_description`/`#access` of each method.
#[must_use]
pub fn cancel_methods(ctx: &PageContext) -> PhpArray {
    let anonymous = ctx
        .config
        .string("user.settings", &["anonymous"])
        .unwrap_or_else(|| "Anonymous".into());
    let methods: [(&str, Value, Value, Option<bool>); 4] = [
        (
            "user_cancel_block",
            t("Disable the account and keep its content.", &[]),
            t(
                "Your account will be blocked and you will no longer be able to log in. All of your content will remain attributed to your username.",
                &[],
            ),
            None,
        ),
        (
            "user_cancel_block_unpublish",
            t("Disable the account and unpublish its content.", &[]),
            t(
                "Your account will be blocked and you will no longer be able to log in. All of your content will be hidden from everyone but administrators.",
                &[],
            ),
            None,
        ),
        (
            "user_cancel_reassign",
            t(
                "Delete the account and make its content belong to the %anonymous-name user. This action cannot be undone.",
                &[("%anonymous-name", Value::str(&anonymous))],
            ),
            t(
                "Your account will be removed and all account information deleted. All of your content will be assigned to the %anonymous-name user.",
                &[("%anonymous-name", Value::str(&anonymous))],
            ),
            None,
        ),
        (
            "user_cancel_delete",
            t(
                "Delete the account and its content. This action cannot be undone.",
                &[],
            ),
            t(
                "Your account will be removed and all account information deleted. All of your content will also be deleted.",
                &[],
            ),
            Some(ctx.account.has_permission("administer users")),
        ),
    ];
    let mut options = PhpArray::new();
    let mut form = PhpArray::new();
    for (name, title, description, access) in methods {
        options.insert(name, title);
        let mut child = arr(&[("#confirm_description", description)]);
        if let Some(a) = access {
            child.insert("#access", Value::Bool(a));
        }
        form.insert(name, Value::Array(child));
    }
    let mut out = arr(&[
        ("#options", Value::Array(options)),
        (
            "#default_value",
            Value::str(
                &ctx.config
                    .string("user.settings", &["cancel_method"])
                    .unwrap_or_else(|| "user_cancel_block".into()),
            ),
        ),
    ]);
    for (k, v) in form.iter() {
        out.insert(k.clone(), v.clone());
    }
    out
}

fn truthy(v: Option<&Value>) -> bool {
    v.is_some_and(|v| !rupal_render::markup::php_empty(v))
}

/// `user.settings:notify.status_canceled`.
fn default_notify(ctx: &PageContext) -> bool {
    truthy(
        ctx.config
            .value("user.settings", &["notify", "status_canceled"]),
    )
}

/// `UserCancelForm` (`entity_form.user.cancel`).
#[derive(Clone)]
pub struct UserCancelForm {
    /// The account to cancel.
    pub account: CancelAccount,
    /// The current user.
    pub current_uid: u64,
    /// `administer users` or `select account cancellation method`.
    pub select_cancel: bool,
    /// `cancelMethods()`.
    pub methods: PhpArray,
    /// `user.settings:notify.status_canceled`.
    pub default_notify: bool,
    /// The cancellation services.
    pub cancellation: AccountCancellation,
}

impl std::fmt::Debug for UserCancelForm {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("UserCancelForm")
            .field("uid", &self.account.uid)
            .finish_non_exhaustive()
    }
}

impl UserCancelForm {
    fn own(&self) -> bool {
        self.account.uid == self.current_uid
    }

    fn question(&self) -> Value {
        if self.own() {
            t("Are you sure you want to cancel your account?", &[])
        } else {
            t(
                "Are you sure you want to cancel the account %name?",
                &[("%name", Value::str(&self.account.name))],
            )
        }
    }

    /// `getDescription()`.
    fn description(&self) -> Value {
        if self.select_cancel {
            return Value::str("");
        }
        let method = php::to_str(self.methods.get("#default_value").unwrap_or(&Value::Null));
        if self.own()
            && let Some(Value::Array(m)) = self.methods.get(method.as_str())
            && let Some(d) = m.get("#confirm_description")
        {
            return d.clone();
        }
        self.methods
            .get("#options")
            .and_then(Value::as_array)
            .and_then(|o| o.get(method.as_str()))
            .cloned()
            .unwrap_or(Value::str(""))
    }

    /// The submit of `UserCancelForm::submitForm()` with the form values.
    async fn submit_values(
        &self,
        values: &PhpArray,
        state: &mut FormState,
        messenger: &dyn Messenger,
    ) -> rupal_form::Result<()> {
        let c = &self.cancellation;
        let method = php::to_str(values.get("user_cancel_method").unwrap_or(&Value::Null));
        let access = truthy(values.get("access"));
        let confirm = truthy(values.get("user_cancel_confirm"));
        if access && !confirm && !self.own() {
            let mut operations = Vec::new();
            c.cancel(
                messenger,
                &mut operations,
                truthy(values.get("user_cancel_notify")),
                self.account.uid,
                &method,
            )
            .await
            .map_err(form_err)?;
            match c
                .start_batch(operations, "entity.user.collection", Vec::new())
                .await
                .map_err(form_err)?
            {
                Some(location) => {
                    state.response = Some(rupal_form::FormResponse {
                        status: 302,
                        content: String::new(),
                        location: Some(location),
                        ..Default::default()
                    });
                }
                None => state.set_redirect("entity.user.collection", PhpArray::new()),
            }
            return Ok(());
        }
        // User::preSave(): the cancellation data in `users_data`.
        let uid = self.account.uid;
        for (key, name) in [
            ("user_cancel_method", "cancel_method"),
            ("user_cancel_notify", "cancel_notify"),
        ] {
            let Some(v) = values.get(key).filter(|v| !matches!(v, Value::Null)) else {
                continue;
            };
            user_data_set(&c.services.conn, uid, name, &php::to_str(v))
                .await
                .map_err(form_err)?;
        }
        c.mailer
            .send("cancel_confirm", uid)
            .await
            .map_err(rupal_form::FormError::Database)?;
        c.log_entry(
            rupal_logger::RfcLogLevel::Info,
            "Sent account cancellation request to %name %email.",
            &[
                ("%name", self.account.name.clone()),
                ("%email", format!("<{}>", self.account.mail)),
            ],
        )
        .await;
        let message = if self.own() {
            t(
                "A confirmation request to cancel your account has been sent to your email address.",
                &[],
            )
        } else {
            t(
                "A confirmation request to cancel the account %name has been sent to the user's email address.",
                &[("%name", Value::str(&self.account.name))],
            )
        };
        messenger.add_message(message, "status");
        state.set_redirect(
            "entity.user.canonical",
            arr(&[("user", Value::Int(i64::try_from(uid).unwrap_or(0)))]),
        );
        Ok(())
    }
}

/// `UserData::set('user', $uid, $name, $value)` of a scalar.
///
/// # Errors
///
/// A database error.
pub async fn user_data_set(
    conn: &rupal_database::Connection,
    uid: u64,
    name: &str,
    value: &str,
) -> Result<(), PageError> {
    let mut q = conn.merge("users_data");
    q.keys([
        ("uid", DbValue::Int(i64::try_from(uid).unwrap_or(i64::MAX))),
        ("module", DbValue::Str("user".into())),
        ("name", DbValue::Str(name.into())),
    ]);
    q.fields([
        ("value", DbValue::Str(value.into())),
        ("serialized", DbValue::Int(0)),
    ]);
    conn.execute_merge(&q).await.map_err(setup)?;
    Ok(())
}

#[async_trait]
impl FormInterface for UserCancelForm {
    fn form_id(&self) -> String {
        "user_cancel_form".into()
    }

    fn base_form_id(&self) -> Option<String> {
        Some("user_form".into())
    }

    async fn build_form(
        &self,
        mut form: PhpArray,
        _state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<PhpArray> {
        let own = self.own();
        let mut method = arr(&[
            ("#type", Value::str("radios")),
            (
                "#title",
                if own {
                    t("When cancelling your account", &[])
                } else {
                    t("Cancellation method", &[])
                },
            ),
            ("#access", Value::Bool(self.select_cancel)),
        ]);
        for (k, v) in self.methods.iter() {
            method.insert(k.clone(), v.clone());
        }
        form.insert("user_cancel_method", Value::Array(method));
        let override_access = !own;
        form.insert(
            "user_cancel_confirm",
            Value::Array(arr(&[
                ("#type", Value::str("checkbox")),
                ("#title", t("Require email confirmation", &[])),
                ("#default_value", Value::Bool(!override_access)),
                ("#access", Value::Bool(override_access)),
                (
                    "#description",
                    t(
                        "When enabled, the user must confirm the account cancellation via email.",
                        &[],
                    ),
                ),
            ])),
        );
        form.insert(
            "user_cancel_notify",
            Value::Array(arr(&[
                ("#type", Value::str("checkbox")),
                ("#title", t("Notify user when account is canceled", &[])),
                (
                    "#default_value",
                    Value::Bool(!override_access && self.default_notify),
                ),
                (
                    "#access",
                    Value::Bool(override_access && self.default_notify),
                ),
                (
                    "#description",
                    t(
                        "When enabled, the user will receive an email notification after the account has been canceled.",
                        &[],
                    ),
                ),
            ])),
        );
        form.insert(
            "uid",
            Value::Array(arr(&[
                ("#type", Value::str("value")),
                (
                    "#value",
                    Value::Int(i64::try_from(self.account.uid).unwrap_or(0)),
                ),
            ])),
        );
        form.insert(
            "access",
            Value::Array(arr(&[
                ("#type", Value::str("value")),
                ("#value", Value::Bool(!own)),
            ])),
        );
        let cancel = rupal_routing::Url::from_route(
            "entity.user.canonical",
            arr(&[(
                "user",
                Value::Int(i64::try_from(self.account.uid).unwrap_or(0)),
            )]),
            PhpArray::new(),
        );
        let mut form = rupal_page::config_entity::confirm_form(
            form,
            self.question(),
            t("Confirm", &[]),
            &cancel,
        );
        form.insert(
            "description",
            Value::Array(arr(&[("#markup", self.description())])),
        );
        Ok(form)
    }

    async fn submit_form(
        &self,
        _form: &mut PhpArray,
        state: &mut FormState,
        ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        let values = state.values.clone();
        self.submit_values(&values, state, ctx.messenger.as_ref())
            .await
    }
}

async fn user_parameter(ctx: &PageContext) -> Result<u64, PageError> {
    ctx.request
        .raw_parameter("user")
        .and_then(|v| v.parse::<u64>().ok())
        .ok_or(PageError::NotFound)
}

async fn cancel_form(
    ctx: &PageContext,
    request: &ControllerRequest,
    uid: u64,
) -> Result<UserCancelForm, PageError> {
    let account = load_account(&request.services.conn, uid)
        .await?
        .ok_or(PageError::NotFound)?;
    Ok(UserCancelForm {
        account,
        current_uid: ctx.account.uid,
        select_cancel: ctx.account.has_permission("administer users")
            || ctx
                .account
                .has_permission("select account cancellation method"),
        methods: cancel_methods(ctx),
        default_notify: default_notify(ctx),
        cancellation: AccountCancellation::of(ctx, request),
    })
}

rupal_page::request_controller!(
    /// `UserCancelForm` (`entity.user.cancel_form`).
    UserCancelController,
    "entity_form.user.cancel",
    |ctx, request| {
        let uid = user_parameter(ctx).await?;
        let form = cancel_form(ctx, request, uid).await?;
        rupal_page::admin_list::form(&form, ctx, request).await
    }
);

/// `users_data` of a user for the module `user`: name → value.
async fn user_data(
    conn: &rupal_database::Connection,
    uid: u64,
) -> Result<Vec<(String, String)>, PageError> {
    Ok(conn
        .fetch_all(
            "SELECT [name], [value] FROM {users_data} WHERE [uid] = :uid AND [module] = 'user'",
            &rupal_database::args![":uid" => i64::try_from(uid).unwrap_or(i64::MAX)],
        )
        .await
        .map_err(setup)?
        .iter()
        .map(|r| {
            let text = |c: &str| {
                r.get(c)
                    .and_then(DbValue::to_php_string)
                    .unwrap_or_default()
            };
            (text("name"), text("value"))
        })
        .collect())
}

/// `UserController::confirmCancel()` (`user.cancel_confirm`).
async fn confirm_cancel(
    ctx: &PageContext,
    request: &ControllerRequest,
) -> Result<ControllerResponse, PageError> {
    let uid = user_parameter(ctx).await?;
    let timestamp = ctx
        .request
        .raw_parameter("timestamp")
        .and_then(|v| v.parse::<i64>().ok())
        .unwrap_or(0);
    let hashed_pass = ctx
        .request
        .raw_parameter("hashed_pass")
        .unwrap_or_default()
        .to_owned();
    let data = user_data(&request.services.conn, uid).await?;
    let get = |name: &str| data.iter().find(|(n, _)| n == name).map(|(_, v)| v.clone());
    let Some(method) = get("cancel_method") else {
        return Err(PageError::AccessDenied);
    };
    if timestamp == 0 || hashed_pass.is_empty() {
        return Err(PageError::AccessDenied);
    }
    let cancellation = AccountCancellation::of(ctx, request);
    let account = crate::mail::load_token_user(&request.services.conn, uid)
        .await
        .map_err(setup)?
        .ok_or(PageError::NotFound)?;
    let messenger = rupal_page::form::form_context(ctx, request).messenger;
    let valid = uid > 0
        && crate::tokens::verify_hmac(
            &account,
            timestamp,
            &hashed_pass,
            86_400,
            request.services.time.request_time(),
            &ctx.config.hash_salt,
        );
    if !valid {
        messenger.add_message(
            t(
                "You have tried to use an account cancellation link that has expired. Request a new one using the form below.",
                &[],
            ),
            "error",
        );
        let url = rupal_routing::Url::from_route(
            "entity.user.cancel_form",
            arr(&[("user", Value::Int(i64::try_from(uid).unwrap_or(0)))]),
            arr(&[("absolute", Value::Bool(true))]),
        );
        return Ok(ControllerResponse::Redirect {
            status: 302,
            location: cancellation.absolute(&url)?,
        });
    }
    let notify = match get("cancel_notify") {
        Some(v) => !v.is_empty() && v != "0",
        None => default_notify(ctx),
    };
    let mut operations = Vec::new();
    cancellation
        .cancel(messenger.as_ref(), &mut operations, notify, uid, &method)
        .await?;
    match cancellation
        .start_batch(operations, "<front>", Vec::new())
        .await?
    {
        Some(location) => Ok(ControllerResponse::Redirect {
            status: 302,
            location,
        }),
        None => Err(PageError::AccessDenied),
    }
}

rupal_page::request_controller!(
    /// `UserController::confirmCancel()` (`user.cancel_confirm`).
    ConfirmCancelController,
    "Drupal\\user\\Controller\\UserController.confirmCancel",
    |ctx, request| { confirm_cancel(ctx, request).await }
);

/// The private tempstore of the cancel action for user `uid`.
#[must_use]
pub fn cancel_tempstore(services: &RequestServices, uid: u64) -> rupal_keyvalue::PrivateTempStore {
    let factory = rupal_keyvalue::TempStoreFactory::new(
        Arc::new(rupal_keyvalue::DatabaseExpirableFactory::new(
            Arc::clone(&services.conn),
            Arc::clone(&services.time),
        )),
        Arc::new(rupal_keyvalue::DatabaseLockBackend::new(
            Arc::clone(&services.conn),
            Arc::clone(&services.time),
        )),
        Arc::clone(&services.time),
        None,
    );
    factory.private(
        CANCEL_COLLECTION,
        rupal_keyvalue::CurrentUser { uid },
        Arc::clone(&services.session) as Arc<dyn rupal_keyvalue::TempStoreSession>,
    )
}

/// `UserMultipleCancelConfirm` (`user.multiple_cancel_confirm`).
#[derive(Clone)]
pub struct UserMultipleCancelConfirm {
    /// The accounts of the tempstore, in their order.
    pub accounts: Vec<CancelAccount>,
    /// `administer users` or `select account cancellation method`.
    pub select_cancel: bool,
    /// `cancelMethods()`.
    pub methods: PhpArray,
    /// `user.settings:notify.status_canceled`.
    pub default_notify: bool,
    /// The cancellation services.
    pub cancellation: AccountCancellation,
    /// The current user's own cancel form (when the selection holds the
    /// current user).
    pub own_form: Option<UserCancelForm>,
}

impl std::fmt::Debug for UserMultipleCancelConfirm {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("UserMultipleCancelConfirm")
            .field("accounts", &self.accounts.len())
            .finish_non_exhaustive()
    }
}

#[async_trait]
impl FormInterface for UserMultipleCancelConfirm {
    fn form_id(&self) -> String {
        "user_multiple_cancel_confirm".into()
    }

    async fn build_form(
        &self,
        mut form: PhpArray,
        _state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<PhpArray> {
        let mut accounts = arr(&[("#tree", Value::Bool(true))]);
        let mut names = PhpArray::new();
        for a in &self.accounts {
            names.insert(a.uid.to_string().as_str(), Value::str(&a.name));
            if a.uid <= 1 {
                continue;
            }
            accounts.insert(
                a.uid.to_string().as_str(),
                Value::Array(arr(&[
                    ("#type", Value::str("hidden")),
                    ("#value", Value::Int(i64::try_from(a.uid).unwrap_or(0))),
                ])),
            );
        }
        form.insert("accounts", Value::Array(accounts));
        form.insert(
            "account",
            Value::Array(arr(&[(
                "names",
                Value::Array(arr(&[
                    ("#theme", Value::str("item_list")),
                    ("#items", Value::Array(names)),
                ])),
            )])),
        );
        form.insert(
            "operation",
            Value::Array(arr(&[
                ("#type", Value::str("hidden")),
                ("#value", Value::str("cancel")),
            ])),
        );
        let mut method = arr(&[
            ("#type", Value::str("radios")),
            ("#title", t("Cancellation method", &[])),
            ("#access", Value::Bool(self.select_cancel)),
        ]);
        for (k, v) in self.methods.iter() {
            method.insert(k.clone(), v.clone());
        }
        form.insert("user_cancel_method", Value::Array(method));
        if !self.select_cancel {
            let default = php::to_str(self.methods.get("#default_value").unwrap_or(&Value::Null));
            let shown = self
                .methods
                .get("#options")
                .and_then(Value::as_array)
                .and_then(|o| o.get(default.as_str()))
                .map(php::to_str)
                .unwrap_or_default();
            form.insert(
                "user_cancel_method_show",
                Value::Array(arr(&[
                    ("#type", Value::str("item")),
                    ("#title", t("When cancelling these accounts", &[])),
                    ("#plain_text", Value::str(&shown)),
                ])),
            );
        }
        form.insert(
            "user_cancel_confirm",
            Value::Array(arr(&[
                ("#type", Value::str("checkbox")),
                ("#title", t("Require email confirmation", &[])),
                ("#default_value", Value::Bool(false)),
                (
                    "#description",
                    t(
                        "When enabled, the user must confirm the account cancellation via email.",
                        &[],
                    ),
                ),
            ])),
        );
        form.insert(
            "user_cancel_notify",
            Value::Array(arr(&[
                ("#type", Value::str("checkbox")),
                ("#title", t("Notify user when account is canceled", &[])),
                ("#default_value", Value::Bool(false)),
                ("#access", Value::Bool(self.default_notify)),
                (
                    "#description",
                    t(
                        "When enabled, the user will receive an email notification after the account has been canceled.",
                        &[],
                    ),
                ),
            ])),
        );
        let cancel = rupal_routing::Url::from_route(
            "entity.user.collection",
            PhpArray::new(),
            PhpArray::new(),
        );
        let mut form = rupal_page::config_entity::confirm_form(
            form,
            t("Are you sure you want to cancel these user accounts?", &[]),
            t("Confirm", &[]),
            &cancel,
        );
        form.insert(
            "description",
            Value::Array(arr(&[("#markup", Value::str(""))])),
        );
        Ok(form)
    }

    async fn submit_form(
        &self,
        _form: &mut PhpArray,
        state: &mut FormState,
        ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        let c = &self.cancellation;
        cancel_tempstore(&c.services, c.current_uid)
            .delete(&c.current_uid.to_string())
            .await
            .map_err(|e| rupal_form::FormError::Database(e.to_string()))?;
        let values = state.values.clone();
        let mut operations = Vec::new();
        if truthy(values.get("confirm")) {
            let method = php::to_str(values.get("user_cancel_method").unwrap_or(&Value::Null));
            let notify = truthy(values.get("user_cancel_notify"));
            let uids: Vec<u64> = values
                .get("accounts")
                .and_then(Value::as_array)
                .map(|a| {
                    a.iter()
                        .filter_map(|(k, _)| php::key_str(k).parse::<u64>().ok())
                        .collect()
                })
                .unwrap_or_default();
            for uid in uids {
                if uid <= 1 {
                    continue;
                }
                if uid == c.current_uid {
                    // The admin's own account: the cancel form's submit
                    // without `user_cancel_confirm` (a confirmation mail).
                    if let Some(own) = &self.own_form {
                        let mut own_values = values.clone();
                        own_values.remove("user_cancel_confirm");
                        own_values.insert("access", Value::Bool(false));
                        let mut own_state = state.clone();
                        own.submit_values(&own_values, &mut own_state, ctx.messenger.as_ref())
                            .await?;
                    }
                    continue;
                }
                c.cancel(
                    ctx.messenger.as_ref(),
                    &mut operations,
                    notify,
                    uid,
                    &method,
                )
                .await
                .map_err(form_err)?;
            }
        }
        match c
            .start_batch(operations, "entity.user.collection", Vec::new())
            .await
            .map_err(form_err)?
        {
            Some(location) => {
                state.response = Some(rupal_form::FormResponse {
                    status: 302,
                    content: String::new(),
                    location: Some(location),
                    ..Default::default()
                });
            }
            None => state.set_redirect("entity.user.collection", PhpArray::new()),
        }
        Ok(())
    }
}

/// The redirect of a page to the user list (`$this->redirect()`, 302).
fn collection_redirect(c: &AccountCancellation) -> Result<ControllerResponse, PageError> {
    let url = rupal_routing::Url::from_route(
        "entity.user.collection",
        PhpArray::new(),
        arr(&[("absolute", Value::Bool(true))]),
    );
    Ok(ControllerResponse::Redirect {
        status: 302,
        location: c.absolute(&url)?,
    })
}

async fn multiple_cancel(
    ctx: &PageContext,
    request: &ControllerRequest,
) -> Result<ControllerResponse, PageError> {
    let cancellation = AccountCancellation::of(ctx, request);
    let uid = ctx.account.uid;
    let stored = cancel_tempstore(&request.services, uid)
        .get(&uid.to_string())
        .await
        .map_err(setup)?;
    let uids: Vec<u64> = stored
        .as_ref()
        .and_then(Json::as_array)
        .map(|a| a.iter().filter_map(Json::as_u64).collect())
        .unwrap_or_default();
    if uids.is_empty() {
        return collection_redirect(&cancellation);
    }
    let mut accounts = Vec::new();
    for id in &uids {
        if let Some(a) = load_account(&request.services.conn, *id).await? {
            accounts.push(a);
        }
    }
    // User 1 cannot be cancelled.
    if let Some(root) = accounts.iter().find(|a| a.uid == 1) {
        let only = accounts.len() == 1;
        let messenger = rupal_page::form::form_context(ctx, request).messenger;
        messenger.add_message(
            t(
                "The user account %name cannot be canceled.",
                &[("%name", Value::str(&root.name))],
            ),
            if only { "error" } else { "warning" },
        );
        if only {
            return collection_redirect(&cancellation);
        }
    }
    let own_form = if uids.contains(&uid) {
        Some(cancel_form(ctx, request, uid).await?)
    } else {
        None
    };
    let form = UserMultipleCancelConfirm {
        accounts,
        select_cancel: ctx.account.has_permission("administer users")
            || ctx
                .account
                .has_permission("select account cancellation method"),
        methods: cancel_methods(ctx),
        default_notify: default_notify(ctx),
        cancellation,
        own_form,
    };
    rupal_page::admin_list::form(&form, ctx, request).await
}

rupal_page::request_controller!(
    /// `UserMultipleCancelConfirm` (`user.multiple_cancel_confirm`).
    UserMultipleCancelController,
    "Drupal\\user\\Form\\UserMultipleCancelConfirm",
    |ctx, request| { multiple_cancel(ctx, request).await }
);

/// `UserController::userEditPage()` (`user.edit`,
/// `user.well-known.change_password`): a 302 to the current user's edit
/// form.
async fn user_edit_page(
    ctx: &PageContext,
    request: &ControllerRequest,
) -> Result<ControllerResponse, PageError> {
    let c = AccountCancellation::of(ctx, request);
    let url = rupal_routing::Url::from_route(
        "entity.user.edit_form",
        arr(&[(
            "user",
            Value::Int(i64::try_from(ctx.account.uid).unwrap_or(0)),
        )]),
        arr(&[("absolute", Value::Bool(true))]),
    );
    Ok(ControllerResponse::Redirect {
        status: 302,
        location: c.absolute(&url)?,
    })
}

rupal_page::request_controller!(
    /// `UserController::userEditPage()`.
    UserEditPageController,
    "Drupal\\user\\Controller\\UserController.userEditPage",
    |ctx, request| { user_edit_page(ctx, request).await }
);

/// `$account->delete()` by ID for the "Delete all users" batch of the
/// uninstall page: PHP deletes every
/// account, the anonymous user and user 1 included.
fn delete_registered<'a>(
    ctx: &'a PageContext,
    request: &'a ControllerRequest,
    uid: i64,
) -> rupal_page::entity_delete::DeleteFuture<'a> {
    Box::pin(async move {
        let uid = u64::try_from(uid).map_err(|e| e.to_string())?;
        AccountCancellation::of(ctx, request)
            .delete_user(uid)
            .await
            .map_err(|e| e.to_string())
    })
}

inventory::submit! {
    rupal_page::entity_delete::EntityDelete {
        entity_type: "user",
        delete: delete_registered,
    }
}
