//! `rupal pm:install` and `rupal pm:uninstall`: drush's output, the
//! database work of `rupal_installer::module_installer`, then the
//! `menu_tree` rebuild of the new module list (`router.builder` rebuild in
//! PHP). A running `rupal serve` sees the new `core.extension` and swaps its
//! site (`rupal_http::LiveSite`).

use std::path::PathBuf;
use std::sync::Arc;

use anyhow::{Result, anyhow};
use rupal_database::Connection;
use rupal_installer::extension::ExtensionList;
use rupal_installer::module_installer::{self, ModuleOptions};
use rupal_kernel::Settings;

/// Splits `a,b c` arguments into module names.
fn names(modules: &[String]) -> Vec<String> {
    modules
        .iter()
        .flat_map(|m| m.split([',', ' ']))
        .filter(|m| !m.is_empty())
        .map(str::to_owned)
        .collect()
}

/// `MenuLinkManager::rebuild()` on the new module list.
pub(crate) async fn rebuild_menu(
    conn: Arc<Connection>,
    settings: Settings,
    site_root: PathBuf,
) -> Result<()> {
    let site = rupal_http::HttpSite::boot(
        settings,
        conn,
        rupal_http::SiteOptions {
            site_root: Some(site_root.clone()),
            ..rupal_http::SiteOptions::default()
        },
    )
    .await?;
    let counts = site
        .rebuild_menu_links()
        .await
        .map_err(|e| anyhow!("menu_tree rebuild: {e}"))?;
    eprintln!(
        " [info] menu_tree: {} added, {} updated, {} removed",
        counts.added, counts.updated, counts.removed
    );
    // Render and menu caches made between the install's flush and the
    // rebuild (a running `rupal serve`) hold the old menus.
    rupal_update::flush::drupal_flush_all_caches(site.connection()).await?;
    Ok(())
}

async fn installed_modules(conn: &Connection) -> Result<(Vec<String>, String)> {
    let ext = crate::core_extension(conn).await?;
    Ok((
        ext.modules().iter().map(|(n, _)| n.clone()).collect(),
        ext.profile().unwrap_or_default().to_owned(),
    ))
}

/// `drush pm:install <modules>`.
///
/// # Errors
///
/// PHP's refusal message (missing module or dependency, a module this
/// binary does not have, config that exists already), or a database error.
pub async fn install(
    conn: Connection,
    settings: Settings,
    modules: &[String],
    site_root: PathBuf,
) -> Result<()> {
    let modules = names(modules);
    let (installed, profile) = installed_modules(&conn).await?;
    let extensions = ExtensionList::declared();
    let missing: Vec<&String> = modules
        .iter()
        .filter(|m| extensions.get(m).is_none())
        .collect();
    if !missing.is_empty() {
        return Err(anyhow!(
            "Unable to install modules {} due to missing modules {}.",
            modules.join(", "),
            missing
                .iter()
                .map(|s| s.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }
    let todo =
        module_installer::install_list_for_display(&extensions, &profile, &installed, &modules);
    if todo.is_empty() {
        println!(" [notice] Already installed: {}", modules.join(", "));
        return Ok(());
    }
    if todo != modules {
        println!(
            "The following module(s) will be installed: {}",
            todo.join(", ")
        );
        println!();
        println!(" // Do you want to continue?: yes.");
        println!();
    }
    let mut opts = ModuleOptions::new();
    // `public://` for file copies of hook_install() (media icons): only an
    // explicit `file_public_path` (Rupal does not derive the site folder).
    opts.public_files = settings.file_public_path.as_ref().map(|p| {
        if p.is_absolute() {
            p.clone()
        } else {
            site_root.join(p)
        }
    });
    module_installer::install(&conn, &opts, &modules).await?;
    rebuild_menu(Arc::new(conn), settings, site_root).await?;
    for m in &todo {
        println!(" [OK] Module {m} has been installed.");
        println!();
    }
    Ok(())
}

/// `drush pm:uninstall <modules>`.
///
/// # Errors
///
/// No module is installed, or PHP's message of the uninstall validators
/// ("The following reasons prevent the modules from being uninstalled: ..."),
/// or a database error.
pub async fn uninstall(
    conn: Connection,
    settings: Settings,
    modules: &[String],
    site_root: PathBuf,
) -> Result<()> {
    let modules = names(modules);
    let (installed, profile) = installed_modules(&conn).await?;
    let extensions = ExtensionList::declared();
    let present: Vec<String> = modules
        .iter()
        .filter(|m| installed.contains(m))
        .cloned()
        .collect();
    if present.is_empty() {
        return Err(anyhow!(
            "The following module(s) are not installed: {}. No modules to uninstall.",
            modules.join(", ")
        ));
    }
    if present != modules {
        eprintln!(
            " [warning] The following module(s) are not installed and will not be uninstalled: {}",
            modules
                .iter()
                .filter(|m| !installed.contains(m))
                .cloned()
                .collect::<Vec<_>>()
                .join(", ")
        );
    }
    let list = module_installer::uninstall_list(&extensions, &profile, &installed, &present);
    if list != modules {
        println!(
            "The following extensions will be uninstalled: {}",
            list.join(", ")
        );
        println!();
        println!(" // Do you want to continue?: yes.");
        println!();
    }
    let opts = ModuleOptions::new();
    module_installer::uninstall(&conn, &opts, &present).await?;
    rebuild_menu(Arc::new(conn), settings, site_root).await?;
    println!(" [OK] Successfully uninstalled: {}", list.join(", "));
    Ok(())
}
