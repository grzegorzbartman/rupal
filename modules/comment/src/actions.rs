//! The comment action plugins of the `system.action.comment_*` config
//! entities (`PublishAction`, `UnpublishAction`, `SaveAction`, `DeleteAction`
//! of the `entity:*_action:comment` derivatives) and the confirm form of the
//! delete action (`Drupal\comment\Form\ConfirmDeleteMultiple`, routes
//! `comment.multiple_delete_confirm` and `entity.comment.delete_multiple_form`,
//! `/admin/content/comment/delete`).
//!
//! The bulk form of the `comment` view (`CommentBulkForm`, a `BulkForm`)
//! runs them: `modules/views/src/render.rs`.

use std::borrow::Cow;
use std::sync::Arc;

use async_trait::async_trait;
use rupal_database::Value as DbValue;
use rupal_entity::save::{ContentEntity, SaveContext};
use rupal_form::php::{self, set, t as tr};
use rupal_form::{FormContext, FormInterface, FormState};
use rupal_page::controller::{Controller, ControllerDefinition, HtmlController};
use rupal_page::{
    ControllerFuture, ControllerRequest, ControllerResponse, MainContent, PageContext, PageError,
    RequestServices,
};
use rupal_php_compat::{PhpArray, Value};
use rupal_plugin::{CreateArgs, CreatePlugin, PluginError, plugin};
use serde_json::{Value as Json, json};

use crate::user_cancel::{comment_storage, host_of, update_host};
use crate::{arr, list, setup};

/// The private tempstore collection of the delete action.
pub const DELETE_COLLECTION: &str = "entity_delete_multiple_confirm";
/// The route of the delete confirm form (`confirm_form_route_name`).
pub const DELETE_CONFIRM_ROUTE: &str = "entity.comment.delete_multiple_form";

/// The action plugins of comment actions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommentActionPlugin {
    /// `entity:publish_action:comment`.
    Publish,
    /// `entity:unpublish_action:comment`.
    Unpublish,
    /// `entity:save_action:comment`.
    Save,
    /// `entity:delete_action:comment`.
    Delete,
}

impl CommentActionPlugin {
    /// The plugin of a plugin ID; `None` for other plugins.
    #[must_use]
    pub fn from_plugin_id(id: &str) -> Option<Self> {
        Some(match id {
            "entity:publish_action:comment" => Self::Publish,
            "entity:unpublish_action:comment" => Self::Unpublish,
            "entity:save_action:comment" => Self::Save,
            "entity:delete_action:comment" => Self::Delete,
            _ => return None,
        })
    }

    /// `confirm_form_route_name` of the plugin definition.
    #[must_use]
    pub fn confirm_form_route_name(self) -> Option<&'static str> {
        (self == Self::Delete).then_some(DELETE_CONFIRM_ROUTE)
    }

    /// `access($comment, $account)` with `CommentAccessControlHandler`:
    /// `administer comments` allows every operation; without it `update`
    /// needs `edit own comments` on the account's own published comment
    /// (the save action). The field update actions also need edit access
    /// to `status` (`checkFieldAccess()`: administrators only); `delete`
    /// has no other grant.
    #[must_use]
    pub fn access(
        self,
        has_permission: &dyn Fn(&str) -> bool,
        uid: u64,
        owner: i64,
        published: bool,
    ) -> bool {
        if has_permission("administer comments") {
            return true;
        }
        match self {
            Self::Save => {
                uid != 0
                    && i64::try_from(uid).ok() == Some(owner)
                    && published
                    && has_permission("edit own comments")
            }
            Self::Publish | Self::Unpublish | Self::Delete => false,
        }
    }
}

/// A `system.action.*` config entity of type `comment`.
#[derive(Debug, Clone)]
pub struct CommentAction {
    /// The config entity ID (`comment_publish_action`).
    pub id: String,
    /// `label()`.
    pub label: String,
    /// The plugin.
    pub plugin: CommentActionPlugin,
}

/// Loads action `id`.
///
/// # Errors
///
/// An action of another plugin (the message names it), a missing action.
pub async fn load_action(
    conn: &rupal_database::Connection,
    id: &str,
) -> Result<CommentAction, String> {
    let storage = rupal_config::DatabaseStorage::cached(conn);
    let Some(Value::Array(a)) = storage
        .read("", &format!("system.action.{id}"))
        .await
        .map_err(|e| e.to_string())?
    else {
        return Err(format!("action {id} does not exist"));
    };
    let plugin_id = a.get("plugin").and_then(Value::as_str).unwrap_or_default();
    let plugin = CommentActionPlugin::from_plugin_id(plugin_id)
        .ok_or_else(|| format!("action plugin {plugin_id}"))?;
    Ok(CommentAction {
        id: id.to_owned(),
        label: a
            .get("label")
            .and_then(Value::as_str)
            .unwrap_or(id)
            .to_owned(),
        plugin,
    })
}

/// A comment of a bulk form row: what the access check and the messages
/// read.
#[derive(Debug, Clone)]
pub struct BulkComment {
    /// The comment ID.
    pub cid: i64,
    /// The langcode of the row.
    pub langcode: String,
    /// `label()` (the subject).
    pub label: String,
    /// The owner.
    pub owner: i64,
    /// `isPublished()`.
    pub published: bool,
}

/// `loadEntityFromBulkFormKey()`: the comment of a row, `None` when it is
/// gone.
///
/// # Errors
///
/// Database errors.
pub async fn load_bulk_comment(
    conn: &rupal_database::Connection,
    cid: i64,
    langcode: &str,
) -> Result<Option<BulkComment>, String> {
    let rows = conn
        .fetch_all(
            "SELECT [subject], [uid], [status] FROM {comment_field_data} WHERE [cid] = :cid AND [langcode] = :langcode",
            &rupal_database::args![":cid" => cid, ":langcode" => langcode.to_owned()],
        )
        .await
        .map_err(|e| e.to_string())?;
    let Some(row) = rows.first() else {
        return Ok(None);
    };
    let int = |c: &str| {
        row.get(c).and_then(|v| {
            v.as_i64()
                .or_else(|| v.to_php_string().and_then(|s| s.parse().ok()))
        })
    };
    Ok(Some(BulkComment {
        cid,
        langcode: langcode.to_owned(),
        label: row
            .get("subject")
            .and_then(DbValue::to_php_string)
            .unwrap_or_default(),
        owner: int("uid").unwrap_or(0),
        published: int("status") == Some(1),
    }))
}

/// The private tempstore of the delete action for user `uid`.
#[must_use]
pub fn delete_tempstore(services: &RequestServices, uid: u64) -> rupal_keyvalue::PrivateTempStore {
    rupal_module_node::actions::delete_tempstore(services, uid)
}

/// `$action->execute($comments)` (`ActionBase::executeMultiple()`): the
/// field update actions set `status` and save each comment
/// (`Comment::postSave()`: the host's cache tags and statistics), the save
/// action saves it (`changed` moves to the request time), the delete action
/// stores the selection for its confirm form.
///
/// # Errors
///
/// Database errors.
pub async fn execute(
    services: &RequestServices,
    uid: u64,
    action: &CommentAction,
    comments: &[BulkComment],
) -> Result<(), String> {
    if action.plugin == CommentActionPlugin::Delete {
        // DeleteAction::executeMultiple(): `[id => [langcode => langcode]]`
        // under `<uid>:comment`.
        let mut selection = serde_json::Map::new();
        for c in comments {
            let entry = selection
                .entry(c.cid.to_string())
                .or_insert_with(|| json!({}));
            if let Json::Object(o) = entry {
                o.insert(c.langcode.clone(), json!(c.langcode));
            }
        }
        return delete_tempstore(services, uid)
            .set(&format!("{uid}:comment"), Json::Object(selection))
            .await
            .map_err(|e| e.to_string());
    }
    let storage = comment_storage(&services.conn)
        .await
        .map_err(|e| e.to_string())?;
    let ctx = SaveContext {
        time: services.time.as_ref(),
        current_user: i64::try_from(uid).unwrap_or(0),
        default_langcode: "en",
    };
    for c in comments {
        let Some(mut comment) = storage
            .load_entity(c.cid)
            .await
            .map_err(|e| e.to_string())?
        else {
            continue;
        };
        if comment.langcode() != c.langcode {
            comment.switch_translation(&c.langcode);
        }
        match action.plugin {
            CommentActionPlugin::Publish => set_status(&mut comment, 1),
            CommentActionPlugin::Unpublish => set_status(&mut comment, 0),
            // SaveAction: `setChangedTime(REQUEST_TIME)->save()`.
            _ => comment.set(
                "changed",
                vec![vec![(
                    "value".into(),
                    DbValue::Int(services.time.request_time()),
                )]],
            ),
        }
        storage
            .save(&mut comment, &ctx)
            .await
            .map_err(|e| e.to_string())?;
        rupal_entity_form::invalidate_tags(services, &[format!("comment:{}", c.cid)]).await;
        if let Some(host) = host_of(&comment) {
            update_host(services, &host)
                .await
                .map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

fn set_status(comment: &mut ContentEntity, status: i64) {
    comment.set("status", vec![vec![("value".into(), DbValue::Int(status))]]);
}

// ---------------------------------------------------------------------------
// The delete confirm form.
// ---------------------------------------------------------------------------

/// `Drupal\comment\Form\ConfirmDeleteMultiple` (`DeleteMultipleForm`).
#[derive(Clone)]
pub struct ConfirmDeleteMultiple {
    /// The services of the request.
    pub services: RequestServices,
    /// The current user.
    pub uid: u64,
    /// `administer comments` (`access('delete')` of every comment).
    pub administer: bool,
    /// The selection: comment ID, langcode, label.
    pub selection: Vec<(i64, String, String)>,
    /// The `destination` query value.
    pub destination: Option<String>,
    /// The `watchdog` rows of the deleted items.
    pub log: rupal_page::config_entity::LogContext,
}

impl std::fmt::Debug for ConfirmDeleteMultiple {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ConfirmDeleteMultiple")
            .field("selection", &self.selection)
            .finish_non_exhaustive()
    }
}

impl ConfirmDeleteMultiple {
    /// `getCancelUrl()` (`comment.admin`), or the destination of the bulk
    /// form (`/admin/content/comment` and its `approval` tab, with their
    /// query); other destinations fall back to the cancel URL.
    fn cancel_url(&self) -> rupal_routing::Url {
        let mut route = "comment.admin";
        let mut options = PhpArray::new();
        if let Some(d) = &self.destination {
            let (path, query) = d.split_once('?').unwrap_or((d.as_str(), ""));
            match path {
                "/admin/content/comment" => {}
                "/admin/content/comment/approval" => route = "comment.admin_approval",
                _ => return rupal_routing::Url::from_route(route, PhpArray::new(), options),
            }
            if !query.is_empty() {
                options.insert(
                    "query",
                    Value::Array(rupal_component::php::parse_str(query.as_bytes())),
                );
            }
        }
        rupal_routing::Url::from_route(route, PhpArray::new(), options)
    }
}

#[async_trait]
impl FormInterface for ConfirmDeleteMultiple {
    fn form_id(&self) -> String {
        "comment_delete_multiple_confirm_form".into()
    }

    fn base_form_id(&self) -> Option<String> {
        Some("entity_delete_multiple_confirm_form".into())
    }

    async fn build_form(
        &self,
        mut form: PhpArray,
        _state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<PhpArray> {
        let mut items = PhpArray::new();
        for (cid, langcode, label) in &self.selection {
            items.insert(format!("{cid}:{langcode}").as_str(), Value::str(label));
        }
        set(
            &mut form,
            "entities",
            Value::Array(arr(&[
                ("#theme", Value::str("item_list")),
                ("#items", Value::Array(items)),
            ])),
        );
        // ConfirmDeleteMultiple::getQuestion() through ConfirmFormBase.
        let question = if self.selection.len() == 1 {
            tr(
                "Are you sure you want to delete this comment and all its children?",
                &[],
            )
        } else {
            tr(
                "Are you sure you want to delete these comments and all their children?",
                &[],
            )
        };
        set(&mut form, "#title", question);
        php::push(
            php::arr_mut(&mut form, "#attributes"),
            "class",
            Value::str("confirmation"),
        );
        set(
            &mut form,
            "description",
            Value::Array(arr(&[(
                "#markup",
                tr("This action cannot be undone.", &[]),
            )])),
        );
        set(
            &mut form,
            "confirm",
            Value::Array(arr(&[
                ("#type", Value::str("hidden")),
                ("#value", Value::Int(1)),
            ])),
        );
        if !php::isset(&form, "#theme") {
            set(&mut form, "#theme", Value::str("confirm_form"));
        }
        let mut actions = arr(&[("#type", Value::str("actions"))]);
        actions.insert(
            "submit",
            Value::Array(arr(&[
                ("#type", Value::str("submit")),
                ("#value", tr("Delete", &[])),
                ("#button_type", Value::str("primary")),
            ])),
        );
        actions.insert(
            "cancel",
            Value::Array(arr(&[
                ("#type", Value::str("link")),
                ("#title", tr("Cancel", &[])),
                (
                    "#attributes",
                    Value::Array(arr(&[("class", list(&["button", "dialog-cancel"]))])),
                ),
                ("#url", rupal_theme::values::url_value(&self.cancel_url())),
                (
                    "#cache",
                    Value::Array(arr(&[("contexts", list(&["url.query_args:destination"]))])),
                ),
            ])),
        );
        set(&mut form, "actions", Value::Array(actions));
        Ok(form)
    }

    async fn submit_form(
        &self,
        _form: &mut PhpArray,
        state: &mut FormState,
        ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        let err = |e: String| rupal_form::FormError::Logic(e);
        let conn = &self.services.conn;
        let storage = comment_storage(conn)
            .await
            .map_err(|e| err(e.to_string()))?;
        let mut deleted: Vec<(i64, String)> = Vec::new();
        let mut inaccessible = 0_i64;
        let mut hosts = Vec::new();
        for (cid, _, _) in &self.selection {
            if deleted.iter().any(|(d, _)| d == cid) {
                continue;
            }
            // `$entity->access('delete')`: administrators only.
            if !self.administer {
                inaccessible += 1;
                continue;
            }
            let Some(comment) = storage
                .load_entity(*cid)
                .await
                .map_err(|e| err(e.to_string()))?
            else {
                continue;
            };
            if let Some(host) = host_of(&comment)
                && !hosts.contains(&host)
            {
                hosts.push(host);
            }
            deleted.push((*cid, rupal_entity_form::text(&comment, "subject", "value")));
        }
        // `$storage->delete($delete_entities)`, then `Comment::postDelete()`:
        // the replies (`getChildCids()`, recursively), the statistics of
        // each host.
        let mut pending: Vec<i64> = deleted.iter().map(|(c, _)| *c).collect();
        while let Some(cid) = pending.pop() {
            let exists = conn
                .fetch_field(
                    "SELECT [cid] FROM {comment} WHERE [cid] = :cid",
                    &rupal_database::args![":cid" => cid],
                )
                .await
                .map_err(|e| err(e.to_string()))?
                .is_some();
            if !exists {
                continue;
            }
            let children = conn
                .fetch_all(
                    "SELECT [cid] FROM {comment_field_data} WHERE [pid] = :cid AND [default_langcode] = 1 ORDER BY [cid]",
                    &rupal_database::args![":cid" => cid],
                )
                .await
                .map_err(|e| err(e.to_string()))?;
            rupal_entity_form::delete_entity(conn, "comment", cid)
                .await
                .map_err(err)?;
            rupal_entity_form::invalidate_tags(&self.services, &[format!("comment:{cid}")]).await;
            for row in children {
                if let Some(c) = row.get("cid").and_then(|v| {
                    v.as_i64()
                        .or_else(|| v.to_php_string().and_then(|s| s.parse().ok()))
                }) {
                    pending.push(c);
                }
            }
        }
        if !deleted.is_empty() {
            rupal_entity_form::invalidate_tags(&self.services, &["comment_list".to_owned()]).await;
        }
        for host in &hosts {
            update_host(&self.services, host)
                .await
                .map_err(|e| err(e.to_string()))?;
        }
        // One `info` row of the comment channel for each deleted comment
        // (`getSingularLabel()`).
        for (_, label) in &deleted {
            self.log
                .log_values(
                    conn,
                    rupal_logger::RfcLogLevel::Info,
                    "comment",
                    "The @entity-type %label has been deleted.",
                    &[
                        (
                            "@entity-type".to_owned(),
                            rupal_logger::LogValue::Translatable("comment".into()),
                        ),
                        (
                            "%label".to_owned(),
                            rupal_logger::LogValue::Str(label.clone()),
                        ),
                    ],
                    "",
                )
                .await;
        }
        let count = i64::try_from(deleted.len()).unwrap_or(0);
        if count > 0 {
            let message = if count == 1 {
                tr("Deleted @count comment.", &[("@count", Value::Int(count))])
            } else {
                tr("Deleted @count comments.", &[("@count", Value::Int(count))])
            };
            ctx.messenger.add_message(message, "status");
        }
        if inaccessible > 0 {
            let message = if inaccessible == 1 {
                tr(
                    "@count comment has not been deleted because you do not have the necessary permissions.",
                    &[("@count", Value::Int(inaccessible))],
                )
            } else {
                tr(
                    "@count comments have not been deleted because you do not have the necessary permissions.",
                    &[("@count", Value::Int(inaccessible))],
                )
            };
            ctx.messenger.add_message(message, "warning");
        }
        // `$this->tempStore->delete($this->currentUser->id())`: PHP deletes
        // the key `<uid>`, not `<uid>:comment`, so the selection stays.
        let _ = delete_tempstore(&self.services, self.uid)
            .delete(&self.uid.to_string())
            .await;
        state.redirect = Some(self.cancel_url());
        Ok(())
    }
}

/// `comment.multiple_delete_confirm` and `entity.comment.delete_multiple_form`
/// (`_form: \Drupal\comment\Form\ConfirmDeleteMultiple`).
#[plugin(Controller, id = "Drupal\\comment\\Form\\ConfirmDeleteMultiple", definition = ControllerDefinition {
    callable: Cow::Borrowed("Drupal\\comment\\Form\\ConfirmDeleteMultiple"),
})]
#[derive(Debug)]
pub struct ConfirmDeleteMultipleController;

impl CreatePlugin<Controller> for ConfirmDeleteMultipleController {
    fn create(_args: CreateArgs<'_, Controller>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

async fn confirm_page(
    ctx: &PageContext,
    req: &ControllerRequest,
) -> Result<ControllerResponse, PageError> {
    let uid = ctx.account.uid;
    let selection = delete_tempstore(&req.services, uid)
        .get(&format!("{uid}:comment"))
        .await
        .map_err(setup)?;
    let Some(Json::Object(selection)) =
        selection.filter(|s| s.as_object().is_some_and(|o| !o.is_empty()))
    else {
        // DeleteMultipleForm::buildForm(): no selection redirects to the
        // cancel URL.
        let host = if ctx.request.http_host.is_empty() {
            &ctx.request.host
        } else {
            &ctx.request.http_host
        };
        return Ok(ControllerResponse::Redirect {
            status: 302,
            location: format!("http://{host}/admin/content/comment"),
        });
    };
    let mut items = Vec::new();
    for (id, langcodes) in &selection {
        let cid = id.parse::<i64>().unwrap_or(0);
        if let Json::Object(l) = langcodes {
            for (langcode, _) in l {
                let label = req
                    .services
                    .conn
                    .fetch_field(
                        "SELECT [subject] FROM {comment_field_data} WHERE [cid] = :cid AND [langcode] = :langcode",
                        &rupal_database::args![":cid" => cid, ":langcode" => langcode.clone()],
                    )
                    .await
                    .map_err(setup)?
                    .and_then(|v| v.to_php_string())
                    .unwrap_or_default();
                items.push((cid, langcode.clone(), label));
            }
        }
    }
    let destination = req
        .query
        .get("destination")
        .and_then(rupal_typed_data::php::to_string);
    let form = ConfirmDeleteMultiple {
        services: req.services.clone(),
        uid,
        administer: ctx.account.has_permission("administer comments"),
        selection: items,
        destination,
        log: rupal_page::config_entity::LogContext::of(ctx, req),
    };
    rupal_page::form::run_form(&form, rupal_page::form::form_context(ctx, req)).await
}

impl HtmlController for ConfirmDeleteMultipleController {
    fn main_content(&self, _ctx: &PageContext) -> Result<MainContent, PageError> {
        Err(PageError::NotImplemented(
            "ConfirmDeleteMultiple needs the request".into(),
        ))
    }

    fn handle<'a>(
        &'a self,
        ctx: &'a PageContext,
        request: &'a Arc<ControllerRequest>,
    ) -> ControllerFuture<'a> {
        Box::pin(async move { confirm_page(ctx, request).await })
    }
}
