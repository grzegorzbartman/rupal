//! `FileSecurity` (`Drupal\Component\FileSecurity`) and the directories of
//! `HtaccessWriter::defaultProtectedDirs()` (system
//! cron calls `HtaccessWriter::ensure()`).

use std::path::{Path, PathBuf};

use rupal_kernel::Settings;

const PREVENT_EXECUTION: &str = "# Turn off all options we don't need.
Options -Indexes -ExecCGI -Includes -MultiViews

# Set the catch-all handler to prevent scripts from being executed.
SetHandler Drupal_Security_Do_Not_Remove_See_SA_2006_006
<Files *>
  # Override the handler again if we're run later in the evaluation list.
  SetHandler Drupal_Security_Do_Not_Remove_See_SA_2013_003
</Files>

# If we know how to do it safely, disable the PHP engine entirely.
<IfModule mod_php.c>
  php_flag engine off
</IfModule>";

const DENY_PUBLIC_ACCESS: &str = "# Deny all requests from Apache 2.4+.
<IfModule mod_authz_core.c>
  Require all denied
</IfModule>

# Deny all requests from Apache 2.0-2.2.
<IfModule !mod_authz_core.c>
  Deny from all
</IfModule>";

/// `FileSecurity::htaccessLines($deny_public_access)`.
#[must_use]
pub fn htaccess_lines(deny_public_access: bool) -> String {
    if deny_public_access {
        format!("{DENY_PUBLIC_ACCESS}\n\n{PREVENT_EXECUTION}")
    } else {
        PREVENT_EXECUTION.to_owned()
    }
}

/// `FileSecurity::writeHtaccess()`: writes `<directory>/.htaccess` (mode
/// 0444) unless it exists and `force` is false. `false` when it cannot be
/// written.
#[must_use]
pub fn write_htaccess(directory: &Path, deny_public_access: bool, force: bool) -> bool {
    let path = directory.join(".htaccess");
    if path.exists() && !force {
        return true;
    }
    if std::fs::write(&path, htaccess_lines(deny_public_access)).is_err() {
        return false;
    }
    set_read_only(&path)
}

#[cfg(unix)]
fn set_read_only(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o444)).is_ok()
}

#[cfg(not(unix))]
fn set_read_only(path: &Path) -> bool {
    std::fs::metadata(path)
        .map(|m| {
            let mut p = m.permissions();
            p.set_readonly(true);
            std::fs::set_permissions(path, p).is_ok()
        })
        .unwrap_or(false)
}

/// A directory of `HtaccessWriter::ensure()`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProtectedDirectory {
    /// The path PHP passes to `write()` (`public://`, an assets path,
    /// the config sync directory): the `%directory` of the error message.
    pub display: String,
    /// The file system path.
    pub path: PathBuf,
    /// `$deny_public_access`.
    pub deny_public_access: bool,
}

/// `HtaccessWriter::defaultProtectedDirs()` plus the config sync directory
/// of `ensure()`. Relative paths are resolved against `site_root` (the site root).
#[must_use]
pub fn protected_dirs(settings: &Settings, site_root: &Path) -> Vec<ProtectedDirectory> {
    let abs = |p: &Path| {
        if p.is_absolute() {
            p.to_path_buf()
        } else {
            site_root.join(p)
        }
    };
    let public = settings.public_files();
    let mut out = vec![ProtectedDirectory {
        display: "public://".into(),
        path: abs(&public),
        deny_public_access: false,
    }];
    if let Some(private) = settings
        .file_private_path
        .as_ref()
        .filter(|p| !p.as_os_str().is_empty())
    {
        out.push(ProtectedDirectory {
            display: "private://".into(),
            path: abs(private),
            deny_public_access: true,
        });
    }
    let temp = crate::stream_wrapper::temp_directory(settings);
    out.push(ProtectedDirectory {
        display: "temporary://".into(),
        path: abs(Path::new(&temp)),
        deny_public_access: false,
    });
    if let Some(assets) = settings.file_assets_path.as_ref().filter(|a| **a != public) {
        out.push(ProtectedDirectory {
            display: assets.to_string_lossy().into_owned(),
            path: abs(assets),
            deny_public_access: false,
        });
    }
    if let Some(sync) = settings
        .config_sync_directory
        .as_ref()
        .filter(|p| !p.as_os_str().is_empty())
    {
        out.push(ProtectedDirectory {
            display: sync
                .to_string_lossy()
                .trim_end_matches(['/', '\\'])
                .to_owned(),
            path: abs(sync),
            deny_public_access: true,
        });
    }
    out
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn lines_follow_file_security() {
        assert!(htaccess_lines(false).starts_with("# Turn off all options"));
        assert!(htaccess_lines(false).ends_with("</IfModule>"));
        let deny = htaccess_lines(true);
        assert!(deny.starts_with("# Deny all requests from Apache 2.4+."));
        assert!(deny.contains("</IfModule>\n\n# Turn off all options"));
    }

    #[test]
    fn writes_once_read_only() {
        let dir = std::env::temp_dir().join(format!("rupal-htaccess-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        assert!(write_htaccess(&dir, true, false));
        let body = std::fs::read_to_string(dir.join(".htaccess")).unwrap();
        assert_eq!(body, htaccess_lines(true));
        // Exists: not written again (read-only file, no force).
        assert!(write_htaccess(&dir, false, false));
        assert_eq!(
            std::fs::read_to_string(dir.join(".htaccess")).unwrap(),
            body
        );
        let _ = std::fs::remove_file(dir.join(".htaccess"));
        let _ = std::fs::remove_dir(&dir);
        assert!(!write_htaccess(&dir, false, false));
    }
}
