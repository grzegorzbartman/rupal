//! drush's `migrate:*` commands (`Drush\Commands\core\MigrateRunnerCommands`
//! and `Drush\Drupal\Migrate\MigrateExecutable`): the same messages,
//! counters, JSON and exit codes.

use indexmap::IndexMap;
use rupal_php_compat::{PhpArray, Value};

use crate::definition::{self, Migration};
use crate::error::{MigrateError, Result};
use crate::executable::{
    self, Executable, display, get_status, parse_id_list, result, set_status, status, status_label,
};
use crate::php;
use crate::site::{Listener, MigrateSite, kv};

/// The options of `migrate:import`.
#[derive(Debug, Clone, Default)]
pub struct ImportOptions {
    /// `--all`.
    pub all: bool,
    /// `--tag`.
    pub tag: Option<String>,
    /// `--limit`.
    pub limit: Option<i64>,
    /// `--update`.
    pub update: bool,
    /// `--force`.
    pub force: bool,
    /// `--execute-dependencies`.
    pub execute_dependencies: bool,
    /// `--idlist`.
    pub idlist: Option<String>,
    /// `--continue-on-failure`.
    pub continue_on_failure: bool,
    /// `--sync` (not ported).
    pub sync: bool,
}

/// The outcome of a command: the exit code.
pub type ExitCode = i32;

fn csv(list: Option<&str>) -> Vec<String> {
    list.unwrap_or_default()
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .collect()
}

/// `getMigrationList()`: the migrations by tag (one group `''` without
/// `--tag`), without those whose source requirements fail.
///
/// # Errors
///
/// Unknown migration IDs (`Invalid migration IDs: ...`).
pub async fn migration_list(
    site: &MigrateSite<'_>,
    defs: &IndexMap<String, Migration>,
    ids: Option<&str>,
    tags: Option<&str>,
) -> Result<Vec<(String, Vec<Migration>)>> {
    let ids = csv(ids);
    let migrations = definition::create_instances(defs, &ids);
    let invalid: Vec<String> = ids
        .iter()
        .filter(|id| !migrations.iter().any(|m| &m.id == *id))
        .cloned()
        .collect();
    if !invalid.is_empty() {
        return Err(MigrateError::Other(format!(
            "Invalid migration IDs: {}",
            invalid.join(", ")
        )));
    }
    let mut kept = Vec::new();
    for m in migrations {
        // A source whose requirements fail is skipped (a debug message).
        let skip = match crate::source::Source::new(site, &m).await {
            Ok(source) => matches!(
                source.check_requirements(site),
                Err(MigrateError::Requirements(_))
            ),
            Err(_) => false,
        };
        if !skip {
            kept.push(m);
        }
    }
    let Some(tags) = tags else {
        return Ok(vec![(String::new(), kept)]);
    };
    let mut out = Vec::new();
    for tag in csv(Some(tags)) {
        let list: Vec<Migration> = kept
            .iter()
            .filter(|m| m.tags.contains(&tag))
            .cloned()
            .collect();
        out.push((tag, list));
    }
    Ok(out)
}

fn plural(n: i64) -> String {
    if n == 1 {
        "1 item".into()
    } else {
        format!("{n} items")
    }
}

fn set_listener(site: &MigrateSite<'_>, l: Option<Listener>) {
    if let Ok(mut g) = site.listener.lock() {
        *g = l;
    }
}

/// `drush migrate:import`.
///
/// # Errors
///
/// A plugin that is not ported, a database error.
pub async fn import(
    site: &MigrateSite<'_>,
    ids: Option<&str>,
    opts: &ImportOptions,
) -> Result<ExitCode> {
    if ids.is_none() && opts.tag.is_none() && !opts.all {
        display(
            "You must specify --all, --tag or one or more migration names separated by commas",
            "error",
        );
        return Ok(1);
    }
    if opts.sync {
        return Err(MigrateError::not_ported(
            "The --sync option of migrate:import",
        ));
    }
    let defs = definition::discover(site)?;
    let list = match migration_list(site, &defs, ids, opts.tag.as_deref()).await {
        Ok(l) => l,
        Err(MigrateError::Other(m)) => {
            display(&m, "error");
            return Ok(1);
        }
        Err(e) => return Err(e),
    };
    if list.iter().all(|(_, l)| l.is_empty()) {
        display("No migrations found.", "error");
    }
    let mut executed: Vec<String> = Vec::new();
    for (_, migrations) in list {
        for m in migrations {
            if let Some(m) = execute(site, &defs, m, opts, &mut executed).await? {
                eprintln!();
                eprintln!("  {m}  ");
                return Ok(1);
            }
        }
    }
    Ok(0)
}

/// `executeMigration()`: the failure message when the migration failed.
fn execute<'a>(
    site: &'a MigrateSite<'a>,
    defs: &'a IndexMap<String, Migration>,
    m: Migration,
    opts: &'a ImportOptions,
    executed: &'a mut Vec<String>,
) -> executable::BoxFuture<'a, Result<Option<String>>> {
    Box::pin(async move {
        if opts.execute_dependencies {
            let required: Vec<String> = if m.requirements.is_empty() {
                m.required.clone()
            } else {
                m.requirements.clone()
            };
            let required: Vec<String> = required
                .into_iter()
                .filter(|r| !executed.contains(r))
                .collect();
            if !required.is_empty() {
                for r in definition::create_instances(defs, &required) {
                    if let Some(msg) = execute(site, defs, r, opts, executed).await? {
                        return Ok(Some(msg));
                    }
                }
            }
        }
        let id = m.id.clone();
        let mut m = m;
        if opts.force {
            m.requirements.clear();
        }
        let mut e = Executable::new(site, defs, m).await?;
        let idlist = opts
            .idlist
            .as_deref()
            .map(parse_id_list)
            .unwrap_or_default();
        if opts.update {
            if idlist.is_empty() {
                e.map.prepare_update(site).await?;
            } else {
                for ids in &idlist {
                    let mut source = PhpArray::new();
                    for ((name, _), v) in e.map.source_id_fields().into_iter().zip(ids) {
                        source.insert(
                            rupal_php_compat::ArrayKey::php(name.as_bytes()),
                            Value::str(v),
                        );
                    }
                    e.map.set_update(site, &source).await?;
                }
            }
        }
        set_listener(
            site,
            Some(Listener {
                map_table: e.map.map_table.clone(),
                idlist,
                limit: opts.limit,
                migration: id.clone(),
                ..Listener::default()
            }),
        );
        let started = std::time::Instant::now();
        let outcome = e.import().await;
        let listener = site.listener.lock().ok().and_then(|mut g| g.take());
        let r = outcome?;
        executed.push(id.clone());
        let saves = listener.map(|l| l.saves).unwrap_or_default();
        if r != result::FAILED {
            // onPostImport(): the feedback message.
            let processed: i64 = saves.iter().sum();
            let secs = started.elapsed().as_secs_f64();
            let per_minute = if secs > 0.0 {
                (processed as f64 / secs * 60.0 * 10.0).round() / 10.0
            } else {
                0.0
            };
            display(
                &format!(
                    "Processed {} ({} created, {} updated, {} failed, {} ignored) in {} seconds ({}/min) - done with '{id}'",
                    plural(processed),
                    saves[0],
                    saves[1],
                    saves[3],
                    saves[2],
                    rupal_php_compat::float_to_string((secs * 10.0).round() / 10.0),
                    rupal_php_compat::float_to_string(per_minute)
                ),
                "notice",
            );
        }
        if saves[3] > 0 {
            let msg = format!("{id} migration: {} failed.", saves[3]);
            if opts.continue_on_failure {
                display(&msg, "error");
            } else {
                return Ok(Some(msg));
            }
        }
        Ok(None)
    })
}

/// `drush migrate:rollback`.
///
/// # Errors
///
/// A destination error, a database error.
pub async fn rollback(
    site: &MigrateSite<'_>,
    ids: Option<&str>,
    all: bool,
    tag: Option<&str>,
    idlist: Option<&str>,
) -> Result<ExitCode> {
    if ids.is_none() && tag.is_none() && !all {
        display(
            "You must specify --all, --tag, or one or more migration names separated by commas",
            "error",
        );
        return Ok(1);
    }
    let defs = definition::discover(site)?;
    let list = match migration_list(site, &defs, ids, tag).await {
        Ok(l) => l,
        Err(MigrateError::Other(m)) => {
            display(&m, "error");
            return Ok(1);
        }
        Err(e) => return Err(e),
    };
    let filter = idlist.map(parse_id_list).filter(|l| !l.is_empty());
    for (_, mut migrations) in list {
        migrations.reverse();
        for m in migrations {
            let id = m.id.clone();
            let mut e = Executable::new(site, &defs, m).await?;
            e.rollback_filter.clone_from(&filter);
            set_listener(
                site,
                Some(Listener {
                    map_table: e.map.map_table.clone(),
                    migration: id.clone(),
                    ..Listener::default()
                }),
            );
            let outcome = e.rollback().await;
            let listener = site.listener.lock().ok().and_then(|mut g| g.take());
            let r = outcome?;
            if r != result::FAILED {
                let n = listener.map_or(0, |l| l.deletes);
                display(
                    &format!("Rolled back {} - done with '{id}'", plural(n)),
                    "notice",
                );
            }
        }
    }
    Ok(0)
}

fn json(v: &serde_json::Value) -> String {
    let mut out = Vec::new();
    let fmt = serde_json::ser::PrettyFormatter::with_indent(b"    ");
    let mut ser = serde_json::Serializer::with_formatter(&mut out, fmt);
    if serde::Serialize::serialize(v, &mut ser).is_err() {
        return String::new();
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn table(fields: &[&str], rows: &[Vec<String>]) -> String {
    let mut width: Vec<usize> = fields.iter().map(|f| f.chars().count()).collect();
    for r in rows {
        for (i, c) in r.iter().enumerate() {
            width[i] = width[i].max(c.chars().count());
        }
    }
    let line = |cells: Vec<String>| -> String {
        let mut s = String::from(" ");
        for (i, c) in cells.iter().enumerate() {
            s.push_str(c);
            s.push_str(&" ".repeat(width[i] - c.chars().count()));
            s.push_str("  ");
        }
        s.trim_end().to_owned()
    };
    let rule = format!(
        " {}",
        width
            .iter()
            .map(|w| "-".repeat(*w))
            .collect::<Vec<_>>()
            .join("  ")
    );
    let mut out = vec![rule.clone()];
    out.push(line(fields.iter().map(|f| (*f).to_owned()).collect()));
    out.push(rule.clone());
    for r in rows {
        out.push(line(r.clone()));
    }
    out.push(rule);
    out.join("\n") + "\n"
}

fn last_imported(site: &MigrateSite<'_>, ms: Option<&Value>) -> String {
    let Some(v) = ms.filter(|v| php::truthy(v)) else {
        return String::new();
    };
    let secs = (php::floatval(v) / 1000.0).floor() as i64;
    let date = rupal_component::datetime::DateTimePlus::create_from_timestamp(
        secs,
        Some(&site.default_timezone),
        &rupal_component::datetime::Settings::default(),
    );
    date.ok()
        .and_then(|d| d.format_in("Y-m-d H:i:s", None))
        .unwrap_or_default()
}

/// `drush migrate:status`.
///
/// # Errors
///
/// A database error.
pub async fn status_command(
    site: &MigrateSite<'_>,
    ids: Option<&str>,
    tag: Option<&str>,
    format: &str,
) -> Result<ExitCode> {
    let defs = definition::discover(site)?;
    let list = match migration_list(site, &defs, ids, tag).await {
        Ok(l) => l,
        Err(MigrateError::Other(m)) => {
            display(&m, "error");
            return Ok(1);
        }
        Err(e) => return Err(e),
    };
    let fields = [
        "id",
        "status",
        "total",
        "imported",
        "unprocessed",
        "last_imported",
    ];
    // padTableRow(): every field NULL but the given ones.
    let pad = |id: Option<String>| {
        let mut row = serde_json::Map::new();
        for f in fields {
            row.insert(f.into(), serde_json::Value::Null);
        }
        if let Some(id) = id {
            row.insert("id".into(), id.into());
        }
        row
    };
    let mut rows: Vec<serde_json::Map<String, serde_json::Value>> = Vec::new();
    for (tag, mut migrations) in list {
        // A tag group: a "Tag: <name>" row, the IDs indented by a space, an
        // empty row after the group.
        if !tag.is_empty() {
            rows.push(pad(Some(format!("Tag: {tag}"))));
        }
        migrations.sort_by(|a, b| a.id.cmp(&b.id));
        for m in migrations {
            let id = m.id.clone();
            let e = Executable::new(site, &defs, m).await?;
            let total = e.source.count(site, &e.migration).await?;
            let imported = e.map.imported_count(site).await?;
            let processed = e.map.processed_count(site).await?;
            let st = get_status(site, &id).await?;
            let mut row = serde_json::Map::new();
            let shown = if tag.is_empty() {
                id.clone()
            } else {
                format!(" {id}")
            };
            row.insert("id".into(), shown.into());
            row.insert("status".into(), status_label(st).into());
            let (total_v, unprocessed_v) = if total < 0 {
                (
                    serde_json::Value::from("N/A"),
                    serde_json::Value::from("N/A"),
                )
            } else {
                (total.into(), (total - processed).into())
            };
            row.insert("total".into(), total_v);
            let imported_v = if total > 0 && imported > 0 {
                let pct = ((imported as f64 / total as f64) * 1000.0).round() / 10.0;
                serde_json::Value::from(format!(
                    "{imported} ({}%)",
                    rupal_php_compat::float_to_string(pct)
                ))
            } else {
                imported.into()
            };
            row.insert("imported".into(), imported_v);
            row.insert("unprocessed".into(), unprocessed_v);
            let last = site.kv_get(kv::LAST_IMPORTED, &id).await?;
            row.insert(
                "last_imported".into(),
                last_imported(site, last.as_ref()).into(),
            );
            rows.push(row);
        }
        if !tag.is_empty() {
            rows.push(pad(None));
        }
    }
    if format == "json" {
        println!(
            "{}",
            json(&serde_json::Value::Array(
                rows.into_iter().map(serde_json::Value::Object).collect()
            ))
        );
    } else {
        let text = |v: Option<&serde_json::Value>| match v {
            Some(serde_json::Value::String(s)) => s.clone(),
            None | Some(serde_json::Value::Null) => String::new(),
            Some(other) => other.to_string(),
        };
        let cells: Vec<Vec<String>> = rows
            .iter()
            .map(|r| fields.iter().map(|f| text(r.get(*f))).collect())
            .collect();
        let labels = [
            "Migration ID",
            "Status",
            "Total",
            "Imported",
            "Unprocessed",
            "Last Imported",
        ];
        print!("{}", table(&labels, &cells));
    }
    Ok(0)
}

/// `drush migrate:messages`.
///
/// # Errors
///
/// A database error.
pub async fn messages(
    site: &MigrateSite<'_>,
    id: &str,
    idlist: Option<&str>,
    format: &str,
) -> Result<ExitCode> {
    let defs = definition::discover(site)?;
    let Some(m) = definition::create_instances(&defs, &[id.to_owned()])
        .into_iter()
        .find(|m| m.id == id)
    else {
        display(&format!("Migration {id} does not exist"), "error");
        return Ok(1);
    };
    let e = Executable::new(site, &defs, m).await?;
    let mut rows: Vec<serde_json::Map<String, serde_json::Value>> = Vec::new();
    let filter = idlist.map(parse_id_list).filter(|l| !l.is_empty());
    for msg in e.map.messages(site, None).await? {
        let col = |prefix: &str| -> Vec<String> {
            msg.iter()
                .filter(|(k, _)| php::key_text(k).starts_with(prefix))
                .map(|(_, v)| php::strval(v))
                .collect()
        };
        let sources = col("src_");
        if let Some(f) = &filter
            && !f.contains(&sources)
        {
            continue;
        }
        // preprocessMessageRow(): `implode(' : ', ...)` of every column,
        // NULL ones included (" :  : " for three).
        let dests = col("dest_");
        let mut row = serde_json::Map::new();
        row.insert(
            "level".into(),
            php::strval(msg.get("level").unwrap_or(&Value::Null)).into(),
        );
        row.insert("source_ids".into(), sources.join(" : ").into());
        row.insert("destination_ids".into(), dests.join(" : ").into());
        row.insert(
            "message".into(),
            php::strval(msg.get("message").unwrap_or(&Value::Null)).into(),
        );
        rows.push(row);
    }
    let fields = ["level", "source_ids", "destination_ids", "message"];
    if format == "json" {
        println!(
            "{}",
            json(&serde_json::Value::Array(
                rows.into_iter().map(serde_json::Value::Object).collect()
            ))
        );
    } else {
        let cells: Vec<Vec<String>> = rows
            .iter()
            .map(|r| {
                fields
                    .iter()
                    .map(|f| {
                        r.get(*f)
                            .and_then(|v| v.as_str())
                            .unwrap_or_default()
                            .to_owned()
                    })
                    .collect()
            })
            .collect();
        print!(
            "{}",
            table(
                &["Level", "Source ID(s)", "Destination ID(s)", "Message"],
                &cells
            )
        );
    }
    Ok(0)
}

/// `drush migrate:reset-status`.
///
/// # Errors
///
/// A database error.
pub async fn reset_status(site: &MigrateSite<'_>, id: &str) -> Result<ExitCode> {
    let defs = definition::discover(site)?;
    if !defs.contains_key(id) {
        display(&format!("Migration {id} does not exist"), "error");
        return Ok(1);
    }
    if get_status(site, id).await? == status::IDLE {
        display(&format!("Migration {id} is already Idle"), "warning");
    } else {
        set_status(site, id, status::IDLE).await?;
        println!(" [success] Migration {id} reset to Idle");
    }
    Ok(0)
}

/// `drush migrate:stop`.
///
/// # Errors
///
/// A database error.
pub async fn stop(site: &MigrateSite<'_>, id: &str) -> Result<ExitCode> {
    let defs = definition::discover(site)?;
    if !defs.contains_key(id) {
        display(&format!("Migration {id} does not exist"), "error");
        return Ok(1);
    }
    match get_status(site, id).await? {
        status::IDLE => display(&format!("Migration {id} is idle"), "warning"),
        status::DISABLED => display(&format!("Migration {id} is disabled"), "warning"),
        status::STOPPING => display(&format!("Migration {id} is already stopping"), "warning"),
        _ => {
            executable::interrupt(site, id, result::STOPPED).await?;
            println!(" [success] Migration {id} requested to stop");
        }
    }
    Ok(0)
}
