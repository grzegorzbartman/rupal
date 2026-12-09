//! The node action plugins of the `system.action.node_*` config entities
//! (`PublishAction`, `UnpublishAction`, `SaveAction`, `DeleteAction` of
//! the `entity:*_action:node` derivatives; `StickyNode`, `UnstickyNode`,
//! `PromoteNode`, `DemoteNode`), and the confirm form of the delete action
//! (`DeleteMultiple`, `DeleteMultipleForm`: route
//! `entity.node.delete_multiple_form`, `/admin/content/node/delete`).
//!
//! The bulk form of Views (`BulkForm::viewsFormSubmit()`) runs them:
//! `modules/views/src/render.rs`.

use std::borrow::Cow;
use std::sync::Arc;

use async_trait::async_trait;
use rupal_database::Value as DbValue;
use rupal_entity::save::SaveContext;
use rupal_entity::sql::SqlContentEntityStorage;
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

/// The private tempstore collection of the delete action.
pub const DELETE_COLLECTION: &str = "entity_delete_multiple_confirm";
/// The route of the delete confirm form (`confirm_form_route_name`).
pub const DELETE_CONFIRM_ROUTE: &str = "entity.node.delete_multiple_form";

fn arr(pairs: &[(&str, Value)]) -> PhpArray {
    let mut a = PhpArray::new();
    for (k, v) in pairs {
        a.insert(*k, v.clone());
    }
    a
}

fn list(items: &[&str]) -> Value {
    php::list(items)
}

/// The action plugins of node actions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NodeActionPlugin {
    /// `entity:publish_action:node`.
    Publish,
    /// `entity:unpublish_action:node`.
    Unpublish,
    /// `node_make_sticky_action`.
    MakeSticky,
    /// `node_make_unsticky_action`.
    MakeUnsticky,
    /// `node_promote_action`.
    Promote,
    /// `node_unpromote_action`.
    Unpromote,
    /// `entity:save_action:node`.
    Save,
    /// `entity:delete_action:node`.
    Delete,
}

impl NodeActionPlugin {
    /// The plugin of a plugin ID; `None` for plugins Rupal does not port.
    #[must_use]
    pub fn from_plugin_id(id: &str) -> Option<Self> {
        Some(match id {
            "entity:publish_action:node" => Self::Publish,
            "entity:unpublish_action:node" => Self::Unpublish,
            "node_make_sticky_action" => Self::MakeSticky,
            "node_make_unsticky_action" => Self::MakeUnsticky,
            "node_promote_action" => Self::Promote,
            "node_unpromote_action" => Self::Unpromote,
            "entity:save_action:node" => Self::Save,
            "entity:delete_action:node" => Self::Delete,
            _ => return None,
        })
    }

    /// `confirm_form_route_name` of the plugin definition.
    #[must_use]
    pub fn confirm_form_route_name(self) -> Option<&'static str> {
        (self == Self::Delete).then_some(DELETE_CONFIRM_ROUTE)
    }

    /// `getFieldsToUpdate()` of the field update actions (`setPublished()`
    /// is `status = 1`).
    fn field_update(self) -> Option<(&'static str, i64)> {
        match self {
            Self::Publish => Some(("status", 1)),
            Self::Unpublish => Some(("status", 0)),
            Self::MakeSticky => Some(("sticky", 1)),
            Self::MakeUnsticky => Some(("sticky", 0)),
            Self::Promote => Some(("promote", 1)),
            Self::Unpromote => Some(("promote", 0)),
            Self::Save | Self::Delete => None,
        }
    }

    /// `access($node, $account)`: `update` (field update actions also need
    /// edit access to the field: `administer nodes`), `delete`. Ported for
    /// the permissions that grant it on every node.
    #[must_use]
    pub fn access(self, has_permission: &dyn Fn(&str) -> bool, bundle: &str) -> bool {
        if has_permission("bypass node access") {
            return true;
        }
        match self {
            Self::Delete => has_permission(&format!("delete any {bundle} content")),
            Self::Save => has_permission(&format!("edit any {bundle} content")),
            _ => {
                has_permission("administer nodes")
                    && has_permission(&format!("edit any {bundle} content"))
            }
        }
    }
}

/// A `system.action.*` config entity of type `node`.
#[derive(Debug, Clone)]
pub struct NodeAction {
    /// The config entity ID (`node_publish_action`).
    pub id: String,
    /// `label()`.
    pub label: String,
    /// The plugin.
    pub plugin: NodeActionPlugin,
}

/// Loads action `id`.
///
/// # Errors
///
/// An unported plugin (the message names it), a missing action.
pub async fn load_action(
    conn: &rupal_database::Connection,
    id: &str,
) -> Result<NodeAction, String> {
    let storage = rupal_config::DatabaseStorage::cached(conn);
    let Some(Value::Array(a)) = storage
        .read("", &format!("system.action.{id}"))
        .await
        .map_err(|e| e.to_string())?
    else {
        return Err(format!("action {id} does not exist"));
    };
    let plugin_id = a.get("plugin").and_then(Value::as_str).unwrap_or_default();
    let plugin = NodeActionPlugin::from_plugin_id(plugin_id)
        .ok_or_else(|| format!("action plugin {plugin_id}"))?;
    Ok(NodeAction {
        id: id.to_owned(),
        label: a
            .get("label")
            .and_then(Value::as_str)
            .unwrap_or(id)
            .to_owned(),
        plugin,
    })
}

/// The private tempstore of the delete action for user `uid`.
#[must_use]
pub fn delete_tempstore(services: &RequestServices, uid: u64) -> rupal_keyvalue::PrivateTempStore {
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
        DELETE_COLLECTION,
        rupal_keyvalue::CurrentUser { uid },
        Arc::clone(&services.session) as Arc<dyn rupal_keyvalue::TempStoreSession>,
    )
}

/// `$action->execute($entities)` (`ActionBase::executeMultiple()`; the
/// delete action stores the selection for its confirm form).
///
/// # Errors
///
/// Database errors.
pub async fn execute(
    services: &RequestServices,
    uid: u64,
    action: &NodeAction,
    nodes: &[(i64, String)],
) -> Result<(), String> {
    if action.plugin == NodeActionPlugin::Delete {
        // DeleteAction::executeMultiple(): `[id => [langcode => langcode]]`
        // under `<uid>:node`.
        let mut selection = serde_json::Map::new();
        for (nid, langcode) in nodes {
            selection.insert(nid.to_string(), json!({ langcode.as_str(): langcode }));
        }
        return delete_tempstore(services, uid)
            .set(&format!("{uid}:node"), Json::Object(selection))
            .await
            .map_err(|e| e.to_string());
    }
    let t = rupal_entity::entity_type::entity_type("node").ok_or("no node entity type")?;
    let storage = SqlContentEntityStorage::new(&services.conn, t)
        .await
        .map_err(|e| e.to_string())?;
    let ctx = SaveContext {
        time: services.time.as_ref(),
        current_user: i64::try_from(uid).unwrap_or(0),
        default_langcode: "en",
    };
    for (nid, _) in nodes {
        let Some(mut node) = storage.load_entity(*nid).await.map_err(|e| e.to_string())? else {
            continue;
        };
        match action.plugin.field_update() {
            Some((field, value)) => {
                node.set(field, vec![vec![("value".into(), DbValue::Int(value))]]);
            }
            // SaveAction: `setChangedTime(REQUEST_TIME)->save()`.
            None => node.set(
                "changed",
                vec![vec![(
                    "value".into(),
                    DbValue::Int(services.time.request_time()),
                )]],
            ),
        }
        storage
            .save(&mut node, &ctx)
            .await
            .map_err(|e| e.to_string())?;
        crate::form::invalidate_node_tags(services, *nid).await;
    }
    Ok(())
}

/// `NodeBulkUpdate::process($ids, $updates, NULL, TRUE, $revisions)`: the
/// node (or revision) IDs and the `(field, property, value)` updates. Up to
/// ten items PHP updates them at once ([`mass_update`]); above ten it adds a
/// batch set (`batchProcess()` in groups of five, then `batchFinished()`)
/// that the caller's batch runs: [`BulkUpdate::process_items`] among the
/// batch's operations, [`bulk_update_finished`] in its finish callback (the
/// account cancellation's batch, `modules/user/src/cancel.rs`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BulkUpdate {
    /// Node IDs, or revision IDs when `revisions` is set.
    pub ids: Vec<i64>,
    /// `(field, property, value)` of each update (`['status' => 0]`).
    pub updates: Vec<(String, String, i64)>,
    /// The IDs are revision IDs (`loadRevision()`).
    pub revisions: bool,
}

impl BulkUpdate {
    /// The update of `ids` with `updates`.
    #[must_use]
    pub fn new(ids: Vec<i64>, updates: &[(&str, &str, i64)], revisions: bool) -> Self {
        Self {
            ids,
            updates: updates
                .iter()
                .map(|(f, p, v)| ((*f).to_owned(), (*p).to_owned(), *v))
                .collect(),
            revisions,
        }
    }

    /// `count($nodes) > 10`: PHP runs the update as a batch set.
    #[must_use]
    pub fn is_batch(&self) -> bool {
        self.ids.len() > 10
    }

    /// The batch data of the set (read by [`BulkUpdate::from_json`]).
    #[must_use]
    pub fn to_json(&self) -> Json {
        json!({
            "ids": self.ids,
            "updates": self
                .updates
                .iter()
                .map(|(f, p, v)| json!([f, p, v]))
                .collect::<Vec<_>>(),
            "revisions": self.revisions,
        })
    }

    /// The set stored by [`BulkUpdate::to_json`].
    #[must_use]
    pub fn from_json(data: &Json) -> Option<Self> {
        let ids = data["ids"]
            .as_array()?
            .iter()
            .filter_map(Json::as_i64)
            .collect();
        let updates = data["updates"]
            .as_array()?
            .iter()
            .filter_map(|u| {
                Some((
                    u.get(0)?.as_str()?.to_owned(),
                    u.get(1)?.as_str()?.to_owned(),
                    u.get(2)?.as_i64()?,
                ))
            })
            .collect();
        Some(Self {
            ids,
            updates,
            revisions: data["revisions"].as_bool().unwrap_or(false),
        })
    }

    /// `processNode()` of each item in order (`batchProcess()` takes five
    /// per call and the batch engine calls it again while its second
    /// lasts, so one request does them all): the node or revision is
    /// loaded, the updates are set on every translation and it is saved
    /// without a new revision. A missing item is skipped.
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn process_items(
        &self,
        services: &RequestServices,
        current_uid: u64,
    ) -> Result<(), PageError> {
        let setup = |e: String| PageError::Setup(e);
        let t = rupal_entity::entity_type::entity_type("node")
            .ok_or_else(|| setup("no node entity type".into()))?;
        let storage = SqlContentEntityStorage::new(&services.conn, t)
            .await
            .map_err(|e| setup(e.to_string()))?;
        let ctx = SaveContext {
            time: services.time.as_ref(),
            current_user: i64::try_from(current_uid).unwrap_or(0),
            default_langcode: "en",
        };
        for id in &self.ids {
            let loaded = if self.revisions {
                storage.load_revision_entity(*id).await
            } else {
                storage.load_entity(*id).await
            }
            .map_err(|e| setup(e.to_string()))?;
            let Some(mut node) = loaded else {
                continue;
            };
            let active = node.langcode();
            for langcode in node.translation_langcodes() {
                node.switch_translation(&langcode);
                for (field, property, value) in &self.updates {
                    node.set(field, vec![vec![(property.clone(), DbValue::Int(*value))]]);
                }
            }
            node.switch_translation(&active);
            storage
                .save(&mut node, &ctx)
                .await
                .map_err(|e| setup(e.to_string()))?;
            if let Some(nid) = node.id() {
                crate::form::invalidate_node_tags(services, nid).await;
            }
        }
        Ok(())
    }
}

/// `NodeBulkUpdate::batchFinished(TRUE, $results)`: "The update has been
/// performed." (an operation's error ends the batch with the error page,
/// so the finish callback sees only success).
pub fn bulk_update_finished(messenger: &dyn rupal_form::Messenger) {
    messenger.add_message(tr("The update has been performed.", &[]), "status");
}

/// `NodeBulkUpdate::process($ids, $updates, NULL, TRUE, $revisions)` for at
/// most ten nodes: [`BulkUpdate::process_items`], then "The update has
/// been performed.". More items are a batch set ([`BulkUpdate::is_batch`])
/// that the caller's batch runs.
///
/// # Errors
///
/// [`rupal_page::PageError::NotImplemented`] for more than ten items (a
/// caller without a batch); a database error.
pub async fn mass_update(
    services: &RequestServices,
    current_uid: u64,
    ids: &[i64],
    updates: &[(&str, &str, i64)],
    revisions: bool,
    messenger: &dyn rupal_form::Messenger,
) -> Result<(), rupal_page::PageError> {
    let update = BulkUpdate::new(ids.to_vec(), updates, revisions);
    if update.is_batch() {
        return Err(rupal_page::PageError::NotImplemented(
            "NodeBulkUpdate::process() of more than ten nodes outside a batch".into(),
        ));
    }
    update.process_items(services, current_uid).await?;
    bulk_update_finished(messenger);
    Ok(())
}

// ---------------------------------------------------------------------------
// The delete confirm form.
// ---------------------------------------------------------------------------

/// `Drupal\node\Form\DeleteMultiple` (`DeleteMultipleForm`).
#[derive(Clone)]
pub struct DeleteMultipleForm {
    /// The services of the request.
    pub services: RequestServices,
    /// The current user.
    pub uid: u64,
    /// The selection: node ID, langcode, label.
    pub selection: Vec<(i64, String, String)>,
    /// The `destination` query value.
    pub destination: Option<String>,
    /// The `watchdog` rows of the deleted items.
    pub log: rupal_page::config_entity::LogContext,
}

impl std::fmt::Debug for DeleteMultipleForm {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DeleteMultipleForm")
            .field("selection", &self.selection)
            .finish_non_exhaustive()
    }
}

impl DeleteMultipleForm {
    /// `getCancelUrl()` (`system.admin_content`), or the destination
    /// (`ConfirmFormHelper::buildCancelLink()`). Ported: destinations of
    /// `/admin/content` (with a query); others fall back to the cancel URL.
    fn cancel_url(&self) -> rupal_routing::Url {
        let mut options = PhpArray::new();
        if let Some(d) = &self.destination
            && let Some(rest) = d.strip_prefix("/admin/content")
            && let Some(q) = rest.strip_prefix('?')
        {
            options.insert(
                "query",
                Value::Array(rupal_component::php::parse_str(q.as_bytes())),
            );
        }
        rupal_routing::Url::from_route("system.admin_content", PhpArray::new(), options)
    }
}

#[async_trait]
impl FormInterface for DeleteMultipleForm {
    fn form_id(&self) -> String {
        "node_delete_multiple_confirm_form".into()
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
        for (nid, langcode, label) in &self.selection {
            items.insert(format!("{nid}:{langcode}").as_str(), Value::str(label));
        }
        set(
            &mut form,
            "entities",
            Value::Array(arr(&[
                ("#theme", Value::str("item_list")),
                ("#items", Value::Array(items)),
            ])),
        );
        // ConfirmFormBase::buildForm().
        let question = if self.selection.len() == 1 {
            tr(
                "Are you sure you want to delete this @item?",
                &[("@item", Value::str("content item"))],
            )
        } else {
            tr(
                "Are you sure you want to delete these @items?",
                &[("@items", Value::str("content items"))],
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
        let mut count = 0_i64;
        for (nid, _, _) in &self.selection {
            crate::form::delete_node(&self.services, *nid)
                .await
                .map_err(err)?;
            count += 1;
        }
        // `$storage->delete($delete_entities)`, then one `info` row of the
        // provider's channel for each deleted entity (`getSingularLabel()`:
        // a TranslatableMarkup of the node type's `label_singular`).
        let mut logged = std::collections::HashSet::new();
        for (nid, _, label) in &self.selection {
            if !logged.insert(*nid) {
                continue;
            }
            self.log
                .log_values(
                    &self.services.conn,
                    rupal_logger::RfcLogLevel::Info,
                    "node",
                    "The @entity-type %label has been deleted.",
                    &[
                        (
                            "@entity-type".to_owned(),
                            rupal_logger::LogValue::Translatable("content item".into()),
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
        if count > 0 {
            // DeleteMultiple::getDeletedMessage().
            let message = if count == 1 {
                tr(
                    "Deleted @count content item.",
                    &[("@count", Value::Int(count))],
                )
            } else {
                tr(
                    "Deleted @count content items.",
                    &[("@count", Value::Int(count))],
                )
            };
            ctx.messenger.add_message(message, "status");
        }
        // `$this->tempStore->delete($this->currentUser->id())`: PHP deletes
        // the key `<uid>`, not `<uid>:node`, so the selection stays.
        let _ = delete_tempstore(&self.services, self.uid)
            .delete(&self.uid.to_string())
            .await;
        state.redirect = Some(self.cancel_url());
        Ok(())
    }
}

/// `entity.node.delete_multiple_form` (`_form: \Drupal\node\Form\DeleteMultiple`).
#[plugin(Controller, id = "Drupal\\node\\Form\\DeleteMultiple", definition = ControllerDefinition {
    callable: Cow::Borrowed("Drupal\\node\\Form\\DeleteMultiple"),
})]
#[derive(Debug)]
pub struct DeleteMultipleController;

impl CreatePlugin<Controller> for DeleteMultipleController {
    fn create(_args: CreateArgs<'_, Controller>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

async fn delete_multiple_page(
    ctx: &PageContext,
    req: &ControllerRequest,
) -> Result<ControllerResponse, PageError> {
    let setup = |e: String| PageError::Setup(e);
    let uid = ctx.account.uid;
    let selection = delete_tempstore(&req.services, uid)
        .get(&format!("{uid}:node"))
        .await
        .map_err(|e| setup(e.to_string()))?;
    let Some(Json::Object(selection)) = selection else {
        // DeleteMultipleForm::buildForm(): no selection redirects to the
        // cancel URL.
        return Ok(ControllerResponse::Redirect {
            status: 302,
            location: format!(
                "http://{}/admin/content",
                if ctx.request.http_host.is_empty() {
                    &ctx.request.host
                } else {
                    &ctx.request.http_host
                }
            ),
        });
    };
    let mut items = Vec::new();
    for (id, langcodes) in &selection {
        let nid = id.parse::<i64>().unwrap_or(0);
        let label = req
            .services
            .conn
            .fetch_field(
                "SELECT [title] FROM {node_field_data} WHERE [nid] = :nid AND [default_langcode] = 1",
                &rupal_database::args![":nid" => nid],
            )
            .await
            .map_err(|e| setup(e.to_string()))?
            .and_then(|v| v.to_php_string())
            .unwrap_or_default();
        if let Json::Object(l) = langcodes {
            for (langcode, _) in l {
                items.push((nid, langcode.clone(), label.clone()));
            }
        }
    }
    let destination = req
        .query
        .get("destination")
        .and_then(rupal_typed_data::php::to_string);
    let form = DeleteMultipleForm {
        services: req.services.clone(),
        uid,
        selection: items,
        destination,
        log: rupal_page::config_entity::LogContext::of(ctx, req),
    };
    let mut builder = rupal_form::FormBuilder::new(rupal_page::form::form_context(ctx, req));
    match builder
        .get_form(&form, Vec::new())
        .await
        .map_err(|e| PageError::Setup(format!("form: {e}")))?
    {
        rupal_form::BuildResult::Form(f) => {
            let title = php::get(&f, "#title").cloned();
            Ok(ControllerResponse::Page(Box::new(MainContent {
                element: rupal_render::Element::from_php(&f)?,
                title,
                parameters: Vec::new(),
            })))
        }
        rupal_form::BuildResult::Response(r) => Ok(match r.location {
            Some(location) => ControllerResponse::Redirect {
                status: r.status,
                location,
            },
            None => ControllerResponse::Response {
                status: r.status,
                body: r.content,
            },
        }),
    }
}

impl HtmlController for DeleteMultipleController {
    fn main_content(&self, _ctx: &PageContext) -> Result<MainContent, PageError> {
        Err(PageError::NotImplemented(
            "DeleteMultiple needs the request".into(),
        ))
    }

    fn handle<'a>(
        &'a self,
        ctx: &'a PageContext,
        request: &'a Arc<ControllerRequest>,
    ) -> ControllerFuture<'a> {
        Box::pin(async move { delete_multiple_page(ctx, request).await })
    }
}

/// `EntityDeleteMultipleAccessCheck::access()` for nodes: the selection
/// of the user in the tempstore, and delete access to one of its nodes.
/// `None` is neutral (no selection).
///
/// # Errors
///
/// Database errors.
pub async fn delete_multiple_access(
    services: &RequestServices,
    uid: u64,
    has_permission: &dyn Fn(&str) -> bool,
) -> Result<Option<bool>, String> {
    let selection = delete_tempstore(services, uid)
        .get(&format!("{uid}:node"))
        .await
        .map_err(|e| e.to_string())?;
    let Some(Json::Object(selection)) = selection else {
        return Ok(None);
    };
    if selection.is_empty() {
        return Ok(None);
    }
    for id in selection.keys() {
        let bundle = services
            .conn
            .fetch_field(
                "SELECT [type] FROM {node} WHERE [nid] = :nid",
                &rupal_database::args![":nid" => id.parse::<i64>().unwrap_or(0)],
            )
            .await
            .map_err(|e| e.to_string())?
            .and_then(|v| v.to_php_string());
        if let Some(bundle) = bundle
            && NodeActionPlugin::Delete.access(has_permission, &bundle)
        {
            return Ok(Some(true));
        }
    }
    Ok(Some(false))
}
