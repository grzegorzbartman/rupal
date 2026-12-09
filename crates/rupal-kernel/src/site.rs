//! Site directory and boot sequence.
//!
//! - [`find_site_path`]: `DrupalKernel::findSitePath()` with `sites/sites.php`
//!   (multisite). Rupal reads `sites.php` with the settings reader: only literal
//!   `$sites['host'] = 'dir';` assignments count.
//! - [`Kernel::boot_available`]: boots with the enabled modules that are
//!   compiled into the binary and reports the others. During the port, a PHP
//!   Drupal site enables modules that Rupal does not have yet.

use crate::extension::CoreExtension;
use crate::kernel::{Kernel, KernelError};
use crate::settings::Settings;
use rupal_php_compat::{ArrayKey, Value, read_settings_php};
use std::path::Path;
use std::sync::Arc;

/// `DrupalKernel::findSitePath()` for `http_host` (with an optional `:port`)
/// and the script path (`SCRIPT_NAME`, for example `/index.php` or `/sub/index.php`).
pub fn find_site_path(
    app_root: &Path,
    http_host: &str,
    script_name: &str,
    require_settings: bool,
) -> String {
    let sites_php = app_root.join("sites/sites.php");
    let Ok(source) = std::fs::read_to_string(&sites_php) else {
        return "sites/default".to_string();
    };
    let sites = read_settings_php(&source);
    let map = match sites.var("sites") {
        Some(Value::Array(a)) => Some(a.clone()),
        _ => None,
    };
    let lookup = |id: &str| -> Option<String> {
        map.as_ref()
            .and_then(|m| m.get(ArrayKey::from_php_source(id)))
            .and_then(Value::as_str)
            .map(str::to_string)
    };
    let path_parts: Vec<&str> = script_name.split('/').collect();
    let host = http_host.trim_end_matches('.');
    let mut reversed: Vec<&str> = host.split(':').collect();
    reversed.reverse();
    let joined = reversed.join(".");
    let host_parts: Vec<&str> = joined.split('.').collect();
    for i in (1..path_parts.len()).rev() {
        for j in (1..=host_parts.len()).rev() {
            let host_id = host_parts[host_parts.len() - j..].join(".");
            let mut site_id = format!("{host_id}{}", path_parts[..i].join("."));
            if let Some(dir) = lookup(&site_id)
                && app_root.join("sites").join(&dir).is_dir()
            {
                site_id = dir;
            }
            let base = app_root.join("sites").join(&site_id);
            if base.join("settings.php").is_file() || (!require_settings && base.is_file()) {
                return format!("sites/{site_id}");
            }
        }
    }
    "sites/default".to_string()
}

/// The result of [`Kernel::boot_available`].
#[derive(Debug)]
pub struct BootReport {
    /// The booted kernel.
    pub kernel: Kernel,
    /// Enabled modules (in `core.extension`) that are not compiled into this binary.
    pub missing: Vec<String>,
}

impl Kernel {
    /// Boots with the enabled modules that are compiled in. The other modules
    /// are removed from the kernel's `core.extension` copy and reported.
    ///
    /// # Errors
    ///
    /// Returns an error if the snapshot cannot be built (for example two
    /// modules define the same service).
    pub fn boot_available(
        extension: &CoreExtension,
        settings: Arc<Settings>,
    ) -> Result<BootReport, KernelError> {
        let mut ext = extension.clone();
        let missing: Vec<String> = ext
            .modules()
            .iter()
            .filter(|(name, _)| rupal_hook::find_module(name).is_none())
            .map(|(name, _)| name.clone())
            .collect();
        for name in &missing {
            ext.remove_module(name);
        }
        let kernel = Kernel::boot_with_settings(ext, settings)?;
        Ok(BootReport { kernel, missing })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tree(files: &[&str], sites_php: Option<&str>) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap_or_else(|e| panic!("{e}"));
        for f in files {
            let p = dir.path().join(f);
            if let Some(parent) = p.parent() {
                std::fs::create_dir_all(parent).unwrap_or_else(|e| panic!("{e}"));
            }
            std::fs::write(&p, "<?php\n").unwrap_or_else(|e| panic!("{e}"));
        }
        if let Some(src) = sites_php {
            std::fs::create_dir_all(dir.path().join("sites")).unwrap_or_else(|e| panic!("{e}"));
            std::fs::write(dir.path().join("sites/sites.php"), src)
                .unwrap_or_else(|e| panic!("{e}"));
        }
        dir
    }

    #[test]
    fn no_sites_php_gives_default() {
        let d = tree(&["sites/example.com/settings.php"], None);
        assert_eq!(
            find_site_path(d.path(), "example.com", "/index.php", true),
            "sites/default"
        );
    }

    /// Expected values: PHP `DrupalKernel::findSitePath()` on the same tree
    /// (Drupal 12.0.0-rc1, 2026-12-02, `rupal-spikes/findsite.php`): 6/6 equal.
    #[test]
    fn matches_like_drupal() {
        let d = tree(
            &[
                "sites/example.com/settings.php",
                "sites/8080.www.example.org.sub/settings.php",
                "sites/mapped/settings.php",
            ],
            Some("<?php\n$sites['alias.test'] = 'mapped';\n"),
        );
        let p = d.path();
        assert_eq!(
            find_site_path(p, "example.com", "/index.php", true),
            "sites/example.com"
        );
        assert_eq!(
            find_site_path(p, "www.example.com", "/index.php", true),
            "sites/example.com"
        );
        assert_eq!(
            find_site_path(p, "www.example.org:8080", "/sub/index.php", true),
            "sites/8080.www.example.org.sub"
        );
        assert_eq!(
            find_site_path(p, "www.example.org:8080", "/index.php", true),
            "sites/default"
        );
        assert_eq!(
            find_site_path(p, "alias.test", "/index.php", true),
            "sites/mapped"
        );
        assert_eq!(
            find_site_path(p, "other.test", "/index.php", true),
            "sites/default"
        );
    }
}
