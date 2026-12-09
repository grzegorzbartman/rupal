//! The zero data loss check of an import (`docs/guides/import.md` "Zero data loss"): every row of every table of
//! the PHP site's database (the original, before the import) is compared
//! with the imported database and put in one class:
//!
//! - [`Outcome::Equal`]: the same row, byte for byte (every column).
//! - [`Outcome::Converted`]: changed by a documented lossless rule, and the
//!   check proves it for this row: Rupal's reader gives the same value for
//!   the PHP bytes and the new bytes (`state`, `entity.storage_schema.sql`,
//!   queue items: `rupal_keyvalue::decode_stored_php`; installed
//!   definitions: [`crate::definitions::decode`]; temp store items: each
//!   property of the PHP `stdClass`), or the theme step's config rows
//!   (the replaced values are in `state`
//!   [`crate::themes::ORIGINALS_STATE_KEY`], `core.extension` keeps every
//!   entry).
//! - [`Outcome::Emptied`]: deleted on purpose by a rule (cache bins, cache
//!   tags, the router, locks, batches, PHP sessions, the PHP form cache,
//!   PHP container hook data, temp store edit sessions with PHP objects).
//! - [`Outcome::Lost`]: anything else (a missing row, a changed column, a
//!   conversion that does not read back equal).
//!
//! Rows of the imported database that the original does not have are
//! counted as added (the theme step's blocks, Rupal's own `state` keys);
//! they are not a loss.
//!
//! [`verify_files`] checks the files: every file of the source public and
//! private directories has a copy with the same SHA-256, and every
//! `file_managed` URI of the imported database resolves.
//!
//! The check only reads both databases.

use crate::definitions;
use crate::rules::{Action, collection_rule, key_rule, table_rule};
use crate::themes::{ORIGINALS_STATE_KEY, TARGET_ADMIN, TARGET_DEFAULT};
use crate::{ImportError, Result};
use rupal_database::{Args, Connection, Row, Value as DbValue};
use rupal_php_compat::{ClassAllowlist, UnserializeOptions, Value as Php, unserialize_with};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

/// The class of one original row after the import.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case", tag = "class", content = "rule")]
pub enum Outcome {
    /// (a) Byte-equal.
    Equal,
    /// (b) Converted by the named lossless rule (proved for the row).
    Converted(String),
    /// (c) Emptied on purpose by the named rule.
    Emptied(String),
    /// A loss (why).
    Lost(String),
}

/// The counts of one table, or of all tables.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Counts {
    /// Rows of the original database.
    pub rows: u64,
    /// (a) Byte-equal rows.
    pub equal: u64,
    /// (b) Rows converted by a lossless rule.
    pub converted: u64,
    /// (c) Rows emptied on purpose.
    pub emptied: u64,
    /// Lost rows.
    pub lost: u64,
    /// Rows of the imported database that the original does not have.
    pub added: u64,
}

impl Counts {
    fn add(&mut self, outcome: &Outcome) {
        self.rows += 1;
        match outcome {
            Outcome::Equal => self.equal += 1,
            Outcome::Converted(_) => self.converted += 1,
            Outcome::Emptied(_) => self.emptied += 1,
            Outcome::Lost(_) => self.lost += 1,
        }
    }

    fn sum(&mut self, other: &Counts) {
        self.rows += other.rows;
        self.equal += other.equal;
        self.converted += other.converted;
        self.emptied += other.emptied;
        self.lost += other.lost;
        self.added += other.added;
    }
}

/// The result of one table.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct TableVerification {
    /// The table (without prefix).
    pub table: String,
    /// The counts.
    pub counts: Counts,
    /// Converted and emptied rows by rule (`<class>: <rule>` => rows).
    pub rules: BTreeMap<String, u64>,
}

/// One lost row.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Loss {
    /// The table.
    pub table: String,
    /// The row (its key, or the start of its values).
    pub row: String,
    /// Why it is a loss.
    pub reason: String,
}

/// The result of [`verify`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Verification {
    /// All tables.
    pub totals: Counts,
    /// Every table of the original database, by name.
    pub tables: Vec<TableVerification>,
    /// Tables of the imported database that the original does not have.
    pub tables_added: Vec<String>,
    /// Every lost row.
    pub losses: Vec<Loss>,
    /// The files check ([`verify_files`]).
    pub files: Option<FileVerification>,
}

impl Verification {
    /// True when nothing is lost (rows and files).
    #[must_use]
    pub fn zero_loss(&self) -> bool {
        self.losses.is_empty() && self.files.as_ref().is_none_or(FileVerification::complete)
    }

    /// The result as Markdown.
    #[must_use]
    pub fn to_markdown(&self) -> String {
        use std::fmt::Write as _;
        let mut s = String::from("# Zero data loss check (rupal import:verify)\n\n");
        let t = &self.totals;
        let _ = writeln!(
            s,
            "Result: **{}**. {} original rows in {} tables: {} equal, {} converted (lossless), {} emptied (rule), {} lost; {} rows added.\n",
            if self.zero_loss() {
                "zero data loss"
            } else {
                "DATA LOSS"
            },
            t.rows,
            self.tables.len(),
            t.equal,
            t.converted,
            t.emptied,
            t.lost,
            t.added
        );
        s.push_str("| Table | Rows | Equal | Converted | Emptied | Lost | Added | Rules |\n|---|---:|---:|---:|---:|---:|---:|---|\n");
        for tv in &self.tables {
            let c = &tv.counts;
            let rules: Vec<String> = tv.rules.iter().map(|(r, n)| format!("{r} ({n})")).collect();
            let _ = writeln!(
                s,
                "| `{}` | {} | {} | {} | {} | {} | {} | {} |",
                tv.table,
                c.rows,
                c.equal,
                c.converted,
                c.emptied,
                c.lost,
                c.added,
                rules.join("; ").replace('|', "\\|")
            );
        }
        if !self.tables_added.is_empty() {
            let _ = writeln!(s, "\nTables added: {}", self.tables_added.join(", "));
        }
        if let Some(f) = &self.files {
            let _ = writeln!(
                s,
                "\n## Files\n\n{} source files: {} copied with an equal SHA-256, {} missing, {} differ; {} not copied by rule ({}); `file_managed` URIs resolved {}/{}.",
                f.files,
                f.equal,
                f.missing.len(),
                f.differ.len(),
                f.not_copied,
                f.not_copied_rule,
                f.managed_resolved,
                f.managed
            );
            for p in f.missing.iter().chain(&f.differ).chain(&f.unresolved) {
                let _ = writeln!(s, "- {p}");
            }
        }
        if !self.losses.is_empty() {
            s.push_str("\n## Losses\n\n");
            for l in &self.losses {
                let _ = writeln!(s, "- `{}` {}: {}", l.table, l.row, l.reason);
            }
        }
        s
    }
}

fn bytes_of(v: Option<&DbValue>) -> Vec<u8> {
    match v {
        Some(DbValue::Bytes(b)) => b.clone(),
        Some(DbValue::Str(s)) => s.as_bytes().to_vec(),
        Some(DbValue::Int(i)) => i.to_string().into_bytes(),
        _ => Vec::new(),
    }
}

/// A canonical, comparable encoding of a whole row (every column).
fn encode(row: &[(String, DbValue)]) -> Vec<u8> {
    let mut out = Vec::new();
    for (column, value) in row {
        out.extend_from_slice(column.as_bytes());
        out.push(0);
        let (tag, bytes): (u8, Vec<u8>) = match value {
            DbValue::Null => (b'n', Vec::new()),
            DbValue::Int(i) => (b'i', i.to_be_bytes().to_vec()),
            DbValue::Float(f) => (b'f', f.to_bits().to_be_bytes().to_vec()),
            DbValue::Str(s) => (b's', s.as_bytes().to_vec()),
            DbValue::Bytes(b) => (b'b', b.clone()),
        };
        out.push(tag);
        out.extend_from_slice(&(bytes.len() as u64).to_be_bytes());
        out.extend_from_slice(&bytes);
    }
    out
}

/// The row without one column (the other columns of a keyed row must stay
/// equal).
fn encode_without(row: &[(String, DbValue)], skip: &str) -> Vec<u8> {
    let kept: Vec<(String, DbValue)> = row.iter().filter(|(c, _)| c != skip).cloned().collect();
    encode(&kept)
}

fn describe(row: &Row) -> String {
    let mut parts = Vec::new();
    for (c, v) in row.columns().iter().take(4) {
        let mut text = v.to_php_string().unwrap_or_else(|| "NULL".into());
        if text.chars().count() > 40 {
            text = text.chars().take(40).collect::<String>() + "...";
        }
        parts.push(format!("{c}={text}"));
    }
    parts.join(", ")
}

fn unserialize_any(bytes: &[u8]) -> Option<Php> {
    unserialize_with(
        bytes,
        &UnserializeOptions {
            allowlist: ClassAllowlist::any_for_diagnostics(),
            ..UnserializeOptions::default()
        },
    )
    .ok()
}

fn is_json(bytes: &[u8]) -> bool {
    serde_json::from_slice::<serde_json::Value>(bytes).is_ok()
}

/// The class of a stored value (`key_value.value`, `key_value_expire.value`,
/// `queue.data`) that differs between the original and the import, by the
/// rule of its collection.
fn converted_value(action: Action, name: &str, orig: &[u8], copy: &[u8]) -> Outcome {
    if !is_json(copy) {
        return Outcome::Lost("the value changed, but not to Rupal's JSON format".into());
    }
    match action {
        Action::ConvertToJson => {
            // The PHP value (`unserialize()`) and the value Rupal reads
            // from the JSON (`json_decode($json, TRUE)`) are the same, and
            // Rupal's stores read the same value from both.
            let (Ok(a), Ok(b)) = (
                rupal_php_compat::unserialize(orig),
                rupal_keyvalue::decode_stored_php(copy),
            ) else {
                return Outcome::Lost("one side does not decode".into());
            };
            let same_for_stores = matches!(
                (rupal_keyvalue::decode_stored(orig), rupal_keyvalue::decode_stored(copy)),
                (Ok(x), Ok(y)) if x == y
            );
            if a == b && same_for_stores {
                Outcome::Converted("PHP serialize() -> JSON, the same PHP value".into())
            } else {
                Outcome::Lost("the JSON does not give back the PHP value".into())
            }
        }
        Action::ConvertDefinitions => {
            match (
                definitions::decode(name, orig),
                definitions::decode(name, copy),
            ) {
                (Ok(a), Ok(b)) if a == b && copy.first() == Some(&b'{') => Outcome::Converted(
                    "installed definition: PHP objects -> typed JSON, read back equal".into(),
                ),
                (Err(e), _) | (_, Err(e)) => Outcome::Lost(format!("does not decode: {e}")),
                _ => Outcome::Lost("the typed definitions differ".into()),
            }
        }
        Action::ConvertTempstore => {
            let Some(Php::Object(o)) = unserialize_any(orig) else {
                return Outcome::Lost("the PHP item is not an object".into());
            };
            let Ok(serde_json::Value::Object(item)) = serde_json::from_slice(copy) else {
                return Outcome::Lost("the JSON item is not an object".into());
            };
            let same = o.class.as_str() == "stdClass"
                && o.props.len() == 3
                && item.len() == 3
                && ["owner", "data", "updated"].iter().all(|p| {
                    matches!((o.prop(p), item.get(*p)), (Some(v), Some(j)) if rupal_keyvalue::json_to_php(j) == *v)
                });
            if same {
                Outcome::Converted(
                    "temp store item: stdClass -> {owner, data, updated}, every property equal"
                        .into(),
                )
            } else {
                Outcome::Lost("the temp store item differs".into())
            }
        }
        _ => Outcome::Lost("the value changed, and its rule keeps it".into()),
    }
}

/// The class of an original stored row that the import deleted.
fn deleted_value(table: &str, action: Action, value: &[u8]) -> Outcome {
    match action {
        Action::Empty => Outcome::Emptied("PHP container hook data".into()),
        Action::DeletePhpRows if !is_json(value) => Outcome::Emptied("PHP form cache".into()),
        Action::ConvertTempstore if crate::tempstore::convert(value).is_err() => Outcome::Emptied(
            "temp store edit session with PHP objects, which Rupal cannot resume".into(),
        ),
        _ => Outcome::Lost(format!("deleted from {table}, and its rule keeps it")),
    }
}

/// The class of a `config` row that the theme step changed.
fn theme_config(name: &str, orig: &[u8], copy: &[u8], originals: &serde_json::Value) -> Outcome {
    let (Ok(Php::Array(a)), Ok(Php::Array(b))) = (
        rupal_php_compat::unserialize(orig),
        rupal_php_compat::unserialize(copy),
    ) else {
        return Outcome::Lost("config data does not decode".into());
    };
    match name {
        "core.extension" => {
            // Every key and entry stays; `theme` only gains Rupal's themes.
            let rupal_themes = [TARGET_DEFAULT, TARGET_ADMIN, "rupal_base"];
            let mut ok = a.len() == b.len();
            for (k, v) in a.iter() {
                match (k, v, b.get(k.clone())) {
                    (k, Php::Array(themes), Some(Php::Array(new)))
                        if k.to_php_string() == b"theme" =>
                    {
                        ok &= themes.iter().all(|(t, w)| new.get(t.clone()) == Some(w));
                        ok &= new.iter().all(|(t, _)| {
                            themes.contains_key(t.clone())
                                || rupal_themes
                                    .iter()
                                    .any(|r| t.to_php_string() == r.as_bytes())
                        });
                    }
                    (_, v, Some(w)) => ok &= v == w,
                    (_, _, None) => ok = false,
                }
            }
            if ok {
                Outcome::Converted(
                    "theme step: Rupal's themes added to core.extension, every PHP entry kept"
                        .into(),
                )
            } else {
                Outcome::Lost("core.extension lost or changed a PHP entry".into())
            }
        }
        "system.theme" | "system.theme.global" => match originals.get(name) {
            Some(j) if rupal_keyvalue::json_to_php(j) == Php::Array(a) => {
                Outcome::Converted(format!(
                    "theme step: replaced, the PHP value is kept in state {ORIGINALS_STATE_KEY}"
                ))
            }
            Some(_) => Outcome::Lost(format!(
                "the PHP value in state {ORIGINALS_STATE_KEY} is not the original"
            )),
            None => Outcome::Lost(format!(
                "replaced without a copy in state {ORIGINALS_STATE_KEY}"
            )),
        },
        _ => Outcome::Lost("the config data changed".into()),
    }
}

/// The rule of a table the import empties.
fn emptied_rule(table: &str) -> String {
    match table {
        "cachetags" => "cache tag counters, emptied with the bins",
        "cache_container" => "PHP's compiled container",
        "router" => "PHP's dumped routes; Rupal builds its routes in memory",
        "semaphore" => "locks of PHP processes",
        "batch" => "running PHP batches",
        _ => "cache rows, rebuilt on demand",
    }
    .to_string()
}

async fn rows(conn: &Connection, table: &str) -> Result<Vec<Row>> {
    Ok(conn
        .fetch_all(&format!("SELECT * FROM {{{table}}}"), &Args::default())
        .await?)
}

/// The key of a row of a keyed table, and the column with the stored value.
fn key_of(table: &str, row: &Row) -> Option<(String, &'static str)> {
    let text = |c: &str| {
        row.get(c)
            .and_then(DbValue::to_php_string)
            .unwrap_or_default()
    };
    match table {
        "key_value" | "key_value_expire" => {
            Some((format!("{}/{}", text("collection"), text("name")), "value"))
        }
        "queue" => Some((text("item_id"), "data")),
        "config" => Some((format!("{}/{}", text("collection"), text("name")), "data")),
        "sessions" => Some((text("sid"), "session")),
        _ => None,
    }
}

struct Ctx {
    originals: serde_json::Value,
    losses: Vec<Loss>,
}

fn record(tv: &mut TableVerification, ctx: &mut Ctx, row: String, outcome: &Outcome) {
    tv.counts.add(outcome);
    match outcome {
        Outcome::Converted(r) => *tv.rules.entry(format!("converted: {r}")).or_default() += 1,
        Outcome::Emptied(r) => *tv.rules.entry(format!("emptied: {r}")).or_default() += 1,
        Outcome::Lost(reason) => ctx.losses.push(Loss {
            table: tv.table.clone(),
            row,
            reason: reason.clone(),
        }),
        Outcome::Equal => {}
    }
}

/// One original row of a keyed table whose copy differs or is missing.
fn keyed_outcome(
    table: &str,
    key: &str,
    column: &str,
    orig: &Row,
    copy: Option<&Row>,
    ctx: &Ctx,
) -> Outcome {
    let value = bytes_of(orig.get(column));
    let (collection, name) = match table {
        "queue" => (
            orig.get("name")
                .and_then(DbValue::to_php_string)
                .unwrap_or_default(),
            key.to_string(),
        ),
        _ => key
            .split_once('/')
            .map(|(c, n)| (c.to_string(), n.to_string()))
            .unwrap_or_default(),
    };
    let action = match table {
        "key_value" | "key_value_expire" | "queue" => {
            key_rule(table, &collection, &name)
                .unwrap_or_else(|| collection_rule(table, &collection))
                .action
        }
        _ => table_rule(table, &|_| false).action,
    };
    let Some(copy) = copy else {
        return match table {
            "sessions" if !value.starts_with(b"{") => {
                Outcome::Emptied("PHP session: users log in again".into())
            }
            "key_value" | "key_value_expire" | "queue" => deleted_value(table, action, &value),
            _ => Outcome::Lost("missing in the imported database".into()),
        };
    };
    // The other columns (`expire`, `created`, the queue name) stay.
    if encode_without(orig.columns(), column) != encode_without(copy.columns(), column) {
        return Outcome::Lost(format!("a column besides `{column}` changed"));
    }
    let new = bytes_of(copy.get(column));
    match table {
        "config" if collection.is_empty() => theme_config(&name, &value, &new, &ctx.originals),
        "config" => Outcome::Lost("the config data changed".into()),
        "key_value" | "key_value_expire" | "queue" => converted_value(action, &name, &value, &new),
        _ => Outcome::Lost("changed".into()),
    }
}

/// Compares every row of every table of `original` (the PHP site's database
/// before the import) with `imported` (see the module documentation).
///
/// # Errors
///
/// A database error.
pub async fn verify(original: &Connection, imported: &Connection) -> Result<Verification> {
    let orig_tables = crate::scan::list_tables(original).await?;
    let copy_tables: BTreeSet<String> = crate::scan::list_tables(imported)
        .await?
        .into_iter()
        .collect();
    let mut ctx = Ctx {
        originals: serde_json::Value::Null,
        losses: Vec::new(),
    };
    if copy_tables.contains("key_value") {
        let mut args = Args::new();
        args.add(":n", ORIGINALS_STATE_KEY);
        if let Some(v) = imported
            .fetch_field(
                "SELECT [value] FROM {key_value} WHERE [collection] = 'state' AND [name] = :n",
                &args,
            )
            .await?
        {
            ctx.originals = serde_json::from_slice(&bytes_of(Some(&v))).unwrap_or_default();
        }
    }
    let mut out = Verification::default();
    for table in &orig_tables {
        let mut tv = TableVerification {
            table: table.clone(),
            ..TableVerification::default()
        };
        let a = rows(original, table).await?;
        let b = if copy_tables.contains(table) {
            rows(imported, table).await?
        } else {
            Vec::new()
        };
        let action = table_rule(table, &|_| false).action;
        if let Some(column) = a.first().and_then(|r| key_of(table, r)).map(|(_, c)| c) {
            let copy: BTreeMap<String, &Row> = b
                .iter()
                .filter_map(|r| key_of(table, r).map(|(k, _)| (k, r)))
                .collect();
            let mut seen = BTreeSet::new();
            for r in &a {
                let key = key_of(table, r).map(|(k, _)| k).unwrap_or_default();
                seen.insert(key.clone());
                let c = copy.get(&key).copied();
                let outcome = if c.is_some_and(|c| encode(c.columns()) == encode(r.columns())) {
                    Outcome::Equal
                } else {
                    keyed_outcome(table, &key, column, r, c, &ctx)
                };
                record(&mut tv, &mut ctx, key, &outcome);
            }
            tv.counts.added = copy.keys().filter(|k| !seen.contains(*k)).count() as u64;
        } else {
            // A multiset of whole rows.
            let mut copy: BTreeMap<Vec<u8>, u64> = BTreeMap::new();
            for r in &b {
                *copy.entry(encode(r.columns())).or_default() += 1;
            }
            for r in &a {
                let e = encode(r.columns());
                let outcome = match copy.get_mut(&e) {
                    Some(n) if *n > 0 => {
                        *n -= 1;
                        Outcome::Equal
                    }
                    _ => match action {
                        Action::Empty | Action::EmptyOneWay => {
                            Outcome::Emptied(emptied_rule(table))
                        }
                        _ => Outcome::Lost(if copy_tables.contains(table) {
                            "missing or changed in the imported database".into()
                        } else {
                            "the table is missing in the imported database".into()
                        }),
                    },
                };
                record(&mut tv, &mut ctx, describe(r), &outcome);
            }
            tv.counts.added = copy.values().sum();
        }
        out.totals.sum(&tv.counts);
        out.tables.push(tv);
    }
    out.tables_added = copy_tables
        .into_iter()
        .filter(|t| !orig_tables.contains(t))
        .collect();
    out.losses = ctx.losses;
    Ok(out)
}

/// The files check of [`verify_files`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct FileVerification {
    /// Files of the source public and private directories (without the
    /// files not copied by rule).
    pub files: u64,
    /// Files whose copy has the same SHA-256.
    pub equal: u64,
    /// Source files without a copy.
    pub missing: Vec<String>,
    /// Source files whose copy differs.
    pub differ: Vec<String>,
    /// Files not copied by rule (PHP's compiled Twig in `php/`, symbolic
    /// links).
    pub not_copied: u64,
    /// The rule of [`Self::not_copied`].
    pub not_copied_rule: String,
    /// `file_managed` rows of the imported database.
    pub managed: u64,
    /// `file_managed` URIs that resolve to a file of the destination (or of
    /// an absolute private directory, which stays in place).
    pub managed_resolved: u64,
    /// URIs that do not resolve.
    pub unresolved: Vec<String>,
}

impl FileVerification {
    /// Every file copied with the same content and every URI resolved.
    #[must_use]
    pub fn complete(&self) -> bool {
        self.missing.is_empty() && self.differ.is_empty() && self.unresolved.is_empty()
    }
}

fn sha256(path: &Path) -> Option<Vec<u8>> {
    std::fs::read(path)
        .ok()
        .map(|b| Sha256::digest(&b).to_vec())
}

/// Walks `dir`: the relative paths of the regular files, and the count of
/// entries not copied by rule (`php/` at the top of the public directory,
/// symbolic links).
fn walk(dir: &Path, skip_php: bool) -> (Vec<PathBuf>, u64) {
    let (mut files, mut skipped) = (Vec::new(), 0);
    let mut stack = vec![PathBuf::new()];
    while let Some(rel) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(dir.join(&rel)) else {
            continue;
        };
        for e in entries.filter_map(std::result::Result::ok) {
            let sub = rel.join(e.file_name());
            let Ok(t) = e.file_type() else { continue };
            if t.is_symlink() {
                skipped += 1;
            } else if t.is_dir() {
                if skip_php && rel.as_os_str().is_empty() && e.file_name() == "php" {
                    skipped += walk(&e.path(), false).0.len() as u64;
                } else {
                    stack.push(sub);
                }
            } else {
                files.push(sub);
            }
        }
    }
    files.sort();
    (files, skipped)
}

/// Checks the files of an import with `--copy-files <dest>`: every file of
/// the source directories (`<source root>/<public path>`, a relative private
/// path) has a copy below `dest` with the same SHA-256, and every
/// `file_managed` URI of `imported` resolves. `public` is the public files
/// path relative to the roots ([`crate::files::public_files_of`]).
///
/// # Errors
///
/// A database error.
pub async fn verify_files(
    imported: &Connection,
    public: &Path,
    private: Option<&Path>,
    source_root: &Path,
    dest: &Path,
) -> Result<FileVerification> {
    let mut out = FileVerification {
        not_copied_rule: "PHP's compiled Twig templates (php/) and symbolic links".into(),
        ..FileVerification::default()
    };
    let mut dirs: Vec<(&str, PathBuf, PathBuf)> =
        vec![("public", source_root.join(public), dest.join(public))];
    match private {
        Some(p) if p.is_absolute() => dirs.push(("private", p.to_path_buf(), p.to_path_buf())),
        Some(p) => dirs.push(("private", source_root.join(p), dest.join(p))),
        None => {}
    }
    for (scheme, src, dst) in &dirs {
        if src.exists() && !src.is_dir() {
            return Err(ImportError::Data(format!(
                "{} is not a directory",
                src.display()
            )));
        }
        let (files, skipped) = walk(src, *scheme == "public");
        out.not_copied += skipped;
        for rel in files {
            out.files += 1;
            let label = format!("{scheme}://{}", rel.display());
            match (sha256(&src.join(&rel)), sha256(&dst.join(&rel))) {
                (Some(a), Some(b)) if a == b => out.equal += 1,
                (_, None) => out.missing.push(label),
                _ => out.differ.push(label),
            }
        }
    }
    if imported.table_exists("file_managed").await? {
        for r in imported
            .fetch_all(
                "SELECT [uri] FROM {file_managed} ORDER BY [fid]",
                &Args::default(),
            )
            .await?
        {
            let uri = String::from_utf8_lossy(&bytes_of(r.get("uri"))).into_owned();
            out.managed += 1;
            let resolved = uri.split_once("://").and_then(|(scheme, target)| {
                dirs.iter()
                    .find(|(s, _, _)| *s == scheme)
                    .map(|(_, _, dst)| dst.join(target).is_file())
            });
            if resolved == Some(true) {
                out.managed_resolved += 1;
            } else {
                out.unresolved.push(uri);
            }
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converted_values_must_read_back_equal() {
        let php = b"a:2:{s:1:\"a\";i:1;s:1:\"b\";a:1:{i:0;s:3:\"x\xc3\xa9\";}}";
        let ok = converted_value(
            Action::ConvertToJson,
            "k",
            php,
            b"{\"a\":1,\"b\":[\"x\xc3\xa9\"]}",
        );
        assert!(matches!(ok, Outcome::Converted(_)), "{ok:?}");
        // A different value, or a value that is not JSON, is a loss.
        let lost = converted_value(
            Action::ConvertToJson,
            "k",
            php,
            b"{\"a\":2,\"b\":[\"x\xc3\xa9\"]}",
        );
        assert!(matches!(lost, Outcome::Lost(_)), "{lost:?}");
        let lost = converted_value(Action::ConvertToJson, "k", php, b"a:0:{}");
        assert!(matches!(lost, Outcome::Lost(_)), "{lost:?}");
        // A float stays a float (`d:1;` is not `i:1;`).
        let lost = converted_value(Action::ConvertToJson, "k", b"d:1;", b"1");
        assert!(matches!(lost, Outcome::Lost(_)), "{lost:?}");
        let ok = converted_value(Action::ConvertToJson, "k", b"d:1;", b"1.0");
        assert!(matches!(ok, Outcome::Converted(_)), "{ok:?}");
        // A collection the import keeps must not change.
        let lost = converted_value(Action::Keep, "k", php, b"{\"a\":1}");
        assert!(matches!(lost, Outcome::Lost(_)), "{lost:?}");
    }

    #[test]
    fn tempstore_items() {
        let item = b"O:8:\"stdClass\":3:{s:5:\"owner\";s:1:\"1\";s:4:\"data\";a:1:{s:1:\"a\";i:5;}s:7:\"updated\";i:1700000000;}";
        let json = crate::tempstore::convert(item).unwrap();
        let ok = converted_value(Action::ConvertTempstore, "k", item, &json);
        assert!(matches!(ok, Outcome::Converted(_)), "{ok:?}");
        let lost = converted_value(
            Action::ConvertTempstore,
            "k",
            item,
            b"{\"owner\":\"1\",\"data\":{\"a\":6},\"updated\":1700000000}",
        );
        assert!(matches!(lost, Outcome::Lost(_)), "{lost:?}");
        // Deleted: only an item with objects is an intended deletion.
        let with_object = b"O:8:\"stdClass\":3:{s:5:\"owner\";i:1;s:4:\"data\";O:6:\"ViewUI\":0:{}s:7:\"updated\";i:1;}";
        assert!(matches!(
            deleted_value("key_value_expire", Action::ConvertTempstore, with_object),
            Outcome::Emptied(_)
        ));
        assert!(matches!(
            deleted_value("key_value_expire", Action::ConvertTempstore, item),
            Outcome::Lost(_)
        ));
        assert!(matches!(
            deleted_value("key_value", Action::Keep, item),
            Outcome::Lost(_)
        ));
    }

    #[test]
    fn theme_config_rows() {
        let orig = b"a:2:{s:5:\"admin\";s:13:\"default_admin\";s:7:\"default\";s:5:\"olive\";}";
        let copy =
            b"a:2:{s:5:\"admin\";s:11:\"rupal_admin\";s:7:\"default\";s:11:\"rupal_front\";}";
        let originals =
            serde_json::json!({"system.theme": {"admin": "default_admin", "default": "olive"}});
        assert!(matches!(
            theme_config("system.theme", orig, copy, &originals),
            Outcome::Converted(_)
        ));
        let wrong = serde_json::json!({"system.theme": {"admin": "x", "default": "olive"}});
        assert!(matches!(
            theme_config("system.theme", orig, copy, &wrong),
            Outcome::Lost(_)
        ));
        assert!(matches!(
            theme_config("system.theme", orig, copy, &serde_json::Value::Null),
            Outcome::Lost(_)
        ));
        let ext =
            b"a:2:{s:6:\"module\";a:1:{s:4:\"node\";i:0;}s:5:\"theme\";a:1:{s:5:\"stark\";i:0;}}";
        let added = b"a:2:{s:6:\"module\";a:1:{s:4:\"node\";i:0;}s:5:\"theme\";a:3:{s:5:\"stark\";i:0;s:10:\"rupal_base\";i:0;s:11:\"rupal_front\";i:0;}}";
        assert!(matches!(
            theme_config("core.extension", ext, added, &originals),
            Outcome::Converted(_)
        ));
        let dropped = b"a:2:{s:6:\"module\";a:0:{}s:5:\"theme\";a:1:{s:5:\"stark\";i:0;}}";
        assert!(matches!(
            theme_config("core.extension", ext, dropped, &originals),
            Outcome::Lost(_)
        ));
        let other = b"a:2:{s:6:\"module\";a:1:{s:4:\"node\";i:0;}s:5:\"theme\";a:2:{s:5:\"stark\";i:0;s:5:\"olive\";i:0;}}";
        assert!(matches!(
            theme_config("core.extension", ext, other, &originals),
            Outcome::Lost(_)
        ));
        assert!(matches!(
            theme_config("system.site", ext, added, &originals),
            Outcome::Lost(_)
        ));
    }

    #[test]
    fn row_encoding_sees_every_column() {
        let a = vec![
            ("a".to_string(), DbValue::Int(1)),
            ("b".to_string(), DbValue::Str("x".into())),
        ];
        let b = vec![
            ("a".to_string(), DbValue::Int(1)),
            ("b".to_string(), DbValue::Bytes(b"x".to_vec())),
        ];
        assert_ne!(encode(&a), encode(&b));
        assert_eq!(encode_without(&a, "b"), encode_without(&b, "b"));
    }
}
