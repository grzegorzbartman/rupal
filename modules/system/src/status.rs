//! The status report (`system.status`):
//!
//! - [`system_runtime_requirements`][]: `SystemRequirementsHooks::
//!   checkRequirements('runtime')` for the rows that make sense for Rupal,
//!   plus Rupal's own rows that replace PHP's (PHP version, memory limit,
//!   extensions, OPcache, APCu, upload progress): the Rupal build, the
//!   binary, the operating system, the process memory and the uptime;
//! - [`status_report_page`][]: the `status_report_page` element with its
//!   `#pre_render` callbacks (`StatusReportPage::preRenderCounters()`,
//!   `preRenderGeneralInfo()`, `preRenderRequirements()` and
//!   `StatusReport::preRenderGroupRequirements()`);
//! - [`StatusReport`][]: `SystemInfoController::status()`.

use std::borrow::Cow;
use std::sync::Arc;

use indexmap::IndexMap;
use rupal_form::php::{t, to_str};
use rupal_page::controller::{
    Controller, ControllerDefinition, ControllerFuture, ControllerRequest, ControllerResponse,
    HtmlController,
};
use rupal_page::requirements::{
    RequirementsFuture, RuntimeRequirement, RuntimeRequirements, Severity, markup,
};
use rupal_page::{MainContent, PageContext, PageError};
use rupal_php_compat::{PhpArray, Value};
use rupal_plugin::{CreateArgs, CreatePlugin, PluginError, plugin};
use rupal_render::Element;

fn tr(template: &str, args: &[(&str, Value)]) -> String {
    to_str(&t(template, args))
}

fn setup<E: std::fmt::Display>(e: E) -> PageError {
    PageError::Setup(e.to_string())
}

/// `%placeholder` markup of a plain text.
pub(crate) fn em(text: &str) -> String {
    format!(
        "<em class=\"placeholder\">{}</em>",
        rupal_component::html::escape(text)
    )
}

/// The version of the Rust compiler of the build (`build.rs`).
pub(crate) fn toolchain() -> &'static str {
    env!("RUPAL_RUSTC_VERSION")
}

/// `Writable` as PHP's `is_writable()` would say for the owner: the
/// permission bits of the path.
fn writable(path: &std::path::Path) -> bool {
    std::fs::metadata(path).is_ok_and(|m| !m.permissions().readonly())
}

/// A size in bytes as `format_size()` (`1.5 MB`).
#[must_use]
pub fn format_size(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    let b = bytes as f64;
    if b < KB {
        return format!("{bytes} bytes");
    }
    let mut size = b / KB;
    for unit in ["KB", "MB", "GB", "TB"] {
        if size < KB || unit == "TB" {
            let rounded = (size * 100.0).round() / 100.0;
            return format!("{rounded} {unit}");
        }
        size /= KB;
    }
    format!("{bytes} bytes")
}

/// A `kB` value of a `/proc` file line (`VmRSS:   5120 kB`).
pub(crate) fn proc_kb(file: &str, key: &str) -> Option<u64> {
    std::fs::read_to_string(file).ok()?.lines().find_map(|l| {
        let rest = l.strip_prefix(key)?.strip_prefix(':')?;
        rest.split_whitespace().next()?.parse::<u64>().ok()
    })
}

/// The seconds since the process started (Linux: the start time of
/// `/proc/self`).
pub(crate) fn uptime_seconds() -> Option<u64> {
    let started = std::fs::metadata("/proc/self").ok()?.modified().ok()?;
    std::time::SystemTime::now()
        .duration_since(started)
        .ok()
        .map(|d| d.as_secs())
}

/// A database text value.
pub(crate) fn db_text(v: Option<rupal_database::Value>) -> Option<String> {
    v.and_then(|v| v.to_php_string())
}

/// `rupal_page::requirements::RuntimeRequirements` of the system module.
#[must_use]
pub fn system_runtime_requirements<'a>(
    ctx: &'a PageContext,
    request: &'a Arc<ControllerRequest>,
) -> RequirementsFuture<'a> {
    Box::pin(async move { requirements(ctx, request).await })
}

inventory::submit! {
    RuntimeRequirements { module: "system", check: system_runtime_requirements }
}

#[allow(clippy::too_many_lines)]
async fn requirements(
    ctx: &PageContext,
    request: &Arc<ControllerRequest>,
) -> Result<Vec<(String, RuntimeRequirement)>, PageError> {
    let services = &request.services;
    let settings = &services.settings;
    let conn = &services.conn;
    let mut out: Vec<(String, RuntimeRequirement)> = Vec::new();
    let mut push = |key: &str, r: RuntimeRequirement| out.push((key.to_owned(), r));

    // Report the version: Rupal's, with the Drupal core version it
    // implements.
    push(
        "drupal",
        RuntimeRequirement::new(
            tr("Rupal", &[]),
            rupal_kernel::version::RUPAL_VERSION,
            Severity::Info,
        )
        .describe(tr(
            "Drupal core @version compatible",
            &[(
                "@version",
                Value::str(rupal_kernel::version::DRUPAL_CORE_VERSION),
            )],
        ))
        .weight(-10),
    );

    // Web server: Rupal serves HTTP itself.
    push(
        "webserver",
        RuntimeRequirement {
            severity: None,
            ..RuntimeRequirement::new(tr("Web server", &[]), "Rupal (axum/hyper)", Severity::Info)
        },
    );

    // The Rupal rows that take the place of PHP's.
    let profile = if cfg!(debug_assertions) {
        tr("debug build", &[])
    } else {
        tr("release build", &[])
    };
    push(
        "rupal_build",
        RuntimeRequirement::new(
            tr("Rupal build", &[]),
            format!(
                "{} ({profile}, Rust {})",
                rupal_kernel::version::RUPAL_VERSION,
                toolchain()
            ),
            Severity::Info,
        ),
    );
    let exe = std::env::current_exe().ok();
    let exe_size = exe
        .as_deref()
        .and_then(|p| std::fs::metadata(p).ok())
        .map(|m| m.len());
    push(
        "rupal_binary",
        RuntimeRequirement::new(
            tr("Rupal binary", &[]),
            exe.as_deref()
                .map(|p| em(&p.display().to_string()))
                .unwrap_or_else(|| tr("Unknown", &[])),
            Severity::Info,
        )
        .describe(match exe_size {
            Some(size) => tr(
                "Size: @size. Templates, CSS, JS and definitions are compiled in.",
                &[("@size", Value::str(&format_size(size)))],
            ),
            None => String::new(),
        }),
    );
    let os_release = std::fs::read_to_string("/proc/sys/kernel/osrelease")
        .map(|s| format!(" {}", s.trim()))
        .unwrap_or_default();
    push(
        "operating_system",
        RuntimeRequirement::new(
            tr("Operating system", &[]),
            format!(
                "{}{os_release} ({})",
                std::env::consts::OS,
                std::env::consts::ARCH
            ),
            Severity::Info,
        ),
    );
    let rss = proc_kb("/proc/self/status", "VmRSS");
    let total = proc_kb("/proc/meminfo", "MemTotal");
    push(
        "rupal_memory",
        match rss {
            Some(rss) => RuntimeRequirement::new(
                tr("Memory", &[]),
                tr(
                    "@rss in use",
                    &[("@rss", Value::str(&format_size(rss * 1024)))],
                ),
                Severity::Info,
            )
            .describe(match total {
                Some(total) => tr(
                    "Resident memory of the Rupal process; the system has @total. Rupal has no per-request memory limit.",
                    &[("@total", Value::str(&format_size(total * 1024)))],
                ),
                None => tr(
                    "Resident memory of the Rupal process. Rupal has no per-request memory limit.",
                    &[],
                ),
            }),
            None => RuntimeRequirement::new(
                tr("Memory", &[]),
                tr("Not available", &[]),
                Severity::Info,
            ),
        },
    );
    if let Some(up) = uptime_seconds() {
        push(
            "rupal_uptime",
            RuntimeRequirement::new(
                tr("Uptime", &[]),
                rupal_token::date::format_interval(up as i64, 2),
                Severity::Info,
            )
            .describe(tr("Time since this Rupal process started.", &[])),
        );
    }

    // Database.
    let driver = conn.driver();
    let db = settings.default_database().ok();
    let mut connection_info = Vec::new();
    if let Some(db) = db {
        if driver == rupal_database::Driver::Sqlite {
            connection_info.push(tr(
                "Database file: %database",
                &[("%database", Value::str(&db.database))],
            ));
        } else {
            if !db.host.is_empty() {
                connection_info.push(tr("Host: %host", &[("%host", Value::str(&db.host))]));
            }
            connection_info.push(tr(
                "Database: %database",
                &[("%database", Value::str(&db.database))],
            ));
        }
        connection_info.push(if db.prefix.is_empty() {
            tr("No prefix", &[])
        } else {
            tr("Prefix: %prefix", &[("%prefix", Value::str(&db.prefix))])
        });
    }
    push(
        "database_connection",
        RuntimeRequirement {
            severity: None,
            ..RuntimeRequirement::new(
                tr("Database connection", &[]),
                connection_info.join("<br/>"),
                Severity::Info,
            )
        },
    );
    let (system_name, version_sql, json_sql) = match driver {
        rupal_database::Driver::Sqlite => (
            tr("SQLite", &[]),
            "SELECT sqlite_version()",
            "SELECT json_valid('[]')",
        ),
        rupal_database::Driver::MySql => (
            tr("MySQL, MariaDB, Percona Server, or equivalent", &[]),
            "SELECT VERSION()",
            "SELECT JSON_TYPE('[]')",
        ),
        rupal_database::Driver::PgSql => (
            tr("PostgreSQL", &[]),
            "SHOW server_version",
            "SELECT CAST('[]' AS json)::text",
        ),
    };
    let args = rupal_database::Args::new();
    push(
        "database_system",
        RuntimeRequirement {
            severity: None,
            ..RuntimeRequirement::new(tr("Database system", &[]), system_name, Severity::Info)
        },
    );
    let version =
        db_text(conn.fetch_field(version_sql, &args).await.map_err(setup)?).unwrap_or_default();
    push(
        "database_system_version",
        RuntimeRequirement {
            severity: None,
            ..RuntimeRequirement::new(
                tr("Database system version", &[]),
                rupal_component::html::escape(&version),
                Severity::Info,
            )
        },
    );
    let json = conn.fetch_field(json_sql, &args).await.is_ok();
    push(
        "database_support_json",
        RuntimeRequirement::new(
            tr("Database support for JSON", &[]),
            if json {
                tr("Available", &[])
            } else {
                tr("Not available", &[])
            },
            if json { Severity::Ok } else { Severity::Error },
        )
        .describe(tr(
            "Rupal requires databases that support JSON storage.",
            &[],
        )),
    );
    if driver == rupal_database::Driver::MySql {
        let isolation = db_text(
            conn.fetch_field("SELECT @@SESSION.transaction_isolation", &args)
                .await
                .map_err(setup)?,
        )
        .unwrap_or_default();
        let ok = isolation == "READ-COMMITTED";
        push(
            "mysql_transaction_level",
            RuntimeRequirement::new(
                tr("Transaction isolation level", &[]),
                rupal_component::html::escape(&isolation),
                if ok { Severity::Ok } else { Severity::Warning },
            )
            .describe(if ok {
                tr("See the <a href=\":performance_doc\">setting MySQL transaction isolation level</a> page for more information.", &[(":performance_doc", Value::str("https://www.drupal.org/docs/system-requirements/setting-the-mysql-transaction-isolation-level"))])
            } else {
                tr("This is not the recommended transaction isolation level. See the <a href=\":performance_doc\">setting MySQL transaction isolation level</a> page for more information.", &[(":performance_doc", Value::str("https://www.drupal.org/docs/system-requirements/setting-the-mysql-transaction-isolation-level"))])
            }),
        );
    }

    // Configuration files: the settings file must not be writable.
    if let Some(path) = settings.source_path.as_deref() {
        let shown = path.display().to_string();
        push(
            "configuration_files",
            if writable(path) {
                RuntimeRequirement::new(
                    tr("Configuration files", &[]),
                    tr("Not protected", &[]),
                    Severity::Error,
                )
                .describe(tr(
                    "The file %file is not protected from modifications and poses a security risk. You must change the file's permissions to be non-writable.",
                    &[("%file", Value::str(&shown))],
                ))
            } else {
                RuntimeRequirement {
                    severity: None,
                    ..RuntimeRequirement::new(
                        tr("Configuration files", &[]),
                        tr("Protected", &[]),
                        Severity::Info,
                    )
                }
            },
        );
    }

    // Cron.
    let state = rupal_keyvalue::State::new(Arc::new(rupal_keyvalue::DatabaseStorage::new(
        Arc::clone(conn),
        "state",
    )));
    let numeric = |v: Option<serde_json::Value>| match v? {
        serde_json::Value::Number(n) => n.as_f64().map(|f| f as i64),
        serde_json::Value::String(s) => s.trim().parse::<f64>().ok().map(|f| f as i64),
        _ => None,
    };
    let cron_last = match numeric(state.get("system.cron_last").await.map_err(setup)?) {
        Some(t) => t,
        None => numeric(state.get("install_time").await.map_err(setup)?).unwrap_or(0),
    };
    let cron_config = rupal_config::DatabaseStorage::cached(conn)
        .read("", "system.cron")
        .await
        .map_err(setup)?;
    let threshold = |key: &str, default: i64| {
        cron_config
            .as_ref()
            .and_then(|c| c.get("threshold"))
            .and_then(|t| t.get(key))
            .and_then(Value::as_int)
            .unwrap_or(default)
    };
    let threshold_warning = threshold("requirements_warning", 172_800);
    let threshold_error = threshold("requirements_error", 1_209_600);
    let now = services.time.request_time();
    let severity = if now - cron_last > threshold_error {
        Severity::Error
    } else if now - cron_last > threshold_warning {
        Severity::Warning
    } else {
        Severity::Info
    };
    let mut description = PhpArray::new();
    if severity != Severity::Info {
        let mut m = PhpArray::new();
        m.insert(
            "#markup",
            Value::str(&format!(
                "{} {} ",
                tr("Cron has not run recently.", &[]),
                tr(
                    "For more information, see the online handbook entry for <a href=\":cron-handbook\">configuring cron jobs</a>.",
                    &[(":cron-handbook", Value::str("https://www.drupal.org/docs/administering-a-drupal-site/cron-automated-tasks/cron-automated-tasks-overview"))],
                )
            )),
        );
        description.insert("warning", Value::Array(m));
    }
    description.insert(
        "more_information",
        link(
            &tr("more information", &[]),
            "system.cron_settings",
            Some(("(", ")")),
            &[],
        ),
    );
    description.insert(
        "run_cron",
        link(
            &tr("Run cron", &[]),
            "system.run_cron",
            Some(("<span class=\"cron-description__run-cron\">", "</span>")),
            &[],
        ),
    );
    push(
        "cron",
        RuntimeRequirement {
            title: tr("Cron maintenance tasks", &[]),
            value: Some(markup(tr(
                "Last run @time ago",
                &[(
                    "@time",
                    Value::str(&rupal_token::date::format_interval(
                        (now - cron_last).max(0),
                        2,
                    )),
                )],
            ))),
            description: Some(Value::Array(description)),
            severity: Some(severity),
            weight: None,
        },
    );

    // The config sync directory.
    let resolve = |p: &std::path::Path| crate::admin::resolve_site_path(ctx, p);
    let settings_file = settings
        .source_path
        .as_deref()
        .map_or_else(|| "settings.toml".to_owned(), |p| p.display().to_string());
    match settings
        .config_sync_directory
        .as_deref()
        .filter(|p| !p.as_os_str().is_empty())
    {
        Some(p) if resolve(p).is_dir() => {}
        Some(p) => push(
            "config sync directory",
            RuntimeRequirement {
                value: None,
                ..RuntimeRequirement::new(
                    tr("Configuration sync directory", &[]),
                    "",
                    Severity::Error,
                )
                .describe(tr(
                    "The directory %directory does not exist.",
                    &[("%directory", Value::str(&p.display().to_string()))],
                ))
            },
        ),
        None => push(
            "config sync directory",
            RuntimeRequirement::new(
                tr("Configuration sync directory", &[]),
                tr("Not present", &[]),
                Severity::Error,
            )
            .describe(tr(
                "Your %file file must define the %setting setting as a string containing the directory in which configuration files can be found.",
                &[
                    ("%file", Value::str(&settings_file)),
                    ("%setting", Value::str("config_sync_directory")),
                ],
            )),
        ),
    }

    // File system.
    let public = settings
        .file_public_path
        .clone()
        .unwrap_or_else(|| "sites/default/files".into());
    let mut directories = vec![resolve(&public)];
    if let Some(private) = settings
        .file_private_path
        .as_deref()
        .filter(|p| !p.as_os_str().is_empty())
    {
        directories.push(resolve(private));
    }
    directories.push(resolve(std::path::Path::new(
        &rupal_file::stream_wrapper::temp_directory(settings),
    )));
    let mut file_system = None;
    for d in &directories {
        let is_dir = d.is_dir();
        if !is_dir || !writable(d) {
            let shown = d.display().to_string();
            let error = if is_dir {
                tr(
                    "The directory %directory is not writable.",
                    &[("%directory", Value::str(&shown))],
                )
            } else {
                tr(
                    "The directory %directory does not exist.",
                    &[("%directory", Value::str(&shown))],
                )
            };
            file_system = Some(
                RuntimeRequirement::new(
                    tr("File system", &[]),
                    tr("Not writable", &[]),
                    Severity::Error,
                )
                .describe(format!(
                    "{error} {}",
                    tr(
                        "You may need to set the correct directory at the <a href=\":admin-file-system\">file system settings page</a> or change the current directory's permissions so that it is writable.",
                        &[(":admin-file-system", Value::str(&ctx.url_path("/admin/config/media/file-system")))],
                    )
                )),
            );
        }
    }
    let default_scheme = rupal_config::DatabaseStorage::cached(conn)
        .read("", "system.file")
        .await
        .map_err(setup)?
        .and_then(|c| {
            c.get("default_scheme")
                .and_then(Value::as_str)
                .map(str::to_owned)
        })
        .unwrap_or_else(|| "public".into());
    push(
        "file system",
        file_system.unwrap_or_else(|| RuntimeRequirement {
            severity: None,
            ..RuntimeRequirement::new(
                tr("File system", &[]),
                if default_scheme == "private" {
                    tr("Writable (<em>private</em> download method)", &[])
                } else {
                    tr("Writable (<em>public</em> download method)", &[])
                },
                Severity::Info,
            )
        }),
    );

    // Database updates (`rupal updatedb`).
    let pending = crate::admin::updates_pending(ctx, request).await?;
    push(
        "update",
        if pending {
            RuntimeRequirement::new(
                tr("Database updates", &[]),
                tr("Out of date", &[]),
                Severity::Error,
            )
            .describe(tr(
                "Some modules have database schema updates to install. You should run <code>rupal updatedb</code> immediately.",
                &[],
            ))
        } else {
            RuntimeRequirement {
                severity: None,
                ..RuntimeRequirement::new(
                    tr("Database updates", &[]),
                    tr("Up to date", &[]),
                    Severity::Info,
                )
            }
        },
    );

    // Update notifications.
    push(
        "update status",
        if ctx.module_exists("update") {
            RuntimeRequirement {
                severity: None,
                ..RuntimeRequirement::new(
                    tr("Update notifications", &[]),
                    tr("Enabled", &[]),
                    Severity::Info,
                )
            }
        } else {
            RuntimeRequirement::new(
                tr("Update notifications", &[]),
                tr("Not enabled", &[]),
                Severity::Warning,
            )
            .describe(tr(
                "Update notifications are not enabled. It is <strong>highly recommended</strong> that you install the Update Status module from the <a href=\":module\">module administration page</a> in order to stay up-to-date on new releases.",
                &[(":module", Value::str(&ctx.url_path("/admin/modules")))],
            ))
        },
    );

    // Password hashing (PHP: the user module's runtime requirement).
    push(
        "password_hashing",
        RuntimeRequirement {
            severity: None,
            value: None,
            ..RuntimeRequirement::new(tr("Password hashing", &[]), "", Severity::Info)
        }
        .describe(tr(
            "Passwords are hashed with the %algorithm algorithm.",
            &[(
                "%algorithm",
                Value::str(rupal_password::PhpPassword::default().algorithm().id()),
            )],
        )),
    );

    // The session cookie's SameSite attribute.
    let samesite = rupal_session::SessionOptions::default()
        .cookie_samesite
        .unwrap_or_default();
    let valid = matches!(samesite.as_str(), "Lax" | "Strict");
    push(
        "php_session_samesite",
        RuntimeRequirement::new(
            tr("SameSite cookie attribute", &[]),
            if samesite.is_empty() {
                tr("Not set", &[])
            } else {
                rupal_component::html::escape(&samesite)
            },
            if valid { Severity::Ok } else { Severity::Warning },
        )
        .describe(tr(
            "This attribute should be explicitly set to Lax, Strict or None. If set to None then the request must be made via HTTPS.",
            &[],
        )),
    );

    // Trusted host patterns.
    push(
        "trusted_host_patterns",
        if settings.trusted_host_patterns.is_empty() {
            RuntimeRequirement::new(
                tr("Trusted Host Settings", &[]),
                tr("Not enabled", &[]),
                Severity::Error,
            )
            .describe(tr(
                "The trusted_host_patterns setting is not configured in %file. This can lead to security vulnerabilities. It is <strong>highly recommended</strong> that you configure this. See <a href=\":url\">Protecting against HTTP HOST Header attacks</a> for more information.",
                &[
                    ("%file", Value::str(&settings_file)),
                    (":url", Value::str("https://www.drupal.org/docs/installing-drupal/trusted-host-settings")),
                ],
            ))
        } else {
            RuntimeRequirement {
                severity: None,
                ..RuntimeRequirement::new(
                    tr("Trusted Host Settings", &[]),
                    tr("Enabled", &[]),
                    Severity::Info,
                )
                .describe(tr(
                    "The trusted_host_patterns setting is set to allow %trusted_host_patterns",
                    &[(
                        "%trusted_host_patterns",
                        Value::str(&settings.trusted_host_patterns.join(", ")),
                    )],
                ))
            }
        },
    );
    Ok(out)
}

/// A `#type link` render array to a route without parameters.
fn link(title: &str, route: &str, wrap: Option<(&str, &str)>, classes: &[&str]) -> Value {
    let mut a = PhpArray::new();
    a.insert("#type", Value::str("link"));
    a.insert("#title", Value::str(title));
    let url = rupal_routing::Url::from_route(route, PhpArray::new(), PhpArray::new());
    a.insert("#url", rupal_theme::values::url_value(&url));
    if let Some((prefix, suffix)) = wrap {
        a.insert("#prefix", Value::str(prefix));
        a.insert("#suffix", Value::str(suffix));
    }
    if !classes.is_empty() {
        let mut attrs = PhpArray::new();
        attrs.insert("class", rupal_form::php::list(classes));
        a.insert("#attributes", Value::Array(attrs));
    }
    Value::Array(a)
}

/// The values of one requirement for the templates: `title`, `value`,
/// `description` (render arrays), `severity_title`, `severity_status`.
fn requirement_value(r: &RuntimeRequirement) -> Value {
    let mut a = PhpArray::new();
    a.insert("title", Value::str(&r.title));
    if let Some(v) = &r.value {
        a.insert("value", v.clone());
    }
    if let Some(d) = &r.description {
        a.insert("description", d.clone());
    }
    let severity = r.severity_or_info();
    a.insert(
        "severity_status",
        Value::str(rupal_page::requirements::status(severity)),
    );
    a.insert("severity_title", Value::str(&severity_label(severity)));
    Value::Array(a)
}

/// The short severity label of a row (for screen readers).
fn severity_label(severity: Severity) -> String {
    match severity {
        Severity::Error => tr("Error", &[]),
        Severity::Warning => tr("Warning", &[]),
        Severity::Ok => tr("OK", &[]),
        Severity::Info => tr("Checked", &[]),
    }
}

/// `RequirementSeverity::title()` of a group.
fn group_title(status: &str) -> String {
    match status {
        "error" => tr("Errors found", &[]),
        "warning" => tr("Warnings found", &[]),
        "ok" => tr("OK", &[]),
        _ => tr("Checked", &[]),
    }
}

/// The `status_report_page` element after its `#pre_render` callbacks.
#[must_use]
pub fn status_report_page(mut requirements: IndexMap<String, RuntimeRequirement>) -> PhpArray {
    // preRenderCounters(): count by severity status (`checked` is Info).
    let mut counts: [(&str, usize, &str, &str); 3] = [
        ("error", 0, "Error", "Errors"),
        ("warning", 0, "Warning", "Warnings"),
        ("checked", 0, "Checked", "Checked"),
    ];
    for r in requirements.values() {
        let status = rupal_page::requirements::status(r.severity_or_info());
        if let Some(c) = counts.iter_mut().find(|c| c.0 == status) {
            c.1 += 1;
        }
    }
    let mut counters = PhpArray::new();
    for (key, amount, one, many) in counts {
        if amount == 0 {
            continue;
        }
        let mut c = PhpArray::new();
        c.insert("#theme", Value::str("status_report_counter"));
        c.insert("#amount", Value::Int(amount as i64));
        c.insert(
            "#text",
            Value::str(&tr(if amount == 1 { one } else { many }, &[])),
        );
        c.insert("#severity", Value::str(key));
        counters.insert(key, Value::Array(c));
    }
    // preRenderGeneralInfo(): the rows of the general information cards
    // (Rupal's build and memory take the PHP card); an Info/OK row leaves
    // the details list.
    let mut general = PhpArray::new();
    general.insert("#theme", Value::str("status_report_general_info"));
    for (key, var) in [
        ("cron", "#cron"),
        ("drupal", "#drupal"),
        ("webserver", "#webserver"),
        ("database_system", "#database_system"),
        ("database_system_version", "#database_system_version"),
        ("rupal_build", "#php"),
        ("rupal_memory", "#php_memory_limit"),
    ] {
        let Some(r) = requirements.get(key) else {
            continue;
        };
        let mut value = requirement_value(r);
        if key == "cron"
            && let (Value::Array(v), Some(Value::Array(desc))) = (&mut value, &r.description)
        {
            // The "Run cron" link becomes a small primary button.
            let mut desc = desc.clone();
            if let Some(Value::Array(run)) = desc.get("run_cron").cloned() {
                let mut run = run;
                let mut attrs = PhpArray::new();
                attrs.insert(
                    "class",
                    rupal_form::php::list(&[
                        "button",
                        "button--small",
                        "button--primary",
                        "r-status-info__run-cron",
                    ]),
                );
                run.insert("#attributes", Value::Array(attrs));
                run.remove("#prefix");
                run.remove("#suffix");
                desc.remove("run_cron");
                v.insert("run_cron", Value::Array(run));
            }
            v.insert("description", Value::Array(desc));
        }
        general.insert(var, value);
        if matches!(r.severity_or_info(), Severity::Info | Severity::Ok) {
            requirements.shift_remove(key);
        }
    }
    // preRenderRequirements() + preRenderGroupRequirements(): groups in the
    // order error, warning, checked (OK rows are grouped as checked).
    let mut groups: IndexMap<&str, PhpArray> = IndexMap::new();
    for status in ["error", "warning", "checked"] {
        groups.insert(status, PhpArray::new());
    }
    for (key, r) in &requirements {
        let status = match r.severity_or_info() {
            Severity::Ok | Severity::Info => "checked",
            s => rupal_page::requirements::status(s),
        };
        if let Some(items) = groups.get_mut(status) {
            items.insert(key.as_str(), requirement_value(r));
        }
    }
    let mut grouped = PhpArray::new();
    for (status, items) in groups {
        if items.is_empty() {
            continue;
        }
        let mut g = PhpArray::new();
        g.insert("title", Value::str(&group_title(status)));
        g.insert("type", Value::str(status));
        g.insert("items", Value::Array(items));
        grouped.insert(status, Value::Array(g));
    }
    let mut report = PhpArray::new();
    report.insert("#theme", Value::str("status_report_grouped"));
    report.insert("#grouped_requirements", Value::Array(grouped));
    let mut attached = PhpArray::new();
    attached.insert("library", rupal_form::php::list(&["system/status.report"]));
    report.insert("#attached", Value::Array(attached));

    let mut page = PhpArray::new();
    page.insert("#theme", Value::str("status_report_page"));
    page.insert("#counters", Value::Array(counters));
    page.insert("#general_info", Value::Array(general));
    page.insert("#requirements", Value::Array(report));
    page
}

/// `SystemInfoController::status()` (`system.status`).
#[plugin(Controller, id = "Drupal\\system\\Controller\\SystemInfoController.status", definition = ControllerDefinition {
    callable: Cow::Borrowed("Drupal\\system\\Controller\\SystemInfoController::status"),
})]
#[derive(Debug)]
pub struct StatusReport;

impl CreatePlugin<Controller> for StatusReport {
    fn create(_args: CreateArgs<'_, Controller>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

impl HtmlController for StatusReport {
    fn main_content(&self, _ctx: &PageContext) -> Result<MainContent, PageError> {
        Err(PageError::NotImplemented(
            "the status report needs the request".into(),
        ))
    }

    fn handle<'a>(
        &'a self,
        ctx: &'a PageContext,
        request: &'a Arc<ControllerRequest>,
    ) -> ControllerFuture<'a> {
        Box::pin(async move {
            let requirements = rupal_page::requirements::list_requirements(ctx, request).await?;
            let page = status_report_page(requirements);
            let mut element = Element::from_php(&page)?;
            // The report shows live values (cron, memory, uptime).
            element.cache_mut().max_age = Some(rupal_cache::MaxAge::Seconds(0));
            Ok(ControllerResponse::Page(Box::new(MainContent {
                parameters: Vec::new(),
                element,
                title: None,
            })))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn req(title: &str, severity: Option<Severity>) -> RuntimeRequirement {
        RuntimeRequirement {
            severity,
            ..RuntimeRequirement::new(title, "v", Severity::Info)
        }
    }

    #[test]
    fn counters_general_info_and_groups() {
        let mut m = IndexMap::new();
        m.insert("drupal".to_owned(), req("Rupal", Some(Severity::Info)));
        m.insert("cron".to_owned(), req("Cron", Some(Severity::Warning)));
        m.insert("a".to_owned(), req("A", Some(Severity::Error)));
        m.insert("b".to_owned(), req("B", Some(Severity::Ok)));
        m.insert("c".to_owned(), req("C", None));
        let page = status_report_page(m);
        let counters = page.get("#counters").and_then(Value::as_array).unwrap();
        let amount = |k: &str| {
            counters
                .get(k)
                .and_then(|c| c.get("#amount"))
                .and_then(Value::as_int)
        };
        // OK rows are not counted (PHP's `status()` is "ok").
        assert_eq!(
            (amount("error"), amount("warning"), amount("checked")),
            (Some(1), Some(1), Some(2))
        );
        let general = page.get("#general_info").and_then(Value::as_array).unwrap();
        assert!(general.get("#drupal").is_some() && general.get("#cron").is_some());
        let groups = page
            .get("#requirements")
            .and_then(|r| r.get("#grouped_requirements"))
            .and_then(Value::as_array)
            .unwrap();
        let keys = |g: &str| -> Vec<String> {
            groups
                .get(g)
                .and_then(|g| g.get("items"))
                .and_then(Value::as_array)
                .map(|i| {
                    i.iter()
                        .map(|(k, _)| String::from_utf8_lossy(&k.to_php_string()).into_owned())
                        .collect()
                })
                .unwrap_or_default()
        };
        // The Info "drupal" row moved to the general info; the warning
        // "cron" row stays in the list too.
        assert_eq!(keys("error"), ["a"]);
        assert_eq!(keys("warning"), ["cron"]);
        assert_eq!(keys("checked"), ["b", "c"]);
        assert_eq!(
            groups
                .iter()
                .map(|(k, _)| String::from_utf8_lossy(&k.to_php_string()).into_owned())
                .collect::<Vec<_>>(),
            ["error", "warning", "checked"]
        );
    }

    #[test]
    fn sizes() {
        assert_eq!(format_size(512), "512 bytes");
        assert_eq!(format_size(1536), "1.5 KB");
        assert_eq!(format_size(52 * 1024 * 1024), "52 MB");
    }
}
