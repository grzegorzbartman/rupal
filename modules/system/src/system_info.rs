//! Two pages of the system module that PHP answers with PHP itself
//!
//! - [`SystemInfoPhpController`][]: `SystemInfoController::php()`
//!   (`system.php`, `/admin/reports/status/php`, `administer site
//!   configuration`). PHP prints `phpinfo()`; Rupal has no PHP, so the page
//!   lists Rupal's runtime facts: the build, the process, the database and
//!   the site's paths (never a secret: no password, no hash salt).
//! - [`DbUpdateController`][]: `DbUpdateController::handle()` of
//!   `update.php` (`system.db_update`, `/update.php/{op}`,
//!   `_access_system_update`) for the `info` step: it empties the
//!   `update` and `update_available_releases` key/value collections like PHP
//!   and shows the steps before a database update. The other steps
//!   (`selection`, `run`, `results`) answer 501: `rupal updatedb` runs the
//!   updates. [`routes_alter`][] gives the route its
//!   controller, as `UpdateKernel::handleRaw()` does.

use std::sync::Arc;

use rupal_form::php::t;
use rupal_page::admin_list::{self, arr};
use rupal_page::controller::{ControllerRequest, ControllerResponse};
use rupal_page::{PageContext, PageError};
use rupal_php_compat::{PhpArray, Value};

use crate::status::{db_text, format_size, proc_kb, toolchain, uptime_seconds};

/// The `_controller` that `UpdateKernel` sets on `system.db_update`.
pub const DB_UPDATE_CONTROLLER: &str = "\\Drupal\\system\\Controller\\DbUpdateController::handle";

/// `UpdateKernel::handleRaw()`: the controller of `update.php`.
#[rupal_hook::hook(rupal_page::hooks::RoutesAlter)]
pub fn routes_alter(args: &mut rupal_page::hooks::RoutesAlterArgs<'_>) {
    alter_db_update(args.collection);
}

/// The alter of [`routes_alter`] on a route collection.
pub fn alter_db_update(collection: &mut rupal_routing::RouteCollection) {
    let Some(original) = collection.get("system.db_update") else {
        return;
    };
    if original.default("_controller").is_some() {
        return;
    }
    let mut defaults = original.defaults().clone();
    defaults.insert("_controller", Value::str(DB_UPDATE_CONTROLLER));
    let definition = rupal_routing::RouteDefinition {
        path: original.path().to_owned(),
        defaults,
        requirements: original.requirements().to_vec(),
        options: original.options().clone(),
        host: original.host().to_owned(),
        schemes: original.schemes().to_vec(),
        methods: original.methods().to_vec(),
        condition: original.condition().to_owned(),
    };
    if let Ok(route) = rupal_routing::Route::new(definition) {
        collection.add(rupal_routing::RouteName::new("system.db_update"), route);
    }
}

fn setup(e: impl std::fmt::Display) -> PageError {
    PageError::Setup(e.to_string())
}

fn s(v: &Value) -> String {
    rupal_form::php::to_str(v)
}

/// `DbUpdateController::info()`: the render array.
#[must_use]
pub fn info_build() -> PhpArray {
    let mut build = PhpArray::new();
    build.insert("#title", t("Drupal database update", &[]));
    // Every visit empties the update module's data: never from a cache.
    build.insert("#cache", Value::Array(arr(&[("max-age", Value::Int(0))])));
    build.insert(
        "info_header",
        Value::Array(arr(&[(
            "#markup",
            Value::str(&format!(
                "<p>{}</p>",
                s(&t(
                    "Use this utility to update your database whenever you install a new version of Drupal or one of the site's modules.",
                    &[]
                ))
            )),
        )])),
    );
    let maintenance = rupal_routing::Url::from_route(
        "system.site_maintenance_mode",
        PhpArray::new(),
        PhpArray::new(),
    );
    let mut items = PhpArray::new();
    items.push(t(
        "<strong>Back up your code</strong>. Hint: when backing up module code, do not store that backup in the 'modules' or 'sites/*/modules' directories as this may confuse Drupal's auto-discovery mechanism.",
        &[],
    ));
    items.push(t(
        "Put your site into <a href=\":url\">maintenance mode</a>.",
        &[(":url", rupal_theme::values::url_value(&maintenance))],
    ));
    items.push(t(
        "<strong>Back up your database</strong>. This process will change your database values and in case of emergency you may need to revert to a backup.",
        &[],
    ));
    items.push(t(
        "Install your new files in the appropriate location, as described in the handbook.",
        &[],
    ));
    build.insert(
        "info",
        Value::Array(arr(&[
            ("#theme", Value::str("item_list")),
            ("#list_type", Value::str("ol")),
            ("#items", Value::Array(items)),
        ])),
    );
    build.insert(
        "info_footer",
        Value::Array(arr(&[(
            "#markup",
            Value::str(&format!(
                "<p>{}</p>",
                s(&t(
                    "When you have performed the steps above, you may proceed.",
                    &[]
                ))
            )),
        )])),
    );
    let mut attrs = PhpArray::new();
    attrs.insert("class", admin_list::list(&["button", "button--primary"]));
    build.insert(
        "link",
        Value::Array(arr(&[
            ("#type", Value::str("link")),
            ("#title", t("Continue", &[])),
            ("#attributes", Value::Array(attrs)),
            (
                "#url",
                rupal_theme::values::url_value(&rupal_routing::Url {
                    target: rupal_routing::UrlTarget::Unrouted {
                        uri: "base://update.php/selection".into(),
                        external: false,
                    },
                    options: PhpArray::new(),
                }),
            ),
        ])),
    );
    build
}

async fn db_update(
    _ctx: &PageContext,
    request: &Arc<ControllerRequest>,
) -> Result<ControllerResponse, PageError> {
    let op = request
        .raw_parameters
        .get("op")
        .map(rupal_page::context::php_text)
        .unwrap_or_else(|| "info".to_owned());
    if op != "info" {
        return Err(PageError::NotImplemented(format!(
            "update.php/{op}: run the updates with `rupal updatedb`"
        )));
    }
    // Flush the cache of all data for the update status module.
    let conn = &request.services.conn;
    for collection in ["update", "update_available_releases"] {
        conn.query(
            "DELETE FROM {key_value_expire} WHERE [collection] = :collection",
            &rupal_database::args![":collection" => collection],
        )
        .await
        .map_err(setup)?;
    }
    admin_list::page(&info_build())
}

rupal_page::request_controller!(
    /// `DbUpdateController::handle()` (`update.php`).
    DbUpdateController,
    "Drupal\\system\\Controller\\DbUpdateController.handle",
    |ctx, request| { db_update(ctx, request).await }
);

/// One row of a facts table: the label (a header cell) and the value.
fn row(label: &str, value: &str) -> Value {
    let mut cells = PhpArray::new();
    cells.push(Value::Array(arr(&[
        ("data", Value::str(label)),
        ("header", Value::Bool(true)),
        ("scope", Value::str("row")),
    ])));
    cells.push(Value::Array(arr(&[(
        "data",
        Value::Array(arr(&[("#plain_text", Value::str(value))])),
    )])));
    Value::Array(cells)
}

fn table(caption: &str, rows: &[(String, String)]) -> Value {
    let mut r = PhpArray::new();
    for (label, value) in rows {
        r.push(row(label, value));
    }
    Value::Array(arr(&[
        ("#theme", Value::str("table")),
        ("#caption", Value::str(caption)),
        ("#rows", Value::Array(r)),
        (
            "#attributes",
            Value::Array(arr(&[("class", admin_list::list(&["system-info"]))])),
        ),
    ]))
}

fn tr(text: &str, args: &[(&str, Value)]) -> String {
    s(&t(text, args))
}

/// The facts of [`SystemInfoPhpController`]: sections of (label, value).
///
/// # Errors
///
/// A database error.
pub async fn facts(
    request: &ControllerRequest,
) -> Result<Vec<(String, Vec<(String, String)>)>, PageError> {
    let settings = &request.services.settings;
    let conn = &request.services.conn;
    let profile = if cfg!(debug_assertions) {
        tr("debug build", &[])
    } else {
        tr("release build", &[])
    };
    let drupal_themes = if cfg!(feature = "drupal-themes") {
        tr("Yes", &[])
    } else {
        tr("No", &[])
    };
    let rupal = vec![
        (
            tr("Version", &[]),
            rupal_kernel::version::RUPAL_VERSION.to_owned(),
        ),
        (
            tr("Drupal core compatibility", &[]),
            rupal_kernel::version::DRUPAL_CORE_VERSION.to_owned(),
        ),
        (tr("Build", &[]), profile),
        (tr("Rust compiler", &[]), toolchain().to_owned()),
        (tr("Drupal themes (legacy path)", &[]), drupal_themes),
        (tr("Web server", &[]), "Rupal (axum/hyper)".to_owned()),
    ];
    let exe = std::env::current_exe().ok();
    let exe_size = exe
        .as_deref()
        .and_then(|p| std::fs::metadata(p).ok())
        .map(|m| format_size(m.len()))
        .unwrap_or_default();
    let os_release = std::fs::read_to_string("/proc/sys/kernel/osrelease")
        .map(|v| format!(" {}", v.trim()))
        .unwrap_or_default();
    let unknown = tr("Not available", &[]);
    let kb = |file: &str, key: &str| {
        proc_kb(file, key).map_or_else(|| unknown.clone(), |v| format_size(v * 1024))
    };
    let mut process = vec![
        (
            tr("Binary", &[]),
            exe.as_deref()
                .map_or_else(|| unknown.clone(), |p| p.display().to_string()),
        ),
        (tr("Binary size", &[]), exe_size),
        (tr("Process ID", &[]), std::process::id().to_string()),
        (
            tr("Operating system", &[]),
            format!(
                "{}{os_release} ({})",
                std::env::consts::OS,
                std::env::consts::ARCH
            ),
        ),
        (
            tr("Available parallelism", &[]),
            std::thread::available_parallelism()
                .map_or_else(|_| unknown.clone(), |n| n.to_string()),
        ),
        (tr("Memory in use", &[]), kb("/proc/self/status", "VmRSS")),
        (tr("Peak memory", &[]), kb("/proc/self/status", "VmHWM")),
        (tr("System memory", &[]), kb("/proc/meminfo", "MemTotal")),
        (
            tr("Threads", &[]),
            proc_kb("/proc/self/status", "Threads")
                .map_or_else(|| unknown.clone(), |n| n.to_string()),
        ),
    ];
    if let Some(up) = uptime_seconds() {
        process.push((
            tr("Uptime", &[]),
            rupal_token::date::format_interval(i64::try_from(up).unwrap_or(0), 2),
        ));
    }
    let driver = conn.driver();
    let (system, version_sql) = match driver {
        rupal_database::Driver::Sqlite => (tr("SQLite", &[]), "SELECT sqlite_version()"),
        rupal_database::Driver::MySql => (
            tr("MySQL, MariaDB, Percona Server, or equivalent", &[]),
            "SELECT VERSION()",
        ),
        rupal_database::Driver::PgSql => (tr("PostgreSQL", &[]), "SHOW server_version"),
    };
    let version = db_text(
        conn.fetch_field(version_sql, &rupal_database::Args::new())
            .await
            .map_err(setup)?,
    )
    .unwrap_or_default();
    let mut database = vec![
        (tr("Database system", &[]), system),
        (tr("Database system version", &[]), version),
    ];
    if let Ok(db) = settings.default_database() {
        if driver == rupal_database::Driver::Sqlite {
            database.push((tr("Database file", &[]), db.database.clone()));
        } else {
            if !db.host.is_empty() {
                database.push((tr("Host", &[]), db.host.clone()));
            }
            database.push((tr("Database", &[]), db.database.clone()));
        }
        database.push((
            tr("Table prefix", &[]),
            if db.prefix.is_empty() {
                tr("No prefix", &[])
            } else {
                db.prefix.clone()
            },
        ));
    }
    let path = |p: &Option<std::path::PathBuf>| {
        p.as_ref()
            .map_or_else(|| tr("Not set", &[]), |p| p.display().to_string())
    };
    let site = vec![
        (tr("Settings file", &[]), path(&settings.source_path)),
        (
            tr("Public file system path", &[]),
            path(&settings.file_public_path),
        ),
        (
            tr("Private file system path", &[]),
            path(&settings.file_private_path),
        ),
        (
            tr("Temporary directory", &[]),
            path(&settings.file_temp_path),
        ),
        (
            tr("Configuration sync directory", &[]),
            path(&settings.config_sync_directory),
        ),
        (
            tr("Trusted host patterns", &[]),
            settings.trusted_host_patterns.len().to_string(),
        ),
    ];
    Ok(vec![
        (tr("Rupal", &[]), rupal),
        (tr("Process", &[]), process),
        (tr("Database", &[]), database),
        (tr("Site", &[]), site),
    ])
}

async fn php(
    _ctx: &PageContext,
    request: &Arc<ControllerRequest>,
) -> Result<ControllerResponse, PageError> {
    let mut build = PhpArray::new();
    build.insert(
        "#title",
        t(
            "Rupal @version",
            &[("@version", Value::str(rupal_kernel::version::RUPAL_VERSION))],
        ),
    );
    build.insert(
        "intro",
        Value::Array(arr(&[(
            "#markup",
            Value::str(&format!(
                "<p>{}</p>",
                tr(
                    "Rupal runs without PHP: this page lists the facts of the running Rupal process in place of phpinfo().",
                    &[]
                )
            )),
        )])),
    );
    for (i, (caption, rows)) in facts(request).await?.into_iter().enumerate() {
        build.insert(i64::try_from(i).unwrap_or(0), table(&caption, &rows));
    }
    let mut cache = PhpArray::new();
    cache.insert("max-age", Value::Int(0));
    build.insert("#cache", Value::Array(cache));
    admin_list::page(&build)
}

rupal_page::request_controller!(
    /// `SystemInfoController::php()` (`system.php`): Rupal's runtime facts.
    SystemInfoPhpController,
    "Drupal\\system\\Controller\\SystemInfoController.php",
    |ctx, request| { php(ctx, request).await }
);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn update_php_gets_its_controller() {
        let system = rupal_extension::find("system").expect("system");
        let mut collection =
            rupal_routing::declared_routes(system, rupal_extension::RouteSource::Static)
                .expect("routes")
                .routes;
        alter_db_update(&mut collection);
        let route = collection.get("system.db_update").expect("route");
        assert_eq!(
            route.default("_controller").and_then(Value::as_str),
            Some(DB_UPDATE_CONTROLLER)
        );
        assert_eq!(
            rupal_page::route_controller_id(route).as_deref(),
            Some("Drupal\\system\\Controller\\DbUpdateController.handle")
        );
    }

    #[test]
    fn info_lists_the_steps() {
        let build = info_build();
        let items = build
            .get("info")
            .and_then(|i| i.get("#items"))
            .and_then(Value::as_array)
            .map_or(0, PhpArray::len);
        assert_eq!(items, 4);
    }
}
