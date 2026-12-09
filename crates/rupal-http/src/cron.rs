//! Cron in the HTTP layer: `CronAccessCheck`
//! (`_access_system_cron` of `system.cron`) and automated_cron's
//! `AutomatedCron::onTerminate()`.

use std::sync::Arc;

use rupal_access::AccessKind;
use rupal_logger::RfcLogLevel;
use rupal_php_compat::{PhpArray, Value};
use rupal_update::bookkeeping::PhpKeyValue;

use crate::HttpSite;
use crate::exception_log::LogRequest;

fn text(v: Option<&Value>) -> String {
    match v {
        Some(Value::String(b)) => String::from_utf8_lossy(b).into_owned(),
        Some(Value::Int(i)) => i.to_string(),
        _ => String::new(),
    }
}

/// `CronAccessCheck::access($key)`: the key must be the state
/// `system.cron_key` and the site must not be in maintenance mode; a
/// refusal logs a `cron` notice. (Both results have max-age 0; the
/// `system.cron` route is `no_cache`.)
pub(crate) async fn access(site: &HttpSite, raw: &PhpArray, log: &LogRequest) -> AccessKind {
    let state = PhpKeyValue::new(&site.conn, "state");
    let key = text(raw.get("key"));
    let cron_key = state
        .get("system.cron_key")
        .await
        .ok()
        .flatten()
        .map(|v| text(Some(&v)))
        .unwrap_or_default();
    if key != cron_key {
        crate::exception_log::log(
            site,
            log,
            "cron",
            RfcLogLevel::Notice,
            "Cron could not run because an invalid key was used.",
        )
        .await;
        return AccessKind::Forbidden;
    }
    let maintenance = state
        .get("system.maintenance_mode")
        .await
        .ok()
        .flatten()
        .is_some_and(|v| rupal_cron::php_bool(&v));
    if maintenance {
        crate::exception_log::log(
            site,
            log,
            "cron",
            RfcLogLevel::Notice,
            "Cron could not run because the site is in maintenance mode.",
        )
        .await;
        return AccessKind::Forbidden;
    }
    AccessKind::Allowed
}

/// The cron services of the site for a request.
pub(crate) fn context(
    site: &HttpSite,
    time: Arc<dyn rupal_kernel::TimeInterface>,
    request: rupal_cron::CronRequest,
) -> Option<rupal_cron::CronContext> {
    let site_root = site.page.as_ref().map(|p| p.site_root().to_path_buf())?;
    Some(rupal_cron::CronContext::with_modules(
        Arc::clone(&site.conn),
        Arc::clone(&site.settings),
        time,
        site.enabled.clone(),
        Vec::new(),
        site_root,
        request,
    ))
}

/// `AutomatedCron::onTerminate()`: after the response, runs cron when
/// `automated_cron.settings:interval` has passed since `system.cron_last`
/// (compared with the real request time, `$_SERVER['REQUEST_TIME']`). With
/// a parity clock it runs only when `$settings['rupal_parity_automated_cron']`
/// is TRUE. The run is a task of its own, so the response is not
/// delayed (PHP-FPM sends the response before the terminate event).
pub(crate) async fn on_terminate(site: &Arc<HttpSite>, log: &LogRequest, http_host: &str) {
    if !site.module_enabled("automated_cron")
        || (site.settings.parity_clock.is_some() && !site.settings.parity_automated_cron)
    {
        return;
    }
    let storage = rupal_config::DatabaseStorage::cached(&site.conn);
    let interval = storage
        .read("", "automated_cron.settings")
        .await
        .ok()
        .flatten()
        .and_then(|data| data.get("interval").map(rupal_cron::php_int))
        .unwrap_or(0);
    if interval <= 0 {
        return;
    }
    let last = PhpKeyValue::new(&site.conn, "state")
        .get("system.cron_last")
        .await
        .ok()
        .flatten()
        .map_or(0, |v| rupal_cron::php_int(&v));
    let server_request_time = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(0));
    if server_request_time <= last + interval {
        return;
    }
    // The request time of the run: the site's clock at this request.
    let now = rupal_kernel::RequestContext::with(|c| c.time.request_time())
        .unwrap_or_else(|| site.time.request_time());
    let time: Arc<dyn rupal_kernel::TimeInterface> = Arc::new(rupal_kernel::ManualTime::new(now));
    let Some(ctx) = context(site, time, log.cron_request(http_host)) else {
        return;
    };
    tokio::spawn(async move {
        let _ = rupal_cron::Cron::run(&ctx).await;
    });
}
