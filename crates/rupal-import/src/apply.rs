//! [`apply`]: the safe import steps. Each step is
//! idempotent: a second run changes nothing but the emptied runtime tables.

use crate::report::{Report, StepReport};
use crate::rules::{Action, key_rule};
use crate::values::{Format, check_value};
use crate::{ImportError, Result};
use rupal_database::{Args, Connection, Value as DbValue};

fn bytes_of(v: Option<&DbValue>) -> Vec<u8> {
    match v {
        Some(DbValue::Bytes(b)) => b.clone(),
        Some(DbValue::Str(s)) => s.as_bytes().to_vec(),
        _ => Vec::new(),
    }
}

/// Empties the tables whose action is [`Action::Empty`], and those whose
/// action is [`Action::EmptyOneWay`] on a one-way import (`one_way`).
async fn empty_tables(conn: &Connection, report: &Report, one_way: bool) -> Result<StepReport> {
    let mut rows = 0;
    let mut names = Vec::new();
    for t in report
        .tables
        .iter()
        .filter(|t| t.action == Action::Empty || (one_way && t.action == Action::EmptyOneWay))
    {
        conn.execute_truncate(&conn.truncate(&t.name)).await?;
        rows += t.rows;
        names.push(t.name.clone());
    }
    Ok(StepReport {
        step: "empty cache bins, the container, cache tags, locks, batches, the router".to_string(),
        rows,
        detail: format!("{} tables: {}", names.len(), names.join(", ")),
    })
}

/// Deletes the rows of the `key_value` collections whose action is
/// [`Action::Empty`] (`hook_data`: PHP container data).
async fn empty_collections(conn: &Connection, report: &Report) -> Result<Vec<StepReport>> {
    let mut steps = Vec::new();
    for c in report
        .collections
        .iter()
        .filter(|c| c.action == Action::Empty && c.table == "key_value")
    {
        let mut args = Args::new();
        args.add(":c", c.collection.as_str());
        let res = conn
            .query("DELETE FROM {key_value} WHERE [collection] = :c", &args)
            .await?;
        steps.push(StepReport {
            step: format!("empty key_value/{}", c.collection),
            rows: res.rows_affected,
            detail: c.reason.clone(),
        });
    }
    Ok(steps)
}

/// Deletes the PHP rows of `sessions` (Rupal's rows are JSON).
async fn delete_php_sessions(conn: &Connection, report: &Report) -> Result<Option<StepReport>> {
    if !report.tables.iter().any(|t| t.name == "sessions") {
        return Ok(None);
    }
    let mut args = Args::new();
    args.add(":p", "{%");
    let res = conn
        .query(
            "DELETE FROM {sessions} WHERE [session] IS NULL OR [session] NOT LIKE :p",
            &args,
        )
        .await?;
    Ok(Some(StepReport {
        step: "delete PHP sessions (users log in again)".to_string(),
        rows: res.rows_affected,
        detail: "rows whose session data is not Rupal JSON".to_string(),
    }))
}

/// Deletes the PHP rows of the collections whose action is
/// [`Action::DeletePhpRows`] (`key_value_expire`: the PHP form cache).
async fn delete_php_rows(conn: &Connection, report: &Report) -> Result<Vec<StepReport>> {
    let mut steps = Vec::new();
    for c in report
        .collections
        .iter()
        .filter(|c| c.action == Action::DeletePhpRows && c.table == "key_value_expire")
    {
        let mut args = Args::new();
        args.add(":c", c.collection.as_str());
        let rows = conn
            .fetch_all(
                "SELECT [name], [value] FROM {key_value_expire} WHERE [collection] = :c",
                &args,
            )
            .await?;
        let mut deleted = 0;
        for r in &rows {
            if check_value(&bytes_of(r.get("value"))).format == Format::Json {
                continue;
            }
            let mut args = Args::new();
            args.add(":c", c.collection.as_str());
            args.add(
                ":n",
                r.get("name")
                    .and_then(DbValue::to_php_string)
                    .unwrap_or_default(),
            );
            deleted += conn
                .query(
                    "DELETE FROM {key_value_expire} WHERE [collection] = :c AND [name] = :n",
                    &args,
                )
                .await?
                .rows_affected;
        }
        steps.push(StepReport {
            step: format!("delete PHP rows of key_value_expire/{}", c.collection),
            rows: deleted,
            detail: c.reason.clone(),
        });
    }
    Ok(steps)
}

/// The new bytes of one PHP row of a converted collection: `Ok(Some)` to
/// rewrite, `Ok(None)` to keep, `Err` to delete (temp store items with
/// objects).
fn converted(
    action: Action,
    name: &str,
    bytes: &[u8],
) -> std::result::Result<Option<Vec<u8>>, String> {
    match action {
        Action::ConvertToJson => {
            let check = check_value(bytes);
            Ok(match (check.format, check.conversion) {
                (Format::Php, Some(Ok(new))) => Some(new),
                _ => None,
            })
        }
        Action::ConvertDefinitions => Ok(crate::definitions::convert(name, bytes).ok()),
        Action::ConvertTempstore => crate::tempstore::convert(bytes).map(Some),
        _ => Ok(None),
    }
}

/// The SQL of [`convert`] for one table: (select the rows of a collection,
/// update one value, delete one row). `queue` rows are items of a queue
/// name, keyed by `item_id`, with the value in `data`.
fn convert_sql(table: &str) -> (String, String, String) {
    if table == "queue" {
        return (
            "SELECT [item_id] AS [name], [data] AS [value] FROM {queue} WHERE [name] = :c"
                .to_string(),
            "UPDATE {queue} SET [data] = :v WHERE [name] = :c AND [item_id] = :n".to_string(),
            "DELETE FROM {queue} WHERE [name] = :c AND [item_id] = :n".to_string(),
        );
    }
    (
        format!("SELECT [name], [value] FROM {{{table}}} WHERE [collection] = :c"),
        format!("UPDATE {{{table}}} SET [value] = :v WHERE [collection] = :c AND [name] = :n"),
        format!("DELETE FROM {{{table}}} WHERE [collection] = :c AND [name] = :n"),
    )
}

/// Converts the PHP values of the collections whose action is
/// [`Action::ConvertToJson`] (`key_value/state`, `entity.storage_schema.sql`,
/// `queue` items), [`Action::ConvertDefinitions`]
/// (`entity.definitions.installed`) or [`Action::ConvertTempstore`]
/// (`key_value_expire/tempstore.*`), one transaction per collection. Rows
/// with their own rule ([`key_rule`]: the PHP-format `state` boot keys)
/// stay as they are.
async fn convert(conn: &Connection, report: &Report) -> Result<Vec<StepReport>> {
    let mut steps = Vec::new();
    for c in report.collections.iter().filter(|c| {
        matches!(
            (c.table.as_str(), c.action),
            (
                "key_value",
                Action::ConvertToJson | Action::ConvertDefinitions
            ) | ("key_value_expire", Action::ConvertTempstore)
                | ("queue", Action::ConvertToJson)
        )
    }) {
        let table = c.table.as_str();
        let (select, update, delete) = convert_sql(table);
        let tx = conn.start_transaction(None).await?;
        let mut args = Args::new();
        args.add(":c", c.collection.as_str());
        let rows = conn.fetch_all(&select, &args).await?;
        let (mut done, mut json, mut kept, mut deleted, mut by_key) =
            (0u64, 0u64, 0u64, 0u64, 0u64);
        for r in &rows {
            let name = r
                .get("name")
                .and_then(DbValue::to_php_string)
                .unwrap_or_default();
            if key_rule(table, &c.collection, &name).is_some() {
                by_key += 1;
                continue;
            }
            let bytes = bytes_of(r.get("value"));
            if check_value(&bytes).format == Format::Json {
                json += 1;
                continue;
            }
            let mut args = Args::new();
            args.add(":c", c.collection.as_str());
            if table == "queue" {
                args.add(":n", r.get_i64("name").unwrap_or_default());
            } else {
                args.add(":n", name.as_str());
            }
            let (sql, what) = match converted(c.action, &name, &bytes) {
                Ok(Some(new)) => {
                    args.add(":v", DbValue::Bytes(new));
                    (&update, &mut done)
                }
                Ok(None) => {
                    kept += 1;
                    continue;
                }
                Err(_) => (&delete, &mut deleted),
            };
            let res = conn.query(sql, &args).await?;
            if res.rows_affected != 1 {
                tx.rollback(conn).await?;
                return Err(ImportError::Data(format!(
                    "{table}/{}/{name}: {} rows changed",
                    c.collection, res.rows_affected
                )));
            }
            *what += 1;
        }
        tx.commit(conn).await?;
        steps.push(StepReport {
            step: format!("convert {table}/{} to JSON", c.collection),
            rows: done + deleted,
            detail: format!(
                "{done} converted (lossless, same value for Rupal), {json} already JSON, {kept} kept in PHP format (not convertible){}{}",
                if by_key > 0 {
                    format!(", {by_key} kept in PHP format by rule (boot keys Rupal writes in PHP format)")
                } else {
                    String::new()
                },
                if deleted > 0 {
                    format!(", {deleted} deleted (PHP objects: an edit session Rupal cannot resume)")
                } else {
                    String::new()
                }
            ),
        });
    }
    Ok(steps)
}

/// Options of [`apply`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ApplyOptions {
    /// Convert the collections whose action is [`Action::ConvertToJson`],
    /// [`Action::ConvertDefinitions`] or [`Action::ConvertTempstore`]
    /// (`state`, the installed definitions and storage schema, temp store
    /// items, queue items) and empty the tables whose action is
    /// [`Action::EmptyOneWay`] (`router`), and map the PHP themes to
    /// Rupal's themes ([`crate::themes`]). Without it the database stays
    /// readable by PHP Drupal (`--keep-php-format`).
    pub convert: bool,
}

impl Default for ApplyOptions {
    fn default() -> Self {
        Self { convert: true }
    }
}

/// Performs the safe import steps on the database of `report` (built by
/// [`crate::inspect`] on the same database just before). Refuses when the
/// report has errors.
///
/// # Errors
///
/// The report has errors, or a database error (the `state` conversion is
/// one transaction; the emptied tables are runtime data).
pub async fn apply(
    conn: &Connection,
    report: &Report,
    options: ApplyOptions,
) -> Result<Vec<StepReport>> {
    if let Some(e) = report.errors().next() {
        return Err(ImportError::Refused(format!(
            "the report has errors ({}: {}); nothing was changed",
            e.item, e.message
        )));
    }
    let mut steps = Vec::new();
    // The theme step first: the cache bins are emptied after its config
    // writes. One-way: PHP does not boot
    // with Rupal's themes in `core.extension`.
    if options.convert
        && let Some(step) = crate::themes::apply(conn, &crate::themes::plan(conn).await?).await?
    {
        steps.push(step);
    }
    steps.push(empty_tables(conn, report, options.convert).await?);
    steps.extend(empty_collections(conn, report).await?);
    steps.extend(delete_php_sessions(conn, report).await?);
    steps.extend(delete_php_rows(conn, report).await?);
    if options.convert {
        steps.extend(convert(conn, report).await?);
    }
    Ok(steps)
}
