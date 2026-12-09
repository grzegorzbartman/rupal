//! `rupal theme:enable`: enables a Rupal theme on an
//! installed site with the theme installer of the Appearance page
//! ([`rupal_module_system::themes_page::install`]): the
//! theme and its base themes join `core.extension`, each gets the block
//! placements it declares (blocks of modules that are not enabled or of
//! menus that do not exist are left out), and `--default`/`--admin` set
//! `system.theme`. The blocks are saved through the config entity storage
//! like the block form saves them (no `config.entity.key_store` rows, as
//! every runtime config entity save of Rupal). Needs no Drupal file. A
//! running `rupal serve` sees the new `core.extension` and swaps its site.

use anyhow::{Result, anyhow};
use rupal_database::Connection;

/// What `theme:enable` changes.
#[derive(Debug, Clone, Copy, Default)]
pub struct EnableOptions {
    /// Make the theme the default theme (`system.theme:default`).
    pub default: bool,
    /// Make the theme the admin theme (`system.theme:admin`).
    pub admin: bool,
}

/// Enables the Rupal theme `theme` (and its base themes).
///
/// # Errors
///
/// An unknown theme (only Rupal's own themes can be enabled here), a config
/// or database error.
pub async fn enable(conn: &Connection, theme: &str, options: EnableOptions) -> Result<()> {
    let installed = crate::core_extension(conn).await?;
    let before: Vec<String> = installed.themes().iter().map(|(n, _)| n.clone()).collect();
    let written =
        rupal_module_system::themes_page::install(conn, theme, options.default, options.admin)
            .await
            .map_err(|e| anyhow!(e))?;
    if !written.is_empty() {
        eprintln!(" [info] blocks: {}", written.join(", "));
    }
    for t in rupal_template::chain(theme).iter().rev() {
        if !before.iter().any(|b| b == t.name) {
            eprintln!(" [success] Theme {} has been installed.", t.name);
        }
    }
    Ok(())
}
