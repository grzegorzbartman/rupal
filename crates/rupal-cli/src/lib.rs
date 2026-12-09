//! The `rupal` command line tool.
//!
//! - `rupal status`: site status from the database of a PHP Drupal 12 site or a Rupal site.
//! - `rupal sql:query <sql>`: run one SQL statement.
//! - `rupal config:get <name>`: one config object from the `config` table, as JSON.
//!
//! Settings come from `--settings` (a `settings.php` or `settings.toml`) and
//! the `RUPAL_*` environment variables (`RUPAL_DATABASE_URL` overrides the
//! connection; use it when the host in `settings.php` is only valid inside DDEV).

pub mod catalog;
pub mod config_sync;
mod inspect;
pub mod migrate;
pub mod pm;
pub mod recipe;
pub mod route;
pub mod theme;

pub use inspect::config_inspect;

use anyhow::{Context, Result, anyhow};
use rupal_database::{Args, Connection, ConnectionOptions};
use rupal_kernel::{CoreExtension, DatabaseInfo, Driver, Settings};
use rupal_php_compat::{UnserializeOptions, Value, unserialize_with};
use std::path::Path;

/// Loads settings from a file and the environment.
pub fn load_settings(path: Option<&Path>) -> Result<Settings> {
    let mut settings = Settings::default();
    if let Some(path) = path {
        let text =
            std::fs::read_to_string(path).with_context(|| format!("read {}", path.display()))?;
        if path.extension().is_some_and(|e| e == "php") {
            let php = rupal_php_compat::read_settings_php(&text);
            settings = Settings::from_settings_php(&php)?;
        } else {
            settings.apply_toml(&text)?;
        }
        settings.source_path =
            Some(std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf()));
    }
    let vars: Vec<(String, String)> = std::env::vars()
        .filter(|(k, _)| k.starts_with("RUPAL_"))
        .collect();
    settings.apply_env(vars.iter().map(|(k, v)| (k.as_str(), v.as_str())))?;
    Ok(settings)
}

/// The sqlx URL for a connection.
pub fn database_url(db: &DatabaseInfo) -> String {
    let auth = if db.username.is_empty() {
        String::new()
    } else {
        format!("{}:{}@", db.username, db.password)
    };
    let port = db.port.map(|p| format!(":{p}")).unwrap_or_default();
    match db.driver {
        Driver::Mysql => format!("mysql://{auth}{}{port}/{}", db.host, db.database),
        Driver::Pgsql => format!("postgres://{auth}{}{port}/{}", db.host, db.database),
        Driver::Sqlite => format!("sqlite://{}", db.database),
    }
}

/// Opens the default connection.
pub async fn connect(settings: &Settings) -> Result<Connection> {
    let db = settings.default_database()?;
    let options = ConnectionOptions {
        prefix: db.prefix.clone(),
        max_connections: Some(2),
    };
    Connection::connect(&database_url(db), options)
        .await
        .map_err(|e| anyhow!("connect to {:?} database {:?}: {e}", db.driver, db.database))
}

/// `rupal serve`: boots the HTTP layer on the site's database and serves it.
pub async fn serve(
    settings: Settings,
    site_root: Option<std::path::PathBuf>,
    listen: &str,
    debug_login: bool,
    extension_poll: std::time::Duration,
) -> Result<()> {
    let db = settings.default_database()?;
    let conn = Connection::connect(
        &database_url(db),
        ConnectionOptions {
            prefix: db.prefix.clone(),
            max_connections: Some(16),
        },
    )
    .await
    .map_err(|e| anyhow!("connect to {:?} database {:?}: {e}", db.driver, db.database))?;
    let options = rupal_http::SiteOptions {
        site_root,
        debug_login,
        ..rupal_http::SiteOptions::default()
    };
    let live = rupal_http::LiveSite::boot(settings, std::sync::Arc::new(conn), options).await?;
    let site = live.site();
    let unsupported = unsupported_modules(site.missing_modules());
    if !unsupported.is_empty() {
        return Err(anyhow!(
            "enabled modules that Rupal does not have: {} (not compiled in and not core modules \
             of Drupal 12). Their hooks, access hooks included, would be ignored; Rupal does \
             not serve this site (docs/security/review-2026-12.md, S-02)",
            unsupported.join(", ")
        ));
    }
    let listener = tokio::net::TcpListener::bind(listen)
        .await
        .with_context(|| format!("listen on {listen}"))?;
    eprintln!(
        "rupal serve: http://{listen} ({} routes, {} enabled modules, {} not compiled in{})",
        site.routes().len(),
        site.enabled_modules().len(),
        site.missing_modules().len(),
        if debug_login { ", DEBUG LOGIN ON" } else { "" }
    );
    // Without page assembly every HTML route answers 501 "controller".
    if let Some(e) = site.page_error() {
        eprintln!("rupal serve: HTML pages are not served (501): {e}");
    }
    // Without menu definitions menu blocks and local tasks answer 501.
    if let Some(e) = site.menu_error() {
        eprintln!("rupal serve: menu blocks and local tasks are not served (501): {e}");
    }
    drop(site);
    live.set_guard(Box::new(move |site| {
        let unsupported = unsupported_modules(site.missing_modules());
        if unsupported.is_empty() {
            Ok(())
        } else {
            Err(format!(
                "enabled modules that Rupal does not have: {} (S-02)",
                unsupported.join(", ")
            ))
        }
    }));
    // Module install and uninstall at runtime: a changed
    // `core.extension` boots a new site and swaps it in.
    if !extension_poll.is_zero() {
        live.watch(extension_poll);
    }
    live.serve(listener).await?;
    Ok(())
}

/// The enabled modules in `missing` (not compiled into this binary) that
/// are not a core module or profile of Drupal 12.0.0-rc1 (the declared core
/// extensions of `rupal-extension`; a core profile's
/// own modules such as demo_umami_content count).
/// Rupal ignores the hooks of a module it does not have; for a contrib or
/// custom module these can be access hooks (`hook_node_grants()`,
/// `hook_entity_access()`), so `rupal serve` refuses such a site.
#[must_use]
pub fn unsupported_modules(missing: &[String]) -> Vec<String> {
    let is_core = |name: &str| {
        rupal_extension::core().iter().any(|e| {
            e.name == name
                && matches!(
                    e.kind,
                    rupal_extension::ExtensionKind::Module
                        | rupal_extension::ExtensionKind::Profile
                )
        })
    };
    missing
        .iter()
        .filter(|name| !is_core(name))
        .cloned()
        .collect()
}

/// Reads one config object (`config` table, collection `''`) as PHP data.
pub async fn config_get(conn: &Connection, name: &str) -> Result<Option<Value>> {
    let args: Args = [(":name", name)].into_iter().collect();
    let data = conn
        .fetch_field(
            "SELECT data FROM {config} WHERE collection = '' AND name = :name",
            &args,
        )
        .await?;
    let Some(data) = data else { return Ok(None) };
    let bytes = match data {
        rupal_database::Value::Bytes(b) => b,
        rupal_database::Value::Str(s) => s.into_bytes(),
        _ => return Err(anyhow!("config {name}: data is not text")),
    };
    // Config data holds arrays and scalars only: no class allowlist.
    let value = unserialize_with(&bytes, &UnserializeOptions::default())
        .map_err(|e| anyhow!("config {name}: {e}"))?;
    Ok(Some(value))
}

/// The site status.
#[derive(Debug, Clone, PartialEq)]
pub struct Status {
    /// Database driver.
    pub driver: Driver,
    /// Database name.
    pub database: String,
    /// `system.site:name`.
    pub site_name: Option<String>,
    /// `core.extension:profile`.
    pub profile: Option<String>,
    /// `system.theme:default`.
    pub default_theme: Option<String>,
    /// `system.theme:admin`.
    pub admin_theme: Option<String>,
    /// Enabled modules in module list order (weight, then name).
    pub modules: Vec<String>,
    /// Enabled themes.
    pub themes: Vec<String>,
}

fn text(v: Option<&Value>, key: &str) -> Option<String> {
    match v {
        Some(Value::Array(a)) => a
            .get(rupal_php_compat::ArrayKey::str(key))
            .and_then(Value::as_str)
            .map(str::to_string),
        _ => None,
    }
}

/// Reads `core.extension` from the `config` table.
pub async fn core_extension(conn: &Connection) -> Result<CoreExtension> {
    let ext = config_get(conn, "core.extension")
        .await?
        .ok_or_else(|| anyhow!("no config core.extension: is Drupal installed?"))?;
    Ok(CoreExtension::from_php(&ext)?)
}

/// Reads the site status from the database.
pub async fn status(settings: &Settings, conn: &Connection) -> Result<Status> {
    let db = settings.default_database()?;
    let ext = config_get(conn, "core.extension")
        .await?
        .ok_or_else(|| anyhow!("no config core.extension: is Drupal installed?"))?;
    let ext = CoreExtension::from_php(&ext)?;
    let site = config_get(conn, "system.site").await?;
    let theme = config_get(conn, "system.theme").await?;
    Ok(Status {
        driver: db.driver,
        database: db.database.clone(),
        site_name: text(site.as_ref(), "name"),
        profile: ext.profile().map(str::to_string),
        default_theme: text(theme.as_ref(), "default"),
        admin_theme: text(theme.as_ref(), "admin"),
        modules: ext.modules().iter().map(|(n, _)| n.clone()).collect(),
        themes: ext.themes().iter().map(|(n, _)| n.clone()).collect(),
    })
}

/// Names of the cache bin tables (`cache_*`) in the database.
pub async fn cache_tables(conn: &Connection) -> Result<Vec<String>> {
    Ok(rupal_update::flush::cache_tables(conn).await?)
}

/// `cache:rebuild` (first version): empties all cache bins and the cache tag
/// checksums (`rupal_update::flush::drupal_flush_all_caches()`). Drupal (PHP
/// or Rupal) rebuilds the content on the next request. The router and the
/// container are rebuilt from the emptied bins.
pub async fn cache_rebuild(conn: &Connection) -> Result<Vec<String>> {
    Ok(rupal_update::flush::drupal_flush_all_caches(conn).await?)
}

/// Converts PHP data to JSON (for `config:get`).
pub fn php_to_json(v: &Value) -> serde_json::Value {
    use serde_json::Value as J;
    match v {
        Value::Null => J::Null,
        Value::Bool(b) => J::Bool(*b),
        Value::Int(n) => J::from(*n),
        Value::Float(f) => serde_json::Number::from_f64(*f).map_or(J::Null, J::Number),
        Value::String(b) => J::String(String::from_utf8_lossy(b).into_owned()),
        Value::Array(a) => {
            let list = a
                .iter()
                .enumerate()
                .all(|(i, (k, _))| *k == rupal_php_compat::ArrayKey::Int(i as i64));
            if list {
                J::Array(a.iter().map(|(_, v)| php_to_json(v)).collect())
            } else {
                J::Object(
                    a.iter()
                        .map(|(k, v)| {
                            (
                                String::from_utf8_lossy(&k.to_php_string()).into_owned(),
                                php_to_json(v),
                            )
                        })
                        .collect(),
                )
            }
        }
        other => J::String(format!("{other:?}")),
    }
}

/// The demo content of a profile with Rupal's defaults:
/// `demo_umami` imports Rupal's own recipes, articles, page,
/// terms, media, pictures and blocks (`rupal_module_demo_umami::CONTENT`)
/// with the default content importer of recipes, as the administrator, the
/// files copied to `public_files`. `None` for a profile without demo
/// content; else the number of content documents.
///
/// # Errors
///
/// The importer's errors (an invalid entity, a missing public files folder).
pub async fn import_profile_content(
    conn: &std::sync::Arc<rupal_database::Connection>,
    profile: &str,
    langcode: &str,
    public_files: Option<std::path::PathBuf>,
) -> anyhow::Result<Option<usize>> {
    let (files, translations) = match profile {
        "demo_umami" => (
            rupal_module_demo_umami::CONTENT,
            rupal_module_demo_umami::translations(),
        ),
        _ => return Ok(None),
    };
    let finder = rupal_recipe::content::Finder::from_memory(
        std::path::Path::new("modules/demo_umami/content"),
        files,
    )?;
    let count = finder.data.len();
    rupal_recipe::content::Importer::new(conn, langcode)
        .with_public_files(public_files)
        .import(&finder)
        .await?;
    // `locale:import <langcode> <file>` of the profile's own strings, then
    // the config translations of the shipped config (locale's config step).
    use rupal_module_locale::import;
    for (langcode, po) in &translations {
        let options = import::ImportOptions::defaults(conn, langcode).await?;
        let source = import::LogSource {
            location: format!("profiles/{profile}/translations/"),
            ip: "127.0.0.1".into(),
            timestamp: std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(0)),
            uid: 0,
        };
        let mut manager = rupal_module_locale::config::LocaleConfigManager::load(conn).await?;
        import::import_po(
            conn,
            &format!("profiles/{profile}/translations/{profile}.{langcode}"),
            po.clone().into_bytes(),
            &options,
            &source,
            Some(&mut manager),
        )
        .await?;
        import::config_batch(conn, &mut manager, &[(*langcode).to_owned()], &source).await?;
    }
    Ok(Some(count))
}
