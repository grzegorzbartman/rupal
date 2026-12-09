//! `rupal migrate:*` (= drush's `migrate:import`, `migrate:rollback`,
//! `migrate:status`, `migrate:messages`, `migrate:reset-status`,
//! `migrate:stop`, docs/guides/modules/migrate.md).

use std::path::PathBuf;
use std::sync::Arc;

use anyhow::{Result, anyhow};
use rupal_database::Connection;
use rupal_kernel::Settings;
use rupal_module_migrate::drush;
use rupal_module_migrate::site::MigrateSite;

/// One `migrate:*` command.
#[derive(Debug, Clone)]
pub enum MigrateCommand {
    /// `migrate:import`.
    Import {
        /// The migration IDs (comma separated).
        ids: Option<String>,
        /// The options.
        options: drush::ImportOptions,
    },
    /// `migrate:rollback`.
    Rollback {
        /// The migration IDs.
        ids: Option<String>,
        /// `--all`.
        all: bool,
        /// `--tag`.
        tag: Option<String>,
        /// `--idlist`.
        idlist: Option<String>,
    },
    /// `migrate:status`.
    Status {
        /// The migration IDs.
        ids: Option<String>,
        /// `--tag`.
        tag: Option<String>,
        /// `--format`.
        format: String,
    },
    /// `migrate:messages`.
    Messages {
        /// The migration ID.
        id: String,
        /// `--idlist`.
        idlist: Option<String>,
        /// `--format`.
        format: String,
    },
    /// `migrate:reset-status`.
    ResetStatus {
        /// The migration ID.
        id: String,
    },
    /// `migrate:stop`.
    Stop {
        /// The migration ID.
        id: String,
    },
}

/// Runs a `migrate:*` command; returns the exit code.
///
/// # Errors
///
/// A plugin that Rupal does not have (the message names it), a database
/// error.
pub async fn run(
    conn: Connection,
    settings: &Settings,
    site_root: PathBuf,
    command: MigrateCommand,
) -> Result<i32> {
    let time: Arc<dyn rupal_kernel::TimeInterface> = Arc::new(rupal_kernel::ManualTime::new(
        rupal_kernel::Clock::from_settings(settings.parity_clock).now(),
    ));
    let ext = crate::core_extension(&conn).await?;
    let boot = rupal_kernel::Kernel::boot_available(&ext, Arc::new(settings.clone()))?;
    let hooks = boot.kernel.snapshot().hooks().clone();
    let site = MigrateSite::new(&conn, &site_root, time)
        .await
        .map_err(|e| anyhow!("{e}"))?
        .with_settings(settings)
        .with_hooks(hooks);
    if !site.module_exists("migrate") {
        return Err(anyhow!("The migrate module is not installed."));
    }
    let outcome = match command {
        MigrateCommand::Import { ids, options } => {
            drush::import(&site, ids.as_deref(), &options).await
        }
        MigrateCommand::Rollback {
            ids,
            all,
            tag,
            idlist,
        } => {
            drush::rollback(
                &site,
                ids.as_deref(),
                all,
                tag.as_deref(),
                idlist.as_deref(),
            )
            .await
        }
        MigrateCommand::Status { ids, tag, format } => {
            drush::status_command(&site, ids.as_deref(), tag.as_deref(), &format).await
        }
        MigrateCommand::Messages { id, idlist, format } => {
            drush::messages(&site, &id, idlist.as_deref(), &format).await
        }
        MigrateCommand::ResetStatus { id } => drush::reset_status(&site, &id).await,
        MigrateCommand::Stop { id } => drush::stop(&site, &id).await,
    };
    outcome.map_err(|e| anyhow!("{e}"))
}
