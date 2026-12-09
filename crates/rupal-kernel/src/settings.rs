//! Site settings (decision: `settings.toml` replaces `settings.php`).
//!
//! Sources, in this order (a later source overrides an earlier one):
//! 1. `settings.php` of an existing Drupal site, read with
//!    [`rupal_php_compat::read_settings_php`] (literal assignments only).
//! 2. `settings.toml`.
//! 3. Environment variables `RUPAL_DATABASE_URL`, `RUPAL_HASH_SALT`,
//!    `RUPAL_CONFIG_SYNC_DIRECTORY`, `RUPAL_PARITY_CLOCK`,
//!    `RUPAL_UPLOAD_MAX_FILESIZE`, `RUPAL_POST_MAX_SIZE`, `RUPAL_MAX_FILE_UPLOADS`.

use rupal_php_compat::{ArrayKey, SettingsPhp, Skipped, Value};
use serde::Deserialize;
use std::collections::BTreeMap;
use std::fmt;
use std::path::PathBuf;

/// A database driver that Rupal supports.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Driver {
    /// MySQL 8.0 and MariaDB 10.11.
    Mysql,
    /// PostgreSQL 18.
    Pgsql,
    /// SQLite 3.45.
    Sqlite,
}

impl Driver {
    /// Reads a Drupal driver name or driver namespace
    /// (`mysql`, `Drupal\mysql\Driver\Database\mysql`, ...).
    pub fn from_drupal(name: &str) -> Option<Self> {
        let last = name.rsplit('\\').next().unwrap_or(name);
        match last.to_ascii_lowercase().as_str() {
            "mysql" | "mariadb" => Some(Self::Mysql),
            "pgsql" | "postgres" | "postgresql" => Some(Self::Pgsql),
            "sqlite" => Some(Self::Sqlite),
            _ => None,
        }
    }
}

/// One database connection (`$databases[key][target]`).
#[derive(Clone, PartialEq, Eq, Deserialize)]
pub struct DatabaseInfo {
    /// The driver.
    pub driver: Driver,
    /// Database name, or the file path for SQLite.
    pub database: String,
    /// User name.
    #[serde(default)]
    pub username: String,
    /// Password. `Debug` does not show it.
    #[serde(default)]
    pub password: String,
    /// Host name.
    #[serde(default)]
    pub host: String,
    /// Port. `None` means the driver default.
    #[serde(default)]
    pub port: Option<u16>,
    /// Table prefix.
    #[serde(default)]
    pub prefix: String,
}

impl fmt::Debug for DatabaseInfo {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("DatabaseInfo")
            .field("driver", &self.driver)
            .field("database", &self.database)
            .field("username", &self.username)
            .field("password", &"[redacted]")
            .field("host", &self.host)
            .field("port", &self.port)
            .field("prefix", &self.prefix)
            .finish()
    }
}

impl DatabaseInfo {
    /// Reads a URL: `mysql://user:pass@host:3306/db`, `pgsql://...`, `sqlite://path/to/file`.
    pub fn from_url(url: &str) -> Result<Self, SettingsError> {
        let bad = || SettingsError::BadDatabaseUrl(url.to_string());
        let (scheme, rest) = url.split_once("://").ok_or_else(bad)?;
        let driver = Driver::from_drupal(scheme).ok_or_else(bad)?;
        if driver == Driver::Sqlite {
            return Ok(Self {
                driver,
                database: rest.to_string(),
                username: String::new(),
                password: String::new(),
                host: String::new(),
                port: None,
                prefix: String::new(),
            });
        }
        let (auth, host_db) = rest.rsplit_once('@').unwrap_or(("", rest));
        let (username, password) = auth.split_once(':').unwrap_or((auth, ""));
        let (host_port, database) = host_db.split_once('/').ok_or_else(bad)?;
        let (host, port) = match host_port.rsplit_once(':') {
            Some((h, p)) => (h, Some(p.parse::<u16>().map_err(|_| bad())?)),
            None => (host_port, None),
        };
        Ok(Self {
            driver,
            database: database.to_string(),
            username: username.to_string(),
            password: password.to_string(),
            host: host.to_string(),
            port,
            prefix: String::new(),
        })
    }
}

/// Site settings.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Settings {
    /// `$databases[key][target]`, for example `["default"]["default"]`.
    pub databases: BTreeMap<String, BTreeMap<String, DatabaseInfo>>,
    /// `$settings['hash_salt']`.
    pub hash_salt: String,
    /// `$settings['config_sync_directory']`.
    pub config_sync_directory: Option<PathBuf>,
    /// `$settings['file_public_path']`. Default: `sites/default/files`.
    pub file_public_path: Option<PathBuf>,
    /// `$settings['file_private_path']`.
    pub file_private_path: Option<PathBuf>,
    /// `$settings['file_temp_path']`.
    pub file_temp_path: Option<PathBuf>,
    /// `$settings['file_public_base_url']`: base URL of public files
    /// (default: `$base_url/<file_public_path>`).
    pub file_public_base_url: Option<String>,
    /// `$settings['rupal_release_feed_url']`: the base URL of the Rupal
    /// release feed. Set, the update module lists the
    /// project `rupal` and fetches `<url>/rupal/current`. Default: none (no
    /// Rupal project, as PHP Drupal).
    pub rupal_release_feed_url: Option<String>,
    /// `$settings['file_assets_path']`: directory of optimized CSS/JS
    /// (`assets://`). Default: the public files path.
    pub file_assets_path: Option<PathBuf>,
    /// `$settings['file_chmod_directory']`. Default (`None`): `0o775`.
    pub file_chmod_directory: Option<u32>,
    /// `$settings['file_chmod_file']`. Default (`None`): `0o664`.
    pub file_chmod_file: Option<u32>,
    /// `$settings['tempstore_expire']` in seconds. Default (`None`): 604800.
    pub tempstore_expire: Option<i64>,
    /// `$settings['session_write_interval']` in seconds: an unchanged session
    /// is written at most this often. Default (`None`): 180.
    pub session_write_interval: Option<i64>,
    /// `$settings['http_client_config']`: options of the HTTP client.
    pub http_client_config: HttpClientConfig,
    /// `$settings['trusted_host_patterns']`.
    pub trusted_host_patterns: Vec<String>,
    /// `$settings['rupal_parity_clock']`: fixed time for the parity harness.
    pub parity_clock: Option<i64>,
    /// `$settings['rupal_parity_automated_cron']`: with a parity clock,
    /// automated_cron runs only when this is TRUE (a
    /// fixed clock keeps `system.cron_last` in the past, so PHP runs cron
    /// at the end of every request).
    pub parity_automated_cron: bool,
    /// `$settings['update_free_access']`: `update.php` without the
    /// `administer software updates` permission (`UpdateAccessCheck`).
    pub update_free_access: bool,
    /// The `php.ini` upload limits that PHP Drupal reads with `ini_get()`.
    pub upload_limits: UploadLimits,
    /// Statements of `settings.php` that the reader did not run.
    pub skipped_php: Vec<Skipped>,
    /// `$config`: the config overrides of `settings.php`
    /// (`ConfigFormBase::checkConfigOverrides()`).
    pub config_overrides: rupal_php_compat::PhpArray,
    /// The settings file these settings were read from (`settings.php` or
    /// `settings.toml`; `None`: environment only). The status report checks
    /// that it is not writable ("Configuration files").
    pub source_path: Option<PathBuf>,
}

/// The `php.ini` limits of request bodies. Rupal has
/// no `php.ini`: the values come from `$settings['rupal_upload_max_filesize']`,
/// `$settings['rupal_post_max_size']`, `$settings['rupal_max_file_uploads']`
/// (PHP shorthand like `100M`), the same keys without `rupal_` in
/// `settings.toml`, or `RUPAL_UPLOAD_MAX_FILESIZE`, `RUPAL_POST_MAX_SIZE`,
/// `RUPAL_MAX_FILE_UPLOADS`. Defaults are PHP's built-in defaults.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UploadLimits {
    /// `upload_max_filesize` in bytes (PHP default `2M`).
    pub upload_max_filesize: u64,
    /// `post_max_size` in bytes (PHP default `8M`); 0 means no limit.
    pub post_max_size: u64,
    /// `max_file_uploads` (PHP default 20).
    pub max_file_uploads: usize,
}

impl Default for UploadLimits {
    fn default() -> Self {
        Self {
            upload_max_filesize: 2 * 1024 * 1024,
            post_max_size: 8 * 1024 * 1024,
            max_file_uploads: 20,
        }
    }
}

impl UploadLimits {
    /// `Environment::getUploadMaxSize()`: the smaller of `upload_max_filesize`
    /// and a non-zero `post_max_size`.
    pub fn upload_max_size(&self) -> u64 {
        if self.post_max_size > 0 && self.post_max_size < self.upload_max_filesize {
            self.post_max_size
        } else {
            self.upload_max_filesize
        }
    }
}

/// PHP's `ini` quantity parser (`zend_ini_parse_quantity()`, as
/// `Bytes::toNumber()` reads it): a number with an optional `K`, `M` or `G`
/// suffix (powers of 1024). `None` for text without a leading number.
pub fn parse_ini_quantity(text: &str) -> Option<u64> {
    let t = text.trim();
    let digits = t.bytes().take_while(u8::is_ascii_digit).count();
    if digits == 0 {
        return None;
    }
    let n: u64 = t[..digits].parse().ok()?;
    let factor = match t[digits..]
        .trim()
        .chars()
        .next()
        .map(|c| c.to_ascii_lowercase())
    {
        None => 1,
        Some('k') => 1024,
        Some('m') => 1024 * 1024,
        Some('g') => 1024 * 1024 * 1024,
        Some(_) => return None,
    };
    n.checked_mul(factor)
}

/// `$settings['http_client_config']` (Guzzle request options that Drupal
/// merges into the default client configuration). Only the keys below are
/// read; others are reported in [`HttpClientConfig::unsupported`].
#[derive(Debug, Clone, PartialEq, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HttpClientConfig {
    /// `timeout` in seconds (Drupal default: 30).
    pub timeout: Option<f64>,
    /// `connect_timeout` in seconds (Guzzle default: none).
    pub connect_timeout: Option<f64>,
    /// `proxy`: `http`, `https` and `no` (hosts without proxy).
    #[serde(default)]
    pub proxy: HttpProxyConfig,
    /// `verify`: check TLS certificates (default: true).
    pub verify: Option<bool>,
    /// `headers.User-Agent`: replaces the default user agent.
    pub user_agent: Option<String>,
    /// Keys of `settings.php` that Rupal does not support (not in TOML).
    #[serde(skip)]
    pub unsupported: Vec<String>,
}

/// `$settings['http_client_config']['proxy']`.
#[derive(Debug, Clone, PartialEq, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HttpProxyConfig {
    /// Proxy URL for `http://` requests.
    pub http: Option<String>,
    /// Proxy URL for `https://` requests.
    pub https: Option<String>,
    /// Hosts that are reached without the proxy.
    #[serde(default)]
    pub no: Vec<String>,
}

/// An error in the settings.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum SettingsError {
    /// The database URL is not valid.
    #[error("invalid database URL: {0}")]
    BadDatabaseUrl(String),
    /// `settings.toml` is not valid.
    #[error("invalid settings.toml: {0}")]
    BadToml(String),
    /// A value has the wrong type.
    #[error("invalid value for {key}: {reason}")]
    BadValue {
        /// The setting name.
        key: String,
        /// What is wrong.
        reason: String,
    },
    /// No default database connection.
    #[error("no database connection databases.default.default")]
    NoDefaultDatabase,
}

#[derive(Debug, Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct TomlSettings {
    #[serde(default)]
    databases: BTreeMap<String, BTreeMap<String, DatabaseInfo>>,
    hash_salt: Option<String>,
    config_sync_directory: Option<PathBuf>,
    file_public_path: Option<PathBuf>,
    file_private_path: Option<PathBuf>,
    file_temp_path: Option<PathBuf>,
    trusted_host_patterns: Option<Vec<String>>,
    parity_clock: Option<i64>,
    upload_max_filesize: Option<String>,
    post_max_size: Option<String>,
    max_file_uploads: Option<usize>,
    file_public_base_url: Option<String>,
    rupal_release_feed_url: Option<String>,
    file_assets_path: Option<PathBuf>,
    file_chmod_directory: Option<u32>,
    file_chmod_file: Option<u32>,
    tempstore_expire: Option<i64>,
    session_write_interval: Option<i64>,
    http_client_config: Option<HttpClientConfig>,
}

fn as_text(v: &Value) -> Option<String> {
    match v {
        Value::String(b) => Some(String::from_utf8_lossy(b).into_owned()),
        Value::Int(n) => Some(n.to_string()),
        _ => None,
    }
}

fn get<'a>(v: &'a Value, key: &str) -> Option<&'a Value> {
    match v {
        Value::Array(a) => a.get(ArrayKey::str(key)),
        _ => None,
    }
}

impl Settings {
    /// Reads the values of a Drupal `settings.php` (see [`rupal_php_compat::read_settings_php`]).
    pub fn from_settings_php(php: &SettingsPhp) -> Result<Self, SettingsError> {
        let mut out = Self {
            skipped_php: php.skipped.clone(),
            config_overrides: match php.var("config") {
                Some(Value::Array(a)) => a.clone(),
                _ => rupal_php_compat::PhpArray::new(),
            },
            ..Self::default()
        };
        if let Some(Value::Array(keys)) = php.var("databases") {
            for (key, targets) in keys.iter() {
                let Value::Array(targets) = targets else {
                    continue;
                };
                for (target, info) in targets.iter() {
                    let text = |k: &str| get(info, k).and_then(as_text).unwrap_or_default();
                    let driver_name = get(info, "driver").and_then(as_text).unwrap_or_default();
                    let driver = Driver::from_drupal(&driver_name).ok_or_else(|| {
                        SettingsError::BadValue {
                            key: "databases.driver".to_string(),
                            reason: format!("unknown driver `{driver_name}`"),
                        }
                    })?;
                    let port = match get(info, "port").and_then(as_text) {
                        Some(p) if !p.is_empty() => {
                            Some(p.parse::<u16>().map_err(|_| SettingsError::BadValue {
                                key: "databases.port".to_string(),
                                reason: format!("`{p}` is not a port"),
                            })?)
                        }
                        _ => None,
                    };
                    let db = DatabaseInfo {
                        driver,
                        database: text("database"),
                        username: text("username"),
                        password: text("password"),
                        host: text("host"),
                        port,
                        prefix: text("prefix"),
                    };
                    out.databases
                        .entry(key_text(key))
                        .or_default()
                        .insert(key_text(target), db);
                }
            }
        }
        let setting = |name: &str| php.setting(name);
        out.hash_salt = setting("hash_salt").and_then(as_text).unwrap_or_default();
        out.config_sync_directory = setting("config_sync_directory")
            .and_then(as_text)
            .map(PathBuf::from);
        out.file_public_path = setting("file_public_path")
            .and_then(as_text)
            .map(PathBuf::from);
        out.file_private_path = setting("file_private_path")
            .and_then(as_text)
            .map(PathBuf::from);
        out.file_temp_path = setting("file_temp_path")
            .and_then(as_text)
            .map(PathBuf::from);
        if let Some(Value::Array(list)) = setting("trusted_host_patterns") {
            out.trusted_host_patterns = list.iter().filter_map(|(_, v)| as_text(v)).collect();
        }
        out.parity_clock = match setting("rupal_parity_clock") {
            Some(Value::Int(n)) => Some(*n),
            _ => None,
        };
        out.parity_automated_cron = matches!(
            setting("rupal_parity_automated_cron"),
            Some(Value::Bool(true) | Value::Int(1))
        );
        out.update_free_access = setting("update_free_access").is_some_and(|v| match v {
            Value::Bool(b) => *b,
            Value::Int(n) => *n != 0,
            Value::Null => false,
            other => as_text(other).is_some_and(|t| !t.is_empty() && t != "0"),
        });
        let quantity = |name: &str| match setting(name) {
            Some(Value::Int(n)) => u64::try_from(*n).ok(),
            Some(v) => as_text(v).and_then(|t| parse_ini_quantity(&t)),
            None => None,
        };
        if let Some(n) = quantity("rupal_upload_max_filesize") {
            out.upload_limits.upload_max_filesize = n;
        }
        if let Some(n) = quantity("rupal_post_max_size") {
            out.upload_limits.post_max_size = n;
        }
        if let Some(n) = quantity("rupal_max_file_uploads") {
            out.upload_limits.max_file_uploads = usize::try_from(n).unwrap_or(usize::MAX);
        }
        out.file_public_base_url = setting("file_public_base_url").and_then(as_text);
        out.rupal_release_feed_url = setting("rupal_release_feed_url")
            .and_then(as_text)
            .filter(|u| !u.is_empty());
        out.file_assets_path = setting("file_assets_path")
            .and_then(as_text)
            .map(PathBuf::from);
        let mode = |name: &str| match setting(name) {
            Some(Value::Int(n)) => u32::try_from(*n).ok(),
            _ => None,
        };
        out.file_chmod_directory = mode("file_chmod_directory");
        out.file_chmod_file = mode("file_chmod_file");
        out.tempstore_expire = match setting("tempstore_expire") {
            Some(Value::Int(n)) => Some(*n),
            _ => None,
        };
        out.session_write_interval = match setting("session_write_interval") {
            Some(Value::Int(n)) => Some(*n),
            _ => None,
        };
        if let Some(config) = setting("http_client_config") {
            out.http_client_config = http_client_config_from_php(config);
        }
        Ok(out)
    }

    /// Applies `settings.toml` over the current values.
    pub fn apply_toml(&mut self, text: &str) -> Result<(), SettingsError> {
        let t: TomlSettings =
            toml::from_str(text).map_err(|e| SettingsError::BadToml(e.to_string()))?;
        for (key, targets) in t.databases {
            self.databases.entry(key).or_default().extend(targets);
        }
        if let Some(v) = t.hash_salt {
            self.hash_salt = v;
        }
        if t.config_sync_directory.is_some() {
            self.config_sync_directory = t.config_sync_directory;
        }
        if t.file_public_path.is_some() {
            self.file_public_path = t.file_public_path;
        }
        if t.file_private_path.is_some() {
            self.file_private_path = t.file_private_path;
        }
        if t.file_temp_path.is_some() {
            self.file_temp_path = t.file_temp_path;
        }
        if let Some(v) = t.trusted_host_patterns {
            self.trusted_host_patterns = v;
        }
        if t.parity_clock.is_some() {
            self.parity_clock = t.parity_clock;
        }
        let quantity = |key: &str, v: &str| {
            parse_ini_quantity(v).ok_or_else(|| SettingsError::BadValue {
                key: key.to_string(),
                reason: format!("`{v}` is not a PHP ini quantity"),
            })
        };
        if let Some(v) = &t.upload_max_filesize {
            self.upload_limits.upload_max_filesize = quantity("upload_max_filesize", v)?;
        }
        if let Some(v) = &t.post_max_size {
            self.upload_limits.post_max_size = quantity("post_max_size", v)?;
        }
        if let Some(n) = t.max_file_uploads {
            self.upload_limits.max_file_uploads = n;
        }
        if t.file_public_base_url.is_some() {
            self.file_public_base_url = t.file_public_base_url;
        }
        if t.rupal_release_feed_url.is_some() {
            self.rupal_release_feed_url = t.rupal_release_feed_url.filter(|u| !u.is_empty());
        }
        if t.file_assets_path.is_some() {
            self.file_assets_path = t.file_assets_path;
        }
        if t.file_chmod_directory.is_some() {
            self.file_chmod_directory = t.file_chmod_directory;
        }
        if t.file_chmod_file.is_some() {
            self.file_chmod_file = t.file_chmod_file;
        }
        if t.tempstore_expire.is_some() {
            self.tempstore_expire = t.tempstore_expire;
        }
        if t.session_write_interval.is_some() {
            self.session_write_interval = t.session_write_interval;
        }
        if let Some(v) = t.http_client_config {
            self.http_client_config = v;
        }
        Ok(())
    }

    /// Applies environment variables (`RUPAL_*`) over the current values.
    pub fn apply_env<'a>(
        &mut self,
        vars: impl IntoIterator<Item = (&'a str, &'a str)>,
    ) -> Result<(), SettingsError> {
        for (name, value) in vars {
            match name {
                "RUPAL_DATABASE_URL" => {
                    let db = DatabaseInfo::from_url(value)?;
                    self.databases
                        .entry("default".to_string())
                        .or_default()
                        .insert("default".to_string(), db);
                }
                "RUPAL_HASH_SALT" => self.hash_salt = value.to_string(),
                "RUPAL_UPLOAD_MAX_FILESIZE" | "RUPAL_POST_MAX_SIZE" | "RUPAL_MAX_FILE_UPLOADS" => {
                    let n = parse_ini_quantity(value).ok_or_else(|| SettingsError::BadValue {
                        key: name.to_string(),
                        reason: format!("`{value}` is not a PHP ini quantity"),
                    })?;
                    match name {
                        "RUPAL_UPLOAD_MAX_FILESIZE" => self.upload_limits.upload_max_filesize = n,
                        "RUPAL_POST_MAX_SIZE" => self.upload_limits.post_max_size = n,
                        _ => {
                            self.upload_limits.max_file_uploads =
                                usize::try_from(n).unwrap_or(usize::MAX);
                        }
                    }
                }
                "RUPAL_CONFIG_SYNC_DIRECTORY" => {
                    self.config_sync_directory = Some(PathBuf::from(value));
                }
                "RUPAL_RELEASE_FEED_URL" => {
                    self.rupal_release_feed_url = (!value.is_empty()).then(|| value.to_string());
                }
                "RUPAL_PARITY_CLOCK" => {
                    self.parity_clock =
                        Some(value.parse().map_err(|_| SettingsError::BadValue {
                            key: name.to_string(),
                            reason: format!("`{value}` is not an integer"),
                        })?);
                }
                _ => {}
            }
        }
        Ok(())
    }

    /// The default connection (`$databases['default']['default']`).
    pub fn default_database(&self) -> Result<&DatabaseInfo, SettingsError> {
        self.databases
            .get("default")
            .and_then(|t| t.get("default"))
            .ok_or(SettingsError::NoDefaultDatabase)
    }

    /// The public files path. Default: `sites/default/files`.
    pub fn public_files(&self) -> PathBuf {
        self.file_public_path
            .clone()
            .unwrap_or_else(|| PathBuf::from("sites/default/files"))
    }

    /// The URL path below which `rupal serve` answers public files and
    /// image style derivatives, without slashes at the ends: the relative
    /// public path (`sites/default/files`), or, for an absolute public path
    /// (a site directory outside the docroot), the path of
    /// `file_public_base_url` (`/files` or `https://host/files` => `files`).
    /// `None`: an absolute public path without a base URL path (the files
    /// are not served).
    pub fn public_files_url_path(&self) -> Option<String> {
        let public = self.public_files();
        if !public.is_absolute() {
            return Some(public.to_string_lossy().trim_matches('/').to_owned());
        }
        let base = self.file_public_base_url.as_deref()?;
        let path = match base.split_once("://") {
            Some((_, rest)) => rest.find('/').map_or("", |i| &rest[i..]),
            None => base,
        };
        let path = path.trim_matches('/');
        (!path.is_empty()).then(|| path.to_owned())
    }
}

fn as_float(v: &Value) -> Option<f64> {
    match v {
        Value::Int(n) => Some(*n as f64),
        Value::Float(f) => Some(*f),
        Value::String(b) => std::str::from_utf8(b).ok()?.trim().parse().ok(),
        _ => None,
    }
}

/// Reads `$settings['http_client_config']`. A `proxy` string applies to
/// both schemes (Guzzle). Unknown keys go to `unsupported`.
fn http_client_config_from_php(v: &Value) -> HttpClientConfig {
    let mut out = HttpClientConfig::default();
    let Value::Array(a) = v else {
        out.unsupported.push("http_client_config".to_owned());
        return out;
    };
    for (key, value) in a.iter() {
        let key = key_text(key);
        match key.as_str() {
            "timeout" => out.timeout = as_float(value),
            "connect_timeout" => out.connect_timeout = as_float(value),
            "verify" => out.verify = Some(matches!(value, Value::Bool(true))),
            "proxy" => match value {
                Value::String(_) => {
                    out.proxy.http = as_text(value);
                    out.proxy.https = as_text(value);
                }
                Value::Array(p) => {
                    for (k, x) in p.iter() {
                        match key_text(k).as_str() {
                            "http" => out.proxy.http = as_text(x),
                            "https" => out.proxy.https = as_text(x),
                            "no" => {
                                if let Value::Array(list) = x {
                                    out.proxy.no =
                                        list.iter().filter_map(|(_, h)| as_text(h)).collect();
                                }
                            }
                            other => out.unsupported.push(format!("proxy.{other}")),
                        }
                    }
                }
                _ => out.unsupported.push(key),
            },
            "headers" => {
                if let Value::Array(h) = value {
                    for (k, x) in h.iter() {
                        let name = key_text(k);
                        if name.eq_ignore_ascii_case("user-agent") {
                            out.user_agent = as_text(x);
                        } else {
                            out.unsupported.push(format!("headers.{name}"));
                        }
                    }
                }
            }
            _ => out.unsupported.push(key),
        }
    }
    out
}

fn key_text(key: &ArrayKey) -> String {
    match key {
        ArrayKey::Int(n) => n.to_string(),
        ArrayKey::Str(s) => String::from_utf8_lossy(s).into_owned(),
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn upload_limits_from_env_and_ini_quantities() {
        assert_eq!(super::parse_ini_quantity("100M"), Some(104_857_600));
        assert_eq!(super::parse_ini_quantity("2k"), Some(2048));
        assert_eq!(super::parse_ini_quantity(" 8 "), Some(8));
        assert_eq!(super::parse_ini_quantity("M"), None);
        let mut s = Settings::default();
        assert_eq!(s.upload_limits.upload_max_size(), 2 * 1024 * 1024);
        s.apply_env([
            ("RUPAL_UPLOAD_MAX_FILESIZE", "100M"),
            ("RUPAL_POST_MAX_SIZE", "50M"),
        ])
        .unwrap();
        assert_eq!(s.upload_limits.upload_max_size(), 50 * 1024 * 1024);
        assert!(s.apply_env([("RUPAL_POST_MAX_SIZE", "lots")]).is_err());
    }

    use super::*;
    use rupal_php_compat::read_settings_php;

    fn fixture(name: &str) -> String {
        let path = format!(
            "{}/../rupal-php-compat/tests/fixtures/settings/{name}",
            env!("CARGO_MANIFEST_DIR")
        );
        std::fs::read_to_string(path).unwrap_or_default()
    }

    #[test]
    fn reads_reference_settings_php() {
        for (file, driver, port) in [
            ("rupal-ref.settings.php", Driver::Mysql, Some(3306)),
            ("rupal-ref-postgres.settings.php", Driver::Pgsql, Some(5432)),
            ("rupal-ref-mariadb.settings.php", Driver::Mysql, Some(3306)),
        ] {
            let php = read_settings_php(&fixture(file));
            let s = Settings::from_settings_php(&php).unwrap();
            let db = s.default_database().unwrap();
            assert_eq!(db.driver, driver, "{file}");
            assert_eq!(db.database, "db", "{file}");
            assert_eq!(db.host, "db", "{file}");
            assert_eq!(db.port, port, "{file}");
            assert_eq!(s.hash_salt, "rupal-test-fixture-salt", "{file}");
        }
    }

    #[test]
    fn reads_config_overrides() {
        let php = read_settings_php(
            "<?php\n$config['system.logging']['error_level'] = 'verbose';\n$settings['hash_salt'] = 'x';\n",
        );
        let s = Settings::from_settings_php(&php).unwrap();
        let logging = s
            .config_overrides
            .get("system.logging")
            .and_then(Value::as_array)
            .unwrap();
        assert_eq!(logging.get("error_level"), Some(&Value::str("verbose")));
        let none = Settings::from_settings_php(&read_settings_php("<?php\n")).unwrap();
        assert!(none.config_overrides.is_empty());
    }

    #[test]
    fn toml_and_env_override() {
        let mut s = Settings::default();
        s.apply_toml(
            r#"
hash_salt = "from-toml"
config_sync_directory = "../config/sync"
trusted_host_patterns = ['^example\.com$']

[databases.default.default]
driver = "sqlite"
database = "sites/default/files/.ht.sqlite"
"#,
        )
        .unwrap();
        assert_eq!(s.default_database().unwrap().driver, Driver::Sqlite);
        assert_eq!(s.hash_salt, "from-toml");
        s.apply_env([
            (
                "RUPAL_DATABASE_URL",
                "pgsql://db:secret@127.0.0.1:5432/drupal",
            ),
            ("RUPAL_PARITY_CLOCK", "1767225600"),
            ("UNRELATED", "x"),
        ])
        .unwrap();
        let db = s.default_database().unwrap();
        assert_eq!(db.driver, Driver::Pgsql);
        assert_eq!(db.port, Some(5432));
        assert_eq!(db.password, "secret");
        assert_eq!(s.parity_clock, Some(1_767_225_600));
        assert!(!format!("{db:?}").contains("secret"));
    }

    #[test]
    fn public_files_url_path() {
        let mut s = Settings::default();
        assert_eq!(
            s.public_files_url_path().as_deref(),
            Some("sites/default/files")
        );
        s.file_public_path = Some(PathBuf::from("/srv/site/files"));
        assert_eq!(s.public_files_url_path(), None);
        s.file_public_base_url = Some("/files/".into());
        assert_eq!(s.public_files_url_path().as_deref(), Some("files"));
        s.file_public_base_url = Some("https://example.com/site/files".into());
        assert_eq!(s.public_files_url_path().as_deref(), Some("site/files"));
        s.file_public_base_url = Some("https://cdn.example.com".into());
        assert_eq!(s.public_files_url_path(), None);
    }

    #[test]
    fn reads_file_tempstore_and_http_client_settings() {
        let php = read_settings_php(
            r#"<?php
$settings['file_chmod_directory'] = 0750;
$settings['file_chmod_file'] = 0640;
$settings['file_public_base_url'] = 'https://cdn.example.com/files';
$settings['rupal_release_feed_url'] = 'https://feed.example.com/release-history';
$settings['file_assets_path'] = 'sites/default/assets';
$settings['tempstore_expire'] = 3600;
$settings['session_write_interval'] = 60;
$settings['http_client_config']['proxy']['http'] = 'http://proxy:8080';
$settings['http_client_config']['proxy']['https'] = 'http://proxy:8443';
$settings['http_client_config']['proxy']['no'] = ['127.0.0.1', 'localhost'];
$settings['http_client_config']['timeout'] = 5;
$settings['http_client_config']['cookies'] = TRUE;
"#,
        );
        let s = Settings::from_settings_php(&php).unwrap();
        assert_eq!(s.file_chmod_directory, Some(0o750));
        assert_eq!(
            s.rupal_release_feed_url.as_deref(),
            Some("https://feed.example.com/release-history")
        );
        assert_eq!(s.file_chmod_file, Some(0o640));
        assert_eq!(
            s.file_public_base_url.as_deref(),
            Some("https://cdn.example.com/files")
        );
        assert_eq!(
            s.file_assets_path,
            Some(PathBuf::from("sites/default/assets"))
        );
        assert_eq!(s.tempstore_expire, Some(3600));
        assert_eq!(s.session_write_interval, Some(60));
        let http = &s.http_client_config;
        assert_eq!(http.proxy.http.as_deref(), Some("http://proxy:8080"));
        assert_eq!(http.proxy.https.as_deref(), Some("http://proxy:8443"));
        assert_eq!(http.proxy.no, ["127.0.0.1", "localhost"]);
        assert_eq!(http.timeout, Some(5.0));
        assert_eq!(http.unsupported, ["cookies"]);

        let mut t = Settings::default();
        t.apply_toml(
            r#"
tempstore_expire = 60
file_chmod_file = 0o600
[http_client_config]
timeout = 2.5
user_agent = "Test/1.0"
[http_client_config.proxy]
https = "http://p:1"
no = ["example.com"]
"#,
        )
        .unwrap();
        assert_eq!(t.tempstore_expire, Some(60));
        assert_eq!(t.file_chmod_file, Some(0o600));
        assert_eq!(t.http_client_config.timeout, Some(2.5));
        assert_eq!(t.http_client_config.user_agent.as_deref(), Some("Test/1.0"));
        assert_eq!(t.http_client_config.proxy.no, ["example.com"]);
    }

    #[test]
    fn rejects_unknown_toml_keys_and_bad_urls() {
        let mut s = Settings::default();
        assert!(matches!(
            s.apply_toml("hash_slat = 'typo'"),
            Err(SettingsError::BadToml(_))
        ));
        assert!(DatabaseInfo::from_url("oracle://x/y").is_err());
        assert!(DatabaseInfo::from_url("mysql://h:notaport/db").is_err());
        assert_eq!(
            Settings::default().default_database(),
            Err(SettingsError::NoDefaultDatabase)
        );
    }
}
