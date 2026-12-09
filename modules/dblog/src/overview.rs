//! `DbLogController::overview()` (`dblog.overview`, `/admin/reports/dblog`)
//! with `DblogFilterForm` and `DbLogFilters`: the log of a site without the
//! views module (the `minimal` profile; views' `watchdog` view takes the
//! route over when it is enabled).
//!
//! - The filter form: the message types of the log (`SELECT DISTINCT type`)
//!   and the severities as two multiple selects in an open details element;
//!   "Filter" stores the selection in the session (`dblog_overview_filter`),
//!   "Reset" (only with a stored filter) removes it; with nothing selected
//!   the form says "You must select something to filter by.".
//! - The table: 50 rows a page, the type, date (wid, the default, descending)
//!   and user columns sortable (`TableSortExtender`), the message truncated
//!   to 56 characters as a link to the event page (title: 256 characters),
//!   the row classes `dblog-<type>` and the severity class.

use std::borrow::Cow;
use std::sync::Arc;

use async_trait::async_trait;
use rupal_database::Args;
use rupal_form::php::t;
use rupal_form::{FormContext, FormInterface, FormState};
use rupal_page::controller::{
    Controller, ControllerDefinition, ControllerFuture, ControllerRequest, ControllerResponse,
    HtmlController,
};
use rupal_page::tablesort;
use rupal_page::{MainContent, PageContext, PageError, RequestServices};
use rupal_php_compat::{PhpArray, Value};
use rupal_plugin::{CreateArgs, CreatePlugin, PluginError, plugin};
use rupal_render::Element;

use crate::controller::{arr, bytes, db_err, list, text, username};
use crate::{LEVEL_CLASSES, LEVELS, format_message};

/// The session key of the stored filter.
pub const SESSION_KEY: &str = "dblog_overview_filter";
/// `PagerSelectExtender::limit(50)`.
pub const LIMIT: u64 = 50;

/// The stored filter: the selected values of `type` and `severity`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Filter {
    /// Selected message types.
    pub types: Vec<String>,
    /// Selected severities (`0`..`7` as text).
    pub severities: Vec<String>,
}

impl Filter {
    /// The filter of the session (`$session->get('dblog_overview_filter', [])`).
    pub fn from_session(session: &rupal_session::Session) -> Self {
        let Some(serde_json::Value::Object(map)) = session.get(SESSION_KEY) else {
            return Self::default();
        };
        let values = |k: &str| -> Vec<String> {
            match map.get(k) {
                Some(serde_json::Value::Array(a)) => a
                    .iter()
                    .map(|v| match v {
                        serde_json::Value::String(s) => s.clone(),
                        other => other.to_string(),
                    })
                    .collect(),
                _ => Vec::new(),
            }
        };
        Self {
            types: values("type"),
            severities: values("severity"),
        }
    }

    /// `!empty($session_filters)`.
    pub fn is_empty(&self) -> bool {
        self.types.is_empty() && self.severities.is_empty()
    }
}

/// `DbLogFilters::getMessageTypes()`.
///
/// # Errors
///
/// A database error.
pub async fn message_types(conn: &rupal_database::Connection) -> Result<Vec<String>, PageError> {
    let rows = conn
        .fetch_all(
            "SELECT DISTINCT([type]) AS [type] FROM {watchdog} ORDER BY [type]",
            &Args::new(),
        )
        .await
        .map_err(db_err)?;
    Ok(rows.iter().filter_map(|r| text(r, "type")).collect())
}

/// `DblogFilterForm`.
#[derive(Clone)]
pub struct DblogFilterForm {
    /// The request services (the session).
    pub services: RequestServices,
    /// `DbLogFilters::getMessageTypes()`.
    pub types: Vec<String>,
}

impl std::fmt::Debug for DblogFilterForm {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("DblogFilterForm")
    }
}

/// The selected values of a multiple select (`$form_state->getValue()`).
fn selected(state: &FormState, key: &str) -> Vec<String> {
    match state.get_value(key) {
        Some(Value::Array(a)) => a.iter().map(|(_, v)| rupal_form::php::to_str(v)).collect(),
        Some(Value::Null) | None => Vec::new(),
        Some(v) => vec![rupal_form::php::to_str(v)],
    }
}

#[async_trait]
impl FormInterface for DblogFilterForm {
    fn form_id(&self) -> String {
        "dblog_filter_form".into()
    }

    async fn build_form(
        &self,
        mut form: PhpArray,
        _state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<PhpArray> {
        let session = Filter::from_session(&self.services.session);
        let mut filters = arr(&[
            ("#type", Value::str("details")),
            ("#title", t("Filter log messages", &[])),
            ("#open", Value::Bool(true)),
        ]);
        let select = |title: Value, options: PhpArray, default: &[String]| {
            let mut s = arr(&[
                ("#title", title),
                ("#type", Value::str("select")),
                ("#multiple", Value::Bool(true)),
                ("#size", Value::Int(8)),
                ("#options", Value::Array(options)),
            ]);
            if !default.is_empty() {
                let mut d = PhpArray::new();
                for v in default {
                    d.push(Value::str(v));
                }
                s.insert("#default_value", Value::Array(d));
            }
            Value::Array(s)
        };
        let mut status = PhpArray::new();
        if !self.types.is_empty() {
            let mut options = PhpArray::new();
            for kind in &self.types {
                options.insert(kind.as_str(), t(kind, &[]));
            }
            status.insert("type", select(t("Type", &[]), options, &session.types));
        }
        let mut levels = PhpArray::new();
        for (i, level) in LEVELS.iter().enumerate() {
            levels.insert(i64::try_from(i).unwrap_or(0), t(level, &[]));
        }
        status.insert(
            "severity",
            select(t("Severity", &[]), levels, &session.severities),
        );
        filters.insert("status", Value::Array(status));
        let mut actions = arr(&[
            ("#type", Value::str("actions")),
            (
                "#attributes",
                Value::Array(arr(&[("class", list(&["container-inline"]))])),
            ),
            (
                "submit",
                Value::Array(arr(&[
                    ("#type", Value::str("submit")),
                    ("#value", t("Filter", &[])),
                ])),
            ),
        ]);
        if !session.is_empty() {
            actions.insert(
                "reset",
                Value::Array(arr(&[
                    ("#type", Value::str("submit")),
                    ("#value", t("Reset", &[])),
                    ("#limit_validation_errors", Value::Array(PhpArray::new())),
                    ("#submit", list(&["::resetForm"])),
                ])),
            );
        }
        filters.insert("actions", Value::Array(actions));
        form.insert("filters", Value::Array(filters));
        Ok(form)
    }

    async fn validate_form(
        &self,
        _form: &mut PhpArray,
        state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        if state.is_value_empty("type") && state.is_value_empty("severity") {
            state.set_error_by_name("type", t("You must select something to filter by.", &[]))?;
        }
        Ok(())
    }

    async fn submit_form(
        &self,
        _form: &mut PhpArray,
        state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        let mut stored = match self.services.session.get(SESSION_KEY) {
            Some(serde_json::Value::Object(m)) => m,
            _ => serde_json::Map::new(),
        };
        // `hasValue()`: the type select exists only with log messages.
        let mut keys = vec!["severity"];
        if !self.types.is_empty() {
            keys.insert(0, "type");
        }
        for key in keys {
            let values = selected(state, key);
            stored.insert(
                key.to_owned(),
                serde_json::Value::Array(
                    values.into_iter().map(serde_json::Value::String).collect(),
                ),
            );
        }
        self.services
            .session
            .set(SESSION_KEY, serde_json::Value::Object(stored));
        Ok(())
    }

    async fn call_method(
        &self,
        method: &str,
        form: &mut PhpArray,
        state: &mut FormState,
        ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        match method {
            "resetForm" => {
                self.services.session.remove(SESSION_KEY);
                Ok(())
            }
            "submitForm" => self.submit_form(form, state, ctx).await,
            "validateForm" => self.validate_form(form, state, ctx).await,
            other => Err(rupal_form::FormError::UnknownCallback(format!("::{other}"))),
        }
    }
}

/// `addFilterToQuery()`: the `WHERE` of the stored filter (only values that
/// are options of the filter), with its arguments.
fn filter_condition(filter: &Filter, types: &[String], args: &mut Args) -> String {
    let mut and = Vec::new();
    let mut n = 0;
    let mut or_group = |field: &str, values: Vec<Value>, args: &mut Args| -> Option<String> {
        let mut or = Vec::new();
        for v in values {
            let name = format!(":db_condition_placeholder_{n}");
            n += 1;
            or.push(format!("{field} = {name}"));
            match v {
                Value::Int(i) => args.add(&name, i),
                other => args.add(&name, rupal_form::php::to_str(&other)),
            }
        }
        (!or.is_empty()).then(|| format!("({})", or.join(" OR ")))
    };
    let type_values: Vec<Value> = filter
        .types
        .iter()
        .filter(|t| types.contains(t))
        .map(|t| Value::str(t))
        .collect();
    if let Some(g) = or_group("[w].[type]", type_values, args) {
        and.push(g);
    }
    // `(int) $value` of a severity.
    let severity_values: Vec<Value> = filter
        .severities
        .iter()
        .filter_map(|s| s.trim().parse::<i64>().ok())
        .filter(|s| (0..8).contains(s))
        .map(Value::Int)
        .collect();
    if let Some(g) = or_group("[w].[severity]", severity_values, args) {
        and.push(g);
    }
    if and.is_empty() {
        String::new()
    } else {
        format!(" WHERE {}", and.join(" AND "))
    }
}

/// The overview table header (`DbLogController::overview()`).
fn build_header() -> PhpArray {
    let mut h = PhpArray::new();
    h.push(Value::str(""));
    h.push(Value::Array(arr(&[
        ("data", t("Type", &[])),
        ("field", Value::str("w.type")),
        ("class", list(&["priority-medium"])),
    ])));
    h.push(Value::Array(arr(&[
        ("data", t("Date", &[])),
        ("field", Value::str("w.wid")),
        ("sort", Value::str("desc")),
        ("class", list(&["priority-low"])),
    ])));
    h.push(t("Message", &[]));
    h.push(Value::Array(arr(&[
        ("data", t("User", &[])),
        ("field", Value::str("ufd.name")),
        ("class", list(&["priority-medium"])),
    ])));
    h.push(Value::Array(arr(&[
        ("data", t("Operations", &[])),
        ("class", list(&["priority-low"])),
    ])));
    h
}

/// `[w].[type]` from `w.type` (the header's `field`; only the three known
/// columns are accepted).
fn order_column(sql: &str) -> &'static str {
    match sql {
        "w.type" => "[w].[type]",
        "ufd.name" => "[ufd].[name]",
        _ => "[w].[wid]",
    }
}

/// The overview page.
async fn overview(
    ctx: &PageContext,
    request: &ControllerRequest,
) -> Result<ControllerResponse, PageError> {
    let conn = &request.services.conn;
    let types = message_types(conn).await?;
    let form = DblogFilterForm {
        services: request.services.clone(),
        types: types.clone(),
    };
    let filter_form = match rupal_page::form::get_form(&form, ctx, request).await? {
        Ok(f) => f,
        Err(response) => return Ok(response),
    };
    let filter = Filter::from_session(&request.services.session);
    let header = build_header();
    let ts = tablesort::context(&header, &ctx.request.query);
    let mut args = Args::new();
    let condition = filter_condition(&filter, &types, &mut args);
    let join = "LEFT OUTER JOIN {users_field_data} [ufd] ON [w].[uid] = [ufd].[uid]";
    let total = conn
        .fetch_field(
            &format!("SELECT COUNT(*) AS [expression] FROM {{watchdog}} [w] {join}{condition}"),
            &args,
        )
        .await
        .map_err(db_err)?
        .and_then(|v| v.as_i64())
        .unwrap_or(0);
    let pager = ctx
        .pager
        .create_pager(u64::try_from(total).unwrap_or(0), LIMIT, 0);
    let sql = format!(
        "SELECT [w].[wid] AS [wid], [w].[uid] AS [uid], [w].[severity] AS [severity], [w].[type] AS [type], [w].[timestamp] AS [timestamp], [w].[message] AS [message], [w].[variables] AS [variables], [w].[link] AS [link], [ufd].[name] AS [rupal_name] FROM {{watchdog}} [w] {join}{condition} ORDER BY {} {} LIMIT {LIMIT} OFFSET {}",
        order_column(&ts.sql),
        ts.direction(),
        pager.current_page * LIMIT
    );
    let rows = conn.fetch_all(&sql, &args).await.map_err(db_err)?;
    let mut out_rows = PhpArray::new();
    for row in &rows {
        let wid = row.get_i64("wid").unwrap_or(0);
        let raw = text(row, "message").unwrap_or_default();
        let message = match format_message(&raw, bytes(row, "variables").as_deref()) {
            Some(m) if !m.message.is_empty() => {
                let plain =
                    rupal_component::html::decode_entities(&rupal_token::strip_tags(&m.message));
                let title = rupal_component::unicode::truncate(&plain, 256, true, true, 1);
                let log_text = rupal_component::unicode::truncate(&title, 56, true, true, 1);
                let mut p = PhpArray::new();
                p.insert("event_id", Value::Int(wid));
                let url = rupal_routing::Url::from_route(
                    "dblog.event",
                    p,
                    arr(&[(
                        "attributes",
                        Value::Array(arr(&[("title", Value::str(&title))])),
                    )]),
                );
                Value::Array(arr(&[(
                    "data",
                    Value::Array(arr(&[
                        ("#type", Value::str("link")),
                        ("#title", Value::str(&log_text)),
                        ("#url", rupal_theme::values::url_value(&url)),
                    ])),
                )]))
            }
            // formatMessage() FALSE (no variables column) or empty.
            Some(_) => Value::str(""),
            None => Value::Bool(false),
        };
        let kind = text(row, "type").unwrap_or_default();
        let severity = usize::try_from(row.get_i64("severity").unwrap_or(0)).unwrap_or(0);
        let uid = row.get_i64("uid").unwrap_or(0);
        let mut cells = PhpArray::new();
        cells.push(Value::Array(arr(&[("class", list(&["icon"]))])));
        cells.push(t(&kind, &[]));
        cells.push(Value::str(&rupal_module_node::view::format_date(
            &ctx.config,
            row.get_i64("timestamp").unwrap_or(0),
            "short",
            "",
            "",
        )));
        cells.push(message);
        cells.push(Value::Array(arr(&[(
            "data",
            username(ctx, uid, text(row, "rupal_name")),
        )])));
        cells.push(Value::Array(arr(&[(
            "data",
            Value::Array(arr(&[(
                "#markup",
                Value::str(&text(row, "link").unwrap_or_default()),
            )])),
        )])));
        let type_class = rupal_component::html::get_class(&format!("dblog-{kind}"));
        let mut classes = vec![type_class.as_str()];
        if let Some(c) = LEVEL_CLASSES.get(severity) {
            classes.push(c);
        }
        out_rows.push(Value::Array(arr(&[
            ("data", Value::Array(cells)),
            ("class", list(&classes)),
        ])));
    }
    let mut table = rupal_form::admin_elements::table_element(
        tablesort::header(ctx, &header, &ts),
        out_rows,
        t("No log messages available.", &[]),
        arr(&[
            ("id", Value::str("admin-dblog")),
            ("class", list(&["admin-dblog"])),
        ]),
        &ctx.theme,
    );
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
    build.insert("dblog_filter_form", Value::Array(filter_form));
    build.insert("dblog_table", Value::Array(table));
    build.insert(
        "dblog_pager",
        Value::Array(arr(&[("#type", Value::str("pager"))])),
    );
    // The rows depend on the session's filter.
    build.insert("#cache", Value::Array(arr(&[("max-age", Value::Int(0))])));
    Ok(ControllerResponse::Page(Box::new(MainContent {
        element: Element::from_php(&build)?,
        title: None,
        parameters: Vec::new(),
    })))
}

/// `DbLogController::overview()` (`dblog.overview` without views).
#[plugin(Controller, id = "Drupal\\dblog\\Controller\\DbLogController.overview", definition = ControllerDefinition {
    callable: Cow::Borrowed("\\Drupal\\dblog\\Controller\\DbLogController::overview"),
})]
#[derive(Debug)]
pub struct Overview;

impl CreatePlugin<Controller> for Overview {
    fn create(_args: CreateArgs<'_, Controller>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

impl HtmlController for Overview {
    fn main_content(&self, _ctx: &PageContext) -> Result<MainContent, PageError> {
        Err(PageError::NotImplemented(
            "the dblog overview needs the request".into(),
        ))
    }

    fn handle<'a>(
        &'a self,
        ctx: &'a PageContext,
        request: &'a Arc<ControllerRequest>,
    ) -> ControllerFuture<'a> {
        Box::pin(async move { overview(ctx, request).await })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filter_uses_only_known_options() {
        let filter = Filter {
            types: vec!["user".into(), "nope".into()],
            severities: vec!["3".into(), "9".into(), "x".into()],
        };
        let mut args = Args::new();
        let w = filter_condition(&filter, &["system".into(), "user".into()], &mut args);
        assert_eq!(
            w,
            " WHERE ([w].[type] = :db_condition_placeholder_0) AND ([w].[severity] = :db_condition_placeholder_1)"
        );
        let mut args = Args::new();
        assert_eq!(filter_condition(&Filter::default(), &[], &mut args), "");
    }

    #[test]
    fn date_column_sorts_descending_by_default() {
        let ts = tablesort::context(&build_header(), &[]);
        assert_eq!(
            (ts.name.as_str(), order_column(&ts.sql), ts.sort),
            ("Date", "[w].[wid]", "desc")
        );
        let q = vec![("order".to_owned(), "User".to_owned())];
        let ts = tablesort::context(&build_header(), &q);
        assert_eq!((order_column(&ts.sql), ts.sort), ("[ufd].[name]", "asc"));
    }
}
