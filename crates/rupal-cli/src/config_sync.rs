//! `rupal config:import` (`drush config:import`): the configuration
//! importer of `rupal_installer::config_importer` on a sync directory or a config archive: the change
//! list, validation with PHP's messages, the sync steps, then the
//! `menu_tree` rebuild when extensions changed.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::{Context, Result, anyhow, bail};
use rupal_config::FileStorage;
use rupal_database::Connection;
use rupal_installer::config_importer::{ConfigImporter, ImportError, Op, StorageData};
use rupal_installer::module_installer::ModuleOptions;
use rupal_kernel::Settings;

/// Imports `source` (a directory) or `archive` (a `config.tar.gz`).
///
/// # Errors
///
/// The validation errors ("The import failed due to the following
/// reasons: ..."), errors logged by the steps, a change Rupal does not port,
/// a database error.
pub async fn import(
    conn: Connection,
    settings: Settings,
    source: Option<PathBuf>,
    archive: Option<PathBuf>,
    site_root: PathBuf,
) -> Result<()> {
    let mut extracted = None;
    let dir = match (source, archive) {
        (Some(dir), _) => dir,
        (None, Some(file)) => {
            let dir = std::env::temp_dir().join(format!("rupal-cim-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir)?;
            let input =
                std::fs::File::open(&file).with_context(|| format!("open {}", file.display()))?;
            rupal_config::archive::extract_yml(input, &dir)?;
            extracted = Some(dir.clone());
            dir
        }
        (None, None) => bail!("--source or --archive is required"),
    };
    let result = run(conn, settings, &dir, site_root).await;
    if let Some(dir) = extracted {
        let _ = std::fs::remove_dir_all(dir);
    }
    result
}

async fn run(conn: Connection, settings: Settings, dir: &Path, site_root: PathBuf) -> Result<()> {
    let data = StorageData::files(&FileStorage::new(dir.to_path_buf())).map_err(import_error)?;
    let mut importer = ConfigImporter::new(&conn, data)
        .await
        .map_err(import_error)?;
    if !importer.comparer().has_changes() {
        println!(" [notice] There are no changes to import.");
        return Ok(());
    }
    for collection in importer.comparer().collection_names() {
        let list = importer.comparer().changelist(&collection);
        for op in Op::PROCESS_ORDER {
            for name in list.of(op) {
                let label = if collection.is_empty() {
                    "default"
                } else {
                    collection.as_str()
                };
                println!(" {label:<12} {name:<60} {}", op.name());
            }
        }
    }
    if !importer.validate(&conn, true).await.map_err(import_error)? {
        let reasons: Vec<String> = importer.errors().iter().map(|m| m.plain()).collect();
        bail!(
            "The import failed due to the following reasons:\n{}",
            reasons.join("\n")
        );
    }
    importer.prepare();
    let extensions = importer.extension_changes().total() > 0;
    let mut opts = ModuleOptions::new();
    opts.public_files = settings.file_public_path.as_ref().map(|p| {
        if p.is_absolute() {
            p.clone()
        } else {
            site_root.join(p)
        }
    });
    for step in importer.steps() {
        importer
            .run_step(&conn, &opts, step)
            .await
            .map_err(import_error)?;
    }
    let errors: Vec<String> = importer.errors().iter().map(|m| m.plain()).collect();
    if extensions {
        crate::pm::rebuild_menu(Arc::new(conn), settings, site_root).await?;
    }
    if !errors.is_empty() {
        bail!(
            "The import failed due to the following reasons:\n{}",
            errors.join("\n")
        );
    }
    println!(" [success] The configuration was imported successfully.");
    Ok(())
}

fn import_error(e: ImportError) -> anyhow::Error {
    match e {
        ImportError::NotPorted(what) => {
            anyhow!("{what} is not ported to Rupal")
        }
        ImportError::Install(e) => anyhow!(e),
    }
}
