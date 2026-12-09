//! The rows of views on the `watchdog` base table (the `watchdog` view of
//! dblog, `/admin/reports/dblog`): the dblog field
//! plugins (`dblog_message`, `dblog_operations`) and the generic `custom`,
//! `standard`, `machine_name` and `date` fields with the `alter` options the
//! view uses (rewrite, strip tags, trim, link), and the table's row classes.

use std::collections::HashMap;

use rupal_page::PageContext;
use rupal_php_compat::{PhpArray, Value};

use crate::ViewExecutable;
use crate::handlers::FieldPlugin;
use crate::render::{NodeRow, field_theme};

/// `RfcLogLevel::getLevels()` by severity (the `severity` filter options).
pub const LEVELS: [&str; 8] = [
    "Emergency",
    "Alert",
    "Critical",
    "Error",
    "Warning",
    "Notice",
    "Info",
    "Debug",
];

/// `DbLogController::getLogLevelClassMap()` by severity (the options of the
/// `severity` machine name field).
pub const LEVEL_CLASSES: [&str; 8] = [
    "dblog-emergency",
    "dblog-alert",
    "dblog-critical",
    "dblog-error",
    "dblog-warning",
    "dblog-notice",
    "dblog-info",
    "dblog-debug",
];

/// One `watchdog` row with the name of its user.
#[derive(Debug, Clone, Default)]
pub struct WatchdogRow {
    /// `wid`.
    pub wid: i64,
    /// `uid`.
    pub uid: i64,
    /// `type`.
    pub kind: String,
    /// `message`.
    pub message: String,
    /// `variables` (serialized; `None` for SQL NULL).
    pub variables: Option<Vec<u8>>,
    /// `severity`.
    pub severity: i64,
    /// `link`.
    pub link: String,
    /// `timestamp`.
    pub timestamp: i64,
    /// The user's name (`None`: no such user).
    pub name: Option<String>,
}

fn arr(pairs: &[(&str, Value)]) -> PhpArray {
    let mut a = PhpArray::new();
    for (k, v) in pairs {
        a.insert(*k, v.clone());
    }
    a
}

fn text(v: &rupal_database::Value) -> String {
    match v {
        rupal_database::Value::Bytes(b) => String::from_utf8_lossy(b).into_owned(),
        other => other.to_php_string().unwrap_or_default(),
    }
}

/// Loads the rows of the result (`wid` → row).
///
/// # Errors
///
/// A database error.
pub async fn load_rows(
    conn: &rupal_database::Connection,
    ids: &[i64],
) -> Result<HashMap<i64, WatchdogRow>, rupal_database::Error> {
    let mut out = HashMap::new();
    if ids.is_empty() {
        return Ok(out);
    }
    let mut q = conn.select("watchdog", Some("w"));
    q.fields(
        "w",
        &[
            "wid",
            "uid",
            "type",
            "message",
            "variables",
            "severity",
            "link",
            "timestamp",
        ],
    );
    q.left_join(
        "users_field_data",
        Some("u"),
        "[u].[uid] = [w].[uid] AND [u].[default_langcode] = 1",
        rupal_database::Args::new(),
    );
    q.add_field("u", "name", Some("user_name"));
    q.condition(
        "w.wid",
        rupal_database::CondValue::list(ids.iter().copied()),
        "IN",
    );
    for row in conn.execute_select(&q).await? {
        let get = |c: &str| {
            row.columns()
                .iter()
                .find(|(k, _)| k == c)
                .map(|(_, v)| v.clone())
                .unwrap_or(rupal_database::Value::Null)
        };
        let int = |c: &str| get(c).as_i64().unwrap_or(0);
        let variables = match get("variables") {
            rupal_database::Value::Null => None,
            rupal_database::Value::Bytes(b) => Some(b),
            other => Some(text(&other).into_bytes()),
        };
        let name = match get("user_name") {
            rupal_database::Value::Null => None,
            other => Some(text(&other)),
        };
        let wid = int("wid");
        out.insert(
            wid,
            WatchdogRow {
                wid,
                uid: int("uid"),
                kind: text(&get("type")),
                message: text(&get("message")),
                variables,
                severity: int("severity"),
                link: text(&get("link")),
                timestamp: int("timestamp"),
                name,
            },
        );
    }
    Ok(out)
}

/// `DblogMessage::render()`: `new FormattableMarkup($message, (array)
/// $variables)` (keys without `@`, `%` or `:` are dropped).
fn dblog_message(row: &WatchdogRow) -> String {
    let vars = row
        .variables
        .as_deref()
        .and_then(|v| rupal_php_compat::unserialize(v).ok());
    let pairs: Vec<(String, Value)> = match vars {
        Some(Value::Array(a)) => a
            .iter()
            .filter_map(|(k, v)| {
                let k = String::from_utf8_lossy(&k.to_php_string()).into_owned();
                matches!(k.chars().next(), Some('@' | '%' | ':')).then(|| (k, v.clone()))
            })
            .collect(),
        _ => Vec::new(),
    };
    let refs: Vec<(&str, Value)> = pairs.iter().map(|(k, v)| (k.as_str(), v.clone())).collect();
    rupal_form::php::format(&row.message, &refs)
}

/// PHP `strip_tags()` without allowed tags: removes `<...>` runs.
fn strip_tags(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut in_tag = false;
    for c in s.chars() {
        match c {
            '<' => in_tag = true,
            '>' if in_tag => in_tag = false,
            _ if !in_tag => out.push(c),
            _ => {}
        }
    }
    out
}

/// `FieldPluginBase::trimText()` (`word_boundary`, `ellipsis`, `html`).
fn trim_text(
    value: &str,
    max_length: usize,
    word_boundary: bool,
    ellipsis: bool,
    html: bool,
) -> String {
    let mut value = value.to_owned();
    if value.chars().count() > max_length {
        value = value.chars().take(max_length).collect();
        if word_boundary {
            // `(.*)(?=[PREG_CLASS_WORD_BOUNDARY]).+`: the text before the
            // last word boundary character ('' without one).
            let chars: Vec<char> = value.chars().collect();
            value = match chars
                .iter()
                .rposition(|c| rupal_component::unicode::is_word_boundary(*c))
            {
                Some(i) => chars[..i].iter().collect(),
                None => String::new(),
            };
        }
        // Scraps of HTML tags or entities at the end.
        if let Some(pos) = value.rfind(['<', '&']) {
            let tail = &value[pos..];
            let open = tail.starts_with('<') && !tail.contains('>');
            let entity = tail.starts_with('&') && !tail.contains(';');
            if open || entity {
                value.truncate(pos);
            }
        }
        value = value.trim_end().to_owned();
        if ellipsis {
            value.push('…');
        }
    }
    if html {
        value = rupal_component::html::normalize(&value);
    }
    value
}

/// The output of one field for a row, and its token value (`last_render`).
fn field_output(
    ctx: &PageContext,
    plugin: FieldPlugin,
    options: &PhpArray,
    field: &str,
    row: &WatchdogRow,
) -> (PhpArray, String) {
    let markup = |s: &str| arr(&[("#markup", Value::str(s))]);
    match (plugin, field) {
        (FieldPlugin::Custom, _) => {
            // Custom::render() + renderText(): the rewrite text.
            let alter = match options.get("alter") {
                Some(Value::Array(a)) => a.clone(),
                _ => PhpArray::new(),
            };
            let t = rupal_form::php::to_str(alter.get("text").unwrap_or(&Value::Null));
            (markup(&t), t)
        }
        (FieldPlugin::MachineName, "severity") => {
            let v = usize::try_from(row.severity)
                .ok()
                .and_then(|i| LEVEL_CLASSES.get(i))
                .copied()
                .unwrap_or_default();
            (markup(v), v.to_owned())
        }
        (FieldPlugin::Date, _) => {
            let kind = rupal_form::php::to_str(options.get("date_format").unwrap_or(&Value::Null));
            let d = rupal_module_node::view::format_date(
                &ctx.config,
                row.timestamp,
                if kind.is_empty() { "small" } else { &kind },
                &rupal_form::php::to_str(options.get("custom_date_format").unwrap_or(&Value::Null)),
                &rupal_form::php::to_str(options.get("timezone").unwrap_or(&Value::Null)),
            );
            (markup(&d), d)
        }
        (FieldPlugin::DblogMessage, _) => {
            let raw = dblog_message(row);
            (message_output(options, row, &raw), raw)
        }
        (FieldPlugin::DblogOperations, _) => {
            let v = rupal_component::xss::filter_admin(
                &row.link,
                &rupal_routing::default_filter_protocols(),
            );
            (markup(&v), v)
        }
        (FieldPlugin::EntityField, "name") => {
            let (uid, name) = match &row.name {
                Some(n) if row.uid > 0 => (row.uid, n.clone()),
                _ => (
                    0,
                    ctx.config
                        .string("user.settings", &["anonymous"])
                        .unwrap_or_else(|| "Anonymous".into()),
                ),
            };
            let user = rupal_module_node::view::UserInfo {
                uid,
                name: name.clone(),
                active: true,
            };
            (
                arr(&[
                    ("#theme", Value::str("username")),
                    (
                        "#account",
                        rupal_module_node::view::account_object(
                            &user,
                            ctx.account.has_permission("access user profiles"),
                        ),
                    ),
                ]),
                name,
            )
        }
        // `standard`: the column, escaped (`sanitizeValue()`).
        (_, "wid") => {
            let v = row.wid.to_string();
            (markup(&v), v)
        }
        (_, "type") => {
            let v = rupal_component::html::escape(&row.kind);
            (markup(&v), v)
        }
        (_, "uid") => {
            let v = row.uid.to_string();
            (markup(&v), v)
        }
        _ => (PhpArray::new(), String::new()),
    }
}

/// `renderText()` of the message field with the view's `alter` options:
/// strip tags, trim, then a link to the event page whose `title` is the
/// untrimmed message when it differs from the text.
fn message_output(options: &PhpArray, row: &WatchdogRow, raw: &str) -> PhpArray {
    let alter = match options.get("alter") {
        Some(Value::Array(a)) => a.clone(),
        _ => PhpArray::new(),
    };
    let on = |k: &str| rupal_form::php::truthy(&alter, k);
    let mut value = raw.to_owned();
    if on("strip_tags") {
        value = strip_tags(&value);
    }
    let max = usize::try_from(rupal_typed_data::php::to_int(
        alter.get("max_length").unwrap_or(&Value::Null),
    ))
    .unwrap_or(0);
    if on("trim") && max > 0 {
        value = trim_text(&value, max, on("word_boundary"), on("ellipsis"), on("html"));
    }
    if !on("make_link") {
        return arr(&[("#markup", Value::str(&value))]);
    }
    // renderAsLink(): the path `admin/reports/dblog/event/{{ wid }}` is the
    // routed `dblog.event`; `alt` is `{{ message }}` (the untrimmed
    // render, Xss::filterAdmin()).
    let alt = rupal_component::xss::filter_admin(raw, &rupal_routing::default_filter_protocols());
    let mut options = PhpArray::new();
    if !alt.is_empty() && alt != value {
        // LinkGenerator::generate() strips the tags of the title.
        let title = strip_tags(&rupal_component::html::decode_entities(&alt));
        options.insert(
            "attributes",
            Value::Array(arr(&[("title", Value::str(&title))])),
        );
    }
    let mut params = PhpArray::new();
    params.insert("event_id", Value::Int(row.wid));
    let url = rupal_routing::Url::from_route("dblog.event", params, options);
    arr(&[
        ("#type", Value::str("link")),
        ("#title", rupal_render::markup::markup_value(&value)),
        ("#url", rupal_theme::values::url_value(&url)),
    ])
}

/// The rows with their field outputs, and the table's row class
/// (`getRowClass()`: the `row_class` option with the rendered field values
/// as tokens, each class through `Html::cleanCssIdentifier()`).
pub fn row_outputs(
    ctx: &PageContext,
    view: &ViewExecutable,
    rows: &[WatchdogRow],
) -> Vec<(NodeRow, Vec<(String, PhpArray)>)> {
    let row_class =
        rupal_form::php::to_str(view.style_options.get("row_class").unwrap_or(&Value::Null));
    rows.iter()
        .map(|row| {
            let mut tokens: Vec<(String, String)> = Vec::new();
            let outputs = view
                .fields
                .iter()
                .map(|f| {
                    let (o, token) =
                        field_output(ctx, f.plugin, &f.item.options, &f.item.field, row);
                    tokens.push((format!("{{{{ {} }}}}", f.item.id), token));
                    (f.item.id.clone(), field_theme(view, &f.item.id, o, None))
                })
                .collect();
            let mut class = row_class.clone();
            for (k, v) in &tokens {
                class = class.replace(k.as_str(), v);
            }
            let class = strip_tags(&class)
                .split(' ')
                .map(|c| {
                    rupal_component::html::clean_css_identifier(
                        c,
                        rupal_component::html::DEFAULT_CSS_IDENTIFIER_FILTER,
                    )
                })
                .collect::<Vec<_>>()
                .join(" ");
            let stand_in = NodeRow {
                nid: row.wid,
                row_class: class,
                ..NodeRow::default()
            };
            (stand_in, outputs)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trim_text_cuts_at_a_word_boundary() {
        assert_eq!(
            trim_text(
                "GuzzleHttp\\Exception\\ConnectException: cURL error 60: SSL certificate problem",
                56,
                true,
                true,
                false
            ),
            "GuzzleHttp\\Exception\\ConnectException: cURL error 60:…"
        );
        assert_eq!(trim_text("short", 56, true, true, false), "short");
        assert_eq!(
            trim_text(
                "Path: /. Drupal\\Core\\Http\\Exception\\CacheableAccessDeniedHttpException: x",
                56,
                true,
                true,
                false
            ),
            "Path: /. Drupal\\Core\\Http\\Exception…"
        );
    }
}
