//! The HTTP layer of Rupal (parts of tasks 2 and 3).
//!
//! An axum application with tower middleware in the order of Drupal's HTTP
//! stack and kernel events (`docs/guides/http.md`):
//!
//! | Layer (outer first) | Drupal (PHP) |
//! |---|---|
//! | [`static_files`]: files, deny rules, `index.php` | web server (nginx rules / `.htaccess`) |
//! | trusted host, kernel snapshot, [`RequestContext`] | `DrupalKernel::handle()` (`initializeSettings()`, boot) |
//! | session start / save, `Set-Cookie` | `http_middleware.session` (`Session` middleware) |
//! | kernel: OPTIONS, authentication, routing, parameter conversion, access, controller, exceptions | `HttpKernel` events `kernel.request` (`OptionsRequestSubscriber` 1000, `AuthenticationSubscriber` 300, `RouterListener` 32 with `AccessAwareRouter`), controller, `kernel.exception` subscribers |
//!
//! No route has a Rust controller yet. A route that matches and passes the
//! access checks answers `501 Not Implemented` with the header
//! `X-Rupal-Not-Implemented: <route name>` (and
//! `X-Rupal-Not-Implemented-Reason`), so the parity harness can count them.
//! The same marker is used for access checks, parameter converters and PHP
//! scripts that are not ported.

pub mod access;
mod api;
#[cfg(feature = "drupal-themes")]
mod assets;
mod breadcrumb;
mod content_translation;
mod cron;
mod exception_log;
mod format_exception;
pub mod host;
mod language;
mod live;
mod menu;
pub mod multipart;
mod page;
mod page_cache;
pub mod params;
mod pipeline;
pub mod routes;
mod rupal_assets;
pub mod static_files;
mod workspaces;

pub use live::LiveSite;
pub use pipeline::{NOT_IMPLEMENTED_HEADER, NOT_IMPLEMENTED_REASON_HEADER, QueryCount};

use rupal_database::Connection;
use rupal_kernel::{Clock, ContextTime, CoreExtension, Kernel, RequestContext, Settings};
use rupal_keyvalue::{CsrfTokenGenerator, PrivateKey, State};
use rupal_session::{SessionConfiguration, SessionHandler, SessionManager, SessionOptions};
use std::path::PathBuf;
use std::sync::Arc;

/// Options of [`HttpSite::boot`].
#[derive(Debug, Clone, Default)]
pub struct SiteOptions {
    /// The site root: the folder that the relative file paths of the
    /// settings start from (`sites/default/files`), served by the web server
    /// rules ([`static_files`]). With the `drupal-themes` feature it may be a
    /// Drupal docroot (a site on a Drupal theme).
    /// `None`: no files.
    pub site_root: Option<PathBuf>,
    /// Enables `GET /_rupal/debug/login?name=<user>` and
    /// `GET /_rupal/debug/logout` (parity runs and tests without the user
    /// module, whose login form is the real way in). Never enable this on a
    /// public server.
    pub debug_login: bool,
    /// More routing files as `(module, YAML)`.
    pub extra_routes: Vec<(String, String)>,
    /// The clock (default: `$settings['rupal_parity_clock']` or the system clock).
    pub clock: Option<Clock>,
    /// Session options (default: `core.services.yml`).
    pub session: Option<SessionOptions>,
}

/// An error while booting the HTTP layer.
#[derive(Debug, thiserror::Error)]
pub enum BootError {
    /// Config could not be read.
    #[error("config: {0}")]
    Config(String),
    /// The kernel could not boot.
    #[error(transparent)]
    Kernel(#[from] rupal_kernel::KernelError),
    /// The route table could not be built.
    #[error(transparent)]
    Routes(#[from] routes::RouteTableError),
}

/// Everything a request needs. Share it with `Arc`.
#[derive(Debug)]
pub struct HttpSite {
    kernel: Kernel,
    settings: Arc<Settings>,
    conn: Arc<Connection>,
    clock: Clock,
    routes: routes::RouteTable,
    sessions: Arc<SessionManager>,
    csrf: Arc<CsrfTokenGenerator>,
    time: Arc<dyn rupal_kernel::TimeInterface>,
    hosts: host::TrustedHosts,
    files: Option<static_files::StaticFiles>,
    page: Option<Arc<rupal_page::PageSite>>,
    /// The page assembly of the admin theme when it differs from the
    /// default theme (`AdminNegotiator`).
    admin_page: Option<Arc<rupal_page::PageSite>>,
    /// Why the admin theme failed to boot (its admin routes then render in
    /// the default theme).
    admin_page_error: Option<String>,
    page_error: Option<String>,
    /// Why the menu definitions (local tasks, actions, menu blocks) failed
    /// to load, if they did.
    menu_error: Option<String>,
    menu: Option<menu::MenuDefinitions>,
    enabled: Vec<String>,
    /// The installed themes (`core.extension`): the page config reads
    /// their settings with the other page config (`page::load_config`).
    themes: Vec<String>,
    missing: Vec<String>,
    debug_login: bool,
    /// Set by [`LiveSite`]: swaps the site after a module install or
    /// uninstall in a request.
    reload: std::sync::OnceLock<ReloadHook>,
    /// Set by [`LiveSite`]: `RouteBuilder::rebuild()` after a request whose
    /// config changes need it.
    rebuild_router: std::sync::OnceLock<ReloadHook>,
    /// The [`rupal_page::hooks::RouterRebuildConfig`] registrations of the
    /// enabled modules.
    router_rebuild: Vec<&'static rupal_page::hooks::RouterRebuildConfig>,
    /// The names that a request records for them (`None`: no registration).
    router_rebuild_filter: Option<rupal_config::changes::ChangeFilter>,
}

/// [`rupal_page::SiteReload`] with a `Debug` impl.
#[derive(Clone)]
pub(crate) struct ReloadHook(pub(crate) rupal_page::SiteReload);

impl std::fmt::Debug for ReloadHook {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ReloadHook")
    }
}

impl HttpSite {
    /// Boots: reads `core.extension` from the `config` table, boots the
    /// kernel with the compiled-in modules (`Kernel::boot_available`) and
    /// builds the route table of all enabled modules.
    ///
    /// # Errors
    ///
    /// [`BootError`] when config cannot be read, the kernel does not boot,
    /// or a routing file is invalid.
    pub async fn boot(
        settings: Settings,
        conn: Arc<Connection>,
        options: SiteOptions,
    ) -> Result<Self, BootError> {
        let storage = rupal_config::DatabaseStorage::new(&conn);
        let ext = storage
            .read("", "core.extension")
            .await
            .map_err(|e| BootError::Config(e.to_string()))?
            .ok_or_else(|| BootError::Config("no config core.extension".into()))?;
        let ext = CoreExtension::from_php(&ext).map_err(|e| BootError::Config(e.to_string()))?;
        let enabled: Vec<String> = ext.modules().iter().map(|(n, _)| n.clone()).collect();
        let themes: Vec<String> = ext.themes().iter().map(|(n, _)| n.clone()).collect();
        let settings = Arc::new(settings);
        let boot = Kernel::boot_available(&ext, Arc::clone(&settings))?;
        // Route subscribers of the module crates (`RoutesAlter`) read config
        // objects by prefix (`views.view.`).
        let mut route_config = std::collections::BTreeMap::new();
        let prefixes: Vec<&str> = inventory::iter::<rupal_page::hooks::RouteConfigPrefix>
            .into_iter()
            .map(|p| p.0)
            .collect();
        if !prefixes.is_empty() {
            let names = storage
                .list_all_prefixes("", &prefixes)
                .await
                .map_err(|e| BootError::Config(e.to_string()))?;
            for (name, data) in storage
                .read_multiple("", &names)
                .await
                .map_err(|e| BootError::Config(e.to_string()))?
            {
                if let rupal_php_compat::Value::Array(a) = data {
                    route_config.insert(name, a);
                }
            }
        }
        let snapshot = boot.kernel.snapshot();
        let hooks = snapshot.hooks();
        let routes =
            routes::RouteTable::build_with(&enabled, &options.extra_routes, |collection| {
                // `ImageStyleRoutes::routes()`; a public path that does not
                // compile keeps the generated path (no derivatives).
                // An absolute public path uses the path of
                // `file_public_base_url`.
                let public = settings
                    .public_files_url_path()
                    .map_or_else(|| settings.public_files(), std::path::PathBuf::from);
                let _ = routes::image_style_routes(collection, &public);
                let mut args = rupal_page::hooks::RoutesAlterArgs {
                    config: &route_config,
                    collection,
                };
                hooks.invoke_all::<rupal_page::hooks::RoutesAlter>(&mut args);
            })?;
        let clock = options
            .clock
            .unwrap_or_else(|| Clock::from_settings(settings.parity_clock));
        let time: Arc<dyn rupal_kernel::TimeInterface> = Arc::new(ContextTime::new(clock));
        let sessions = Arc::new(SessionManager::new(
            SessionHandler::new(Arc::clone(&conn), Arc::clone(&time)),
            SessionConfiguration::new(options.session.unwrap_or_default()),
            Arc::clone(&time),
            settings.session_write_interval,
        ));
        let state = Arc::new(State::new(Arc::new(rupal_keyvalue::DatabaseStorage::new(
            Arc::clone(&conn),
            "state",
        ))));
        let csrf = Arc::new(CsrfTokenGenerator::new(
            Arc::new(PrivateKey::new(state)),
            settings.hash_salt.clone(),
        ));
        let files = options
            .site_root
            .as_ref()
            .map(|d| static_files::StaticFiles::new(d.clone(), Some(&settings)));
        // No site_root: an empty path; only Rupal themes boot (page::boot_theme).
        let no_site_root = std::path::PathBuf::new();
        let site_root = options.site_root.as_deref().unwrap_or(&no_site_root);
        let (page, page_error) = match page::boot(&storage, &ext, site_root, &routes).await {
            Ok(p) => (Some(Arc::new(p)), None),
            Err(e) => (None, Some(e)),
        };
        let (admin_page, admin_page_error) = match &page {
            Some(_) => match page::boot_admin(&storage, &ext, site_root, &routes).await {
                Ok(p) => (p.map(Arc::new), None),
                Err(e) => (None, Some(e)),
            },
            None => (None, None),
        };
        let (menu, menu_error) = match &page {
            Some(p) => {
                // Local tasks and actions; an unported deriver leaves the
                // menu blocks not implemented.
                match menu::boot_definitions(&ext, &p.theme().name) {
                    Ok(m) => (Some(m), None),
                    Err(e) => (None, Some(e.to_string())),
                }
            }
            None => (None, None),
        };
        let router_rebuild: Vec<&'static rupal_page::hooks::RouterRebuildConfig> =
            inventory::iter::<rupal_page::hooks::RouterRebuildConfig>
                .into_iter()
                .filter(|r| enabled.iter().any(|m| m == r.module))
                .collect();
        let router_rebuild_filter = (!router_rebuild.is_empty()).then(|| {
            let registrations = router_rebuild.clone();
            rupal_config::changes::ChangeFilter::new(move |name: &str| {
                registrations.iter().any(|r| r.matches(name))
            })
        });
        Ok(Self {
            kernel: boot.kernel,
            hosts: host::TrustedHosts::new(&settings.trusted_host_patterns),
            settings,
            conn,
            clock,
            routes,
            sessions,
            csrf,
            time,
            files,
            page,
            admin_page,
            admin_page_error,
            page_error,
            menu_error,
            menu,
            enabled,
            themes,
            missing: boot.missing,
            debug_login: options.debug_login,
            reload: std::sync::OnceLock::new(),
            rebuild_router: std::sync::OnceLock::new(),
            router_rebuild,
            router_rebuild_filter,
        })
    }

    /// The axum application.
    pub fn router(self: Arc<Self>) -> axum::Router {
        pipeline::app(self)
    }

    /// Serves HTTP/1.1 on `listener` until the process ends. The client
    /// address is the session `hostname`.
    ///
    /// # Errors
    ///
    /// An I/O error of the listener.
    pub async fn serve(self: Arc<Self>, listener: tokio::net::TcpListener) -> std::io::Result<()> {
        let app = self.router();
        axum::serve(
            listener,
            app.into_make_service_with_connect_info::<std::net::SocketAddr>(),
        )
        .await
    }

    /// The route table.
    pub fn routes(&self) -> &routes::RouteTable {
        &self.routes
    }

    /// `MenuLinkManager::rebuild()` into an empty `menu_tree` table: the
    /// rebuild of `drupal_flush_all_caches()` at the end of an install
    /// (`install_finished()`). Discovery takes the declared menu links
    /// of the enabled modules, keeps links whose
    /// route exists, applies `core.menu.static_menu_link_overrides`; no
    /// `menu_link_content` links exist yet. Returns the number of rows.
    ///
    /// # Errors
    ///
    /// The table is not empty, a links file is invalid, an unported
    /// deriver, or a database error.
    pub async fn rebuild_menu_tree(&self) -> Result<usize, String> {
        self.rebuild_menu_links().await.map(|c| c.added)
    }

    /// `MenuLinkManager::rebuild()` on a table that may have rows (after a
    /// module install or uninstall): see
    /// [`rupal_menu::links::write_rebuild_in_place`].
    ///
    /// # Errors
    ///
    /// A links file is invalid, an unported deriver, or a database error.
    pub async fn rebuild_menu_links(&self) -> Result<rupal_menu::links::RebuildCounts, String> {
        self.rebuild_menu_links_with(rupal_menu::links::MenuTagInvalidation::WhenChanged)
            .await
    }

    /// [`HttpSite::rebuild_menu_links`] with the choice of when the menu
    /// cache tags are invalidated.
    ///
    /// # Errors
    ///
    /// A links file is invalid, an unported deriver, or a database error.
    pub async fn rebuild_menu_links_with(
        &self,
        invalidation: rupal_menu::links::MenuTagInvalidation,
    ) -> Result<rupal_menu::links::RebuildCounts, String> {
        use rupal_php_compat::Value;
        let storage = rupal_config::DatabaseStorage::without_caches(&self.conn);
        let extensions: Vec<rupal_menu::links::Extension> = self
            .enabled
            .iter()
            .map(|name| rupal_menu::links::Extension::declared(name))
            .collect();
        let mut node_types = Vec::new();
        let names = storage
            .list_all("", "node.type.")
            .await
            .map_err(|e| e.to_string())?;
        for (_, data) in storage
            .read_multiple("", &names)
            .await
            .map_err(|e| e.to_string())?
        {
            let id = data.get("type").and_then(Value::as_str).unwrap_or_default();
            let label = data.get("name").and_then(Value::as_str).unwrap_or_default();
            node_types.push((id.to_owned(), label.to_owned(), 0));
        }
        let overrides = match storage
            .read("", "core.menu.static_menu_link_overrides")
            .await
            .map_err(|e| e.to_string())?
        {
            Some(Value::Array(a)) => match a.get("definitions") {
                Some(Value::Array(d)) => d.clone(),
                _ => rupal_php_compat::PhpArray::new(),
            },
            _ => rupal_php_compat::PhpArray::new(),
        };
        // ViewsMenuLink: the `views.view.*` configs and the route names of
        // views that took over a path (state `views.view_route_names`).
        let mut views = Vec::new();
        if self.module_enabled("views") {
            let names = storage
                .list_all("", "views.view.")
                .await
                .map_err(|e| e.to_string())?;
            for (_, data) in storage
                .read_multiple("", &names)
                .await
                .map_err(|e| e.to_string())?
            {
                if let Value::Array(a) = data {
                    views.push(a);
                }
            }
        }
        let route_names = {
            let state = rupal_keyvalue::State::new(Arc::new(rupal_keyvalue::DatabaseStorage::new(
                Arc::clone(&self.conn),
                rupal_keyvalue::State::COLLECTION,
            )));
            match state
                .get("views.view_route_names")
                .await
                .map_err(|e| e.to_string())?
            {
                Some(j) => match rupal_keyvalue::json_to_php(&j) {
                    Value::Array(a) => a,
                    _ => rupal_php_compat::PhpArray::new(),
                },
                None => rupal_php_compat::PhpArray::new(),
            }
        };
        let provider = self.routes.router().provider();
        let exists = |r: &str| provider.route_by_name(r).is_some();
        // MenuLinkContentDeriver: the links with `rediscover = 1`. The path
        // validator of their `internal:` URIs is the site's router (no
        // request: no alias or language prefix).
        let menu_link_content = if self.module_enabled("menu_link_content") {
            let router = self.routes.router();
            let match_path = |path: &str| {
                router
                    .match_request(&rupal_routing::MatchRequest::get(path))
                    .ok()
                    .map(|m| (m.route_name.as_str().to_owned(), m.raw_variables()))
            };
            rupal_menu::content::rediscovered_definitions(&self.conn, &match_path)
                .await
                .map_err(|e| e.to_string())?
        } else {
            Vec::new()
        };
        let definitions = rupal_menu::links::discover(&rupal_menu::links::DiscoveryInput {
            extensions: &extensions,
            node_types: &node_types,
            route_exists: &exists,
            static_overrides: &overrides,
            menu_link_content,
            views: rupal_menu::links::views_menu_links(&views, &route_names),
            create_links_weight: rupal_menu::links::next_create_links_weight(
                self.enabled.iter().any(|m| m == "navigation")
                    && self.enabled.iter().any(|m| m == "node"),
            ),
        })
        .map_err(|e| e.to_string())?;
        rupal_menu::links::write_rebuild(&self.conn, &definitions, invalidation)
            .await
            .map_err(|e| e.to_string())
    }

    /// The recorder of a request's config changes that may need a router
    /// rebuild (`None`: no enabled module has a
    /// [`rupal_page::hooks::RouterRebuildConfig`]).
    pub(crate) fn config_changes(&self) -> Option<Arc<rupal_config::ConfigChanges>> {
        self.router_rebuild_filter
            .as_ref()
            .map(|f| rupal_config::ConfigChanges::new(f.clone()))
    }

    /// True when one of `changes` sets the router rebuild needed
    /// (`setRebuildNeeded()` of the enabled modules).
    #[must_use]
    pub fn router_rebuild_needed(&self, changes: &[rupal_config::ConfigChange]) -> bool {
        changes.iter().any(|c| {
            self.router_rebuild
                .iter()
                .any(|r| r.matches(&c.name) && (r.needs)(&c.name, c.old.as_ref(), c.new.as_ref()))
        })
    }

    /// `RouteBuilder::rebuildIfNeeded()` at the end of a request: the
    /// [`LiveSite`] rebuilds the router (a site without one does nothing).
    pub(crate) async fn rebuild_router_if_needed(&self, changes: &[rupal_config::ConfigChange]) {
        if !self.router_rebuild_needed(changes) {
            return;
        }
        if let Some(hook) = self.rebuild_router.get() {
            (hook.0)().await;
        }
    }

    /// Enabled modules (`core.extension`), compiled in or not.
    pub fn enabled_modules(&self) -> &[String] {
        &self.enabled
    }

    /// Enabled modules that are not compiled into this binary.
    pub fn missing_modules(&self) -> &[String] {
        &self.missing
    }

    /// The route table of the default theme's page assembly (the URL
    /// generator of its pages and templates). A test checks with it that a
    /// site swap frees the old site's routes.
    pub fn page_routes(&self) -> Option<Arc<rupal_routing::RouteProvider>> {
        self.page.as_ref().map(|p| p.routes())
    }

    /// True when the default theme is one of Rupal's themes: the site prints
    /// Rupal's product wording. A site on a Drupal
    /// theme (the legacy path) keeps PHP's text.
    pub fn rupal_site(&self) -> bool {
        self.page
            .as_ref()
            .is_some_and(|p| p.rupal_templates().is_some())
    }

    /// Why HTML pages are not rendered (no site_root, unsupported theme), if so.
    pub fn page_error(&self) -> Option<&str> {
        self.page_error.as_deref()
    }

    /// Why the admin theme's page assembly failed to boot, if it did (its
    /// admin routes then render in the default theme).
    pub fn admin_page_error(&self) -> Option<&str> {
        self.admin_page_error.as_deref()
    }

    /// Why menu blocks, local tasks and actions are not served (the menu
    /// definitions failed to load), if they are not.
    pub fn menu_error(&self) -> Option<&str> {
        self.menu_error.as_deref()
    }

    /// The database connection.
    pub fn connection(&self) -> &Arc<Connection> {
        &self.conn
    }

    /// The per-request context (one kernel snapshot, request time).
    fn request_context(&self) -> RequestContext {
        RequestContext {
            snapshot: self.kernel.snapshot(),
            settings: Arc::clone(&self.settings),
            time: rupal_kernel::RequestTime::start(self.clock),
        }
    }

    fn module_enabled(&self, name: &str) -> bool {
        self.enabled.iter().any(|m| m == name)
    }
}
