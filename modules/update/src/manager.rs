//! `UpdateManager`, `UpdateProcessor` and `UpdateFetcher`.
//!
//! Stores (PHP format, PHP reads them):
//! - `key_value_expire` `update`: `update_project_projects`,
//!   `update_project_data` (one hour), `fetch_failures` (five minutes);
//! - `key_value_expire` `update_available_releases`: the parsed release
//!   history of each project (`check.interval_days`);
//! - `key_value` `update_fetch_task`: the projects waiting for a fetch;
//! - `queue` `update_fetch_tasks`: the fetch tasks (`serialize($project)`);
//! - `state` `update.last_check`.

use std::sync::Arc;

use rupal_database::{Args, Connection, Value as Db};
use rupal_kernel::TimeInterface;
use rupal_logger::{DbLog, LogMeta, LogValue, RfcLogLevel};
use rupal_php_compat::{PhpArray, Value};
use rupal_update::bookkeeping::{PhpKeyValue, PhpKeyValueExpirable};

use crate::calculator::{
    ServerProjectInfo, UpdateProject, process_project_info, update_project_status,
};
use crate::{Error, FETCH_PENDING, UNKNOWN, UPDATE_DEFAULT_URL, php_truthy, s, text, tr};

/// The queue of the fetch tasks.
pub const FETCH_QUEUE: &str = "update_fetch_tasks";

/// The routes on which `projectStorage()` rebuilds the stored data.
const REBUILD_ROUTES: [&str; 7] = [
    "system.modules_list",
    "system.theme_install",
    "update.status",
    "update.settings",
    "system.status",
    "update.manual_status",
    "system.themes_page",
];

/// What the update services need from the request or the cron run.
#[derive(Debug, Clone)]
pub struct UpdateEnv {
    /// `database`.
    pub conn: Arc<Connection>,
    /// `datetime.time`.
    pub time: Arc<dyn TimeInterface>,
    /// `http_client_config` of `settings.php`.
    pub http: rupal_kernel::HttpClientConfig,
    /// The enabled modules.
    pub modules: Vec<String>,
    /// The installed themes.
    pub themes: Vec<String>,
    /// `$base_url` (the site key).
    pub base_url: String,
    /// The route name of the request (`projectStorage()`); empty in cron.
    pub route: String,
    /// The log facts of the request (`None`: dblog is not enabled).
    pub log: Option<LogMeta>,
    /// `$settings['rupal_release_feed_url']`: the
    /// project `rupal` is listed and fetched from this feed.
    pub release_feed: Option<String>,
}

/// Deletes PHP's state cache items (`cache_bootstrap:state` and the bin's
/// last write timestamp). A bin whose table does not exist yet holds no
/// item: PHP's `DatabaseBackend::deleteMultiple()` ignores the missing table
/// (`catchException()`), and a new site has no `cache_bootstrap` table
/// until the first cache write (the first page of a
/// fresh SQLite site answered 500).
async fn invalidate_state_cache(conn: &Connection) -> Result<(), Error> {
    if !conn.table_exists("cache_bootstrap").await? {
        return Ok(());
    }
    conn.query(
        "DELETE FROM {cache_bootstrap} WHERE [cid] IN ('state', 'last_write_timestamp_cache_bootstrap')",
        &Args::new(),
    )
    .await?;
    Ok(())
}

/// `PHP time()`.
fn wall_time() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(0))
}

fn arr(v: Option<&Value>) -> PhpArray {
    v.and_then(Value::as_array).cloned().unwrap_or_default()
}

fn int(v: Option<&Value>) -> i64 {
    match v {
        Some(Value::Int(i)) => *i,
        Some(Value::Bool(b)) => i64::from(*b),
        Some(Value::Float(f)) => *f as i64,
        Some(other) => crate::version::php_number(&text(other)),
        None => 0,
    }
}

/// The update services of one request (PHP keeps the projects and the
/// fetch tasks in the service objects).
#[derive(Debug)]
pub struct UpdateManager {
    env: UpdateEnv,
    settings: PhpArray,
    projects: Option<PhpArray>,
    fetch_tasks: Option<PhpArray>,
    failed: Option<Value>,
    /// Whether the project `drupal` (Drupal core) is checked against
    /// Drupal's release history: only on the legacy Drupal-theme path. A
    /// site on Rupal's themes runs no Drupal code; its core is the project
    /// `rupal` of Rupal's release feed.
    drupal_core: bool,
}

impl UpdateManager {
    /// The manager with `update.settings`.
    ///
    /// # Errors
    ///
    /// The config cannot be read.
    pub async fn new(env: UpdateEnv) -> Result<Self, Error> {
        let storage = rupal_config::DatabaseStorage::cached(&env.conn);
        let settings = match storage
            .read("", "update.settings")
            .await
            .map_err(|e| Error(e.to_string()))?
        {
            Some(Value::Array(a)) => a,
            _ => PhpArray::new(),
        };
        let default_theme = match storage
            .read("", "system.theme")
            .await
            .map_err(|e| Error(e.to_string()))?
        {
            Some(Value::Array(a)) => a.get("default").map(text).unwrap_or_default(),
            _ => String::new(),
        };
        Ok(Self {
            env,
            settings,
            projects: None,
            fetch_tasks: None,
            failed: None,
            drupal_core: !rupal_template::is_rupal_theme(&default_theme),
        })
    }

    /// Whether the project `drupal` is checked: `false` on a site on
    /// Rupal's themes.
    #[must_use]
    pub fn checks_drupal_core(&self) -> bool {
        self.drupal_core
    }

    /// The services of the request.
    #[must_use]
    pub fn env(&self) -> &UpdateEnv {
        &self.env
    }

    /// `update.settings` at `path`.
    #[must_use]
    pub fn setting(&self, path: &[&str]) -> Option<&Value> {
        let mut cur = &self.settings;
        let (last, parents) = path.split_last()?;
        for p in parents {
            cur = cur.get(*p)?.as_array()?;
        }
        cur.get(*last)
    }

    fn now(&self) -> i64 {
        self.env.time.request_time()
    }

    fn store(&self) -> PhpKeyValueExpirable<'_> {
        PhpKeyValueExpirable::new(&self.env.conn, "update", self.now())
    }

    fn releases_store(&self) -> PhpKeyValueExpirable<'_> {
        PhpKeyValueExpirable::new(&self.env.conn, "update_available_releases", self.now())
    }

    fn task_store(&self) -> PhpKeyValue<'_> {
        PhpKeyValue::new(&self.env.conn, "update_fetch_task")
    }

    /// `state`.
    #[must_use]
    pub fn state(&self) -> PhpKeyValue<'_> {
        PhpKeyValue::new(&self.env.conn, "state")
    }

    /// `state->set($name, $value)` in PHP format. PHP's State is a cache
    /// collector (`cache_bootstrap:state`, behind the APCu fast chain): the
    /// item and the bin's last write timestamp are deleted so that PHP
    /// reads the new value.
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn state_set(&self, name: &str, value: &Value) -> Result<(), Error> {
        self.state().set(name, value).await?;
        self.invalidate_state_cache().await
    }

    async fn invalidate_state_cache(&self) -> Result<(), Error> {
        invalidate_state_cache(&self.env.conn).await
    }

    /// `ModuleExtensionList::reset()` and `ThemeExtensionList::reset()`
    /// (`getProjects()` rebuilds the lists): the path names in state and
    /// the list and info cache items (PHP builds them again).
    async fn reset_extension_lists(&self) -> Result<(), Error> {
        // A bin without a table holds no item (see `invalidate_state_cache`).
        let cache_default = self.env.conn.table_exists("cache_default").await?;
        for kind in ["module", "theme"] {
            self.state().delete(&format!("system.{kind}.files")).await?;
            if !cache_default {
                continue;
            }
            let mut a = Args::new();
            a.add(":list", format!("core.extension.list.{kind}"));
            a.add(":info", format!("system.{kind}.info"));
            self.env
                .conn
                .query(
                    "DELETE FROM {cache_default} WHERE [cid] IN (:list, :info)",
                    &a,
                )
                .await?;
        }
        self.invalidate_state_cache().await
    }

    /// `ThemeExtensionList::getPathNames()` of a rendered page: after
    /// [`Self::reset_extension_lists`] deleted `system.theme.files`, PHP's
    /// next rendered page stores the theme paths again (a cron run alone
    /// does not render and leaves the state deleted).
    ///
    /// # Errors
    ///
    /// A store error.
    pub async fn restore_theme_path_names(&self) -> Result<(), Error> {
        if self.state().get("system.theme.files").await?.is_some() {
            return Ok(());
        }
        let names = crate::projects::theme_path_names()?;
        self.state_set("system.theme.files", &Value::Array(names))
            .await
    }

    /// `projectStorage($key)`.
    async fn project_storage(&self, key: &str) -> Result<PhpArray, Error> {
        if REBUILD_ROUTES.contains(&self.env.route.as_str()) {
            self.store().delete(key).await?;
            return Ok(PhpArray::new());
        }
        Ok(arr(self.store().get(key).await?.as_ref()))
    }

    /// `getProjects()`.
    ///
    /// # Errors
    ///
    /// A store error.
    pub async fn get_projects(&mut self) -> Result<PhpArray, Error> {
        if let Some(p) = self.projects.as_ref().filter(|p| !p.is_empty()) {
            return Ok(p.clone());
        }
        let mut projects = self.project_storage("update_project_projects").await?;
        if projects.is_empty() {
            let disabled = self
                .setting(&["check", "disabled_extensions"])
                .is_some_and(php_truthy);
            self.reset_extension_lists().await?;
            projects =
                crate::projects::get_projects(&self.env.modules, &self.env.themes, disabled)?;
            if let Some(feed) = &self.env.release_feed {
                crate::projects::add_rupal_project(&mut projects, feed);
            }
            if !self.drupal_core {
                projects.remove("drupal");
            }
            self.store()
                .set_with_expire(
                    "update_project_projects",
                    &Value::Array(projects.clone()),
                    3600,
                )
                .await?;
        }
        // Rows stored before the site moved to Rupal's themes.
        if !self.drupal_core {
            projects.remove("drupal");
        }
        self.projects = Some(projects.clone());
        Ok(projects)
    }

    /// `refreshUpdateData()`.
    ///
    /// # Errors
    ///
    /// A store error.
    pub async fn refresh_update_data(&mut self) -> Result<(), Error> {
        self.store().delete("update_project_projects").await?;
        self.store().delete("update_project_data").await?;
        let projects = self.get_projects().await?;
        self.releases_store().delete_all().await?;
        for (_, project) in projects.iter() {
            if let Value::Array(p) = project {
                self.create_fetch_task(p).await?;
            }
        }
        Ok(())
    }

    /// `getAvailable($refresh)`.
    ///
    /// # Errors
    ///
    /// A store or fetch error.
    pub async fn get_available(&mut self, refresh: bool) -> Result<PhpArray, Error> {
        let mut needs_refresh = false;
        let mut available = self.available_all().await?;
        let projects = self.get_projects().await?;
        for (key, project) in projects.iter() {
            let Value::Array(project) = project else {
                continue;
            };
            let entry = available.get(key.clone()).cloned();
            if !entry.as_ref().is_some_and(php_truthy) {
                self.create_fetch_task(project).await?;
                needs_refresh = true;
                continue;
            }
            let Some(Value::Array(mut a)) = entry else {
                continue;
            };
            let ctime = int(arr(project.get("info")).get("_info_file_ctime"));
            let last_fetch = int(a.get("last_fetch"));
            if ctime > last_fetch {
                a.insert("fetch_status", Value::Int(FETCH_PENDING));
            }
            if !a.get("releases").is_some_and(php_truthy)
                && !a.get("last_fetch").is_some_and(php_truthy)
            {
                a.insert("fetch_status", Value::Int(FETCH_PENDING));
            }
            let pending = int(a.get("fetch_status")) == FETCH_PENDING;
            available.insert(key.clone(), Value::Array(a));
            if pending {
                self.create_fetch_task(project).await?;
                needs_refresh = true;
            }
        }
        if needs_refresh && refresh {
            self.fetch_data().await?;
            available = self.available_all().await?;
        }
        Ok(available)
    }

    async fn available_all(&self) -> Result<PhpArray, Error> {
        let mut out = PhpArray::new();
        for (k, v) in self.releases_store().get_all().await? {
            out.insert(k.as_str(), v);
        }
        Ok(out)
    }

    /// `calculateProjectData($available)`. Projects other than `drupal` do
    /// not get `ProjectCoreCompatibility` messages (Rupal lists core projects only).
    ///
    /// # Errors
    ///
    /// A store error.
    pub async fn calculate_project_data(
        &mut self,
        available: &PhpArray,
    ) -> Result<PhpArray, Error> {
        let stored = self.project_storage("update_project_data").await?;
        if !stored.is_empty() {
            return Ok(stored);
        }
        let mut projects = self.get_projects().await?;
        process_project_info(&mut projects);
        let mut checked = Vec::new();
        for (key, project) in projects.iter() {
            let name = crate::calculator::key_string(key);
            let Value::Array(p) = project else { continue };
            match available.get(key.clone()) {
                Some(Value::Array(a)) => {
                    let done = update_project_status(
                        UpdateProject::from_array(p),
                        &ServerProjectInfo::from_array(a),
                    );
                    checked.push((name, Value::Array(done.to_array())));
                }
                Some(_) => checked.push((name, project.clone())),
                None => {
                    let mut p = p.clone();
                    p.insert("status", Value::Int(UNKNOWN));
                    p.insert("reason", s(&tr("No available releases found", &[])));
                    checked.push((name, Value::Array(p)));
                }
            }
        }
        // `drupal` is calculated first; the array keeps its key order.
        for (name, value) in checked {
            projects.insert(name.as_str(), value);
        }
        self.store()
            .set_with_expire("update_project_data", &Value::Array(projects.clone()), 3600)
            .await?;
        Ok(projects)
    }

    /// `reset()`.
    ///
    /// # Errors
    ///
    /// A store error.
    pub async fn reset(&self) -> Result<(), Error> {
        self.store().delete_all().await?;
        self.releases_store().delete_all().await?;
        Ok(())
    }

    /// `UpdateProcessor::createFetchTask($project)`.
    async fn create_fetch_task(&mut self, project: &PhpArray) -> Result<(), Error> {
        if self.fetch_tasks.as_ref().is_none_or(PhpArray::is_empty) {
            let mut tasks = PhpArray::new();
            for (k, v) in self.task_store().get_all().await? {
                tasks.insert(k.as_str(), v);
            }
            self.fetch_tasks = Some(tasks);
        }
        let name = project.get("name").map(text).unwrap_or_default();
        let known = self
            .fetch_tasks
            .as_ref()
            .and_then(|t| t.get(name.as_str()))
            .is_some_and(php_truthy);
        if !known {
            self.queue_create_item(project).await?;
            self.task_store()
                .set(&name, &Value::Array(project.clone()))
                .await?;
            let now = self.now();
            if let Some(t) = self.fetch_tasks.as_mut() {
                t.insert(name.as_str(), Value::Int(now));
            }
        }
        Ok(())
    }

    /// `DatabaseQueue::catchException()`: an error on a missing `queue`
    /// table (PHP makes it on the first write; a new site has none) reads as
    /// no items.
    async fn queue_missing(&self, e: rupal_database::Error) -> Result<(), Error> {
        if self.env.conn.table_exists("queue").await? {
            return Err(e.into());
        }
        Ok(())
    }

    async fn queue_create_item(&self, project: &PhpArray) -> Result<(), Error> {
        // ensureTableExists().
        if !self.env.conn.table_exists("queue").await? {
            let spec = rupal_keyvalue::schema::queue();
            if let Err(e) = self.env.conn.create_table("queue", &spec).await
                && !self.env.conn.table_exists("queue").await?
            {
                return Err(e.into());
            }
        }
        let mut q = self.env.conn.insert("queue");
        q.set([
            ("name", Db::from(FETCH_QUEUE)),
            (
                "data",
                Db::Bytes(rupal_php_compat::serialize(&Value::Array(project.clone()))),
            ),
            ("created", Db::Int(self.env.time.current_time())),
        ]);
        self.env.conn.execute_insert(&q).await?;
        Ok(())
    }

    async fn queue_count(&self) -> Result<i64, Error> {
        let mut a = Args::new();
        a.add(":name", FETCH_QUEUE);
        let v = match self
            .env
            .conn
            .fetch_field(
                "SELECT COUNT([item_id]) FROM {queue} WHERE [name] = :name",
                &a,
            )
            .await
        {
            Ok(v) => v,
            Err(e) => {
                self.queue_missing(e).await?;
                None
            }
        };
        Ok(match v {
            Some(Db::Int(i)) => i,
            Some(Db::Str(s)) => s.parse().unwrap_or(0),
            _ => 0,
        })
    }

    /// `DatabaseQueue::claimItem()` (lease 30 seconds).
    async fn queue_claim(&self) -> Result<Option<(i64, PhpArray)>, Error> {
        loop {
            let mut a = Args::new();
            a.add(":name", FETCH_QUEUE);
            let rows = match self
                .env
                .conn
                .fetch_all(
                    "SELECT [data], [created], [item_id] FROM {queue} q WHERE [expire] = 0 AND [name] = :name ORDER BY [created] ASC, [item_id] ASC LIMIT 1",
                    &a,
                )
                .await
            {
                Ok(rows) => rows,
                Err(e) => {
                    self.queue_missing(e).await?;
                    Vec::new()
                }
            };
            let Some(row) = rows.first() else {
                return Ok(None);
            };
            let id = row.get_i64("item_id").unwrap_or(0);
            let mut u = Args::new();
            u.add(":expire", self.env.time.current_time() + 30);
            u.add(":id", id);
            let n = self
                .env
                .conn
                .query(
                    "UPDATE {queue} SET [expire] = :expire WHERE [item_id] = :id AND [expire] = 0",
                    &u,
                )
                .await?
                .rows_affected;
            if n == 0 {
                continue;
            }
            let data = match row.get("data") {
                Some(Db::Bytes(b)) => b.clone(),
                Some(Db::Str(s)) => s.clone().into_bytes(),
                _ => Vec::new(),
            };
            let project = match rupal_php_compat::unserialize(&data) {
                Ok(Value::Array(p)) => p,
                _ => PhpArray::new(),
            };
            return Ok(Some((id, project)));
        }
    }

    async fn queue_delete(&self, id: i64) -> Result<(), Error> {
        let mut a = Args::new();
        a.add(":id", id);
        self.env
            .conn
            .query("DELETE FROM {queue} WHERE [item_id] = :id", &a)
            .await?;
        Ok(())
    }

    /// `UpdateManager::fetchDataBatch()` run until the fetch queue is empty
    /// (the `update.manual_status` batch): each claimed project is fetched
    /// and its queue item deleted. Returns `results['updated']` and
    /// `results['failures']`.
    ///
    /// # Errors
    ///
    /// A store or queue error.
    pub async fn fetch_data_batch(&mut self) -> Result<(i64, i64), Error> {
        let (mut updated, mut failures) = (0, 0);
        while let Some((id, project)) = self.queue_claim().await? {
            if self.process_fetch_task(&project).await? {
                updated += 1;
            } else {
                failures += 1;
            }
            self.queue_delete(id).await?;
        }
        Ok((updated, failures))
    }

    /// `UpdateProcessor::fetchData()`.
    ///
    /// # Errors
    ///
    /// A store error.
    pub async fn fetch_data(&mut self) -> Result<(), Error> {
        let end = wall_time() + int(self.setting(&["fetch", "timeout"]));
        if self.queue_count().await? > 0 {
            self.store().delete("update_project_data").await?;
        }
        while wall_time() < end {
            let Some((id, project)) = self.queue_claim().await? else {
                break;
            };
            self.process_fetch_task(&project).await?;
            self.queue_delete(id).await?;
        }
        Ok(())
    }

    /// `UpdateFetcher::getFetchBaseUrl($project)`.
    #[must_use]
    pub fn fetch_base_url(&self, project: &PhpArray) -> String {
        if let Some(url) = arr(project.get("info")).get("project status url") {
            return text(url);
        }
        let url = self
            .setting(&["fetch", "url"])
            .map(text)
            .unwrap_or_default();
        if url.is_empty() {
            UPDATE_DEFAULT_URL.to_owned()
        } else {
            url
        }
    }

    /// `UpdateFetcher::buildFetchUrl($project, $site_key)`.
    #[must_use]
    pub fn build_fetch_url(&self, project: &PhpArray, site_key: &str) -> String {
        let raw = |v: &str| rupal_component::php::rawurlencode(v.as_bytes());
        let name = project.get("name").map(text).unwrap_or_default();
        let mut url = format!("{}/{name}/current", self.fetch_base_url(project));
        let project_type = project.get("project_type").map(text).unwrap_or_default();
        if !site_key.is_empty() && !project_type.contains("disabled") {
            url.push(if url.contains('?') { '&' } else { '?' });
            url.push_str("site_key=");
            url.push_str(&raw(site_key));
            let version = arr(project.get("info"))
                .get("version")
                .map(text)
                .unwrap_or_default();
            if !version.is_empty() && version != "0" {
                url.push_str("&version=");
                url.push_str(&raw(&version));
            }
            let list: Vec<String> = arr(project.get("includes"))
                .iter()
                .map(|(k, _)| crate::calculator::key_string(k))
                .collect();
            url.push_str("&list=");
            url.push_str(&raw(&list.join(",")));
        }
        url
    }

    /// `UpdateFetcher::doRequest()`: the body, or `''` after logging the
    /// error in the `update` channel.
    async fn fetch(&self, url: &str) -> String {
        let client = match rupal_http_client::ClientFactory::new(self.env.http.clone())
            .from_options(&rupal_kernel::HttpClientConfig::default())
        {
            Ok(c) => c,
            Err(e) => {
                self.log_exception("GuzzleHttp\\Exception\\ConnectException", &e.to_string())
                    .await;
                return String::new();
            }
        };
        let response = client.get(url).header("Accept", "text/xml").send().await;
        match response {
            Ok(r) if r.status().is_client_error() || r.status().is_server_error() => {
                let status = r.status();
                let kind = if status.is_client_error() {
                    ("GuzzleHttp\\Exception\\ClientException", "Client error")
                } else {
                    ("GuzzleHttp\\Exception\\ServerException", "Server error")
                };
                let body = r.text().await.unwrap_or_default();
                let mut message = format!(
                    "{}: `GET {}` resulted in a `{} {}` response",
                    kind.1,
                    uri_for_message(url),
                    status.as_u16(),
                    diagnostic_escape(status.canonical_reason().unwrap_or_default()),
                );
                if let Some(summary) = body_summary(&body) {
                    message.push_str(": ");
                    message.push_str(&diagnostic_escape(&summary));
                }
                self.log_exception(kind.0, &message).await;
                String::new()
            }
            Ok(r) => r.text().await.unwrap_or_default(),
            Err(e) => {
                self.log_exception("GuzzleHttp\\Exception\\ConnectException", &e.to_string())
                    .await;
                String::new()
            }
        }
    }

    /// `Error::logException($this->logger, $exception)` in the `update`
    /// channel.
    async fn log_exception(&self, php_type: &str, message: &str) {
        let Some(meta) = &self.env.log else { return };
        let mut meta = meta.clone();
        meta.channel = "update".into();
        meta.timestamp = wall_time();
        let vars = [
            ("%type".to_owned(), LogValue::Str(php_type.to_owned())),
            ("@message".to_owned(), LogValue::Str(message.to_owned())),
            (
                "%function".to_owned(),
                LogValue::Str("GuzzleHttp\\Exception\\RequestException::create()".into()),
            ),
            ("%file".to_owned(), LogValue::Str("rupal".into())),
            ("%line".to_owned(), LogValue::Int(0)),
            ("@backtrace_string".to_owned(), LogValue::Str(String::new())),
        ];
        let _ = DbLog::new(Arc::clone(&self.env.conn))
            .log(
                RfcLogLevel::Error,
                "%type: @message in %function (line %line of %file).",
                &vars,
                &meta,
            )
            .await;
    }

    /// `Crypt::hmacBase64($base_url, $private_key)`.
    async fn site_key(&self) -> Result<String, Error> {
        let key = self
            .state()
            .get(rupal_keyvalue::private_key::PRIVATE_KEY_STATE)
            .await?
            .map(|v| text(&v))
            .unwrap_or_default();
        Ok(rupal_component::crypt::hmac_base64(
            self.env.base_url.as_bytes(),
            key.as_bytes(),
        ))
    }

    /// `UpdateProcessor::processFetchTask($project)`.
    ///
    /// # Errors
    ///
    /// A store error.
    pub async fn process_fetch_task(&mut self, project: &PhpArray) -> Result<bool, Error> {
        let request_time = self.now();
        let diff = self.env.time.current_time() - request_time;
        if !self.failed.as_ref().is_some_and(php_truthy) {
            self.failed = self.store().get("fetch_failures").await?;
        }
        let max_attempts = int(self.setting(&["fetch", "max_attempts"]));
        let site_key = self.site_key().await?;
        let base = self.fetch_base_url(project);
        let name = project.get("name").map(text).unwrap_or_default();
        let failures = |failed: &Option<Value>| {
            failed
                .as_ref()
                .and_then(Value::as_array)
                .and_then(|f| f.get(base.as_str()))
                .map_or(0, |v| int(Some(v)))
        };
        let mut data = String::new();
        if failures(&self.failed) == 0 || failures(&self.failed) < max_attempts {
            let url = self.build_fetch_url(project, &site_key);
            data = self.fetch(&url).await;
        }
        let mut success = false;
        let mut available = PhpArray::new();
        if data.is_empty() {
            available.insert("project_status", s("not-fetched"));
            let count = failures(&self.failed) + 1;
            let mut failed = match self.failed.take() {
                Some(Value::Array(a)) => a,
                _ => PhpArray::new(),
            };
            failed.insert(base.as_str(), Value::Int(count));
            self.failed = Some(Value::Array(failed));
        } else if let Some(parsed) = crate::xml::parse_xml(&data) {
            available = parsed;
            success = !available.is_empty();
        }
        let days = int(self.setting(&["check", "interval_days"]));
        available.insert("last_fetch", Value::Int(request_time + diff));
        self.releases_store()
            .set_with_expire(&name, &Value::Array(available), diff + 60 * 60 * 24 * days)
            .await?;
        self.store()
            .set_with_expire(
                "fetch_failures",
                self.failed.as_ref().unwrap_or(&Value::Null),
                diff + 60 * 5,
            )
            .await?;
        self.state_set("update.last_check", &Value::Int(request_time + diff))
            .await?;
        self.task_store().delete(&name).await?;
        Ok(success)
    }
}

/// `UriRedactor::redactUriForMessage()` of Guzzle: the URI without its
/// query and fragment, the user info replaced by `***`.
fn uri_for_message(url: &str) -> String {
    let end = url.find(['?', '#']).unwrap_or(url.len());
    let mut uri = url[..end].to_owned();
    if let Some(scheme) = uri.find("://") {
        let rest = &uri[scheme + 3..];
        let authority = &rest[..rest.find('/').unwrap_or(rest.len())];
        if let Some(at) = authority.rfind('@').filter(|at| *at > 0) {
            uri = format!("{}***{}", &uri[..scheme + 3], &uri[scheme + 3 + at..]);
        }
    }
    diagnostic_escape(&uri)
}

/// `DiagnosticValue::escape()` of Guzzle: C0 and C1 control characters as
/// `\xNN`.
fn diagnostic_escape(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for c in value.chars() {
        let code = u32::from(c);
        if code <= 0x1F || (0x7F..=0x9F).contains(&code) {
            out.push_str(&format!("\\x{:02X}", code & 0xFF));
        } else {
            out.push(c);
        }
    }
    out
}

/// `Message::bodySummary()` of Guzzle (120 bytes): `None` for an empty
/// body or one with a non-printable character.
fn body_summary(body: &str) -> Option<String> {
    const TRUNCATE_AT: usize = 120;
    if body.is_empty() {
        return None;
    }
    let mut end = body.len().min(TRUNCATE_AT);
    while !body.is_char_boundary(end) {
        end -= 1;
    }
    let mut summary = body[..end].to_owned();
    if body.len() > TRUNCATE_AT {
        summary.push_str(" (truncated...)");
    }
    let printable = summary
        .chars()
        .all(|c| matches!(c, '\n' | '\r' | '\t') || !c.is_control());
    printable.then_some(summary)
}

#[cfg(test)]
mod guzzle_message_tests {
    use super::*;

    #[test]
    fn message_parts_match_guzzle() {
        assert_eq!(
            uri_for_message("http://u:p@h:1/missing/drupal/current?site_key=a&list=b"),
            "http://***@h:1/missing/drupal/current"
        );
        assert_eq!(diagnostic_escape("a\nb"), "a\\x0Ab");
        assert_eq!(body_summary("Not found").as_deref(), Some("Not found"));
        assert_eq!(body_summary(""), None);
        assert_eq!(body_summary("a\u{1}b"), None);
        let long = "x".repeat(130);
        assert_eq!(
            body_summary(&long),
            Some(format!("{} (truncated...)", "x".repeat(120)))
        );
    }
}

#[cfg(test)]
mod state_cache_tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use super::*;

    /// A new site has no `cache_bootstrap` table until the first cache
    /// write; deleting the state cache items must not fail there (the first
    /// page of a fresh SQLite site answered 500).
    #[tokio::test]
    async fn state_cache_delete_without_and_with_the_bin() {
        let conn = Connection::connect("sqlite::memory:", Default::default())
            .await
            .unwrap();
        invalidate_state_cache(&conn).await.unwrap();
        conn.query(
            "CREATE TABLE {cache_bootstrap} (cid VARCHAR(255) PRIMARY KEY)",
            &Args::new(),
        )
        .await
        .unwrap();
        for cid in ["state", "last_write_timestamp_cache_bootstrap", "other"] {
            let mut a = Args::new();
            a.add(":cid", cid);
            conn.query("INSERT INTO {cache_bootstrap} (cid) VALUES (:cid)", &a)
                .await
                .unwrap();
        }
        invalidate_state_cache(&conn).await.unwrap();
        let rows = conn
            .fetch_all("SELECT cid FROM {cache_bootstrap}", &Args::new())
            .await
            .unwrap();
        let cids: Vec<String> = rows
            .iter()
            .filter_map(|r| r.get_str("cid").map(str::to_owned))
            .collect();
        assert_eq!(cids, ["other"]);
    }
}
