//! Rupal cron (`docs/guides/cron.md`): the port of
//! `Drupal\Core\Cron`.
//!
//! - [`Cron::run`]: the `cron` lock, `hook_cron()` of every enabled module in
//!   module list order (with the "Starting execution of ..." log rows of
//!   `system.cron:logging`), the cron queues, `system.cron_last` (PHP format,
//!   PHP reads it) and "Cron run completed.". The current user is anonymous
//!   during the run: every log row has `uid` 0.
//! - [`HookCron`] registrations ([`hook_cron!`]): the module crates register
//!   their `hook_cron()`; [`core_modules`] registers the implementations of
//!   modules without a crate and the ones Rupal has not ported
//!   ([`Body::NotImplemented`]: the run logs an error for them, as PHP logs
//!   an exception, and goes on).
//! - [`QueueWorker`] registrations ([`queue_worker!`]): `@QueueWorker`
//!   plugins with a `cron` time.
//! - [`CronContext`]: what an implementation gets (database, settings, time,
//!   enabled modules, the request facts of the log rows).

use std::future::Future;
use std::path::PathBuf;
use std::pin::Pin;
use std::sync::Arc;
use std::time::Instant;

use rupal_database::Connection;
use rupal_kernel::{Settings, TimeInterface};
use rupal_logger::{DbLog, LogMeta, LogValue, RfcLogLevel};
use rupal_php_compat::{PhpArray, Value};
use rupal_update::bookkeeping::{PhpKeyValue, PhpKeyValueExpirable};

pub mod core_modules;

pub use inventory;

/// An error of a cron implementation (PHP: an exception that
/// `Cron::invokeCronHandlers()` logs and catches).
#[derive(Debug, thiserror::Error)]
pub enum CronError {
    /// A database error.
    #[error("{0}")]
    Database(#[from] rupal_database::Error),
    /// A key/value or state error.
    #[error("{0}")]
    KeyValue(String),
    /// An HTTP request failed (PHP: a Guzzle exception).
    #[error("{0}")]
    Http(String),
    /// Code that Rupal has not ported runs.
    #[error("not implemented in Rupal: {0}")]
    NotImplemented(String),
    /// Another failure (the PHP exception message).
    #[error("{0}")]
    Failed(String),
}

impl CronError {
    /// The `%type` of the log row (PHP: the exception class).
    #[must_use]
    pub fn php_type(&self) -> &'static str {
        match self {
            Self::Database(_) => "Drupal\\Core\\Database\\DatabaseExceptionWrapper",
            Self::KeyValue(_) | Self::Failed(_) => "Exception",
            Self::Http(_) => "GuzzleHttp\\Exception\\TransferException",
            Self::NotImplemented(_) => "Rupal\\NotImplemented",
        }
    }
}

impl From<rupal_update::UpdateError> for CronError {
    fn from(e: rupal_update::UpdateError) -> Self {
        match e {
            rupal_update::UpdateError::Database(d) => Self::Database(d),
            other => Self::KeyValue(other.to_string()),
        }
    }
}

impl From<rupal_keyvalue::Error> for CronError {
    fn from(e: rupal_keyvalue::Error) -> Self {
        Self::KeyValue(e.to_string())
    }
}

/// The future of a `hook_cron()` implementation.
pub type CronFuture<'a> = Pin<Box<dyn Future<Output = Result<(), CronError>> + Send + 'a>>;

/// A `hook_cron()` implementation.
pub type CronBody = for<'a> fn(&'a CronContext) -> CronFuture<'a>;

/// What runs for an implementation.
#[derive(Clone, Copy)]
pub enum Body {
    /// A Rust port.
    Ported(CronBody),
    /// PHP has the implementation, Rupal has not ported it: the run logs an
    /// error (`%type` `Rupal\NotImplemented`) and goes on.
    NotImplemented(&'static str),
}

impl std::fmt::Debug for Body {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Ported(_) => f.write_str("Ported"),
            Self::NotImplemented(what) => write!(f, "NotImplemented({what})"),
        }
    }
}

/// `hook_cron()` of a module (`#[Hook('cron')]`).
#[derive(Debug)]
pub struct HookCron {
    /// The module.
    pub module: &'static str,
    /// The body.
    pub body: Body,
}

inventory::collect!(HookCron);

/// Registers `hook_cron()`: `hook_cron!("dblog", my_fn);` or
/// `hook_cron!("comment", not_implemented "CommentHooks::cron()");`.
#[macro_export]
macro_rules! hook_cron {
    ($module:literal, not_implemented $what:literal) => {
        $crate::inventory::submit! {
            $crate::HookCron {
                module: $module,
                body: $crate::Body::NotImplemented($what),
            }
        }
    };
    ($module:literal, $body:path) => {
        $crate::inventory::submit! {
            $crate::HookCron {
                module: $module,
                body: $crate::Body::Ported($body as $crate::CronBody),
            }
        }
    };
}

/// A `@QueueWorker` plugin definition.
#[derive(Debug)]
pub struct QueueWorker {
    /// The plugin ID (the queue name).
    pub id: &'static str,
    /// The provider module.
    pub module: &'static str,
    /// `cron['time']`: the lease time when cron processes the queue
    /// (`None`: cron does not process it).
    pub cron_time: Option<i64>,
    /// What processes an item; Rupal has not ported any worker yet, so
    /// a cron run with items in such a queue logs an error and leaves them.
    pub body: &'static str,
}

inventory::collect!(QueueWorker);

/// Registers a queue worker definition:
/// `queue_worker!("media_entity_thumbnail", "media", Some(60), "ThumbnailDownloader");`.
#[macro_export]
macro_rules! queue_worker {
    ($id:literal, $module:literal, $time:expr, $what:literal) => {
        $crate::inventory::submit! {
            $crate::QueueWorker {
                id: $id,
                module: $module,
                cron_time: $time,
                body: $what,
            }
        }
    };
}

/// The request facts of the log rows (`LoggerChannel::log()` context) and
/// `$base_url` (the update module's site key).
#[derive(Debug, Clone, Default)]
pub struct CronRequest {
    /// `request_uri` (the absolute URL of the request: `location`).
    pub location: String,
    /// `referer`.
    pub referer: String,
    /// The client IP (`hostname`).
    pub ip: String,
    /// `$base_url` (`http://host`).
    pub base_url: String,
}

/// What a cron implementation gets (PHP: the services of the container).
#[derive(Debug, Clone)]
pub struct CronContext {
    /// `database`.
    pub conn: Arc<Connection>,
    /// `settings`.
    pub settings: Arc<Settings>,
    /// `datetime.time`.
    pub time: Arc<dyn TimeInterface>,
    /// The enabled modules (`core.extension`) in module list order.
    pub modules: Vec<String>,
    /// The installed themes (`core.extension`).
    pub themes: Vec<String>,
    /// The site root: the folder that the relative file paths of the
    /// settings start from (`sites/default/files`).
    pub site_root: PathBuf,
    /// The request facts of the log rows.
    pub request: CronRequest,
}

impl CronContext {
    /// A context; `modules` and `themes` are the `core.extension` lists with
    /// their weights (sorted here like `ModuleHandler`).
    #[must_use]
    pub fn new(
        conn: Arc<Connection>,
        settings: Arc<Settings>,
        time: Arc<dyn TimeInterface>,
        extension: &rupal_kernel::CoreExtension,
        site_root: PathBuf,
        request: CronRequest,
    ) -> Self {
        let mut modules = extension.modules().to_vec();
        rupal_kernel::module_weight_sort(&mut modules);
        Self {
            conn,
            settings,
            time,
            modules: modules.into_iter().map(|(m, _)| m).collect(),
            themes: extension.themes().iter().map(|(t, _)| t.clone()).collect(),
            site_root,
            request,
        }
    }

    /// A context with the enabled modules already in module list order (the
    /// site's `core.extension` order).
    #[must_use]
    pub fn with_modules(
        conn: Arc<Connection>,
        settings: Arc<Settings>,
        time: Arc<dyn TimeInterface>,
        modules: Vec<String>,
        themes: Vec<String>,
        site_root: PathBuf,
        request: CronRequest,
    ) -> Self {
        Self {
            conn,
            settings,
            time,
            modules,
            themes,
            site_root,
            request,
        }
    }

    /// `moduleExists($module)`.
    #[must_use]
    pub fn module_exists(&self, module: &str) -> bool {
        self.modules.iter().any(|m| m == module)
    }

    /// `config.factory->get($name)->get()`: the active config with the
    /// `$config` overrides of `settings.php` (empty when missing).
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn config(&self, name: &str) -> Result<PhpArray, CronError> {
        let storage = rupal_config::DatabaseStorage::new(&self.conn);
        let data = match storage
            .read("", name)
            .await
            .map_err(|e| CronError::KeyValue(e.to_string()))?
        {
            Some(Value::Array(a)) => a,
            _ => PhpArray::new(),
        };
        match self.settings.config_overrides.get(name) {
            Some(Value::Array(o)) => Ok(rupal_component::nested_array::merge_deep(&[
                data,
                o.clone(),
            ])),
            _ => Ok(data),
        }
    }

    /// One value of a config object (`$config->get('a.b')`).
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn config_get(&self, name: &str, path: &[&str]) -> Result<Option<Value>, CronError> {
        let data = self.config(name).await?;
        let mut cur: Option<&Value> = None;
        let mut arr = &data;
        for (i, key) in path.iter().enumerate() {
            cur = arr.get(*key);
            if i + 1 < path.len() {
                match cur {
                    Some(Value::Array(a)) => arr = a,
                    _ => return Ok(None),
                }
            }
        }
        Ok(cur.cloned())
    }

    /// The `state` collection in PHP format (rows that PHP reads).
    #[must_use]
    pub fn php_state(&self) -> PhpKeyValue<'_> {
        PhpKeyValue::new(&self.conn, "state")
    }

    /// A `key_value` collection in PHP format.
    #[must_use]
    pub fn key_value<'a>(&'a self, collection: &'a str) -> PhpKeyValue<'a> {
        PhpKeyValue::new(&self.conn, collection)
    }

    /// A `key_value_expire` collection in PHP format.
    #[must_use]
    pub fn key_value_expirable<'a>(&'a self, collection: &'a str) -> PhpKeyValueExpirable<'a> {
        PhpKeyValueExpirable::new(&self.conn, collection, self.time.request_time())
    }

    /// `http_client` with the site's `http_client_config` and `options`.
    ///
    /// # Errors
    ///
    /// The client cannot be built.
    pub fn http_client(
        &self,
        options: &rupal_kernel::HttpClientConfig,
    ) -> Result<reqwest::Client, CronError> {
        rupal_http_client::ClientFactory::new(self.settings.http_client_config.clone())
            .from_options(options)
            .map_err(|e| CronError::Http(e.to_string()))
    }

    /// A log entry of `channel` (dblog, when it is enabled), written as the
    /// anonymous user (`AccountSwitcher::switchTo(new AnonymousUserSession())`).
    pub async fn log(
        &self,
        channel: &str,
        level: RfcLogLevel,
        message: &str,
        placeholders: &[(&str, LogValue)],
    ) {
        if !self.module_exists("dblog") {
            return;
        }
        let vars: Vec<(String, LogValue)> = placeholders
            .iter()
            .map(|(k, v)| ((*k).to_owned(), v.clone()))
            .collect();
        let meta = LogMeta {
            channel: channel.to_owned(),
            link: String::new(),
            uid: 0,
            request_uri: self.request.location.clone(),
            referer: self.request.referer.clone(),
            ip: self.request.ip.clone(),
            // LoggerChannel::log(): `'timestamp' => time()`, the wall
            // clock (not the request time, not a parity clock).
            timestamp: wall_time(),
        };
        let _ = DbLog::new(Arc::clone(&self.conn))
            .log(level, message, &vars, &meta)
            .await;
    }

    /// `Error::logException($logger, $e)`: `%type: @message in %function
    /// (line %line of %file).` with Rupal's error and the implementation
    /// as the function (no file and line).
    pub async fn log_exception(&self, channel: &str, function: &str, error: &CronError) {
        self.log(
            channel,
            RfcLogLevel::Error,
            "%type: @message in %function (line %line of %file).",
            &[
                ("%type", LogValue::Str(error.php_type().to_owned())),
                ("@message", LogValue::Str(error.to_string())),
                ("%function", LogValue::Str(function.to_owned())),
                ("%file", LogValue::Str("rupal".into())),
                ("%line", LogValue::Int(0)),
                ("@backtrace_string", LogValue::Str(String::new())),
            ],
        )
        .await;
    }
}

/// PHP's `time()`: the wall clock.
fn wall_time() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(0))
}

/// PHP's boolean cast of a value (`if ($value)`).
#[must_use]
pub fn php_bool(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Int(i) => *i != 0,
        Value::Float(f) => *f != 0.0,
        Value::String(s) => !(s.is_empty() || s.as_slice() == b"0"),
        Value::Array(a) => !a.is_empty(),
        _ => true,
    }
}

/// PHP's integer cast of a value (`(int) $value`; numeric strings).
#[must_use]
pub fn php_int(v: &Value) -> i64 {
    match v {
        Value::Bool(b) => i64::from(*b),
        Value::Int(i) => *i,
        #[allow(clippy::cast_possible_truncation)]
        Value::Float(f) => *f as i64,
        Value::String(s) => {
            let s = String::from_utf8_lossy(s);
            let t = s.trim_start();
            let end = t
                .char_indices()
                .take_while(|(i, c)| c.is_ascii_digit() || (*i == 0 && (*c == '-' || *c == '+')))
                .map(|(i, c)| i + c.len_utf8())
                .last()
                .unwrap_or(0);
            t[..end].parse().unwrap_or(0)
        }
        _ => 0,
    }
}

/// `Timer::read()` . 'ms': milliseconds rounded to two digits, as PHP
/// prints a float (`12.5`, `3`).
fn timer_ms(start: Instant) -> String {
    let ms = start.elapsed().as_secs_f64() * 1000.0;
    let rounded = (ms * 100.0).round() / 100.0;
    let mut s = format!("{rounded:.2}");
    while s.ends_with('0') {
        s.pop();
    }
    if s.ends_with('.') {
        s.pop();
    }
    format!("{s}ms")
}

/// The `hook_cron()` implementations of the enabled modules, in module list
/// order (`invokeAllWith('cron')`).
#[must_use]
pub fn implementations(modules: &[String]) -> Vec<&'static HookCron> {
    let mut out = Vec::new();
    for module in modules {
        out.extend(
            inventory::iter::<HookCron>
                .into_iter()
                .filter(|h| h.module == module),
        );
    }
    out
}

/// The queue worker definitions of the enabled modules
/// (`plugin.manager.queue_worker->getDefinitions()`).
#[must_use]
pub fn queue_workers(modules: &[String]) -> Vec<&'static QueueWorker> {
    let mut out: Vec<&'static QueueWorker> = inventory::iter::<QueueWorker>
        .into_iter()
        .filter(|w| modules.iter().any(|m| m == w.module))
        .collect();
    out.sort_by_key(|w| w.id);
    out
}

/// `Cron` (`CronInterface`).
#[derive(Debug, Clone, Copy, Default)]
pub struct Cron;

impl Cron {
    /// `Cron::run()`: `true` when cron ran, `false` when the `cron` lock is
    /// held by another run ("Attempting to re-run cron while it is already
    /// running.").
    ///
    /// # Errors
    ///
    /// The lock or `system.cron_last` cannot be written. Errors of the
    /// implementations are logged, not returned.
    pub async fn run(ctx: &CronContext) -> Result<bool, CronError> {
        // DatabaseLockBackend uses `microtime(TRUE)`: the wall clock, also
        // under a parity clock (the cron journey proves it).
        let lock = rupal_keyvalue::lock::DatabaseLockBackend::new(
            Arc::clone(&ctx.conn),
            Arc::new(rupal_kernel::SystemTime),
        );
        if !lock.acquire("cron", 900.0).await? {
            ctx.log(
                "cron",
                RfcLogLevel::Warning,
                "Attempting to re-run cron while it is already running.",
                &[],
            )
            .await;
            return Ok(false);
        }
        let result = Self::run_locked(ctx).await;
        lock.release("cron").await?;
        result?;
        ctx.log("cron", RfcLogLevel::Info, "Cron run completed.", &[])
            .await;
        Ok(true)
    }

    async fn run_locked(ctx: &CronContext) -> Result<(), CronError> {
        Self::invoke_cron_handlers(ctx).await?;
        Self::process_queues(ctx).await?;
        // setCronLastTime().
        ctx.php_state()
            .set("system.cron_last", &Value::Int(ctx.time.request_time()))
            .await?;
        Ok(())
    }

    /// `invokeCronHandlers()`.
    async fn invoke_cron_handlers(ctx: &CronContext) -> Result<(), CronError> {
        let logging = ctx
            .config_get("system.cron", &["logging"])
            .await?
            .is_some_and(|v| php_bool(&v));
        let mut previous: Option<(&str, String)> = None;
        for hook in implementations(&ctx.modules) {
            if logging {
                match &previous {
                    None => {
                        ctx.log(
                            "cron",
                            RfcLogLevel::Info,
                            "Starting execution of @module_cron().",
                            &[("@module", LogValue::Str(hook.module.into()))],
                        )
                        .await;
                    }
                    Some((module, time)) => {
                        ctx.log(
                            "cron",
                            RfcLogLevel::Info,
                            "Starting execution of @module_cron(), execution of @module_previous_cron() took @time.",
                            &[
                                ("@module", LogValue::Str(hook.module.into())),
                                ("@module_previous", LogValue::Str((*module).into())),
                                ("@time", LogValue::Str(time.clone())),
                            ],
                        )
                        .await;
                    }
                }
            }
            let start = Instant::now();
            let result = match hook.body {
                Body::Ported(body) => body(ctx).await,
                Body::NotImplemented(what) => Err(CronError::NotImplemented(what.into())),
            };
            if let Err(e) = result {
                ctx.log_exception("cron", &format!("{}_cron()", hook.module), &e)
                    .await;
            }
            previous = Some((hook.module, timer_ms(start)));
        }
        if logging && let Some((module, time)) = previous {
            ctx.log(
                "cron",
                RfcLogLevel::Info,
                "Execution of @module_previous_cron() took @time.",
                &[
                    ("@module_previous", LogValue::Str(module.into())),
                    ("@time", LogValue::Str(time)),
                ],
            )
            .await;
        }
        Ok(())
    }

    /// `processQueues()`: no queue worker is ported yet; a queue with items
    /// logs an error and keeps its items.
    async fn process_queues(ctx: &CronContext) -> Result<(), CronError> {
        for worker in queue_workers(&ctx.modules) {
            if worker.cron_time.is_none() {
                continue;
            }
            let queue = rupal_keyvalue::queue::DatabaseQueue::new(
                Arc::clone(&ctx.conn),
                worker.id,
                Arc::clone(&ctx.time),
            );
            queue.create_queue().await?;
            if queue.number_of_items().await? > 0 {
                ctx.log_exception(
                    "cron",
                    "Drupal\\Core\\Cron->processQueue()",
                    &CronError::NotImplemented(format!(
                        "queue worker {} ({})",
                        worker.id, worker.body
                    )),
                )
                .await;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn timer_prints_like_php_floats() {
        let s = timer_ms(Instant::now());
        assert!(s.ends_with("ms"));
        assert!(!s.contains(".00"));
    }

    #[test]
    fn core_registrations_are_in_module_list_order() {
        let modules: Vec<String> = ["announcements_feed", "comment", "locale"]
            .iter()
            .map(|s| (*s).to_owned())
            .collect();
        let found: Vec<&str> = implementations(&modules).iter().map(|h| h.module).collect();
        assert_eq!(found, ["announcements_feed", "comment", "locale"]);
    }
}
