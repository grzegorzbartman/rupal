//! [`inspect`]: reads a PHP site's database and files (no writes) and builds
//! the [`Report`].

use crate::definitions::{EntityTypeKind, FieldStorageKind, InstalledDefinition};
use crate::report::{
    CollectionReport, DefinitionsReport, FileReport, ModuleReport, Report, Severity, SourceReport,
    TableReport, VersionReport,
};
use crate::rules::{Action, Class, collection_rule, key_rule, table_rule};
use crate::values::{Format, check_value};
use crate::{ImportError, Result};
use rupal_database::{Args, Connection, Driver, Value as DbValue};
use rupal_kernel::{CoreExtension, Settings};
use rupal_php_compat::{Value as Php, unserialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

/// The version of Drupal core that Rupal ports.
pub const RUPAL_REFERENCE: &str = rupal_kernel::version::DRUPAL_CORE_VERSION;

/// The most problems listed per collection (the counts are always complete).
const MAX_ROW_PROBLEMS: usize = 20;

/// What [`inspect`] needs besides the database.
pub struct Inputs<'a> {
    /// The effective settings (after the `RUPAL_*` environment overrides).
    pub settings: &'a Settings,
    /// The `settings.php` file, if the settings came from one.
    pub settings_file: Option<&'a Path>,
    /// The Drupal root of the site's code (with `core/lib/Drupal.php`).
    pub app_root: Option<PathBuf>,
    /// True for a module that Rupal compiles in.
    pub ported: &'a (dyn Fn(&str) -> bool + Sync),
    /// The Rupal version (for the report).
    pub rupal_version: &'a str,
}

impl std::fmt::Debug for Inputs<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Inputs")
            .field("settings_file", &self.settings_file)
            .field("app_root", &self.app_root)
            .finish_non_exhaustive()
    }
}

/// The site root of a `settings.php` in `<root>/sites/<dir>/settings.php`
/// (the folder of `sites/`). With the `drupal-themes` feature it must be a
/// Drupal root (`core/lib/Drupal.php`); without it nothing below the root is
/// probed.
#[must_use]
pub fn app_root_of(settings_file: &Path) -> Option<PathBuf> {
    let site_dir = settings_file.parent()?;
    let sites = site_dir.parent()?;
    if sites.file_name()? != "sites" {
        return None;
    }
    let root = sites.parent()?;
    #[cfg(feature = "drupal-themes")]
    if !root.join("core/lib/Drupal.php").is_file() {
        return None;
    }
    Some(root.to_path_buf())
}

/// `\Drupal::VERSION` from `core/lib/Drupal.php` of the PHP site's code: the
/// legacy tooling only; the default build checks the
/// system schema of the database.
#[cfg(feature = "drupal-themes")]
fn code_version(app_root: &Path) -> Option<String> {
    let text = std::fs::read_to_string(app_root.join("core/lib/Drupal.php")).ok()?;
    let rest = text.split("const VERSION = '").nth(1)?;
    rest.split('\'').next().map(str::to_string)
}

/// Rupal reads no Drupal file: the code version is
/// not known, the system schema decides.
#[cfg(not(feature = "drupal-themes"))]
fn code_version(_app_root: &Path) -> Option<String> {
    None
}

fn bytes_of(v: Option<&DbValue>) -> Option<Vec<u8>> {
    match v? {
        DbValue::Bytes(b) => Some(b.clone()),
        DbValue::Str(s) => Some(s.as_bytes().to_vec()),
        _ => None,
    }
}

fn text_of(v: Option<&DbValue>) -> Option<String> {
    bytes_of(v).map(|b| String::from_utf8_lossy(&b).into_owned())
}

/// The tables of the database, without the prefix, sorted.
pub(crate) async fn list_tables(conn: &Connection) -> Result<Vec<String>> {
    let sql = match conn.driver() {
        Driver::MySql => {
            "SELECT table_name AS name FROM information_schema.tables WHERE table_schema = DATABASE() AND table_type = 'BASE TABLE'"
        }
        Driver::PgSql => {
            "SELECT tablename AS name FROM pg_catalog.pg_tables WHERE schemaname = current_schema()"
        }
        Driver::Sqlite => {
            "SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%'"
        }
    };
    let prefix = conn.prefix().as_str().to_string();
    let mut names: Vec<String> = conn
        .fetch_all(sql, &Args::default())
        .await?
        .iter()
        .filter_map(|r| r.to_strings().into_iter().next().and_then(|(_, v)| v))
        .filter_map(|n| n.strip_prefix(prefix.as_str()).map(str::to_string))
        .collect();
    names.sort();
    Ok(names)
}

async fn count(conn: &Connection, sql: &str, args: &Args) -> Result<u64> {
    let v = conn.fetch_field(sql, args).await?;
    Ok(v.and_then(|v| v.as_i64())
        .and_then(|n| u64::try_from(n).ok())
        .unwrap_or(0))
}

async fn config(conn: &Connection, name: &str) -> Result<Option<Php>> {
    let mut args = Args::new();
    args.add(":name", name);
    let data = conn
        .fetch_field(
            "SELECT [data] FROM {config} WHERE [collection] = '' AND [name] = :name",
            &args,
        )
        .await?;
    let Some(bytes) = bytes_of(data.as_ref()) else {
        return Ok(None);
    };
    unserialize(&bytes)
        .map(Some)
        .map_err(|e| ImportError::Data(format!("config {name}: {e}")))
}

/// One stored row of a mixed table.
struct StoredRow {
    collection: String,
    name: String,
    value: Vec<u8>,
    /// `key_value_expire.expire`.
    expire: Option<i64>,
}

async fn stored_rows(conn: &Connection, table: &str) -> Result<Vec<StoredRow>> {
    let sql = match table {
        "queue" => {
            "SELECT [name] AS collection, [item_id] AS name, [data] AS value FROM {queue} ORDER BY [name], [item_id]"
        }
        "key_value_expire" => {
            "SELECT [collection], [name], [value], [expire] FROM {key_value_expire} ORDER BY [collection], [name]"
        }
        _ => "SELECT [collection], [name], [value] FROM {key_value} ORDER BY [collection], [name]",
    };
    Ok(conn
        .fetch_all(sql, &Args::default())
        .await?
        .iter()
        .map(|r| StoredRow {
            collection: text_of(r.get("collection")).unwrap_or_default(),
            name: r
                .get("name")
                .and_then(DbValue::to_php_string)
                .unwrap_or_default(),
            value: bytes_of(r.get("value")).unwrap_or_default(),
            expire: r.get_i64("expire"),
        })
        .collect())
}

/// The entity tables named in `entity.storage_schema.sql` (the top-level keys
/// of each value: table names), in PHP or (after an import) JSON format.
fn entity_tables(rows: &[StoredRow]) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    for r in rows
        .iter()
        .filter(|r| r.collection == "entity.storage_schema.sql")
    {
        if let Ok(serde_json::Value::Object(m)) = rupal_keyvalue::decode_stored(&r.value) {
            out.extend(m.keys().cloned());
        }
    }
    out
}

/// Builds the collection reports of one mixed table, and the row problems.
fn collections(report: &mut Report, table: &str, rows: &[StoredRow]) -> u64 {
    let mut by: BTreeMap<&str, Vec<&StoredRow>> = BTreeMap::new();
    for r in rows {
        by.entry(r.collection.as_str()).or_default().push(r);
    }
    let mut affected_total = 0;
    for (collection, rows) in by {
        let rule = collection_rule(table, collection);
        let mut c = CollectionReport {
            table: table.to_string(),
            collection: collection.to_string(),
            class: rule.class,
            action: rule.action,
            rows: rows.len() as u64,
            json: 0,
            php: 0,
            other: 0,
            rupal_reads: 0,
            convertible: 0,
            affected: 0,
            kept_by_key: 0,
            classes: BTreeMap::new(),
            reason: rule.reason.to_string(),
        };
        let mut listed = 0;
        let mut unlisted = 0;
        for r in rows {
            let check = check_value(&r.value);
            // A row whose own rule differs (the PHP-format `state` boot keys).
            let rule = match key_rule(table, collection, &r.name) {
                Some(own) => {
                    c.kept_by_key += 1;
                    own
                }
                None => rule,
            };
            // The readers and converters of the collections with their own
            // format.
            let (rupal_reads, conversion) = match (rule.action, check.format) {
                (Action::ConvertDefinitions, format) => (
                    crate::definitions::decode(&r.name, &r.value).is_ok(),
                    (format == Format::Php).then(|| {
                        crate::definitions::convert(&r.name, &r.value).map_err(|e| e.to_string())
                    }),
                ),
                (Action::ConvertTempstore, Format::Php) => {
                    (false, Some(crate::tempstore::convert(&r.value)))
                }
                // A collection that its component reads in PHP format with
                // its own class allowlist (Views UI items).
                (Action::Keep, Format::Php) if !check.rupal_reads => (
                    rupal_keyvalue::php_format_reader(table, collection)
                        .is_some_and(|reader| (reader.reads)(&r.value)),
                    check.conversion.clone(),
                ),
                _ => (check.rupal_reads, check.conversion.clone()),
            };
            match check.format {
                Format::Json => c.json += 1,
                Format::Php => c.php += 1,
                Format::Other => c.other += 1,
            }
            if rupal_reads {
                c.rupal_reads += 1;
            }
            for class in &check.classes {
                *c.classes.entry(class.clone()).or_default() += 1;
            }
            let converts = matches!(conversion, Some(Ok(_)));
            if converts {
                c.convertible += 1;
            }
            c.affected += match rule.action {
                Action::ConvertToJson | Action::ConvertDefinitions => u64::from(converts),
                Action::ConvertTempstore => u64::from(check.format != Format::Json),
                Action::DeletePhpRows => u64::from(check.format != Format::Json),
                Action::Empty | Action::EmptyOneWay => 1,
                Action::Keep => 0,
            };
            // A row Rupal should read but cannot, or cannot convert.
            let problem = match (rule.class, &conversion) {
                (Class::Unread | Class::Dropped | Class::Rebuilt, _) => None,
                (Class::Converted, Some(Err(reason)))
                    if rule.action == Action::ConvertTempstore =>
                {
                    Some(format!(
                        "not convertible ({reason}): a PHP edit session Rupal cannot resume; the import deletes it (owner {}, expire {})",
                        crate::tempstore::owner_of(&r.value).unwrap_or_else(|| "unknown".into()),
                        r.expire.map_or_else(|| "-".to_string(), |e| e.to_string())
                    ))
                }
                (Class::Converted, Some(Err(reason))) => {
                    Some(format!("not converted, kept in PHP format: {reason}"))
                }
                (Class::Converted, Some(Ok(_))) => None,
                _ if !rupal_reads => Some(if check.classes.is_empty() {
                    "Rupal cannot read the value".to_string()
                } else {
                    format!(
                        "Rupal cannot read the value: PHP classes {}",
                        check.classes.iter().cloned().collect::<Vec<_>>().join(", ")
                    )
                }),
                _ => None,
            };
            if let Some(message) = problem {
                if listed < MAX_ROW_PROBLEMS {
                    report.problem(
                        Severity::Warning,
                        format!("{table}/{collection}/{}", r.name),
                        message,
                    );
                    listed += 1;
                } else {
                    unlisted += 1;
                }
            }
        }
        if unlisted > 0 {
            report.problem(
                Severity::Warning,
                format!("{table}/{collection}"),
                format!("{unlisted} more rows like the ones above"),
            );
        }
        if rule.class == Class::Unread && !c.classes.is_empty() {
            report.problem(
                Severity::Info,
                format!("{table}/{collection}"),
                format!(
                    "{} rows hold PHP objects ({} classes); kept in PHP format, Rupal does not read them",
                    c.rows,
                    c.classes.len()
                ),
            );
        }
        if rule.class == Class::Unknown && c.rows > 0 {
            report.problem(
                Severity::Info,
                format!("{table}/{collection}"),
                format!(
                    "collection not in the import rules: {} rows kept ({} readable by Rupal)",
                    c.rows, c.rupal_reads
                ),
            );
        }
        affected_total += c.affected;
        report.collections.push(c);
    }
    affected_total
}

/// Reads the installed definitions and storage schema rows (both formats)
/// and compares them with Rupal's.
fn definitions(report: &mut Report, rows: &[StoredRow]) -> DefinitionsReport {
    let mut d = DefinitionsReport::default();
    let mut defs = Vec::new();
    let mut schema = BTreeMap::new();
    for r in rows {
        match r.collection.as_str() {
            "entity.definitions.installed" => {
                d.rows += 1;
                if r.value.first() == Some(&b'{') {
                    d.json += 1;
                }
                // A row that does not read is listed by the collection scan.
                if let Ok(def) = crate::definitions::decode(&r.name, &r.value) {
                    d.read += 1;
                    match &def {
                        InstalledDefinition::EntityType(t) => match t.kind {
                            EntityTypeKind::Content => d.content_entity_types += 1,
                            EntityTypeKind::Config => d.config_entity_types += 1,
                        },
                        InstalledDefinition::FieldStorageDefinitions(list) => {
                            for f in list {
                                match f.kind {
                                    FieldStorageKind::Base => d.base_field_storages += 1,
                                    FieldStorageKind::Config => d.config_field_storages += 1,
                                }
                            }
                        }
                    }
                    defs.push((r.name.clone(), def));
                }
            }
            "entity.storage_schema.sql" => {
                d.schema_rows += 1;
                if let Ok(j) = rupal_keyvalue::decode_stored(&r.value) {
                    d.schema_read += 1;
                    schema.insert(r.name.clone(), j);
                }
            }
            _ => {}
        }
    }
    d.comparison = crate::compare::compare(&defs, &schema);
    let mismatches = &d.comparison.mismatches;
    for m in mismatches.iter().take(MAX_ROW_PROBLEMS) {
        report.problem(
            Severity::Warning,
            "entity definitions",
            format!("installed definition differs from Rupal's (Rupal uses its own): {m}"),
        );
    }
    if mismatches.len() > MAX_ROW_PROBLEMS {
        report.problem(
            Severity::Warning,
            "entity definitions",
            format!(
                "{} more differences (see the definitions section)",
                mismatches.len() - MAX_ROW_PROBLEMS
            ),
        );
    }
    if !d.comparison.not_in_rupal.is_empty() {
        report.problem(
            Severity::Info,
            "entity definitions",
            format!(
                "installed but not defined by Rupal (data kept, not served): {}",
                d.comparison.not_in_rupal.join(", ")
            ),
        );
    }
    d
}

/// Details of a cache bin: rows by `serialized` value and Rupal's prefixed rows.
async fn cache_detail(conn: &Connection, table: &str) -> Result<String> {
    let rows = conn
        .fetch_all(
            &format!(
                "SELECT [serialized], COUNT(*) AS n FROM {{{table}}} GROUP BY [serialized] ORDER BY [serialized]"
            ),
            &Args::default(),
        )
        .await?;
    let mut parts: Vec<String> = rows
        .iter()
        .map(|r| {
            let s = r.get_i64("serialized").unwrap_or(-1);
            let n = r.get_i64("n").unwrap_or(0);
            let what = match s {
                0 => "raw",
                1 => "PHP",
                2 => "Rupal JSON",
                _ => "other",
            };
            format!("{n} {what}")
        })
        .collect();
    let mut args = Args::new();
    args.add(":p", "rupal:%");
    let prefixed = count(
        conn,
        &format!("SELECT COUNT(*) FROM {{{table}}} WHERE [cid] LIKE :p"),
        &args,
    )
    .await?;
    if prefixed > 0 {
        parts.push(format!("{prefixed} under the rupal: prefix"));
    }
    Ok(parts.join(", "))
}

/// Rows of `sessions` that Rupal wrote (JSON).
async fn rupal_sessions(conn: &Connection) -> Result<u64> {
    let mut args = Args::new();
    args.add(":p", "{%");
    count(
        conn,
        "SELECT COUNT(*) FROM {sessions} WHERE [session] LIKE :p",
        &args,
    )
    .await
}

fn resolve(root: Option<&Path>, path: &Path) -> Option<PathBuf> {
    if path.is_absolute() {
        Some(path.to_path_buf())
    } else {
        root.map(|r| r.join(path))
    }
}

async fn files(
    conn: &Connection,
    report: &mut Report,
    settings: &Settings,
    settings_file: Option<&Path>,
    root: Option<&Path>,
    tables: &[String],
) -> Result<FileReport> {
    let (public_path, derived) = crate::files::public_files_of(settings, settings_file);
    if derived {
        report.problem(
            Severity::Warning,
            "settings.php",
            format!(
                "no file_public_path: PHP uses {} (the site directory); Rupal does not derive it: add $settings['file_public_path'] = '{}'; before serving the site",
                public_path.display(),
                public_path.display()
            ),
        );
    }
    let public = resolve(root, &public_path);
    let private = settings
        .file_private_path
        .as_deref()
        .and_then(|p| resolve(root, p));
    let mut f = FileReport {
        public_path: public.as_ref().map(|p| p.display().to_string()),
        public_exists: public.as_ref().is_some_and(|p| p.is_dir()),
        private_path: private.as_ref().map(|p| p.display().to_string()),
        private_exists: private.as_ref().is_some_and(|p| p.is_dir()),
        ..FileReport::default()
    };
    if !tables.iter().any(|t| t == "file_managed") {
        return Ok(f);
    }
    let rows = conn
        .fetch_all("SELECT [uri] FROM {file_managed}", &Args::default())
        .await?;
    let mut listed = 0;
    for r in &rows {
        f.managed += 1;
        let uri = text_of(r.get("uri")).unwrap_or_default();
        let (scheme, target) = uri.split_once("://").unwrap_or(("", uri.as_str()));
        *f.by_scheme.entry(scheme.to_string()).or_default() += 1;
        let dir = match scheme {
            "public" => public.as_ref(),
            "private" => private.as_ref(),
            _ => None,
        };
        let Some(dir) = dir else { continue };
        if !dir.join(target).is_file() {
            f.missing += 1;
            if listed < MAX_ROW_PROBLEMS {
                report.problem(
                    Severity::Warning,
                    format!("file_managed/{uri}"),
                    "the file is missing on disk",
                );
                listed += 1;
            }
        }
    }
    if public.is_none() && f.by_scheme.contains_key("public") {
        report.problem(
            Severity::Warning,
            "files",
            "the site root is unknown: the public files were not checked (pass --site-root)",
        );
    }
    Ok(f)
}

/// The warning when the PHP site's code version is not known.
#[cfg(feature = "drupal-themes")]
const UNKNOWN_CODE_VERSION: &str = "the code version is unknown (no Drupal root: pass --site-root); only the system schema was checked";
/// The warning of a build that reads no Drupal file.
#[cfg(not(feature = "drupal-themes"))]
const UNKNOWN_CODE_VERSION: &str = "the code version is not checked (Rupal reads no Drupal file); only the system schema was checked";

/// Reads the site and builds the report (dry run: no writes).
///
/// # Errors
///
/// A database error, or a `core.extension` that is not valid.
pub async fn inspect(conn: &Connection, inputs: &Inputs<'_>) -> Result<Report> {
    let settings = inputs.settings;
    let mut report = Report {
        mode: "dry-run".to_string(),
        rupal_version: inputs.rupal_version.to_string(),
        ..Report::default()
    };

    // Settings.
    let db = settings
        .default_database()
        .map_err(|e| ImportError::Data(e.to_string()))?;
    report.source = SourceReport {
        settings_file: inputs.settings_file.map(|p| p.display().to_string()),
        app_root: inputs.app_root.as_ref().map(|p| p.display().to_string()),
        database: format!("{:?} {}/{}", db.driver, db.host, db.database),
        prefix: db.prefix.clone(),
        hash_salt_set: !settings.hash_salt.is_empty(),
        skipped_statements: settings.skipped_php.len(),
    };
    if settings.hash_salt.is_empty() {
        report.problem(
            Severity::Error,
            "settings.php",
            "no hash_salt: Rupal needs the PHP site's salt (CSRF tokens, image style tokens, aggregate file names); set RUPAL_HASH_SALT",
        );
    }
    for s in &settings.skipped_php {
        let includes = s.text.contains("require") || s.text.contains("include");
        let excerpt: String = s.text.chars().take(60).collect();
        report.problem(
            if includes {
                Severity::Warning
            } else {
                Severity::Info
            },
            format!("settings.php:{}", s.line),
            if includes {
                format!(
                    "not run ({}): it includes another file, whose values (database, hash_salt) the reader does not see; set RUPAL_DATABASE_URL and RUPAL_HASH_SALT to the effective values: `{excerpt}`",
                    s.reason
                )
            } else {
                format!("not run ({}): `{excerpt}`", s.reason)
            },
        );
    }

    // Version.
    let mut version = VersionReport {
        code_version: inputs.app_root.as_deref().and_then(code_version),
        rupal_reference: RUPAL_REFERENCE.to_string(),
        ..VersionReport::default()
    };
    let tables = list_tables(conn).await?;
    let kv_rows = if tables.iter().any(|t| t == "key_value") {
        stored_rows(conn, "key_value").await?
    } else {
        Vec::new()
    };
    version.system_schema = kv_rows
        .iter()
        .find(|r| r.collection == "system.schema" && r.name == "system")
        .and_then(|r| rupal_keyvalue::decode_stored(&r.value).ok())
        .and_then(|j| j.as_i64());
    let schema_12 = version
        .system_schema
        .is_some_and(|v| (12000..13000).contains(&v));
    let code_12 = version
        .code_version
        .as_deref()
        .is_none_or(|v| v.starts_with("12."));
    version.supported = schema_12 && code_12;
    if !version.supported {
        report.problem(
            Severity::Error,
            "drupal",
            format!(
                "not a Drupal 12 site (code {}, system schema {}): Rupal imports Drupal 12 only",
                version.code_version.as_deref().unwrap_or("unknown"),
                version
                    .system_schema
                    .map_or_else(|| "unknown".to_string(), |v| v.to_string())
            ),
        );
    } else if let Some(code) = version.code_version.as_deref() {
        if code != RUPAL_REFERENCE {
            report.problem(
                Severity::Warning,
                "drupal",
                format!(
                    "code version {code} is not the version Rupal ports ({RUPAL_REFERENCE}): compare the update status of both (`drush updatedb:status`, `rupal updatedb:status`)"
                ),
            );
        }
    } else {
        report.problem(Severity::Warning, "drupal", UNKNOWN_CODE_VERSION);
    }
    report.drupal = version;

    // Modules.
    let ext = config(conn, "core.extension").await?.ok_or_else(|| {
        ImportError::Data("no config core.extension: is Drupal installed?".into())
    })?;
    let ext = CoreExtension::from_php(&ext).map_err(|e| ImportError::Data(e.to_string()))?;
    let mut modules = ModuleReport {
        profile: ext.profile().map(str::to_string),
        themes: ext.themes().iter().map(|(n, _)| n.clone()).collect(),
        ..ModuleReport::default()
    };
    for (name, _) in ext.modules() {
        modules.enabled.push(name.clone());
        if (inputs.ported)(name) {
            modules.ported.push(name.clone());
        } else {
            modules.unported.push(name.clone());
        }
    }
    if !modules.unported.is_empty() {
        report.problem(
            Severity::Warning,
            "modules",
            format!(
                "enabled modules without a module crate in the Rupal binary (the count of `rupal status`): {}. Their data is kept; their routes that Rupal does not serve answer 501 and their hooks do not run (some are served by framework crates, for example page_cache and dynamic_page_cache by rupal-page-cache, field by rupal-field, dblog by rupal-logger)",
                modules.unported.join(", ")
            ),
        );
    }
    report.modules = modules;

    // Themes: what the import maps to Rupal's themes.
    match crate::themes::plan(conn).await {
        Ok(plan) => {
            let m = &plan.mapping;
            if m.status == "planned" {
                report.problem(
                    Severity::Info,
                    "themes",
                    format!(
                        "the PHP themes {} are replaced by Rupal's themes {}/{} (without --keep-php-format): {} own blocks, {} PHP blocks mapped, {} covered; the PHP themes' config is kept",
                        m.themes_kept.join(", "),
                        m.target_default,
                        m.target_admin,
                        m.count(crate::themes::BlockAction::Own),
                        m.count(crate::themes::BlockAction::Mapped),
                        m.count(crate::themes::BlockAction::Covered),
                    ),
                );
                for r in &m.unknown_regions {
                    report.problem(
                        Severity::Info,
                        format!("themes/{r}"),
                        "no equivalent region in Rupal's themes: its blocks are placed in content",
                    );
                }
            }
            report.themes = plan.mapping;
        }
        Err(e) => report.problem(
            Severity::Warning,
            "themes",
            format!("the theme mapping cannot be planned: {e}"),
        ),
    }

    // Tables and collections.
    let entity = entity_tables(&kv_rows);
    let is_entity = |t: &str| entity.contains(t);
    for name in &tables {
        let rule = table_rule(name, &is_entity);
        let rows = count(
            conn,
            &format!("SELECT COUNT(*) FROM {{{name}}}"),
            &Args::default(),
        )
        .await?;
        let mut t = TableReport {
            name: name.clone(),
            class: rule.class,
            action: rule.action,
            rows,
            affected: if matches!(rule.action, Action::Empty | Action::EmptyOneWay) {
                rows
            } else {
                0
            },
            detail: String::new(),
            reason: rule.reason.to_string(),
        };
        match name.as_str() {
            n if n.starts_with("cache_") => t.detail = cache_detail(conn, n).await?,
            "sessions" => {
                let rupal = rupal_sessions(conn).await?;
                t.affected = rows.saturating_sub(rupal);
                t.detail = format!("{} PHP, {rupal} Rupal (JSON)", rows.saturating_sub(rupal));
            }
            "key_value" => t.affected = collections(&mut report, "key_value", &kv_rows),
            "key_value_expire" | "queue" => {
                let rows = stored_rows(conn, name).await?;
                t.affected = collections(&mut report, name, &rows);
            }
            _ => {}
        }
        if rule.class == Class::Unknown {
            report.problem(
                Severity::Info,
                name.clone(),
                format!("table not in the import rules: {rows} rows kept"),
            );
        }
        report.tables.push(t);
    }

    // Installed definitions.
    report.definitions = definitions(&mut report, &kv_rows);

    // Files.
    report.files = files(
        conn,
        &mut report,
        settings,
        inputs.settings_file,
        inputs.app_root.as_deref(),
        &tables,
    )
    .await?;
    report.sort_problems();
    Ok(report)
}
