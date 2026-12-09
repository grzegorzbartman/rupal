//! Test-only helpers of Rupal. Only ever a `[dev-dependencies]` entry: the
//! guard `crates/rupal/tests/no_drupal_files.rs` fails when a crate has it
//! as a normal dependency, and it does not scan this crate (it is the one
//! place that names the Drupal source of the tests).
//!
//! # The oracle tier
//!
//! Rupal builds, tests and runs without any Drupal file. A few tests compare
//! Rupal with an *oracle*: the Drupal 12.0.0-rc1 source checkout (golden
//! inputs read from `core/`), the PHP reference site (its docroot or its
//! database) or another external service. Those tests are opt-in: they ask
//! this module for their input, and get `None` when it is missing. Then the
//! test returns early (it passes) and the skip is **visible**:
//!
//! - one line on the terminal, written past the test harness' output capture:
//!   `oracle skip [drupal-source] <binary> <test>: <reason>`;
//! - one line in the file `$RUPAL_ORACLE_SKIP_LOG` when it is set
//!   (`scripts/check.sh` counts them).
//!
//! `RUPAL_ORACLE` selects the mode:
//!
//! | Value | Mode |
//! |---|---|
//! | unset, `auto` | Use what is found, skip what is missing. |
//! | `require` | A missing Drupal source fails the test (no silent skip). Reference inputs still skip: each is opt-in by its own variable. |
//! | `off` | Skip every oracle test, even when its input is present (`scripts/check.sh --standalone`). |
//!
//! Usage:
//!
//! ```no_run
//! let Some(root) = rupal_test_support::drupal_root() else { return };
//! let info = root.join("core/modules/node/node.info.yml");
//! # let _ = info;
//! ```

use std::io::Write as _;
use std::path::{Path, PathBuf};

/// Selects the mode (table above).
pub const MODE_ENV: &str = "RUPAL_ORACLE";
/// The Drupal 12.0.0-rc1 source root (the folder that holds `core/`).
pub const DRUPAL_ROOT_ENV: &str = "RUPAL_DRUPAL_ROOT";
/// A file that collects one line for each skip.
pub const SKIP_LOG_ENV: &str = "RUPAL_ORACLE_SKIP_LOG";
/// The docroot of the PHP reference site.
pub const REFERENCE_DOCROOT_ENV: &str = "RUPAL_TEST_DOCROOT";
/// The reference site's docroot in the cloud container (`scripts/env-up.sh`).
pub const DEFAULT_REFERENCE_DOCROOT: &str = "/home/dev/rupal-ref/web";

/// A file that only a Drupal root has.
const DRUPAL_MARKER: &str = "core/lib/Drupal.php";

/// What an oracle test needs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Oracle {
    /// The Drupal 12.0.0-rc1 source checkout (`tmp/drupal`).
    DrupalSource,
    /// The PHP reference environment (`scripts/env-up.sh`): the reference
    /// site's docroot, its databases, scratch databases on its database
    /// servers. Named by a variable (`RUPAL_TEST_MYSQL_URL`, ...).
    Reference,
}

impl Oracle {
    /// The name in skip lines.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::DrupalSource => "drupal-source",
            Self::Reference => "reference",
        }
    }
}

/// The value of `RUPAL_ORACLE`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// Use what is found, skip what is missing.
    Auto,
    /// A missing Drupal source fails the test.
    Require,
    /// Skip every oracle test.
    Off,
}

/// The mode from `RUPAL_ORACLE`.
///
/// # Panics
///
/// On an unknown value (a typo must not turn the oracle tier off).
#[must_use]
pub fn mode() -> Mode {
    match std::env::var(MODE_ENV).as_deref() {
        Err(_) | Ok("" | "auto") => Mode::Auto,
        Ok("require") => Mode::Require,
        Ok("off") => Mode::Off,
        #[allow(clippy::panic)]
        Ok(other) => panic!("{MODE_ENV}={other}: expected auto, require or off"),
    }
}

/// Records a skip of the running test: one line on the terminal (past the
/// output capture of the test harness) and one in `$RUPAL_ORACLE_SKIP_LOG`.
pub fn skip(oracle: Oracle, reason: &str) {
    let binary = std::env::args()
        .next()
        .map(|a| {
            let name = Path::new(&a)
                .file_name()
                .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
            // Test binaries are `<name>-<16 hex digits>`.
            match name.rsplit_once('-') {
                Some((base, hash)) if hash.len() == 16 => base.to_owned(),
                _ => name,
            }
        })
        .unwrap_or_default();
    let thread = std::thread::current();
    let test = thread.name().unwrap_or("?");
    let reason = reason.replace(['\n', '\t'], " ");
    let line = format!(
        "oracle skip [{}] {binary} {test}: {reason}\n",
        oracle.name()
    );
    // `eprintln!` is captured by the harness and shown only for a failing
    // test (the silent skips); a direct write is not.
    let _ = std::io::stderr().lock().write_all(line.as_bytes());
    if let Some(log) = std::env::var_os(SKIP_LOG_ENV).filter(|l| !l.is_empty()) {
        let entry = format!("{}\t{binary}\t{test}\t{reason}\n", oracle.name());
        if let Ok(mut f) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(log)
        {
            let _ = f.write_all(entry.as_bytes());
        }
    }
}

/// The Drupal 12.0.0-rc1 source root (the folder that holds `core/`), from
/// `RUPAL_DRUPAL_ROOT` or the first `tmp/drupal` in the folders above the
/// workspace (a git worktree under `.claude/worktrees/` finds the main
/// checkout's `tmp/drupal`). `None` (a recorded skip) when it is
/// missing or `RUPAL_ORACLE=off`.
///
/// # Panics
///
/// When `RUPAL_DRUPAL_ROOT` is set to a folder that is not a Drupal root, and
/// in `RUPAL_ORACLE=require` mode when no source is found.
#[must_use]
pub fn drupal_root() -> Option<PathBuf> {
    if mode() == Mode::Off {
        skip(Oracle::DrupalSource, "RUPAL_ORACLE=off");
        return None;
    }
    if let Some(root) = std::env::var_os(DRUPAL_ROOT_ENV).filter(|r| !r.is_empty()) {
        let root = PathBuf::from(root);
        if root.join(DRUPAL_MARKER).is_file() {
            return Some(root);
        }
        #[allow(clippy::panic)]
        {
            panic!(
                "{DRUPAL_ROOT_ENV}={} is not a Drupal root (no {DRUPAL_MARKER})",
                root.display()
            );
        }
    }
    let found = Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .map(|a| a.join("tmp/drupal"))
        .find(|p| p.join(DRUPAL_MARKER).is_file());
    if found.is_some() {
        return found;
    }
    let reason = format!("no Drupal 12.0.0-rc1 source ({DRUPAL_ROOT_ENV} unset, no tmp/drupal)");
    if mode() == Mode::Require {
        #[allow(clippy::panic)]
        {
            panic!("{MODE_ENV}=require: {reason}");
        }
    }
    skip(Oracle::DrupalSource, &reason);
    None
}

/// The `core/` folder of [`drupal_root()`].
#[must_use]
pub fn drupal_core() -> Option<PathBuf> {
    drupal_root().map(|r| r.join("core"))
}

/// [`drupal_root()`] when it also holds `rel` (for example
/// `core/profiles/demo_umami`); else a recorded skip.
#[must_use]
pub fn drupal_root_with(rel: &str) -> Option<PathBuf> {
    let root = drupal_root()?;
    if root.join(rel).exists() {
        return Some(root);
    }
    skip(
        Oracle::DrupalSource,
        &format!("{} has no {rel}", root.display()),
    );
    None
}

/// A committed fixture that holds Drupal-derived data and serves only oracle
/// tests: `Some(path)` when the checkout has it, else a
/// recorded skip. A checkout of the standalone repository has none of these
/// fixtures. Call it after
/// the oracle input itself ([`drupal_root()`], ...), so that `RUPAL_ORACLE`
/// decides first.
#[must_use]
pub fn oracle_fixture(path: &Path) -> Option<PathBuf> {
    if path.is_file() {
        return Some(path.to_path_buf());
    }
    skip(
        Oracle::DrupalSource,
        &format!("oracle fixture {} is not in this checkout", path.display()),
    );
    None
}

/// The docroot of the PHP reference site (`RUPAL_TEST_DOCROOT`, default
/// `/home/dev/rupal-ref/web`) when it is a Drupal root; else a recorded skip.
#[must_use]
pub fn reference_docroot() -> Option<PathBuf> {
    if mode() == Mode::Off {
        skip(Oracle::Reference, "RUPAL_ORACLE=off");
        return None;
    }
    let root = std::env::var_os(REFERENCE_DOCROOT_ENV)
        .filter(|r| !r.is_empty())
        .map_or_else(|| PathBuf::from(DEFAULT_REFERENCE_DOCROOT), PathBuf::from);
    if root.join(DRUPAL_MARKER).is_file() {
        return Some(root);
    }
    skip(
        Oracle::Reference,
        &format!("no reference site docroot at {}", root.display()),
    );
    None
}

/// An opt-in variable that names an oracle input (the reference site's
/// database URL, a scratch database, a port): its non-empty value, or a
/// recorded skip.
#[must_use]
pub fn env(var: &str) -> Option<String> {
    if mode() == Mode::Off {
        skip(Oracle::Reference, &format!("RUPAL_ORACLE=off ({var})"));
        return None;
    }
    if let Some(v) = std::env::var(var).ok().filter(|v| !v.is_empty()) {
        return Some(v);
    }
    skip(Oracle::Reference, &format!("{var} is not set"));
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn oracle_names() {
        assert_eq!(Oracle::DrupalSource.name(), "drupal-source");
        assert_eq!(Oracle::Reference.name(), "reference");
    }
}
