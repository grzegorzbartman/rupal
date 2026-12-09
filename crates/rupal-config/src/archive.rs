//! Config archive: the `config.tar.gz` of the config
//! module's "Export" page (`ConfigController::downloadExport()`) and of the
//! "Import" upload (`ConfigImportForm`).
//!
//! Layout: one `<name>.yml` entry for each config object of the default
//! collection (in `listAll()` order), then the collections in
//! `getAllCollectionNames()` order as `<collection with / for .>/<name>.yml`.
//! YAML is `Yaml::encode()` (the same bytes as `drush config:export`).
//! Entries are regular files with mode 0600, uid/gid 0 and the current time,
//! like PHP `ArchiveTar::addString()`; long names use GNU long name entries.

use crate::memory::{MemoryStorage, SyncStorage};
use crate::{ConfigError, DEFAULT_COLLECTION, Result};
use flate2::Compression;
use flate2::read::GzDecoder;
use flate2::write::GzEncoder;
use std::io::{Read, Write};

fn io(path: &str, source: std::io::Error) -> ConfigError {
    ConfigError::Io {
        path: path.to_string(),
        source,
    }
}

/// The archive path of a config object.
pub fn archive_path(collection: &str, name: &str) -> String {
    if collection.is_empty() {
        format!("{name}.yml")
    } else {
        format!("{}/{name}.yml", collection.replace('.', "/"))
    }
}

/// Writes all collections of `source` as a gzip-compressed tar archive.
/// Returns the number of entries.
pub fn write_archive(source: &impl SyncStorage, out: impl Write) -> Result<usize> {
    let mtime = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let mut builder = tar::Builder::new(GzEncoder::new(out, Compression::default()));
    let mut collections = vec![DEFAULT_COLLECTION.to_string()];
    collections.extend(source.all_collection_names()?);
    let mut n = 0;
    for collection in &collections {
        for name in source.list_all(collection, "")? {
            let Some(data) = source.read(collection, &name)? else {
                continue;
            };
            let yaml = rupal_yaml::encode(&data).map_err(|e| ConfigError::Encode {
                name: name.clone(),
                reason: e.to_string(),
            })?;
            let path = archive_path(collection, &name);
            let mut header = tar::Header::new_gnu();
            header.set_size(yaml.len() as u64);
            header.set_mode(0o600);
            header.set_uid(0);
            header.set_gid(0);
            header.set_mtime(mtime);
            header.set_entry_type(tar::EntryType::Regular);
            builder
                .append_data(&mut header, &path, yaml.as_bytes())
                .map_err(|e| io(&path, e))?;
            n += 1;
        }
    }
    let gz = builder.into_inner().map_err(|e| io("archive", e))?;
    gz.finish().map_err(|e| io("archive", e))?;
    Ok(n)
}

/// Reads a config archive (`.tar.gz`) into a memory storage. Entries that are
/// not `.yml` files are ignored; a path `a/b/name.yml` is collection `a.b`.
pub fn read_archive(input: impl Read) -> Result<MemoryStorage> {
    let mut storage = MemoryStorage::new();
    let mut archive = tar::Archive::new(GzDecoder::new(input));
    let entries = archive.entries().map_err(|e| io("archive", e))?;
    for entry in entries {
        let mut entry = entry.map_err(|e| io("archive", e))?;
        if !entry.header().entry_type().is_file() {
            continue;
        }
        let path = entry
            .path()
            .map_err(|e| io("archive", e))?
            .to_string_lossy()
            .into_owned();
        let path = path.trim_start_matches("./").to_string();
        let Some(stem) = path.strip_suffix(".yml") else {
            continue;
        };
        let (collection, name) = match stem.rsplit_once('/') {
            Some((dir, name)) => (dir.replace('/', "."), name.to_string()),
            None => (String::new(), stem.to_string()),
        };
        if name.is_empty() || name.starts_with('.') {
            continue;
        }
        let mut raw = Vec::new();
        entry.read_to_end(&mut raw).map_err(|e| io(&path, e))?;
        let data = rupal_yaml::decode(&raw).map_err(|e| ConfigError::Decode {
            name: name.clone(),
            reason: e.to_string(),
        })?;
        storage.write(&collection, &name, &data)?;
    }
    Ok(storage)
}

/// The largest `.yml` entry [`extract_yml()`] writes (16 MiB; a large view
/// is about 100 KB).
pub const MAX_EXTRACTED_ENTRY: u64 = 16 * 1024 * 1024;

/// The most bytes [`extract_yml()`] writes for one archive (256 MiB).
///
/// PHP's `ArchiveTar` has no limit: a PHP worker's `memory_limit` and
/// `max_execution_time` end a request. One `rupal serve` process serves
/// every site and request, and a gzip stream inflates about 1000 times, so
/// an 8 MB upload could fill the disk and the memory of the server
/// (security review 2026-12 follow-up, S-13).
pub const MAX_EXTRACTED_TOTAL: u64 = 256 * 1024 * 1024;

fn too_large(path: &str, limit: u64) -> ConfigError {
    io(
        path,
        std::io::Error::other(format!("the archive inflates to more than {limit} bytes")),
    )
}

/// `ArchiveTar::extractList()` of the `.yml` entries of a config archive
/// into a directory (`ConfigImportForm::submitForm()`): the bytes as they
/// are in the archive, sub-directories created; entries with `..`, absolute
/// paths or hidden names are skipped. Returns the extracted paths.
///
/// An entry larger than [`MAX_EXTRACTED_ENTRY`] or an archive larger than
/// [`MAX_EXTRACTED_TOTAL`] is an error (the partial file is removed); the
/// entries are streamed to disk, never read into memory whole.
pub fn extract_yml(input: impl Read, directory: &std::path::Path) -> Result<Vec<String>> {
    let mut archive = tar::Archive::new(GzDecoder::new(input));
    let entries = archive.entries().map_err(|e| io("archive", e))?;
    let mut out = Vec::new();
    let mut total: u64 = 0;
    for entry in entries {
        let mut entry = entry.map_err(|e| io("archive", e))?;
        if !entry.header().entry_type().is_file() {
            continue;
        }
        let path = entry
            .path()
            .map_err(|e| io("archive", e))?
            .to_string_lossy()
            .into_owned();
        let path = path.trim_start_matches("./").to_string();
        if !path.ends_with(".yml")
            || path.starts_with('/')
            || path
                .split('/')
                .any(|part| part.is_empty() || part == ".." || part.starts_with('.'))
        {
            continue;
        }
        // The header's size first (no write for an announced bomb), then
        // the bytes actually inflated.
        let declared = entry.header().size().map_err(|e| io(&path, e))?;
        if declared > MAX_EXTRACTED_ENTRY {
            return Err(too_large(&path, MAX_EXTRACTED_ENTRY));
        }
        if total.saturating_add(declared) > MAX_EXTRACTED_TOTAL {
            return Err(too_large(&path, MAX_EXTRACTED_TOTAL));
        }
        let target = directory.join(&path);
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent).map_err(|e| io(&path, e))?;
        }
        let mut file = std::fs::File::create(&target).map_err(|e| io(&path, e))?;
        let written = std::io::copy(&mut (&mut entry).take(MAX_EXTRACTED_ENTRY + 1), &mut file)
            .map_err(|e| io(&path, e))?;
        drop(file);
        total = total.saturating_add(written);
        if written > MAX_EXTRACTED_ENTRY || total > MAX_EXTRACTED_TOTAL {
            // A sparse entry inflates past its header's size.
            let _ = std::fs::remove_file(&target);
            let limit = if written > MAX_EXTRACTED_ENTRY {
                MAX_EXTRACTED_ENTRY
            } else {
                MAX_EXTRACTED_TOTAL
            };
            return Err(too_large(&path, limit));
        }
        out.push(path);
    }
    Ok(out)
}

/// `rupal config:export --archive`: the active config as `config.tar.gz`.
pub async fn export_archive(active: &crate::DatabaseStorage<'_>, out: impl Write) -> Result<usize> {
    let mut memory = MemoryStorage::new();
    crate::export(active, &mut memory).await?;
    write_archive(&memory, out)
}

/// `rupal config:import --archive`: imports a config archive into the active
/// storage (data only, like [`crate::import`]).
pub async fn import_archive(
    input: impl Read,
    active: &crate::DatabaseStorage<'_>,
) -> Result<crate::CopyReport> {
    let memory = read_archive(input)?;
    crate::import(&memory, active).await
}
