//! `DbLogController::eventDetails()` and `topLogMessages()`.

use std::borrow::Cow;
use std::sync::Arc;

use rupal_database::Args;
use rupal_page::controller::{
    Controller, ControllerDefinition, ControllerFuture, ControllerRequest, ControllerResponse,
    HtmlController,
};
use rupal_page::{MainContent, PageContext, PageError};
use rupal_php_compat::{PhpArray, Value};
use rupal_plugin::{CreateArgs, CreatePlugin, PluginError, plugin};
use rupal_render::Element;

use crate::{LEVELS, format_message};

pub(crate) fn arr(pairs: &[(&str, Value)]) -> PhpArray {
    let mut a = PhpArray::new();
    for (k, v) in pairs {
        a.insert(*k, v.clone());
    }
    a
}

pub(crate) fn list(items: &[&str]) -> Value {
    let mut a = PhpArray::new();
    for i in items {
        a.push(Value::str(i));
    }
    Value::Array(a)
}

pub(crate) fn db_err(e: impl std::fmt::Display) -> PageError {
    PageError::Setup(format!("dblog: {e}"))
}

pub(crate) fn text(row: &rupal_database::Row, column: &str) -> Option<String> {
    row.get(column).and_then(|v| match v {
        rupal_database::Value::Null => None,
        rupal_database::Value::Bytes(b) => Some(String::from_utf8_lossy(b).into_owned()),
        other => other.to_php_string(),
    })
}

pub(crate) fn bytes(row: &rupal_database::Row, column: &str) -> Option<Vec<u8>> {
    row.get(column).and_then(|v| match v {
        rupal_database::Value::Null => None,
        rupal_database::Value::Bytes(b) => Some(b.clone()),
        other => other.to_php_string().map(String::into_bytes),
    })
}

/// The `#attached` library of the dblog pages.
fn attached() -> Value {
    Value::Array(arr(&[("library", list(&["dblog/drupal.dblog"]))]))
}

/// A `username` render array for an account (`User::getAnonymousUser()`
/// for uid 0 or a deleted user).
pub(crate) fn username(ctx: &PageContext, uid: i64, name: Option<String>) -> Value {
    let (uid, name) = match name {
        Some(n) if uid > 0 => (uid, n),
        _ => (
            0,
            ctx.config
                .string("user.settings", &["anonymous"])
                .unwrap_or_else(|| "Anonymous".into()),
        ),
    };
    let user = rupal_module_node::view::UserInfo {
        uid,
        name,
        active: true,
    };
    Value::Array(arr(&[
        ("#theme", Value::str("username")),
        (
            "#account",
            rupal_module_node::view::account_object(
                &user,
                ctx.account.has_permission("access user profiles"),
            ),
        ),
    ]))
}

/// A path validator for absolute URLs only (`createLink()` gets valid
/// absolute URLs, never `internal:` paths).
struct NoPaths;

impl rupal_routing::PathValidator for NoPaths {
    fn url_if_valid_without_access_check(&self, _path: &str) -> Option<rupal_routing::Url> {
        None
    }
}

/// `DbLogController::createLink()`: a link for a valid absolute URL, else
/// the text.
fn create_link(uri: Option<&str>) -> Value {
    let Some(uri) = uri else {
        return Value::Null;
    };
    if rupal_component::url_helper::is_valid(uri, true) {
        let url = rupal_routing::Url::from_uri(
            uri,
            PhpArray::new(),
            &NoPaths,
            &rupal_routing::default_filter_protocols(),
        );
        if let Ok(url) = url {
            // A `Link` object in PHP: a table cell's content, not its
            // attributes.
            let link = Value::Array(arr(&[
                ("#type", Value::str("link")),
                ("#title", Value::str(uri)),
                ("#url", rupal_theme::values::url_value(&url)),
            ]));
            return Value::Array(arr(&[("data", link)]));
        }
    }
    Value::str(uri)
}

/// `DbLogController::eventDetails()` (`dblog.event`).
#[plugin(Controller, id = "Drupal\\dblog\\Controller\\DbLogController.eventDetails", definition = ControllerDefinition {
    callable: Cow::Borrowed("\\Drupal\\dblog\\Controller\\DbLogController::eventDetails"),
})]
#[derive(Debug)]
pub struct EventDetails;

impl CreatePlugin<Controller> for EventDetails {
    fn create(_args: CreateArgs<'_, Controller>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

impl HtmlController for EventDetails {
    fn main_content(&self, _ctx: &PageContext) -> Result<MainContent, PageError> {
        Err(PageError::NotImplemented(
            "dblog event details need the request".into(),
        ))
    }

    fn handle<'a>(
        &'a self,
        ctx: &'a PageContext,
        request: &'a Arc<ControllerRequest>,
    ) -> ControllerFuture<'a> {
        Box::pin(async move {
            let conn = &request.services.conn;
            let id = ctx.request.raw_parameter("event_id").unwrap_or_default();
            let mut args = Args::new();
            args.add(":wid", id.to_owned());
            let rows = conn
                .fetch_all(
                    "SELECT [w].*, [u].[uid] AS [uid], [ufd].[name] AS [rupal_name] FROM {watchdog} [w] LEFT OUTER JOIN {users} [u] ON [u].[uid] = [w].[uid] LEFT OUTER JOIN {users_field_data} [ufd] ON [ufd].[uid] = [u].[uid] AND [ufd].[default_langcode] = 1 WHERE [w].[wid] = :wid",
                    &args,
                )
                .await
                .map_err(db_err)?;
            let Some(row) = rows.into_iter().next() else {
                return Err(PageError::NotFound);
            };
            let message_raw = text(&row, "message").unwrap_or_default();
            let formatted = format_message(&message_raw, bytes(&row, "variables").as_deref());
            let uid = row.get_i64("uid").unwrap_or(0);
            let severity = usize::try_from(row.get_i64("severity").unwrap_or(0)).unwrap_or(0);
            let timestamp = row.get_i64("timestamp").unwrap_or(0);
            let header = |label: &str| {
                Value::Array(arr(&[
                    ("data", Value::str(label)),
                    ("header", Value::Bool(true)),
                ]))
            };
            let row_of = |label: &str, value: Value| {
                let mut r = PhpArray::new();
                r.push(header(label));
                r.push(value);
                Value::Array(r)
            };
            let markup = |s: &str| rupal_render::markup::markup_value(s);
            let mut rows_out = PhpArray::new();
            rows_out.push(row_of(
                "Type",
                Value::str(&text(&row, "type").unwrap_or_default()),
            ));
            rows_out.push(row_of(
                "Date",
                Value::str(&rupal_module_node::view::format_date(
                    &ctx.config,
                    timestamp,
                    "long",
                    "",
                    "",
                )),
            ));
            rows_out.push(row_of(
                "User",
                Value::Array(arr(&[(
                    "data",
                    username(ctx, uid, text(&row, "rupal_name")),
                )])),
            ));
            rows_out.push(row_of(
                "Location",
                create_link(text(&row, "location").as_deref()),
            ));
            rows_out.push(row_of(
                "Referrer",
                create_link(text(&row, "referer").as_deref()),
            ));
            rows_out.push(row_of(
                "Message",
                formatted
                    .as_ref()
                    .map_or(Value::Bool(false), |m| markup(&m.message)),
            ));
            rows_out.push(row_of(
                "Severity",
                Value::str(LEVELS.get(severity).copied().unwrap_or_default()),
            ));
            rows_out.push(row_of(
                "Hostname",
                Value::str(&text(&row, "hostname").unwrap_or_default()),
            ));
            rows_out.push(row_of(
                "Operations",
                Value::Array(arr(&[(
                    "data",
                    Value::Array(arr(&[(
                        "#markup",
                        Value::str(&text(&row, "link").unwrap_or_default()),
                    )])),
                )])),
            ));
            if let Some(bt) = formatted.as_ref().and_then(|m| m.backtrace.as_deref()) {
                rows_out.push(row_of("Backtrace", markup(bt)));
            }
            let mut table = rupal_form::admin_elements::table_element(
                PhpArray::new(),
                rows_out,
                Value::str(""),
                arr(&[("class", list(&["dblog-event"]))]),
                &ctx.theme,
            );
            table.insert("#attached", attached());
            let mut build = PhpArray::new();
            build.insert("dblog_table", Value::Array(table));
            Ok(ControllerResponse::Page(Box::new(MainContent {
                element: Element::from_php(&build)?,
                title: None,
                parameters: Vec::new(),
            })))
        })
    }
}

/// default_admin's `tablesort-indicator.html.twig` for a style.
fn tablesort_indicator(style: &str) -> String {
    let label = if style == "asc" {
        "Sort ascending"
    } else {
        "Sort descending"
    };
    format!(
        "<span class=\"tablesort tablesort--{style}\">\n      <span class=\"visually-hidden\">\n      {label}\n          </span>\n  </span>\n"
    )
}

/// `TableSort::getContextFromRequest()` for the two columns of the top
/// pages: `(order label, sort)`.
fn table_sort(query: &[(String, String)]) -> (&'static str, &'static str) {
    let get = |k: &str| query.iter().find(|(n, _)| n == k).map(|(_, v)| v.as_str());
    let order = match get("order") {
        Some("Message") => "Message",
        _ => "Count",
    };
    let sort = match get("sort") {
        Some("asc") => "asc",
        Some("desc") => "desc",
        // The header's `sort` key: Count desc, Message none (asc).
        _ if order == "Count" => "desc",
        _ => "asc",
    };
    (order, sort)
}

/// `TableSort::header()` + default_admin `preprocessTable()`: the header
/// cell of a sortable column.
fn sort_header(
    ctx: &PageContext,
    label: &str,
    order: &str,
    sort: &str,
) -> Result<Value, PageError> {
    // default_admin: its `tablesort-indicator.html.twig` markup (HTML
    // parity); another theme renders the `tablesort_indicator` theme hook in
    // the link title (`TableSort::header()`), e.g. Rupal's own template.
    let printed = ctx.theme == "default_admin";
    let mut attrs = PhpArray::new();
    let (next, image) = if label == order {
        attrs.insert(
            "aria-sort",
            Value::str(if sort == "asc" {
                "ascending"
            } else {
                "descending"
            }),
        );
        let next = if sort == "asc" { "desc" } else { "asc" };
        (next, Some(next))
    } else {
        ("asc", None)
    };
    let mut query: Vec<(String, String)> = ctx
        .request
        .query
        .iter()
        .filter(|(k, _)| k != "sort" && k != "order" && k != "q")
        .cloned()
        .collect();
    query.push(("sort".into(), next.into()));
    query.push(("order".into(), label.into()));
    let mut q = PhpArray::new();
    for (k, v) in &query {
        q.insert(k.as_str(), Value::str(v));
    }
    let mut options = PhpArray::new();
    options.insert(
        "attributes",
        Value::Array(arr(&[
            ("title", Value::str(&format!("sort by {label}"))),
            ("rel", Value::str("nofollow")),
        ])),
    );
    options.insert("query", Value::Array(q));
    // `<current>`: the route of the request with its raw parameters.
    let mut params = PhpArray::new();
    for (k, v) in &ctx.request.raw_parameters {
        params.insert(k.as_str(), Value::str(v));
    }
    let url = rupal_routing::Url::from_route(&ctx.request.route, params, options);
    let title = match image {
        Some(style) if !printed => Value::Array(arr(&[
            (
                "label",
                Value::Array(arr(&[(
                    "#markup",
                    Value::str(&rupal_component::html::escape(label)),
                )])),
            ),
            (
                "indicator",
                Value::Array(arr(&[
                    ("#theme", Value::str("tablesort_indicator")),
                    ("#style", Value::str(style)),
                ])),
            ),
        ])),
        image => rupal_render::markup::markup_value(&format!(
            "{}{}",
            rupal_component::html::escape(label),
            image.map(tablesort_indicator).unwrap_or_default()
        )),
    };
    let link = Value::Array(arr(&[
        ("#type", Value::str("link")),
        ("#title", title),
        ("#url", rupal_theme::values::url_value(&url)),
    ]));
    let mut classes = Vec::new();
    if label == order {
        classes.push("is-active");
    }
    classes.push("sortable-heading");
    attrs.insert("class", list(&classes));
    attrs.insert("data", link);
    Ok(Value::Array(attrs))
}

/// `DbLogController::topLogMessages()` (`dblog.page_not_found`,
/// `dblog.access_denied`, `dblog.search`).
#[plugin(Controller, id = "Drupal\\dblog\\Controller\\DbLogController.topLogMessages", definition = ControllerDefinition {
    callable: Cow::Borrowed("\\Drupal\\dblog\\Controller\\DbLogController::topLogMessages"),
})]
#[derive(Debug)]
pub struct TopLogMessages;

impl CreatePlugin<Controller> for TopLogMessages {
    fn create(_args: CreateArgs<'_, Controller>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

impl HtmlController for TopLogMessages {
    fn main_content(&self, _ctx: &PageContext) -> Result<MainContent, PageError> {
        Err(PageError::NotImplemented(
            "dblog top messages need the request".into(),
        ))
    }

    fn handle<'a>(
        &'a self,
        ctx: &'a PageContext,
        request: &'a Arc<ControllerRequest>,
    ) -> ControllerFuture<'a> {
        Box::pin(async move {
            let kind = ctx
                .request
                .route_defaults
                .iter()
                .find(|(k, _)| k == "type")
                .map(|(_, v)| v.clone())
                .ok_or_else(|| PageError::Setup("top messages without type".into()))?;
            let conn = &request.services.conn;
            let (order, sort) = table_sort(&ctx.request.query);
            let mut args = Args::new();
            args.add(":type", kind.clone());
            // PagerSelectExtender: the count query first.
            let total = conn
                .fetch_field(
                    "SELECT COUNT(DISTINCT([message])) AS [expression] FROM {watchdog} [watchdog] WHERE [type] = :type",
                    &args,
                )
                .await
                .map_err(db_err)?
                .and_then(|v| v.as_i64())
                .unwrap_or(0);
            let pager = ctx
                .pager
                .create_pager(u64::try_from(total).unwrap_or(0), 30, 0);
            let order_by = if order == "Count" { "count" } else { "message" };
            let sql = format!(
                "SELECT [w].[message] AS [message], [w].[variables] AS [variables], COUNT([wid]) AS [count] FROM {{watchdog}} [w] WHERE [w].[type] = :type GROUP BY [message], [variables] ORDER BY [{order_by}] {} LIMIT 30 OFFSET {}",
                sort.to_ascii_uppercase(),
                pager.current_page * 30
            );
            let rows = conn.fetch_all(&sql, &args).await.map_err(db_err)?;
            let mut out_rows = PhpArray::new();
            for row in &rows {
                let message = text(row, "message").unwrap_or_default();
                if let Some(m) = format_message(&message, bytes(row, "variables").as_deref())
                    && !m.message.is_empty()
                {
                    let mut r = PhpArray::new();
                    r.push(Value::Int(row.get_i64("count").unwrap_or(0)));
                    r.push(rupal_render::markup::markup_value(&m.message));
                    out_rows.push(Value::Array(r));
                }
            }
            let mut header = PhpArray::new();
            header.push(sort_header(ctx, "Count", order, sort)?);
            header.push(sort_header(ctx, "Message", order, sort)?);
            let mut table = rupal_form::admin_elements::table_element(
                header,
                out_rows,
                Value::str("No log messages available."),
                PhpArray::new(),
                &ctx.theme,
            );
            // The tablesort indicator of the active column attaches
            // `core/drupal.tablesort` (ThemePreprocess::preprocessTablesortIndicator()).
            table.insert(
                "#attached",
                Value::Array(arr(&[(
                    "library",
                    list(&[
                        "dblog/drupal.dblog",
                        rupal_template::library_map::core::DRUPAL_TABLESORT,
                    ]),
                )])),
            );
            let mut build = PhpArray::new();
            build.insert("dblog_top_table", Value::Array(table));
            build.insert(
                "dblog_top_pager",
                Value::Array(arr(&[("#type", Value::str("pager"))])),
            );
            Ok(ControllerResponse::Page(Box::new(MainContent {
                element: Element::from_php(&build)?,
                title: None,
                parameters: Vec::new(),
            })))
        })
    }
}
