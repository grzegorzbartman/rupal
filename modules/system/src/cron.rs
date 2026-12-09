//! Cron of the system module:
//!
//! - `SystemHooks::cron()` (`hook_cron()`): flood, cache bins, expirable key
//!   value and queue garbage collection, `HtaccessWriter::ensure()`, the
//!   security advisories fetch, the deleted field purge;
//! - `CronController::run()` (`system.cron`, `/cron/{key}`) and
//!   `runManually()` (`system.run_cron`, "Run cron" of the status report);
//! - [`cron_context()`]: the cron services of a controller request.

use std::borrow::Cow;
use std::sync::Arc;

use rupal_cache::CacheBackend;
use rupal_cron::{CronContext, CronError, CronFuture, CronRequest};
use rupal_form::php::t;
use rupal_logger::{LogValue, RfcLogLevel};
use rupal_page::controller::{
    Controller, ControllerDefinition, ControllerFuture, ControllerRequest, ControllerResponse,
    HtmlController,
};
use rupal_page::{MainContent, PageContext, PageError};
use rupal_php_compat::Value;
use rupal_plugin::{CreateArgs, CreatePlugin, PluginError, plugin};

/// The cache bins of `Cache::getBins()` with a database backend
/// (`cache.bin` services of core and of the enabled modules; the memory
/// bins have nothing to collect in the database).
#[must_use]
pub fn cache_bins(modules: &[String]) -> Vec<&'static str> {
    let mut bins = vec![
        "bootstrap",
        "config",
        "default",
        "entity",
        "menu",
        "render",
        "access_policy",
        "data",
        "discovery",
        "routes",
    ];
    for (module, module_bins) in [
        ("dynamic_page_cache", &["dynamic_page_cache"][..]),
        ("page_cache", &["page"][..]),
        ("jsonapi", &["jsonapi_normalizations"][..]),
        ("rest", &["rest"][..]),
        ("migrate", &["migrate", "discovery_migration"][..]),
    ] {
        if modules.iter().any(|m| m == module) {
            bins.extend_from_slice(module_bins);
        }
    }
    bins
}

/// `SystemHooks::cron()`.
fn system_cron(ctx: &CronContext) -> CronFuture<'_> {
    Box::pin(async move {
        // \Drupal::flood()->garbageCollection().
        rupal_keyvalue::DatabaseFlood::new(Arc::clone(&ctx.conn), Arc::clone(&ctx.time))
            .garbage_collection()
            .await?;
        // Cache::getBins(): garbageCollection() of each bin
        // (`database_cache_max_rows` is not read by Rupal's settings: 5000).
        let checksum = Arc::new(rupal_cache::DatabaseCacheTagsChecksum::new(Arc::clone(
            &ctx.conn,
        )));
        for bin in cache_bins(&ctx.modules) {
            let backend = rupal_cache::DatabaseBackend::new(
                Arc::clone(&ctx.conn),
                checksum.clone(),
                bin,
                Arc::clone(&ctx.time),
                Some(5000),
            );
            let _ = backend.garbage_collection().await;
        }
        // keyvalue.expirable.database->garbageCollection().
        rupal_keyvalue::keyvalue::DatabaseStorageExpirable::garbage_collection(
            &ctx.conn,
            ctx.time.as_ref(),
        )
        .await?;
        // The queues of the queue worker definitions (DatabaseQueue: one
        // statement for every queue, so one call is enough).
        if let Some(worker) = rupal_cron::queue_workers(&ctx.modules).first() {
            rupal_keyvalue::DatabaseQueue::new(
                Arc::clone(&ctx.conn),
                worker.id,
                Arc::clone(&ctx.time),
            )
            .garbage_collection()
            .await?;
        }
        // file.htaccess_writer->ensure() (`auto_create_htaccess` is not a
        // Rupal setting: always on).
        for dir in rupal_file::htaccess::protected_dirs(&ctx.settings, &ctx.site_root) {
            if !rupal_file::htaccess::write_htaccess(&dir.path, dir.deny_public_access, false) {
                ctx.log(
                    "security",
                    RfcLogLevel::Error,
                    "Security warning: Couldn't write .htaccess file. Create a .htaccess file in your %directory directory which contains the following lines: <pre><code>@htaccess</code></pre>",
                    &[
                        ("%directory", LogValue::Str(dir.display.clone())),
                        (
                            "@htaccess",
                            LogValue::Str(rupal_file::htaccess::htaccess_lines(
                                dir.deny_public_access,
                            )),
                        ),
                    ],
                )
                .await;
            }
        }
        if ctx
            .config_get("system.advisories", &["enabled"])
            .await?
            .is_some_and(|v| rupal_cron::php_bool(&v))
        {
            security_advisories(ctx).await?;
        }
        // FieldPurger::purgeBatch() with `field.settings:purge_batch_size`
        // (else 50; Rupal's settings have no `field_purge_batch_size`).
        let failed = |e: rupal_field::crud::CrudError| CronError::Failed(e.to_string());
        let batch = rupal_field::purge::batch_size(&ctx.conn, None)
            .await
            .map_err(failed)?;
        let report = rupal_field::purge::purge_batch(&ctx.conn, batch, None)
            .await
            .map_err(failed)?;
        for w in &report.warnings {
            let args: Vec<(&str, LogValue)> = w
                .args
                .iter()
                .map(|(k, v)| (*k, LogValue::Str(v.clone())))
                .collect();
            ctx.log("field", RfcLogLevel::Warning, w.message, &args)
                .await;
        }
        Ok(())
    })
}

rupal_cron::hook_cron!("system", system_cron);

/// The feed of `SecurityAdvisoriesFetcher::doRequest()`.
pub const ADVISORIES_URL: &str = "https://updates.drupal.org/psa.json";

/// `SecurityAdvisoriesFetcher::getSecurityAdvisories(TRUE)` as cron calls
/// it: a stored response (`system` `advisories_response`) is kept; else the
/// feed is fetched and stored for `system.advisories:interval_hours`. The
/// advisories themselves are not used by cron (the status report and
/// `system_page_top()` read them), so the filter is not run here.
async fn security_advisories(ctx: &CronContext) -> Result<(), CronError> {
    let store = ctx.key_value_expirable("system");
    if matches!(
        store.get("advisories_response").await?,
        Some(Value::Array(_))
    ) {
        return Ok(());
    }
    let client = ctx.http_client(&rupal_kernel::HttpClientConfig {
        timeout: Some(0.0),
        ..rupal_kernel::HttpClientConfig::default()
    })?;
    let body = client
        .get(ADVISORIES_URL)
        .send()
        .await
        .and_then(reqwest::Response::error_for_status)
        .map_err(|e| CronError::Http(e.to_string()))?
        .text()
        .await
        .map_err(|e| CronError::Http(e.to_string()))?;
    let hours = ctx
        .config_get("system.advisories", &["interval_hours"])
        .await?
        .map_or(0, |v| rupal_cron::php_int(&v));
    match serde_json::from_str::<serde_json::Value>(&body) {
        Ok(json @ (serde_json::Value::Array(_) | serde_json::Value::Object(_))) => {
            store
                .set_with_expire(
                    "advisories_response",
                    &rupal_update::bookkeeping::json_to_php(&json),
                    hours * 3600,
                )
                .await?;
        }
        _ => {
            ctx.log(
                "system",
                RfcLogLevel::Error,
                "The security advisory JSON feed from Drupal.org could not be decoded.",
                &[],
            )
            .await;
        }
    }
    Ok(())
}

/// The cron services of a controller request: the site's modules in
/// module list order, the request facts of the log rows.
#[must_use]
pub fn cron_context(ctx: &PageContext, request: &ControllerRequest) -> CronContext {
    let host = rupal_page::form::http_host(ctx);
    let referer = request
        .headers
        .iter()
        .find(|(k, _)| k == "referer")
        .map(|(_, v)| v.clone())
        .unwrap_or_default();
    let services = &request.services;
    CronContext::with_modules(
        Arc::clone(&services.conn),
        Arc::clone(&services.settings),
        Arc::clone(&services.time),
        ctx.modules.clone(),
        ctx.installed_themes.clone(),
        ctx.site_root.clone(),
        CronRequest {
            location: format!("http://{host}{}", request.request_uri),
            referer,
            ip: request.client_ip.clone(),
            base_url: format!("http://{host}"),
        },
    )
}

fn cron_failed(e: &CronError) -> PageError {
    PageError::Setup(format!("cron: {e}"))
}

/// `CronController::run()` (`system.cron`): runs cron, `204 No Content`.
/// The key is checked by the access check `_access_system_cron`
/// (rupal-http).
#[plugin(Controller, id = "Drupal\\system\\CronController.run", definition = ControllerDefinition {
    callable: Cow::Borrowed("Drupal\\system\\CronController::run"),
})]
#[derive(Debug)]
pub struct CronRunController;

impl CreatePlugin<Controller> for CronRunController {
    fn create(_args: CreateArgs<'_, Controller>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

impl HtmlController for CronRunController {
    fn main_content(&self, _ctx: &PageContext) -> Result<MainContent, PageError> {
        Err(PageError::NotImplemented("cron needs the request".into()))
    }

    fn handle<'a>(
        &'a self,
        ctx: &'a PageContext,
        request: &'a Arc<ControllerRequest>,
    ) -> ControllerFuture<'a> {
        Box::pin(async move {
            rupal_cron::Cron::run(&cron_context(ctx, request))
                .await
                .map_err(|e| cron_failed(&e))?;
            Ok(ControllerResponse::Binary {
                status: 204,
                headers: Vec::new(),
                body: Vec::new(),
            })
        })
    }
}

/// `CronController::runManually()` (`system.run_cron`): runs cron, "Cron ran
/// successfully." (or "Cron run failed."), redirect to `system.status`.
#[plugin(Controller, id = "Drupal\\system\\CronController.runManually", definition = ControllerDefinition {
    callable: Cow::Borrowed("Drupal\\system\\CronController::runManually"),
})]
#[derive(Debug)]
pub struct CronRunManuallyController;

impl CreatePlugin<Controller> for CronRunManuallyController {
    fn create(_args: CreateArgs<'_, Controller>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

impl HtmlController for CronRunManuallyController {
    fn main_content(&self, _ctx: &PageContext) -> Result<MainContent, PageError> {
        Err(PageError::NotImplemented("cron needs the request".into()))
    }

    fn handle<'a>(
        &'a self,
        ctx: &'a PageContext,
        request: &'a Arc<ControllerRequest>,
    ) -> ControllerFuture<'a> {
        Box::pin(async move {
            let ran = rupal_cron::Cron::run(&cron_context(ctx, request))
                .await
                .map_err(|e| cron_failed(&e))?;
            let messenger = rupal_page::form::form_context(ctx, request).messenger;
            if ran {
                messenger.add_message(t("Cron ran successfully.", &[]), "status");
            } else {
                messenger.add_message(t("Cron run failed.", &[]), "error");
            }
            Ok(ControllerResponse::Redirect {
                status: 302,
                location: format!(
                    "http://{}/admin/reports/status",
                    rupal_page::form::http_host(ctx)
                ),
            })
        })
    }
}
