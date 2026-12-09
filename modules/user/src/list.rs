//! `UserListBuilder` (`entity_list.user`, `entity.user.collection`,
//! `/admin/people`): the people list of a site without the views module
//! (the `minimal` profile; views' `user_admin_people` takes the route over
//! when it is enabled).
//!
//! `load()`: an access-checked entity query without the anonymous user, 50
//! a page, sorted by the clicked header column (`tableSort()` on the
//! `specifier`: username, status, member for (default, descending), last
//! access). `buildRow()`: the username, active/blocked, the role labels
//! (without anonymous and authenticated, sorted by label), "Member for" and
//! "Last access" as `formatTimeDiffSince()` (`never` without an access),
//! the operations (edit with the destination of the page, view; by
//! `UserAccessControlHandler`). `render()`: "No people available."
//!
//! Not ported: `hook_entity_operation()` of other modules.

use rupal_entity::query::{EntityQuery, QueryResult, QueryValue};
use rupal_entity::save::ContentEntity;
use rupal_entity::sql::SqlContentEntityStorage;
use rupal_form::php::t;
use rupal_page::admin_list::{self, arr, list};
use rupal_page::controller::{ControllerRequest, ControllerResponse};
use rupal_page::tablesort;
use rupal_page::{PageContext, PageError};
use rupal_php_compat::{PhpArray, Value};

/// `EntityListBuilder::$limit`.
pub const LIMIT: u64 = 50;

fn setup(e: impl std::fmt::Display) -> PageError {
    PageError::Setup(format!("user list: {e}"))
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

/// The `max-age` of a `FormattedDateDiff` (`DateFormatter::formatDiff()`):
/// the smallest unit that the text names; 0 for "0 seconds".
#[must_use]
pub fn diff_max_age(text: &str) -> i64 {
    let mut max_age = i64::MAX;
    for (unit, age) in [
        ("year", 365 * 86400),
        ("month", 30 * 86400),
        ("week", 7 * 86400),
        ("day", 86400),
        ("hour", 3600),
        ("minute", 60),
        ("second", 1),
    ] {
        if text.split(' ').any(|w| w.trim_end_matches('s') == unit) {
            max_age = max_age.min(age);
        }
    }
    if text == "0 seconds" || max_age == i64::MAX {
        0
    } else {
        max_age
    }
}

/// `DateFormatter::formatTimeDiffSince($timestamp)` (granularity 2) as
/// `(text, max-age)`.
fn time_diff_since(ctx: &PageContext, timestamp: i64, now: i64) -> (String, i64) {
    let tz = ctx
        .config
        .string("system.date", &["timezone", "default"])
        .unwrap_or_else(|| "UTC".into());
    let text = rupal_token::date::format_diff_in(&tz, timestamp, now, 2)
        .unwrap_or_else(|| "0 seconds".into());
    let age = diff_max_age(&text);
    (text, age)
}

/// `UserListBuilder::buildHeader()` + `EntityListBuilder::buildHeader()`.
fn build_header() -> PhpArray {
    let mut header = PhpArray::new();
    let cell = |pairs: &[(&str, Value)]| Value::Array(arr(pairs));
    header.insert(
        "username",
        cell(&[
            ("data", t("Username", &[])),
            ("field", Value::str("name")),
            ("specifier", Value::str("name")),
        ]),
    );
    header.insert(
        "status",
        cell(&[
            ("data", t("Status", &[])),
            ("field", Value::str("status")),
            ("specifier", Value::str("status")),
            ("class", list(&["priority-low"])),
        ]),
    );
    header.insert(
        "roles",
        cell(&[
            ("data", t("Roles", &[])),
            ("class", list(&["priority-low"])),
        ]),
    );
    header.insert(
        "created",
        cell(&[
            ("data", t("Member for", &[])),
            ("field", Value::str("created")),
            ("specifier", Value::str("created")),
            ("sort", Value::str("desc")),
            ("class", list(&["priority-low"])),
        ]),
    );
    header.insert(
        "access",
        cell(&[
            ("data", t("Last access", &[])),
            ("field", Value::str("access")),
            ("specifier", Value::str("access")),
            ("class", list(&["priority-low"])),
        ]),
    );
    header.insert("operations", t("Operations", &[]));
    header
}

async fn render(
    ctx: &PageContext,
    request: &ControllerRequest,
) -> Result<ControllerResponse, PageError> {
    let conn = &request.services.conn;
    let entity_type = rupal_entity::entity_type::entity_type("user")
        .ok_or_else(|| setup("no user entity type"))?;
    let storage = SqlContentEntityStorage::new(conn, entity_type)
        .await
        .map_err(setup)?;
    let header = build_header();
    // QueryBase::tableSort(): the order column's `specifier`.
    let ts = tablesort::context(&header, &ctx.request.query);
    let not_anonymous = |q: &mut EntityQuery| {
        q.access_check(true)
            .condition("uid", QueryValue::One(rupal_database::Value::Int(0)), "<>");
    };
    let mut count = EntityQuery::new();
    not_anonymous(&mut count);
    count.count();
    let total = match count.execute(&storage).await.map_err(setup)? {
        QueryResult::Count(n) => u64::try_from(n).unwrap_or(0),
        QueryResult::Ids(_) => 0,
    };
    let pager = ctx.pager.create_pager(total, LIMIT, 0);
    let mut query = EntityQuery::new();
    not_anonymous(&mut query);
    if !ts.sql.is_empty() {
        query.sort(&ts.sql, ts.direction());
    }
    query.range(pager.current_page * LIMIT, LIMIT);
    let ids = match query.execute(&storage).await.map_err(setup)? {
        QueryResult::Ids(ids) => ids,
        QueryResult::Count(_) => Vec::new(),
    };
    // Role::loadMultiple(): the role labels by ID.
    let role_labels: std::collections::HashMap<String, String> =
        admin_list::config_entities(conn, "user.role.")
            .await?
            .into_iter()
            .map(|(id, data)| {
                let label = admin_list::text(data.get("label"));
                (id, label)
            })
            .collect();
    let account = rupal_entity_form::access_account(&ctx.account);
    let profile_access = ctx.account.has_permission("access user profiles");
    let now = request.services.time.request_time();
    let destination = ctx.request.destination.clone();
    let mut rows = PhpArray::new();
    for id in ids {
        let Some(user) = storage.load_entity(id).await.map_err(setup)? else {
            continue;
        };
        let name = db_text(&user, "name", "value");
        let active = db_int(&user, "status", "value") != 0;
        let mut row = PhpArray::new();
        let info = rupal_module_node::view::UserInfo {
            uid: id,
            name: name.clone(),
            active,
        };
        row.insert(
            "username",
            Value::Array(arr(&[(
                "data",
                Value::Array(arr(&[
                    ("#theme", Value::str("username")),
                    (
                        "#account",
                        rupal_module_node::view::account_object(&info, profile_access),
                    ),
                ])),
            )])),
        );
        row.insert("status", t(if active { "active" } else { "blocked" }, &[]));
        let mut roles: Vec<String> = user
            .get("roles")
            .iter()
            .filter_map(|item| {
                item.iter()
                    .find(|(k, _)| k == "target_id")
                    .and_then(|(_, v)| v.to_php_string())
            })
            .filter(|r| r != "anonymous" && r != "authenticated")
            .filter_map(|r| role_labels.get(&r).cloned())
            .collect();
        roles.sort();
        let mut items = PhpArray::new();
        for r in &roles {
            items.push(Value::str(r));
        }
        row.insert(
            "roles",
            Value::Array(arr(&[(
                "data",
                Value::Array(arr(&[
                    ("#theme", Value::str("item_list")),
                    ("#items", Value::Array(items)),
                ])),
            )])),
        );
        let (created, created_age) = time_diff_since(ctx, db_int(&user, "created", "value"), now);
        row.insert(
            "created",
            Value::Array(arr(&[(
                "data",
                Value::Array(arr(&[
                    ("#markup", Value::str(&created)),
                    (
                        "#cache",
                        Value::Array(arr(&[("max-age", Value::Int(created_age))])),
                    ),
                ])),
            )])),
        );
        let last = db_int(&user, "access", "value");
        let access_cell = if last != 0 {
            let (text, age) = time_diff_since(ctx, last, now);
            arr(&[
                ("#markup", Value::str(&text)),
                ("#cache", Value::Array(arr(&[("max-age", Value::Int(age))]))),
            ])
        } else {
            arr(&[("#markup", t("never", &[]))])
        };
        row.insert(
            "access",
            Value::Array(arr(&[("data", Value::Array(access_cell))])),
        );
        // getDefaultOperations() (user has no delete-form link template) +
        // UserListBuilder::getOperations(): the edit link's destination.
        let mut ops: Vec<(&str, Value)> = Vec::new();
        let url = |route: &str, verb: &str, destination: Option<&str>| {
            let mut p = PhpArray::new();
            p.insert("user", Value::Int(id));
            let mut options = arr(&[
                ("language", Value::str(&user.langcode())),
                (
                    "attributes",
                    Value::Array(arr(&[(
                        "aria-label",
                        Value::str(&format!("{verb} {name}")),
                    )])),
                ),
            ]);
            if let Some(d) = destination {
                options.insert(
                    "query",
                    Value::Array(arr(&[("destination", Value::str(d))])),
                );
            }
            rupal_routing::Url::from_route(route, p, options)
        };
        if rupal_entity::access::user_access(id, active, "update", &account).is_allowed() {
            ops.push((
                "edit",
                admin_list::operation(
                    t("Edit", &[]),
                    &url("entity.user.edit_form", "Edit", Some(&destination)),
                ),
            ));
        }
        if rupal_entity::access::user_access(id, active, "view", &account).is_allowed() {
            ops.push((
                "view",
                admin_list::operation(t("View", &[]), &url("entity.user.canonical", "View", None)),
            ));
        }
        row.insert("operations", admin_list::operations_cell(ops, &ctx.theme));
        rows.insert(id, Value::Array(row));
    }
    let mut table = admin_list::table(
        ctx,
        tablesort::header(ctx, &header, &ts),
        rows,
        t("No people available.", &[]),
    );
    // The pager and the sort vary by the query; access by the permissions.
    table.insert(
        "#cache",
        Value::Array(arr(&[
            ("contexts", list(&["url.query_args", "user.permissions"])),
            ("tags", list(&["user_list"])),
        ])),
    );
    if !ts.name.is_empty() {
        table.insert("#attached", tablesort::attached());
    }
    let mut build = PhpArray::new();
    build.insert("table", Value::Array(table));
    build.insert(
        "pager",
        Value::Array(arr(&[("#type", Value::str("pager"))])),
    );
    admin_list::page(&build)
}

rupal_page::request_controller!(
    /// `entity_list.user`: `UserListBuilder` (`entity.user.collection`
    /// without views).
    UserListController,
    "entity_list.user",
    |ctx, request| { render(ctx, request).await }
);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn max_age_of_a_date_diff() {
        assert_eq!(diff_max_age("18 seconds"), 1);
        assert_eq!(diff_max_age("1 second"), 1);
        assert_eq!(diff_max_age("3 minutes 2 seconds"), 1);
        assert_eq!(diff_max_age("2 hours 5 minutes"), 60);
        assert_eq!(diff_max_age("1 week 2 days"), 86400);
        assert_eq!(diff_max_age("1 year 2 months"), 30 * 86400);
        assert_eq!(diff_max_age("0 seconds"), 0);
    }

    #[test]
    fn header_cells_sort_like_php() {
        let header = build_header();
        let ts = tablesort::context(&header, &[]);
        assert_eq!(
            (ts.name.as_str(), ts.sql.as_str(), ts.sort),
            ("Member for", "created", "desc")
        );
    }
}
