//! `DblogHooks::cron()`: pares `watchdog` to
//! `dblog.settings:row_limit` rows.

use rupal_cron::{CronContext, CronFuture};
use rupal_database::Value as DbValue;

/// `hook_cron()`: deletes the rows older than the `row_limit`-th newest
/// row (by `wid`).
fn dblog_cron(ctx: &CronContext) -> CronFuture<'_> {
    Box::pin(async move {
        let row_limit = ctx
            .config_get("dblog.settings", &["row_limit"])
            .await?
            .map_or(0, |v| rupal_cron::php_int(&v));
        if row_limit > 0 {
            let mut q = ctx.conn.select("watchdog", Some("w"));
            q.fields("w", &["wid"])
                .order_by("wid", "DESC")
                .range(u64::try_from(row_limit - 1).unwrap_or(0), 1);
            let rows = ctx.conn.execute_select(&q).await?;
            let min_row = rows.first().and_then(|r| match r.get("wid") {
                Some(DbValue::Int(i)) => Some(*i),
                Some(DbValue::Str(s)) => s.parse().ok(),
                _ => None,
            });
            if let Some(min_row) = min_row.filter(|w| *w != 0) {
                let mut d = ctx.conn.delete("watchdog");
                d.condition("wid", min_row, "<");
                ctx.conn.execute_delete(&d).await?;
            }
        }
        Ok(())
    })
}

rupal_cron::hook_cron!("dblog", dblog_cron);
