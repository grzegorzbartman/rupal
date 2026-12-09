//! `drush updatedb:status` and `drush updatedb` (Drush 14 `UpdateDbStatusCommand`,
//! `UpdateDBCommand`, `DatabaseUpdate::doOne()`, `update_invoke_post_update()`).

use std::collections::BTreeSet;
use std::sync::Arc;

use indexmap::IndexMap;
use rupal_config::schema::SchemaRegistry;
use rupal_config::{ConfigFactory, DatabaseStorage};
use rupal_database::Connection;
use rupal_kernel::{CoreExtension, Settings};
use rupal_keyvalue::State;
use rupal_php_compat::Value;

use crate::UpdateError;
use crate::bookkeeping::{CORE_MINIMUM_SCHEMA_VERSION, PhpKeyValue, PostUpdateStore, SchemaStore};
use crate::context::{Sandbox, UpdateContext};
use crate::list::{
    ListNotice, SiteExtensions, pending_post_updates, update_get_update_list,
    update_resolve_dependencies,
};
use crate::registry::{Body, Registry};
use crate::requirements::{
    Requirement, RequirementsInput, Severity, get_requirements, max_severity,
};

/// The site the update system works on.
#[derive(Debug, Clone)]
pub struct Site {
    /// The database.
    pub conn: Arc<Connection>,
    /// `settings.php`.
    pub settings: Settings,
}

/// `update_id` of a status row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdateId {
    /// `hook_update_N()`: N.
    Number(i64),
    /// A post update: the name after `_post_update_`.
    Name(String),
}

/// One row of `drush updatedb:status`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatusRow {
    /// The row key (`system_update_12000`, `system-post-remove_path_key`).
    pub key: String,
    /// `module`.
    pub module: String,
    /// `update_id`.
    pub update_id: UpdateId,
    /// `description`.
    pub description: String,
    /// `type`: `hook_update_n` or `post-update`.
    pub kind: &'static str,
}

/// The result of [`status`].
#[derive(Debug, Clone, Default)]
pub struct StatusReport {
    /// The pending updates.
    pub rows: Vec<StatusRow>,
    /// The first update to run per module (`system` first).
    pub start: IndexMap<String, i64>,
    /// Module warnings (`update_get_update_list()[$m]['warning']`).
    pub warnings: IndexMap<String, String>,
    /// Orphaned `system.schema` entries.
    pub notices: Vec<ListNotice>,
}

/// One log line (drush logger level and text).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LogLine {
    /// `notice`, `warning`, `error`, `success`.
    pub level: &'static str,
    /// The text.
    pub text: String,
}

/// Options of [`updatedb`].
#[derive(Debug, Clone, Copy)]
pub struct UpdateDbOptions {
    /// `--cache-clear` (default on).
    pub cache_clear: bool,
    /// `--force`: report requirement errors but go on.
    pub force: bool,
}

impl Default for UpdateDbOptions {
    fn default() -> Self {
        Self {
            cache_clear: true,
            force: false,
        }
    }
}

/// The result of [`updatedb`].
#[derive(Debug, Clone, Default)]
pub struct UpdateDbReport {
    /// The status before the run.
    pub status: StatusReport,
    /// Requirements with a warning or an error.
    pub requirements: Vec<(String, Requirement)>,
    /// The functions that ran to the end.
    pub completed: Vec<String>,
    /// The functions that failed (`#abort`).
    pub aborted: Vec<String>,
    /// The log, in order.
    pub log: Vec<LogLine>,
    /// Whether the run succeeded.
    pub success: bool,
}

async fn core_extension(conn: &Connection) -> Result<CoreExtension, UpdateError> {
    let storage = DatabaseStorage::new(conn);
    let factory = ConfigFactory::new(&storage);
    let config = factory.get("core.extension").await?;
    if config.is_new() {
        return Err(UpdateError::Site(
            "no config core.extension: is Drupal installed?".into(),
        ));
    }
    CoreExtension::from_php(&Value::Array(config.data().clone()))
        .map_err(|e| UpdateError::Site(format!("core.extension: {e}")))
}

/// The known extensions with their `name:`: the
/// core extensions of `core/{modules,themes,profiles}/*` (also the database
/// driver modules; not the nested ones), then the registered extensions of
/// crates outside core.
fn scan_extensions() -> IndexMap<String, String> {
    let mut out = IndexMap::new();
    for prefix in ["modules/", "themes/", "profiles/"] {
        let mut found: Vec<(String, String)> = rupal_extension::all()
            .iter()
            .filter(|e| {
                matches!(e.path, rupal_extension::ExtensionPath::Core(p)
                    if p.strip_prefix(prefix).is_some_and(|rest| !rest.contains('/')))
            })
            .map(|e| (e.name.to_owned(), e.label().to_owned()))
            .collect();
        found.sort();
        out.extend(found);
    }
    for e in rupal_extension::all() {
        if matches!(e.path, rupal_extension::ExtensionPath::Root(_)) {
            out.insert(e.name.to_owned(), e.label().to_owned());
        }
    }
    out
}

struct Loaded {
    site: SiteExtensions,
    names: IndexMap<String, String>,
    profile: Option<String>,
}

async fn load(site: &Site) -> Result<Loaded, UpdateError> {
    let ext = core_extension(&site.conn).await?;
    let names = scan_extensions();
    Ok(Loaded {
        site: SiteExtensions {
            modules: ext.modules().iter().map(|(m, _)| m.clone()).collect(),
            themes: ext.themes().iter().map(|(t, _)| t.clone()).collect(),
            known: names.keys().cloned().collect::<BTreeSet<_>>(),
        },
        names,
        profile: ext.profile().map(str::to_owned),
    })
}

/// `drush updatedb:status`: the pending `hook_update_N()` in
/// `update_get_update_list()` order, then the pending post updates (sorted).
///
/// # Errors
///
/// A database error, a site without `core.extension`, or a registered post
/// update that is also listed as removed.
pub async fn status(site: &Site, registry: &Registry) -> Result<StatusReport, UpdateError> {
    let loaded = load(site).await?;
    status_of(site, registry, &loaded).await
}

async fn status_of(
    site: &Site,
    registry: &Registry,
    loaded: &Loaded,
) -> Result<StatusReport, UpdateError> {
    let schema = SchemaStore::new(&site.conn);
    let installed = schema.all_installed_versions().await?;
    let mut report = StatusReport::default();
    let list = update_get_update_list(registry, &installed, &loaded.site, &mut report.notices);
    for (module, updates) in &list {
        if let Some(start) = updates.start {
            report.start.insert(module.clone(), start);
            for (id, description) in &updates.pending {
                report.rows.push(StatusRow {
                    key: format!("{module}_update_{id}"),
                    module: module.clone(),
                    update_id: UpdateId::Number(*id),
                    // str_replace($update_id . ' -   ', '', $description)
                    description: description.replace(&format!("{id} -   "), ""),
                    kind: "hook_update_n",
                });
            }
        }
        if let Some(w) = &updates.warning {
            report.warnings.insert(module.clone(), w.clone());
        }
    }
    let existing = PostUpdateStore::new(&site.conn).existing_updates().await?;
    for function in pending_post_updates(registry, &loaded.site, &existing)? {
        let Some(p) = registry.post_update(&function) else {
            continue;
        };
        report.rows.push(StatusRow {
            key: format!("{}-post-{}", p.extension, p.name),
            module: p.extension.to_owned(),
            update_id: UpdateId::Name(p.name.to_owned()),
            description: p.description.trim().to_owned(),
            kind: "post-update",
        });
    }
    Ok(report)
}

/// `DatabaseUpdate::fixMissingSchema()`: enabled modules without a
/// `system.schema` row get their last update (or last removed) number.
async fn fix_missing_schema(
    site: &Site,
    registry: &Registry,
    modules: &[String],
    log: &mut Vec<LogLine>,
) -> Result<(), UpdateError> {
    let schema = SchemaStore::new(&site.conn);
    let versions = schema.all_installed_versions().await?;
    for module in modules {
        if versions.contains_key(module) {
            continue;
        }
        let mut last = registry
            .available_updates(module)
            .into_iter()
            .max()
            .unwrap_or(CORE_MINIMUM_SCHEMA_VERSION);
        if let Some(removed) = registry.last_removed(module).filter(|n| *n != 0) {
            last = last.max(removed);
        }
        schema.set_installed_version(module, last).await?;
        log.push(LogLine {
            level: "warning",
            text: format!("Schema information for module {module} was missing from the database. You should manually review the module updates and your database to check if any updates have been skipped up to, and including, {module}_update_{last}()."),
        });
    }
    Ok(())
}

/// The requirements of the `update` phase (after `fixMissingSchema()`).
///
/// # Errors
///
/// A database error.
pub async fn requirements(
    site: &Site,
    registry: &Registry,
) -> Result<IndexMap<String, Requirement>, UpdateError> {
    let loaded = load(site).await?;
    requirements_of(site, registry, &loaded).await
}

async fn requirements_of(
    site: &Site,
    registry: &Registry,
    loaded: &Loaded,
) -> Result<IndexMap<String, Requirement>, UpdateError> {
    let schema = SchemaStore::new(&site.conn);
    let installed = schema.all_installed_versions().await?;
    let existing = PostUpdateStore::new(&site.conn).existing_updates().await?;
    let equivalent = schema.all_equivalent_updates().await?;
    Ok(get_requirements(&RequirementsInput {
        registry,
        modules: &loaded.site.modules,
        module_names: &loaded.names,
        installed: &installed,
        existing_post_updates: &existing,
        equivalent_updates: &equivalent,
    }))
}

enum Operation {
    Update {
        module: String,
        number: i64,
        depends_on: Vec<String>,
    },
    CacheRebuild,
    PostUpdate(String),
    RestoreMaintenanceMode,
}

/// The most passes of one batch operation (PHP has no limit; a bug in a
/// port must not loop forever).
const MAX_PASSES: usize = 100_000;

/// `drush updatedb -y`.
///
/// # Errors
///
/// A database error, unreadable site data, or requirement errors without
/// `force`. Failing update functions do not return an error: they are in
/// [`UpdateDbReport::aborted`] and `success` is false.
pub async fn updatedb(
    site: &Site,
    registry: &Registry,
    options: UpdateDbOptions,
) -> Result<UpdateDbReport, UpdateError> {
    let loaded = load(site).await?;
    let mut report = UpdateDbReport::default();
    fix_missing_schema(site, registry, &loaded.site.modules, &mut report.log).await?;
    let requirements = requirements_of(site, registry, &loaded).await?;
    let severity = max_severity(&requirements);
    for (key, r) in &requirements {
        if let Some(s @ (Severity::Warning | Severity::Error)) = r.severity {
            let mut message = r.description.clone().unwrap_or_default();
            if let Some(v) = r.value.as_ref().filter(|v| !v.is_empty()) {
                message.push_str(&format!(" (Currently using {} {v})", r.title));
            }
            report.log.push(LogLine {
                level: if s == Severity::Error {
                    "error"
                } else {
                    "warning"
                },
                text: message,
            });
            report.requirements.push((key.clone(), r.clone()));
        }
    }
    if severity == Severity::Error && !options.force {
        return Err(UpdateError::Failed(
            "Requirements check reports errors. Use --force to bypass.".into(),
        ));
    }
    report.status = status_of(site, registry, &loaded).await?;
    if report.status.rows.is_empty() {
        report.log.push(LogLine {
            level: "success",
            text: "No pending updates.".into(),
        });
        report.success = true;
    } else {
        report.success = run_batch(site, registry, &loaded, &mut report).await?;
        report.log.push(LogLine {
            level: if report.success { "success" } else { "error" },
            text: "Finished performing updates.".into(),
        });
    }
    if options.cache_clear {
        crate::flush::drupal_flush_all_caches(&site.conn).await?;
    }
    Ok(report)
}

async fn run_batch(
    site: &Site,
    registry: &Registry,
    loaded: &Loaded,
    report: &mut UpdateDbReport,
) -> Result<bool, UpdateError> {
    let conn = &site.conn;
    let schema = SchemaStore::new(conn);
    let installed = schema.all_installed_versions().await?;
    let mut start = report.status.start.clone();
    let resolved = update_resolve_dependencies(registry, &loaded.site.modules, &installed, &start);
    let mut ops = Vec::new();
    for u in resolved.into_iter().filter(|u| u.allowed) {
        if start.shift_remove(&u.module).is_some() {
            schema
                .set_installed_version(&u.module, u.number - 1)
                .await?;
        }
        ops.push(Operation::Update {
            module: u.module,
            number: u.number,
            depends_on: u.depends_on,
        });
    }
    let post = PostUpdateStore::new(conn);
    let existing = post.existing_updates().await?;
    let pending = pending_post_updates(registry, &loaded.site, &existing)?;
    if !pending.is_empty() {
        if !ops.is_empty() {
            ops.push(Operation::CacheRebuild);
        }
        ops.extend(pending.into_iter().map(Operation::PostUpdate));
    }
    let php_state = PhpKeyValue::new(conn, "state");
    let maintenance = php_state.get("system.maintenance_mode").await?;
    if !matches!(maintenance, Some(Value::Bool(true) | Value::Int(1))) {
        php_state
            .set("system.maintenance_mode", &Value::Bool(true))
            .await?;
        ops.push(Operation::RestoreMaintenanceMode);
    }

    // The services of the update kernel.
    let mut all_extensions = loaded.site.modules.clone();
    all_extensions.extend(loaded.profile.iter().cloned());
    let schema_registry = SchemaRegistry::installed(
        loaded.profile.as_deref(),
        &loaded.site.modules,
        &loaded.site.themes,
    )
    .map_err(|e| UpdateError::Site(format!("config schema: {e}")))?;
    let storage = DatabaseStorage::new(conn);
    let factory = ConfigFactory::new(&storage).with_schema(&schema_registry);
    let state = State::new(Arc::new(rupal_keyvalue::keyvalue::DatabaseStorage::new(
        Arc::clone(conn),
        "state",
    )));

    let mut aborted: Vec<String> = Vec::new();
    for op in ops {
        match op {
            Operation::CacheRebuild => {
                crate::flush::drupal_flush_all_caches(conn).await?;
            }
            Operation::RestoreMaintenanceMode => {
                php_state
                    .set("system.maintenance_mode", &Value::Bool(false))
                    .await?;
            }
            Operation::Update {
                module,
                number,
                depends_on,
            } => {
                let function = format!("{module}_update_{number}");
                if !aborted.is_empty()
                    && aborted
                        .iter()
                        .any(|a| *a == function || depends_on.contains(a))
                {
                    continue;
                }
                if let Some(eq) = schema.equivalent_update(&module, number).await? {
                    report.log.push(LogLine {
                        level: "notice",
                        text: eq.to_skip_message(),
                    });
                    schema.set_installed_version(&module, number).await?;
                    report.completed.push(function);
                    continue;
                }
                let Some(update) = registry.update(&module, number) else {
                    report.log.push(LogLine {
                        level: "warning",
                        text: format!(
                            "Update function {function} not found in file {module}.install"
                        ),
                    });
                    aborted.push(function.clone());
                    report.aborted.push(function);
                    continue;
                };
                report.log.push(LogLine {
                    level: "notice",
                    text: format!("Update started: {function}"),
                });
                let mut ctx = UpdateContext {
                    conn,
                    config: &factory,
                    state: &state,
                    php_state,
                    schema,
                    settings: &site.settings,
                    modules: &loaded.site.modules,
                    registry,
                    sandbox: Sandbox::default(),
                    current_update: Some((module.clone(), number)),
                };
                match run_passes(&mut ctx, update.body, &function).await {
                    Ok(message) => {
                        if let Some(m) = message.filter(|m| !m.is_empty()) {
                            report.log.push(LogLine {
                                level: "notice",
                                text: m,
                            });
                        }
                        schema.set_installed_version(&module, number).await?;
                        report.log.push(LogLine {
                            level: "notice",
                            text: format!("Update completed: {function}"),
                        });
                        report.completed.push(function);
                    }
                    Err(e) => {
                        report.log.push(LogLine {
                            level: "error",
                            text: e.to_string(),
                        });
                        report.log.push(LogLine {
                            level: "error",
                            text: format!("Update failed: {function}"),
                        });
                        aborted.push(function.clone());
                        report.aborted.push(function);
                    }
                }
            }
            Operation::PostUpdate(function) => {
                if !aborted.is_empty() {
                    continue;
                }
                let Some(p) = registry.post_update(&function) else {
                    report.log.push(LogLine {
                        level: "warning",
                        text: format!("Post update function {function} not found."),
                    });
                    continue;
                };
                report.log.push(LogLine {
                    level: "notice",
                    text: format!("Update started: {function}"),
                });
                let mut ctx = UpdateContext {
                    conn,
                    config: &factory,
                    state: &state,
                    php_state,
                    schema,
                    settings: &site.settings,
                    modules: &loaded.site.modules,
                    registry,
                    sandbox: Sandbox::default(),
                    current_update: None,
                };
                match run_passes(&mut ctx, p.body, &function).await {
                    Ok(message) => {
                        // registerInvokedUpdates() after the last pass.
                        post.register_invoked_updates(std::slice::from_ref(&function))
                            .await?;
                        if let Some(m) = message.filter(|m| !m.is_empty()) {
                            report.log.push(LogLine {
                                level: "notice",
                                text: m,
                            });
                        }
                        report.log.push(LogLine {
                            level: "notice",
                            text: format!("Update completed: {function}"),
                        });
                        report.completed.push(function);
                    }
                    Err(e) => {
                        report.log.push(LogLine {
                            level: "error",
                            text: e.to_string(),
                        });
                        report.log.push(LogLine {
                            level: "error",
                            text: format!("Update failed: {function}"),
                        });
                        aborted.push(function.clone());
                        report.aborted.push(function);
                    }
                }
            }
        }
    }
    if !aborted.is_empty() {
        report.log.push(LogLine {
            level: "error",
            text: format!("Update aborted by: {}", aborted.join(", ")),
        });
    }
    Ok(aborted.is_empty())
}

/// Calls the body until `$sandbox['#finished']` is unset or at least 1 (the
/// batch API's `$context['finished']`), with one sandbox for all passes.
async fn run_passes(
    ctx: &mut UpdateContext<'_>,
    body: Body,
    function: &str,
) -> Result<Option<String>, UpdateError> {
    let Body::Ported(f) = body else {
        return Err(UpdateError::NotImplemented(format!(
            "{function}() has no Rust port; port it before running this update"
        )));
    };
    let mut message = None;
    for _ in 0..MAX_PASSES {
        ctx.sandbox.finished = None;
        message = f(ctx).await?;
        match ctx.sandbox.finished {
            Some(done) if done < 1.0 => {}
            _ => return Ok(message),
        }
    }
    let _ = message;
    Err(UpdateError::Failed(format!(
        "{function}() did not finish after {MAX_PASSES} batch passes"
    )))
}

/// The `drush updatedb:status` table (Symfony console table style).
#[must_use]
pub fn status_table(rows: &[StatusRow]) -> String {
    let header = ["Module", "Update ID", "Type", "Description"];
    let cells: Vec<[String; 4]> = rows
        .iter()
        .map(|r| {
            [
                r.module.clone(),
                match &r.update_id {
                    UpdateId::Number(n) => n.to_string(),
                    UpdateId::Name(s) => s.clone(),
                },
                r.kind.to_owned(),
                r.description.clone(),
            ]
        })
        .collect();
    let mut widths = header.map(|h| h.chars().count());
    for row in &cells {
        for (i, c) in row.iter().enumerate() {
            widths[i] = widths[i].max(c.chars().count());
        }
    }
    let border = format!(
        " {} \n",
        widths
            .iter()
            .map(|w| "-".repeat(w + 2))
            .collect::<Vec<_>>()
            .join(" ")
    );
    let line = |row: &[&str]| -> String {
        let parts: Vec<String> = row
            .iter()
            .enumerate()
            .map(|(i, c)| format!(" {c:<w$} ", w = widths[i]))
            .collect();
        format!(" {} \n", parts.join(" "))
    };
    let mut out = String::new();
    out.push_str(&border);
    out.push_str(&line(&header));
    out.push_str(&border);
    for row in &cells {
        let r: Vec<&str> = row.iter().map(String::as_str).collect();
        out.push_str(&line(&r));
    }
    out.push_str(&border);
    out
}

/// `drush updatedb:status --format=json` (PHP `JSON_PRETTY_PRINT`, 4 spaces).
#[must_use]
pub fn status_json(rows: &[StatusRow]) -> String {
    let mut map = serde_json::Map::new();
    for r in rows {
        let mut o = serde_json::Map::new();
        o.insert("module".into(), r.module.clone().into());
        o.insert(
            "update_id".into(),
            match &r.update_id {
                UpdateId::Number(n) => (*n).into(),
                UpdateId::Name(s) => s.clone().into(),
            },
        );
        o.insert("description".into(), r.description.clone().into());
        o.insert("type".into(), r.kind.into());
        map.insert(r.key.clone(), serde_json::Value::Object(o));
    }
    let mut buf = Vec::new();
    let fmt = serde_json::ser::PrettyFormatter::with_indent(b"    ");
    let mut ser = serde_json::Serializer::with_formatter(&mut buf, fmt);
    let _ = serde::Serialize::serialize(&serde_json::Value::Object(map), &mut ser);
    String::from_utf8(buf).unwrap_or_default()
}
