//! `UpdateCronHooks::cron()`.
//!
//! The notification mail (`MailHandler::sendUpdateNotifications()`,
//! `UpdateHooks::mail()`) is not ported: with recipients and an item to
//! report, the run logs a "not implemented" error, as PHP logs an
//! exception.

use std::sync::Arc;

use rupal_cron::{CronContext, CronError, php_int};
use rupal_logger::LogMeta;
use rupal_php_compat::Value;

use crate::manager::{UpdateEnv, UpdateManager};
use crate::requirements::Severity;

rupal_cron::hook_cron!("update", cron);

/// The update services of a cron run.
#[must_use]
pub fn env(ctx: &CronContext) -> UpdateEnv {
    UpdateEnv {
        conn: Arc::clone(&ctx.conn),
        time: Arc::clone(&ctx.time),
        http: ctx.settings.http_client_config.clone(),
        modules: ctx.modules.clone(),
        themes: ctx.themes.clone(),
        base_url: ctx.request.base_url.clone(),
        route: String::new(),
        log: ctx.module_exists("dblog").then(|| LogMeta {
            channel: "update".into(),
            link: String::new(),
            uid: 0,
            request_uri: ctx.request.location.clone(),
            referer: ctx.request.referer.clone(),
            ip: ctx.request.ip.clone(),
            timestamp: 0,
        }),
        release_feed: ctx.settings.rupal_release_feed_url.clone(),
    }
}

fn cron(ctx: &CronContext) -> rupal_cron::CronFuture<'_> {
    Box::pin(async move {
        let mut manager = UpdateManager::new(env(ctx)).await?;
        let frequency = manager
            .setting(&["check", "interval_days"])
            .map_or(0, php_int);
        let interval = 60 * 60 * 24 * frequency;
        let state = manager.state();
        let int = |v: Option<Value>| v.as_ref().map_or(0, php_int);
        let last_check = int(state.get("update.last_check").await?);
        let request_time = ctx.time.request_time();
        if request_time - last_check > interval {
            manager.refresh_update_data().await?;
            manager.fetch_data().await?;
        } else {
            manager.get_available(true).await?;
        }
        let last_notice = int(manager
            .state()
            .get("update.last_email_notification")
            .await?);
        if request_time - last_notice > interval && notify(&mut manager).await? {
            manager
                .state_set("update.last_email_notification", &Value::Int(request_time))
                .await?;
        }
        Ok(())
    })
}

/// `notify()`.
async fn notify(manager: &mut UpdateManager) -> Result<bool, CronError> {
    let notify_all = manager
        .setting(&["notification", "threshold"])
        .map(crate::text)
        .as_deref()
        == Some("all");
    let recipients = manager
        .setting(&["notification", "emails"])
        .and_then(Value::as_array)
        .map_or(0, rupal_php_compat::PhpArray::len);
    if recipients == 0 {
        return Ok(false);
    }
    // The mail links to the report (`$is_email`): the absolute URL.
    let url = format!("{}/admin/reports/updates", manager.env().base_url);
    let status = crate::requirements::runtime(manager, Some(&url)).await?;
    let items = status.iter().any(|(_, r)| {
        r.severity == Severity::Error || (notify_all && r.reason == Some(crate::NOT_CURRENT))
    });
    if !items {
        return Ok(false);
    }
    Err(CronError::NotImplemented(
        "update notification mail (MailHandler::sendUpdateNotifications())".into(),
    ))
}
