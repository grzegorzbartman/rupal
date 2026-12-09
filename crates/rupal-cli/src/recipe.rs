//! `rupal recipe <path>` (= `drush recipe`): applies a recipe with
//! `rupal_recipe::runner`, then rebuilds the menu links and flushes the
//! caches like `rupal pm:install`.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::{Result, anyhow};
use rupal_database::Connection;
use rupal_kernel::Settings;
use rupal_recipe::runner::{self, RunOptions};

/// `drush recipe <path> [--input=<recipe>.<name>=<value>]`.
///
/// # Errors
///
/// PHP's message of the failing step (recipe file, validation, missing
/// extensions, pre-existing config, config action, default content), or a
/// part of the recipe system that Rupal does not have.
pub async fn recipe(
    conn: Connection,
    settings: Settings,
    path: &Path,
    inputs: &[String],
    site_root: PathBuf,
    verbose: bool,
) -> Result<()> {
    let path = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    if !path.is_dir() {
        return Err(anyhow!("{} does not exist.", path.display()));
    }
    let mut opts = RunOptions::new(site_root.clone());
    opts.public_files = settings.file_public_path.as_ref().map(|p| {
        if p.is_absolute() {
            p.clone()
        } else {
            site_root.join(p)
        }
    });
    for i in inputs {
        let Some((k, v)) = i.split_once('=') else {
            return Err(anyhow!(
                "The input \"{i}\" must be in the form <recipe>.<input>=<value>."
            ));
        };
        opts.inputs.push((k.to_owned(), v.to_owned()));
    }
    let conn = Arc::new(conn);
    {
        let (conn, settings, root) = (Arc::clone(&conn), settings.clone(), site_root.clone());
        opts.after_install = Some(Arc::new(move || {
            let (conn, settings, root) = (Arc::clone(&conn), settings.clone(), root.clone());
            Box::pin(async move {
                crate::pm::rebuild_menu(conn, settings, root)
                    .await
                    .map_err(|e| e.to_string())
            })
        }));
    }
    let result = runner::apply(&conn, &opts, &path).await;
    // A failed run rolled back to its checkpoint (and rebuilt the menus when
    // it uninstalled modules): nothing to rebuild here.
    let changed = matches!(&result, Ok(r) if !r.messages.is_empty());
    if changed {
        crate::pm::rebuild_menu(conn, settings, site_root).await?;
    }
    let report = result.map_err(|e| anyhow!("{e}"))?;
    if verbose {
        for m in &report.messages {
            println!(" [notice] {m}");
        }
    }
    println!(" [OK] {} applied successfully", report.name);
    Ok(())
}
