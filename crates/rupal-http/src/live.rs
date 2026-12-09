//! The running site that follows module installs and uninstalls: [`LiveSite`] holds the current [`HttpSite`] (kernel
//! snapshot, route table, page assembly, menu definitions) behind an
//! [`ArcSwap`]. A request takes the current site once at its start and keeps
//! it to the end; a module install or uninstall (`rupal pm:install` in another
//! process, or the admin form) changes `core.extension`, and the next
//! [`LiveSite::reload_if_changed`] boots a new site from the database and
//! swaps it in. The process keeps running; requests in flight finish on the
//! old site.
//!
//! A request whose config changes set the router rebuild needed (a view
//! with a new page display, a new content type: the registrations
//! [`rupal_page::hooks::RouterRebuildConfig`]) calls
//! [`LiveSite::rebuild_router`] before it answers: a new site with a new
//! route table is swapped in the same way, then the `RoutingEvents::FINISHED`
//! steps run (cache tags, menu links).
//!
//! PHP Drupal reads its container from `cache_container` on each request and
//! sees a rebuilt one at once. `rupal serve` polls the `core.extension` row
//! ([`LiveSite::watch`], one primary-key read per interval) and reloads in
//! the same process right after its own installs.

use std::sync::Arc;
use std::time::Duration;

use arc_swap::ArcSwap;
use axum::extract::Request;
use axum::response::IntoResponse;
use rupal_database::Connection;
use rupal_kernel::Settings;
use tower::ServiceExt;

use crate::{BootError, HttpSite, SiteOptions};

/// One booted site and its axum application.
struct Generation {
    site: Arc<HttpSite>,
    app: axum::Router,
    /// The stored `core.extension` row the site was booted from.
    extension: Option<Vec<u8>>,
}

/// A site that swaps itself when `core.extension` changes. Share it with
/// `Arc`.
pub struct LiveSite {
    current: ArcSwap<Generation>,
    settings: Settings,
    conn: Arc<Connection>,
    options: SiteOptions,
    reload: tokio::sync::Mutex<u64>,
    guard: std::sync::OnceLock<SiteGuard>,
    me: std::sync::OnceLock<std::sync::Weak<LiveSite>>,
}

/// A check that a new site must pass before it serves (`rupal serve`:
/// no enabled module that the binary does not have). A site that
/// fails it answers 503 for every request: Rupal never serves without the
/// hooks of an enabled module.
pub type SiteGuard = Box<dyn Fn(&HttpSite) -> Result<(), String> + Send + Sync>;

impl std::fmt::Debug for LiveSite {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LiveSite")
            .field("generation", &self.generation())
            .finish_non_exhaustive()
    }
}

async fn read_extension(conn: &Connection) -> Result<Option<Vec<u8>>, BootError> {
    rupal_config::DatabaseStorage::new(conn)
        .read_raw("", "core.extension")
        .await
        .map_err(|e| BootError::Config(e.to_string()))
}

/// Empties the cache bins (`drupal_flush_all_caches()` as Rupal does it).
async fn rupal_update_flush(conn: &Connection) -> Result<(), String> {
    rupal_update::flush::drupal_flush_all_caches(conn)
        .await
        .map(|_| ())
        .map_err(|e| e.to_string())
}

/// An application that answers 503 to every request.
fn refusing_app(reason: String) -> axum::Router {
    axum::Router::new().fallback(move || {
        let reason = reason.clone();
        async move {
            (
                axum::http::StatusCode::SERVICE_UNAVAILABLE,
                format!("Rupal does not serve this site: {reason}\n"),
            )
        }
    })
}

impl LiveSite {
    /// Boots the first site ([`HttpSite::boot`]).
    ///
    /// # Errors
    ///
    /// See [`HttpSite::boot`].
    pub async fn boot(
        settings: Settings,
        conn: Arc<Connection>,
        options: SiteOptions,
    ) -> Result<Arc<Self>, BootError> {
        let extension = read_extension(&conn).await?;
        let site =
            Arc::new(HttpSite::boot(settings.clone(), Arc::clone(&conn), options.clone()).await?);
        let app = Arc::clone(&site).router();
        let live = Arc::new(Self {
            current: ArcSwap::from_pointee(Generation {
                site,
                app,
                extension,
            }),
            settings,
            conn,
            options,
            reload: tokio::sync::Mutex::new(0),
            guard: std::sync::OnceLock::new(),
            me: std::sync::OnceLock::new(),
        });
        let _ = live.me.set(Arc::downgrade(&live));
        live.set_reload_hook(&live.site());
        Ok(live)
    }

    /// Gives `site` the hook that its requests call after a module install
    /// or uninstall ([`rupal_page::RequestServices::site_reload`]) and the
    /// one they call when their config changes need a router rebuild.
    fn set_reload_hook(self: &Arc<Self>, site: &HttpSite) {
        let weak = Arc::downgrade(self);
        let hook: rupal_page::SiteReload = Arc::new(move || {
            let weak = weak.clone();
            Box::pin(async move {
                if let Some(live) = weak.upgrade() {
                    live.after_module_change().await;
                }
            })
        });
        let _ = site.reload.set(crate::ReloadHook(hook));
        let weak = Arc::downgrade(self);
        let hook: rupal_page::SiteReload = Arc::new(move || {
            let weak = weak.clone();
            Box::pin(async move {
                if let Some(live) = weak.upgrade() {
                    live.rebuild_router().await;
                }
            })
        });
        let _ = site.rebuild_router.set(crate::ReloadHook(hook));
    }

    /// `RouteBuilder::rebuild()` without a module change: a new site (route
    /// table, page assembly, menu definitions) from the database is swapped
    /// in, then [`LiveSite::router_rebuild_finished`]. Errors are printed;
    /// the old site stays.
    pub async fn rebuild_router(self: &Arc<Self>) {
        if let Err(e) = self.reload(true).await {
            eprintln!("rupal serve: router rebuild failed, the old site stays: {e}");
            return;
        }
        self.router_rebuild_finished().await;
    }

    /// The `RoutingEvents::FINISHED` subscribers of a router rebuild, in
    /// PHP's priority order: `CacheRouterRebuildSubscriber` (200:
    /// `4xx-response`, `route_match`, `http_response`),
    /// `MenuRouterRebuildSubscriber` (100: `MenuLinkManager::rebuild()`,
    /// which invalidates `config:system.menu.<menu>` of every menu and
    /// empties the `menu` bin, then `local_task`) and
    /// `RouteProvider::reset()` (`routes`). Errors are printed.
    async fn router_rebuild_finished(&self) {
        let tags = |list: &[&str]| list.iter().map(|t| (*t).to_owned()).collect::<Vec<_>>();
        if let Err(e) = rupal_cache::invalidate_tags_now(
            &self.conn,
            &tags(&["4xx-response", "route_match", "http_response"]),
        )
        .await
        {
            eprintln!("rupal serve: cache tag invalidation failed: {e}");
        }
        let site = self.site();
        // One PHP request: its own `static` variables.
        rupal_menu::links::reset_create_links_weight();
        if let Err(e) = site
            .rebuild_menu_links_with(rupal_menu::links::MenuTagInvalidation::Always)
            .await
        {
            eprintln!("rupal serve: menu_tree rebuild failed: {e}");
        }
        // `\Drupal::cache('menu')->deleteAll()`; the bin table exists only
        // after its first write.
        let _ = self
            .conn
            .execute_delete(&self.conn.delete("cache_menu"))
            .await;
        for tag in ["local_task", "routes"] {
            if let Err(e) = rupal_cache::invalidate_tags_now(&self.conn, &tags(&[tag])).await {
                eprintln!("rupal serve: cache tag invalidation failed: {e}");
            }
        }
    }

    /// After a module install or uninstall in this process: the new site,
    /// then `MenuLinkManager::rebuild()` on it and empty cache bins (as
    /// `rupal pm:install` does). Errors are printed; the old site stays.
    pub async fn after_module_change(self: &Arc<Self>) {
        match self.reload_if_changed().await {
            Ok(_) => {}
            Err(e) => {
                eprintln!("rupal serve: reload failed, the old site stays: {e}");
                return;
            }
        }
        // `ModuleInstaller` rebuilds the router: the menu links and the
        // router rebuild tags; the request's config changes need no second
        // rebuild.
        rupal_config::changes::clear_current();
        self.router_rebuild_finished().await;
        if let Err(e) = rupal_update_flush(&self.conn).await {
            eprintln!("rupal serve: cache flush failed: {e}");
        }
    }

    /// Sets the check of each new site (once).
    pub fn set_guard(&self, guard: SiteGuard) {
        let _ = self.guard.set(guard);
    }

    /// The current site. Take it once per request.
    #[must_use]
    pub fn site(&self) -> Arc<HttpSite> {
        Arc::clone(&self.current.load().site)
    }

    /// How many times the site was swapped.
    #[must_use]
    pub fn generation(&self) -> u64 {
        self.reload.try_lock().map_or(0, |g| *g)
    }

    /// Boots a new site when the stored `core.extension` differs from the
    /// one of the current site, and swaps it in. Returns true when it
    /// swapped. A failed boot keeps the current site.
    ///
    /// # Errors
    ///
    /// The new site does not boot (the current one stays).
    pub async fn reload_if_changed(&self) -> Result<bool, BootError> {
        self.reload(false).await
    }

    /// Boots and swaps in a new site: always (`force`, a router rebuild) or
    /// when `core.extension` changed. Returns true when it swapped.
    async fn reload(&self, force: bool) -> Result<bool, BootError> {
        let mut generation = self.reload.lock().await;
        let extension = read_extension(&self.conn).await?;
        if !force && extension == self.current.load().extension {
            return Ok(false);
        }
        let site = Arc::new(
            HttpSite::boot(
                self.settings.clone(),
                Arc::clone(&self.conn),
                self.options.clone(),
            )
            .await?,
        );
        let app = match self.guard.get().map(|g| g(&site)) {
            Some(Err(reason)) => {
                eprintln!("rupal serve: the new site is refused: {reason}");
                refusing_app(reason)
            }
            _ => Arc::clone(&site).router(),
        };
        if let Some(me) = self.me.get().and_then(std::sync::Weak::upgrade) {
            me.set_reload_hook(&site);
        }
        self.current.store(Arc::new(Generation {
            site,
            app,
            extension,
        }));
        *generation += 1;
        Ok(true)
    }

    /// Polls `core.extension` every `every` and reloads when it changed.
    /// Errors are printed; the current site stays.
    pub fn watch(self: &Arc<Self>, every: Duration) -> tokio::task::JoinHandle<()> {
        let live = Arc::clone(self);
        tokio::spawn(async move {
            let mut tick = tokio::time::interval(every);
            tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
            loop {
                tick.tick().await;
                match live.reload_if_changed().await {
                    Ok(true) => {
                        let site = live.site();
                        eprintln!(
                            "rupal serve: core.extension changed: new site ({} routes, {} enabled modules)",
                            site.routes().len(),
                            site.enabled_modules().len()
                        );
                    }
                    Ok(false) => {}
                    Err(e) => eprintln!("rupal serve: reload failed, the old site stays: {e}"),
                }
            }
        })
    }

    /// The axum application: each request goes to the application of the
    /// site that is current when it starts.
    pub fn router(self: Arc<Self>) -> axum::Router {
        axum::Router::new().fallback(move |req: Request| {
            let app = self.current.load().app.clone();
            async move {
                match app.oneshot(req).await {
                    Ok(r) => r.into_response(),
                    Err(never) => match never {},
                }
            }
        })
    }

    /// Serves HTTP/1.1 on `listener` until the process ends.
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
}
