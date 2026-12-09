//! `/admin/content` without the views module (the `minimal` profile):
//! node's `RouteSubscriber` and `NodeListBuilder` (`entity_list.node`).
//!
//! - [`routes_alter`]: `RouteSubscriber::alterRoutes()`: `system.admin_content`
//!   lists nodes (`_entity_list: node`, permission `access content
//!   overview`) instead of the child links of the admin block page. When
//!   views is enabled, the `content` view takes the route over afterwards
//!   (views' route subscriber runs after node's: module weight 10).
//! - [`NodeListController`]: `EntityListBuilder::render()` with
//!   `NodeListBuilder::buildHeader()`/`buildRow()`: 50 nodes a page sorted
//!   by `nid` (an access-checked entity query), title, content type, author,
//!   status, updated (`short` date), the language on a multilingual site,
//!   and the operations (edit, delete, view by entity access, with the
//!   destination of the page).
//!
//! Not ported: `hook_entity_operation()`/`hook_entity_operation_alter()` of
//! other modules (content_translation's "Translate" link).

use std::sync::Arc;

use rupal_entity::query::{EntityQuery, QueryResult};
use rupal_entity::save::ContentEntity;
use rupal_entity::sql::SqlContentEntityStorage;
use rupal_form::php::t;
use rupal_page::admin_list::{self, arr, list};
use rupal_page::controller::{ControllerRequest, ControllerResponse};
use rupal_page::{PageContext, PageError};
use rupal_php_compat::{PhpArray, Value};
use rupal_routing::{Route, RouteDefinition, RouteName};

/// `EntityListBuilder::$limit`.
pub const LIMIT: u64 = 50;

/// `RouteSubscriber::alterRoutes()` (node): `/admin/content` is the node
/// list (`setDefaults()` and `setRequirements()` replace the route's
/// defaults and requirements).
#[rupal_hook::hook(rupal_page::hooks::RoutesAlter)]
pub fn routes_alter(args: &mut rupal_page::hooks::RoutesAlterArgs<'_>) {
    alter_admin_content(args.collection);
}

/// The alter of [`routes_alter`] on a route collection.
pub fn alter_admin_content(collection: &mut rupal_routing::RouteCollection) {
    let Some(original) = collection.get("system.admin_content") else {
        return;
    };
    let definition = RouteDefinition {
        path: original.path().to_owned(),
        defaults: arr(&[
            ("_title", Value::str("Content")),
            ("_entity_list", Value::str("node")),
        ]),
        requirements: vec![("_permission".into(), "access content overview".into())],
        options: original.options().clone(),
        host: original.host().to_owned(),
        schemes: original.schemes().to_vec(),
        methods: original.methods().to_vec(),
        condition: original.condition().to_owned(),
    };
    if let Ok(route) = Route::new(definition) {
        collection.add(RouteName::new("system.admin_content"), route);
    }
}

fn setup(e: impl std::fmt::Display) -> PageError {
    PageError::Setup(format!("node list: {e}"))
}

fn db_text(e: &ContentEntity, field: &str, prop: &str) -> String {
    e.get_value(field, prop)
        .and_then(rupal_database::Value::to_php_string)
        .unwrap_or_default()
}

fn db_int(e: &ContentEntity, field: &str, prop: &str) -> i64 {
    e.get_value(field, prop)
        .and_then(rupal_database::Value::as_i64)
        .unwrap_or(0)
}

/// `$entity->toUrl($rel)` of a node with options (the entity language).
fn node_route(route: &str, nid: i64, langcode: &str, options: PhpArray) -> rupal_routing::Url {
    let mut p = PhpArray::new();
    p.insert("node", Value::Int(nid));
    let mut o = arr(&[(
        "language",
        Value::str(if langcode.is_empty() { "en" } else { langcode }),
    )]);
    for (k, v) in options.iter() {
        o.insert(k.clone(), v.clone());
    }
    rupal_routing::Url::from_route(route, p, o)
}

/// The account names of the node owners (`$entity->getOwner()`).
async fn owners(
    conn: &rupal_database::Connection,
    uids: &[i64],
) -> Result<std::collections::HashMap<i64, (String, bool)>, PageError> {
    let mut out = std::collections::HashMap::new();
    if uids.is_empty() {
        return Ok(out);
    }
    let mut q = conn.select("users_field_data", Some("u"));
    q.fields("u", &["uid", "name", "status"]);
    q.condition(
        "u.uid",
        rupal_database::CondValue::list(uids.iter().copied()),
        "IN",
    );
    q.condition(
        "u.default_langcode",
        rupal_database::CondValue::from(1),
        "=",
    );
    for row in conn.execute_select(&q).await.map_err(setup)? {
        let uid = row.get_i64("uid").unwrap_or(0);
        let name = row
            .get("name")
            .and_then(rupal_database::Value::to_php_string)
            .unwrap_or_default();
        out.insert(uid, (name, row.get_i64("status").unwrap_or(0) != 0));
    }
    Ok(out)
}

/// `EntityListBuilder::render()` of `NodeListBuilder`.
async fn render(
    ctx: &PageContext,
    request: &ControllerRequest,
) -> Result<ControllerResponse, PageError> {
    let conn = &request.services.conn;
    let entity_type = rupal_entity::entity_type::entity_type("node")
        .ok_or_else(|| setup("no node entity type"))?;
    let storage = SqlContentEntityStorage::new(conn, entity_type)
        .await
        .map_err(setup)?;
    let account = rupal_entity_form::access_account(&ctx.account);
    let snapshot = rupal_kernel::RequestContext::with(|c| Arc::clone(&c.snapshot));
    let actx = rupal_entity::access::EntityAccessContext {
        conn,
        hooks: snapshot.as_ref().map(|s| s.hooks()),
        multilingual: ctx.request.language.multilingual,
        content_moderation: ctx.module_exists("content_moderation"),
    };
    // getEntityListQuery(): accessCheck(TRUE), sort by the ID key, pager.
    let mut count = EntityQuery::new();
    count.access_check(true).count();
    let total = match count
        .execute_for(&storage, &actx, &account)
        .await
        .map_err(setup)?
    {
        QueryResult::Count(n) => u64::try_from(n).unwrap_or(0),
        QueryResult::Ids(_) => 0,
    };
    let pager = ctx.pager.create_pager(total, LIMIT, 0);
    let mut query = EntityQuery::new();
    query
        .access_check(true)
        .sort("nid", "ASC")
        .range(pager.current_page * LIMIT, LIMIT);
    let ids = match query
        .execute_for(&storage, &actx, &account)
        .await
        .map_err(setup)?
    {
        QueryResult::Ids(ids) => ids,
        QueryResult::Count(_) => Vec::new(),
    };
    let mut nodes = Vec::new();
    for id in ids {
        if let Some(node) = storage.load_entity(id).await.map_err(setup)? {
            nodes.push(node);
        }
    }
    let uids: Vec<i64> = nodes
        .iter()
        .map(|n| db_int(n, "uid", "target_id"))
        .collect();
    let owners = owners(conn, &uids).await?;
    let multilingual = ctx.request.language.multilingual;

    // NodeListBuilder::buildHeader() + EntityListBuilder::buildHeader().
    let mut header = PhpArray::new();
    header.insert("title", t("Title", &[]));
    header.insert(
        "type",
        Value::Array(arr(&[
            ("data", t("Content type", &[])),
            ("class", list(&["priority-medium"])),
        ])),
    );
    header.insert(
        "author",
        Value::Array(arr(&[
            ("data", t("Author", &[])),
            ("class", list(&["priority-low"])),
        ])),
    );
    header.insert("status", t("Status", &[]));
    header.insert(
        "changed",
        Value::Array(arr(&[
            ("data", t("Updated", &[])),
            ("class", list(&["priority-low"])),
        ])),
    );
    if multilingual {
        header.insert(
            "language_name",
            Value::Array(arr(&[
                ("data", t("Language", &[])),
                ("class", list(&["priority-low"])),
            ])),
        );
    }
    header.insert("operations", t("Operations", &[]));

    let destination = ctx.request.destination.clone();
    let profile_access = ctx.account.has_permission("access user profiles");
    let mut rows = PhpArray::new();
    for node in &nodes {
        let nid = node.id().unwrap_or(0);
        let langcode = node.langcode();
        let title = db_text(node, "title", "value");
        let bundle = node.bundle();
        let mut row = PhpArray::new();
        row.insert(
            "title",
            Value::Array(arr(&[(
                "data",
                Value::Array(arr(&[
                    ("#type", Value::str("link")),
                    ("#title", Value::str(&title)),
                    (
                        "#url",
                        rupal_theme::values::url_value(&node_route(
                            "entity.node.canonical",
                            nid,
                            &langcode,
                            PhpArray::new(),
                        )),
                    ),
                ])),
            )])),
        );
        let type_label = ctx
            .config
            .string(&format!("node.type.{bundle}"), &["name"])
            .unwrap_or_else(|| bundle.clone());
        row.insert("type", Value::str(&type_label));
        let uid = db_int(node, "uid", "target_id");
        let (name, active) = owners.get(&uid).cloned().unwrap_or_else(|| {
            (
                ctx.config
                    .string("user.settings", &["anonymous"])
                    .unwrap_or_else(|| "Anonymous".into()),
                true,
            )
        });
        let owner = crate::view::UserInfo {
            uid: if owners.contains_key(&uid) { uid } else { 0 },
            name,
            active,
        };
        row.insert(
            "author",
            Value::Array(arr(&[(
                "data",
                Value::Array(arr(&[
                    ("#theme", Value::str("username")),
                    (
                        "#account",
                        crate::view::account_object(&owner, profile_access),
                    ),
                ])),
            )])),
        );
        let published = db_int(node, "status", "value") != 0;
        row.insert(
            "status",
            t(
                if published {
                    "published"
                } else {
                    "not published"
                },
                &[],
            ),
        );
        row.insert(
            "changed",
            Value::str(&crate::view::format_date(
                &ctx.config,
                db_int(node, "changed", "value"),
                "short",
                "",
                "",
            )),
        );
        if multilingual {
            let language = ctx
                .config
                .string(&format!("language.entity.{langcode}"), &["label"])
                .unwrap_or_else(|| langcode.clone());
            row.insert("language_name", Value::str(&language));
        }
        // getDefaultOperations(): edit (weight 10), delete (100), view (200).
        let label_args = |verb: &str| {
            if title.is_empty() {
                format!("{verb} {bundle} {nid}")
            } else {
                format!("{verb} {title}")
            }
        };
        let allowed = |op: &'static str| {
            let (actx, node, account) = (&actx, node, &account);
            async move {
                rupal_entity::access::access(actx, node, op, account)
                    .await
                    .map(|r| r.is_allowed())
                    .map_err(setup)
            }
        };
        let with_destination = |aria: String| {
            arr(&[
                (
                    "query",
                    Value::Array(arr(&[("destination", Value::str(&destination))])),
                ),
                (
                    "attributes",
                    Value::Array(arr(&[("aria-label", Value::str(&aria))])),
                ),
            ])
        };
        let mut ops: Vec<(&str, Value)> = Vec::new();
        if allowed("update").await? {
            let url = node_route(
                "entity.node.edit_form",
                nid,
                &langcode,
                with_destination(label_args("Edit")),
            );
            ops.push(("edit", crate::node_type::operation("Edit", &url, None)));
        }
        if allowed("delete").await? {
            let url = node_route(
                "entity.node.delete_form",
                nid,
                &langcode,
                with_destination(label_args("Delete")),
            );
            let dialog = arr(&[
                ("class", list(&["use-ajax"])),
                ("data-dialog-type", Value::str("modal")),
                (
                    "data-dialog-options",
                    Value::str(&rupal_page::json::encode(&Value::Array(arr(&[(
                        "width",
                        Value::Int(880),
                    )])))),
                ),
            ]);
            ops.push((
                "delete",
                crate::node_type::operation("Delete", &url, Some(dialog)),
            ));
        }
        if allowed("view").await? {
            let url = node_route(
                "entity.node.canonical",
                nid,
                &langcode,
                arr(&[(
                    "attributes",
                    Value::Array(arr(&[("aria-label", Value::str(&label_args("View")))])),
                )]),
            );
            ops.push(("view", crate::node_type::operation("View", &url, None)));
        }
        row.insert("operations", admin_list::operations_cell(ops, &ctx.theme));
        rows.insert(nid, Value::Array(row));
    }

    let mut table = admin_list::table(
        ctx,
        header,
        rows,
        t(
            "There are no @label yet.",
            &[("@label", Value::str("content items"))],
        ),
    );
    // getListCacheContexts() / getListCacheTags() of the node type.
    table.insert(
        "#cache",
        Value::Array(arr(&[
            ("contexts", list(&["user.node_grants:view"])),
            ("tags", list(&["node_list"])),
        ])),
    );
    let mut build = PhpArray::new();
    build.insert("table", Value::Array(table));
    build.insert(
        "pager",
        Value::Array(arr(&[("#type", Value::str("pager"))])),
    );
    admin_list::page(&build)
}

rupal_page::request_controller!(
    /// `entity_list.node`: `NodeListBuilder` (`system.admin_content`
    /// without views).
    NodeListController,
    "entity_list.node",
    |ctx, request| { render(ctx, request).await }
);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn admin_content_becomes_the_node_list() {
        let mut c = rupal_routing::RouteCollection::new();
        let route = Route::new(RouteDefinition {
            path: "/admin/content".into(),
            defaults: arr(&[
                (
                    "_controller",
                    Value::str(
                        "Drupal\\system\\Controller\\SystemController::systemAdminMenuBlockPage",
                    ),
                ),
                ("_title", Value::str("Content")),
            ]),
            requirements: vec![("_permission".into(), "access administration pages".into())],
            ..RouteDefinition::default()
        })
        .unwrap();
        c.add(RouteName::new("system.admin_content"), route);
        alter_admin_content(&mut c);
        let r = c.get("system.admin_content").unwrap();
        assert_eq!(r.path(), "/admin/content");
        assert!(r.default("_controller").is_none());
        assert_eq!(
            r.default("_entity_list").and_then(Value::as_str),
            Some("node")
        );
        assert_eq!(r.default("_title").and_then(Value::as_str), Some("Content"));
        assert_eq!(r.requirements().len(), 1);
        assert_eq!(r.permission(), Some("access content overview"));
    }
}
