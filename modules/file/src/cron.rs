//! `file`'s `CronHook`: deletes temporary files older
//! than `system.file:temporary_maximum_age` that no module uses.

use std::sync::Arc;

use rupal_cron::{CronContext, CronError, CronFuture};
use rupal_database::{Args, Value as DbValue};
use rupal_file::file_system::FileSystem;
use rupal_file::stream_wrapper::StreamWrapperManager;
use rupal_logger::{LogValue, RfcLogLevel};

fn int(v: Option<&DbValue>) -> i64 {
    match v {
        Some(DbValue::Int(i)) => *i,
        Some(DbValue::Str(s)) => s.parse().unwrap_or(0),
        _ => 0,
    }
}

/// `CronHook::__invoke()`.
fn file_cron(ctx: &CronContext) -> CronFuture<'_> {
    Box::pin(async move {
        let age = ctx
            .config_get("system.file", &["temporary_maximum_age"])
            .await?
            .map_or(0, |v| rupal_cron::php_int(&v));
        if age == 0 {
            return Ok(());
        }
        // The entity query: status <> PERMANENT, changed < now - age, 100.
        let mut args = Args::new();
        args.add(":status", 1);
        args.add(":changed", ctx.time.request_time() - age);
        let rows = ctx
            .conn
            .fetch_all(
                "SELECT [base_table].[fid] AS [fid] FROM {file_managed} [base_table] WHERE [base_table].[status] <> :status AND [base_table].[changed] < :changed LIMIT 100 OFFSET 0",
                &args,
            )
            .await?;
        let mut fids: Vec<i64> = rows.iter().map(|r| int(r.get("fid"))).collect();
        // loadMultiple() returns the entities by ID.
        fids.sort_unstable();
        let wrappers = Arc::new(StreamWrapperManager::from_settings(
            &ctx.settings,
            ctx.site_root.clone(),
        ));
        let fs = FileSystem::new(Arc::clone(&wrappers), &ctx.settings);
        for fid in fids {
            let Some(file) = crate::load(&ctx.conn, fid)
                .await
                .map_err(|e| CronError::Failed(e.to_string()))?
            else {
                continue;
            };
            let mut usage_args = Args::new();
            usage_args.add(":fid", fid);
            let usage = ctx
                .conn
                .fetch_all(
                    "SELECT [module] FROM {file_usage} WHERE [fid] = :fid AND [count] > 0 ORDER BY [type], [id], [module]",
                    &usage_args,
                )
                .await?;
            let mut modules: Vec<String> = Vec::new();
            for row in &usage {
                let m = match row.get("module") {
                    Some(DbValue::Str(m)) => m.clone(),
                    Some(DbValue::Bytes(b)) => String::from_utf8_lossy(b).into_owned(),
                    _ => continue,
                };
                if !modules.contains(&m) {
                    modules.push(m);
                }
            }
            if modules.is_empty() {
                let exists = fs.local_path(&file.uri).is_some_and(|p| p.exists());
                if !exists {
                    let message = if wrappers.is_valid_uri(&file.uri) {
                        "Temporary file \"%path\" that was deleted during garbage collection did not exist on the filesystem."
                    } else {
                        "Temporary file \"%path\" that was deleted during garbage collection did not exist on the filesystem. This could be caused by a missing stream wrapper."
                    };
                    ctx.log(
                        "file",
                        RfcLogLevel::Warning,
                        message,
                        &[("%path", LogValue::Str(file.uri.clone()))],
                    )
                    .await;
                    // FileSystem::delete() of a missing file logs nothing in
                    // Drupal 12 (the journey proves it).
                }
                crate::delete(&ctx.conn, &fs, &file)
                    .await
                    .map_err(|e| CronError::Failed(e.to_string()))?;
            } else {
                ctx.log(
                    "file",
                    RfcLogLevel::Info,
                    "Did not delete temporary file \"%path\" during garbage collection because it is in use by the following modules: %modules.",
                    &[
                        ("%path", LogValue::Str(file.uri.clone())),
                        ("%modules", LogValue::Str(modules.join(", "))),
                    ],
                )
                .await;
            }
        }
        Ok(())
    })
}

rupal_cron::hook_cron!("file", file_cron);
