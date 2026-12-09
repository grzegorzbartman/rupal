//! `--copy-files <dest>`: copies the
//! public and private files of the PHP site into the Drupal root that Rupal
//! will serve, keeping the URIs (`public://a/b.jpg` stays `public://a/b.jpg`,
//! the files directories keep their paths relative to the root), checks
//! every copy by SHA-256 and that every `file_managed` URI resolves to a
//! copied file.
//!
//! - Public files: `<root>/<file_public_path>` to `<dest>/<file_public_path>`
//!   (a public path must be relative: it is also the URL path).
//! - Private files: a relative `file_private_path` is copied the same way;
//!   an absolute one stays where it is (it is valid for Rupal as it is) and
//!   is checked in place.
//! - Not copied: `php/` of the public directory (PHP's compiled Twig
//!   templates: PHP code Rupal never runs) and symbolic links (listed).
//!
//! The copy never changes the database.

use crate::report::{FileCopyReport, FileProblem};
use crate::{ImportError, Result};
use rupal_database::{Args, Connection, Value as DbValue};
use rupal_kernel::Settings;
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

/// The public files directory of the site, relative to the Drupal root:
/// `file_public_path`, else PHP's default `sites/<dir>/files` of the site
/// directory of `settings.php` (`DrupalKernel::getSitePath()`), else
/// `sites/default/files`. The flag is true when the path was derived from
/// the settings file: Rupal does not derive it (it needs
/// `file_public_path` in `settings.php` to serve the files).
#[must_use]
pub fn public_files_of(settings: &Settings, settings_file: Option<&Path>) -> (PathBuf, bool) {
    if settings.file_public_path.is_some() {
        return (settings.public_files(), false);
    }
    let site_dir = settings_file
        .and_then(Path::parent)
        .filter(|d| {
            d.parent()
                .and_then(Path::file_name)
                .is_some_and(|n| n == "sites")
        })
        .and_then(Path::file_name)
        .filter(|n| *n != "default");
    match site_dir {
        Some(dir) => (Path::new("sites").join(dir).join("files"), true),
        None => (settings.public_files(), false),
    }
}

/// The most problems listed (the counts are always complete).
const MAX_PROBLEMS: usize = 50;

fn sha256_file(path: &Path) -> std::io::Result<String> {
    let bytes = std::fs::read(path)?;
    Ok(hex(&Sha256::digest(&bytes)))
}

fn hex(bytes: &[u8]) -> String {
    let mut s = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        let _ = write!(s, "{b:02x}");
    }
    s
}

fn problem(report: &mut FileCopyReport, item: impl Into<String>, message: impl Into<String>) {
    if report.problems.len() < MAX_PROBLEMS {
        report.problems.push(FileProblem {
            item: item.into(),
            message: message.into(),
        });
    }
}

/// Copies `src` into `dst` recursively; returns `relative path => sha256`
/// of the copied files.
fn copy_tree(
    src: &Path,
    dst: &Path,
    skip_top: &[&str],
    report: &mut FileCopyReport,
) -> Result<BTreeMap<String, String>> {
    let mut out = BTreeMap::new();
    let mut stack = vec![PathBuf::new()];
    while let Some(rel) = stack.pop() {
        let dir = src.join(&rel);
        let entries = std::fs::read_dir(&dir)
            .map_err(|e| ImportError::Data(format!("read {}: {e}", dir.display())))?;
        let mut names: Vec<_> = entries.filter_map(std::result::Result::ok).collect();
        names.sort_by_key(std::fs::DirEntry::file_name);
        for entry in names {
            let name = entry.file_name();
            let sub = rel.join(&name);
            let sub_text = sub.to_string_lossy().into_owned();
            let file_type = entry
                .file_type()
                .map_err(|e| ImportError::Data(format!("{sub_text}: {e}")))?;
            if rel.as_os_str().is_empty() && skip_top.iter().any(|s| name.to_str() == Some(*s)) {
                report.skipped += count_files(&entry.path());
                continue;
            }
            if file_type.is_symlink() {
                report.skipped += 1;
                problem(report, sub_text, "a symbolic link: not copied");
                continue;
            }
            if file_type.is_dir() {
                std::fs::create_dir_all(dst.join(&sub))
                    .map_err(|e| ImportError::Data(format!("mkdir {sub_text}: {e}")))?;
                stack.push(sub);
                continue;
            }
            let target = dst.join(&sub);
            if let Some(parent) = target.parent() {
                std::fs::create_dir_all(parent)
                    .map_err(|e| ImportError::Data(format!("mkdir {}: {e}", parent.display())))?;
            }
            let bytes = std::fs::copy(entry.path(), &target)
                .map_err(|e| ImportError::Data(format!("copy {sub_text}: {e}")))?;
            // The modification time stays (`cp -p`): it is the `Last-Modified`
            // of every file response (private downloads, derivatives).
            let modified = entry.metadata().and_then(|m| m.modified()).and_then(|t| {
                std::fs::OpenOptions::new()
                    .write(true)
                    .open(&target)?
                    .set_modified(t)
            });
            if let Err(e) = modified {
                problem(
                    report,
                    sub_text.clone(),
                    format!("the modification time was not kept: {e}"),
                );
            }
            report.files += 1;
            report.bytes += bytes;
            let a = sha256_file(&entry.path())
                .map_err(|e| ImportError::Data(format!("read {sub_text}: {e}")))?;
            let b = sha256_file(&target)
                .map_err(|e| ImportError::Data(format!("read copy {sub_text}: {e}")))?;
            if a == b {
                report.checksum_equal += 1;
            } else {
                problem(report, sub_text.clone(), "the copy's SHA-256 differs");
            }
            out.insert(sub_text, a);
        }
    }
    Ok(out)
}

fn count_files(path: &Path) -> u64 {
    let Ok(entries) = std::fs::read_dir(path) else {
        return 0;
    };
    entries
        .filter_map(std::result::Result::ok)
        .map(|e| match e.file_type() {
            Ok(t) if t.is_dir() => count_files(&e.path()),
            _ => 1,
        })
        .sum()
}

/// Copies the files of the site whose Drupal root is `root` into the Drupal
/// root `dest` and checks them (see the module documentation).
///
/// # Errors
///
/// `dest` is the source root or inside a files directory, an I/O error, or a
/// database error (`file_managed`).
pub async fn copy_files(
    conn: &Connection,
    settings: &Settings,
    settings_file: Option<&Path>,
    root: &Path,
    dest: &Path,
) -> Result<FileCopyReport> {
    let mut report = FileCopyReport {
        destination: dest.display().to_string(),
        ..FileCopyReport::default()
    };
    std::fs::create_dir_all(dest)
        .map_err(|e| ImportError::Data(format!("mkdir {}: {e}", dest.display())))?;
    let canon = |p: &Path| p.canonicalize().unwrap_or_else(|_| p.to_path_buf());
    if canon(root) == canon(dest) {
        return Err(ImportError::Refused(
            "--copy-files: the destination is the PHP site's own root".into(),
        ));
    }
    let mut dirs: Vec<(&str, PathBuf, PathBuf)> = Vec::new();
    let (public, _) = public_files_of(settings, settings_file);
    if public.is_absolute() {
        problem(
            &mut report,
            "public",
            format!(
                "file_public_path {} is absolute: not copied (it must be relative to the Drupal root)",
                public.display()
            ),
        );
    } else {
        dirs.push(("public", root.join(&public), dest.join(&public)));
    }
    let mut in_place: Option<PathBuf> = None;
    if let Some(private) = settings.file_private_path.as_deref() {
        if private.is_absolute() {
            in_place = Some(private.to_path_buf());
        } else {
            dirs.push(("private", root.join(private), dest.join(private)));
        }
    }
    let mut copied: BTreeMap<&str, (PathBuf, BTreeMap<String, String>)> = BTreeMap::new();
    for (scheme, src, dst) in &dirs {
        if canon(dst).starts_with(canon(src)) {
            return Err(ImportError::Refused(format!(
                "--copy-files: the destination {} is inside the {scheme} files directory",
                dst.display()
            )));
        }
        if !src.is_dir() {
            problem(
                &mut report,
                *scheme,
                format!("{} does not exist", src.display()),
            );
            continue;
        }
        std::fs::create_dir_all(dst)
            .map_err(|e| ImportError::Data(format!("mkdir {}: {e}", dst.display())))?;
        let skip: &[&str] = if *scheme == "public" { &["php"] } else { &[] };
        let sums = copy_tree(src, dst, skip, &mut report)?;
        report.directories.push((
            (*scheme).to_string(),
            src.display().to_string(),
            dst.display().to_string(),
        ));
        copied.insert(scheme, (dst.clone(), sums));
    }
    let mut manifest = String::new();
    for (scheme, (_, sums)) in &copied {
        for (rel, sum) in sums {
            let _ = writeln!(manifest, "{scheme}://{rel} {sum}");
        }
    }
    report.manifest_sha256 = hex(&Sha256::digest(manifest.as_bytes()));

    // Every managed file of a copied (or in-place private) scheme resolves.
    if conn.table_exists("file_managed").await? {
        let rows = conn
            .fetch_all(
                "SELECT [uri] FROM {file_managed} ORDER BY [fid]",
                &Args::default(),
            )
            .await?;
        for r in &rows {
            let uri = match r.get("uri") {
                Some(DbValue::Bytes(b)) => String::from_utf8_lossy(b).into_owned(),
                Some(DbValue::Str(s)) => s.clone(),
                _ => continue,
            };
            let Some((scheme, target)) = uri.split_once("://") else {
                continue;
            };
            match (copied.get(scheme), scheme, &in_place) {
                (Some((dst, sums)), _, _) => {
                    report.managed += 1;
                    let file = dst.join(target);
                    match (sums.get(target), sha256_file(&file)) {
                        (Some(a), Ok(b)) if *a == b => report.managed_resolved += 1,
                        (None, _) => problem(
                            &mut report,
                            uri.clone(),
                            "no source file: the URI does not resolve",
                        ),
                        _ => problem(&mut report, uri.clone(), "the copy is missing or differs"),
                    }
                }
                (None, "private", Some(dir)) => {
                    report.managed += 1;
                    if dir.join(target).is_file() {
                        report.managed_resolved += 1;
                    } else {
                        problem(&mut report, uri.clone(), "missing in the private directory");
                    }
                }
                _ => {}
            }
        }
    }
    if let Some(dir) = in_place {
        report.directories.push((
            "private".to_string(),
            dir.display().to_string(),
            format!("{} (absolute: kept in place)", dir.display()),
        ));
    }
    Ok(report)
}
