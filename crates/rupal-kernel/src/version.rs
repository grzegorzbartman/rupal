//! The version of Rupal and the version of Drupal core that it implements
//! (`docs/guides/release.md`).
//!
//! - [`RUPAL_VERSION`]: `workspace.package.version` of the root `Cargo.toml`
//!   (every crate inherits it). It is Rupal's own semver, restricted to the
//!   versions that Drupal's `ExtensionVersion` reads, because the update
//!   module compares it with the Rupal release feed.
//! - [`DRUPAL_CORE_VERSION`]: `workspace.metadata.rupal.drupal-core` of the
//!   root `Cargo.toml`, the Drupal core version whose data model and pages
//!   Rupal implements (`\Drupal::VERSION`).

/// The Drupal core version as a literal, for `concat!`.
macro_rules! drupal_core_version {
    () => {
        "12.0.0-rc1"
    };
}

/// Rupal's version (`CARGO_PKG_VERSION`: the workspace version).
pub const RUPAL_VERSION: &str = env!("CARGO_PKG_VERSION");

/// The Drupal core version that Rupal implements (`\Drupal::VERSION`).
pub const DRUPAL_CORE_VERSION: &str = drupal_core_version!();

/// The version line of `rupal --version`: `0.1.0 (Drupal core 12.0.0-rc1)`.
pub const LONG_VERSION: &str = concat!(
    env!("CARGO_PKG_VERSION"),
    " (Drupal core ",
    drupal_core_version!(),
    ")"
);

/// The kind of a Rupal version string.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VersionKind {
    /// `MAJOR.MINOR.PATCH` or with `-alphaN`, `-betaN`, `-rcN`: a release.
    Release,
    /// `MAJOR.MINOR.PATCH-dev`: a build between releases.
    Dev,
}

/// Checks a Rupal version string: `MAJOR.MINOR.PATCH` (numbers without
/// leading zeros) with an optional `-alphaN`, `-betaN`, `-rcN` (N ≥ 1) or
/// `-dev`. `None` for every other string: semver build metadata (`+...`)
/// and dotted pre-releases (`-dev.1`) are refused, because Drupal's
/// `ExtensionVersion` reads them as invalid versions.
#[must_use]
pub fn version_kind(version: &str) -> Option<VersionKind> {
    let (core, extra) = match version.split_once('-') {
        Some((c, e)) => (c, Some(e)),
        None => (version, None),
    };
    let number = |s: &str| {
        !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()) && (s == "0" || !s.starts_with('0'))
    };
    let parts: Vec<&str> = core.split('.').collect();
    if parts.len() != 3 || !parts.iter().all(|p| number(p)) {
        return None;
    }
    match extra {
        None => Some(VersionKind::Release),
        Some("dev") => Some(VersionKind::Dev),
        Some(e) => {
            let n = ["alpha", "beta", "rc"]
                .iter()
                .find_map(|p| e.strip_prefix(p))?;
            (number(n) && n != "0").then_some(VersionKind::Release)
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use super::*;

    #[test]
    fn grammar() {
        for v in [
            "0.0.1",
            "0.1.0",
            "1.0.0",
            "12.10.3",
            "0.1.0-alpha1",
            "0.1.0-beta2",
            "1.0.0-rc10",
        ] {
            assert_eq!(version_kind(v), Some(VersionKind::Release), "{v}");
        }
        assert_eq!(version_kind("0.2.0-dev"), Some(VersionKind::Dev));
        for v in [
            "0.1",
            "0.1.0.1",
            "01.1.0",
            "0.1.0-dev.1",
            "0.1.0+drupal.12.0.0-rc1",
            "0.1.0-alpha",
            "0.1.0-alpha0",
            "0.1.0-alpha.1",
            "0.1.0-preview1",
            "v0.1.0",
            "0.1.x-dev",
            "",
        ] {
            assert_eq!(version_kind(v), None, "{v}");
        }
    }

    #[test]
    fn long_version() {
        assert_eq!(
            LONG_VERSION,
            format!("{RUPAL_VERSION} (Drupal core {DRUPAL_CORE_VERSION})")
        );
    }

    /// The constants equal the root `Cargo.toml`, and the workspace version
    /// follows the grammar.
    #[test]
    fn workspace_manifest_matches() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../Cargo.toml");
        let text = std::fs::read_to_string(path).unwrap();
        let manifest: toml::Table = text.parse().unwrap();
        let workspace = manifest["workspace"].as_table().unwrap();
        let version = workspace["package"]["version"].as_str().unwrap();
        assert_eq!(version, RUPAL_VERSION);
        assert!(version_kind(version).is_some(), "{version}");
        let core = workspace["metadata"]["rupal"]["drupal-core"]
            .as_str()
            .unwrap();
        assert_eq!(core, DRUPAL_CORE_VERSION);
    }
}
