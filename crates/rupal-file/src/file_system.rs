//! `Drupal\Core\File\FileSystem` (`file_system`).
//!
//! Each method takes a URI (`public://a.txt`) or a path (absolute, or
//! relative to the Drupal root), like PHP. URIs are mapped to local paths with
//! the [`StreamWrapperManager`]; a URI with an unknown scheme behaves like a
//! missing file (PHP: "Unable to find the wrapper").

use crate::error::{FileError, Result};
use crate::php;
use crate::stream_wrapper::StreamWrapperManager;
use rupal_kernel::Settings;
use std::fs;
use std::io::Write;
use std::ops::BitOr;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// `FileSystem::CHMOD_DIRECTORY`.
pub const CHMOD_DIRECTORY: u32 = 0o775;
/// `FileSystem::CHMOD_FILE`.
pub const CHMOD_FILE: u32 = 0o664;
/// `FileSystemInterface::INSECURE_EXTENSIONS`.
pub const INSECURE_EXTENSIONS: [&str; 9] = [
    "phar", "php", "pl", "py", "cgi", "asp", "js", "htaccess", "phtml",
];

/// `Drupal\Core\File\FileExists`: what to do when the destination exists.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FileExists {
    /// Append `_{counter}` before the extension until the name is free.
    Rename,
    /// Overwrite the existing file.
    Replace,
    /// Do nothing and report an error.
    Error,
}

impl FileExists {
    /// The PHP case name.
    pub fn name(self) -> &'static str {
        match self {
            Self::Rename => "Rename",
            Self::Replace => "Replace",
            Self::Error => "Error",
        }
    }
}

/// `prepareDirectory()` options (`FileSystemInterface::CREATE_DIRECTORY`,
/// `MODIFY_PERMISSIONS`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PrepareDirectory(u8);

impl PrepareDirectory {
    /// No option.
    pub const NONE: Self = Self(0);
    /// `CREATE_DIRECTORY` (1): create the directory if it does not exist.
    pub const CREATE_DIRECTORY: Self = Self(1);
    /// `MODIFY_PERMISSIONS` (2): make the directory writable (the default).
    pub const MODIFY_PERMISSIONS: Self = Self(2);

    /// True when all bits of `other` are set.
    pub fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }
}

impl BitOr for PrepareDirectory {
    type Output = Self;
    fn bitor(self, rhs: Self) -> Self {
        Self(self.0 | rhs.0)
    }
}

/// `FileSystem`.
#[derive(Debug, Clone)]
pub struct FileSystem {
    wrappers: Arc<StreamWrapperManager>,
    chmod_directory: u32,
    chmod_file: u32,
    temp_directory: String,
}

impl FileSystem {
    /// The file system on `wrappers` with the chmod settings of `settings`.
    pub fn new(wrappers: Arc<StreamWrapperManager>, settings: &Settings) -> Self {
        Self {
            wrappers,
            chmod_directory: settings.file_chmod_directory.unwrap_or(CHMOD_DIRECTORY),
            chmod_file: settings.file_chmod_file.unwrap_or(CHMOD_FILE),
            temp_directory: crate::stream_wrapper::temp_directory(settings),
        }
    }

    /// The stream wrapper manager.
    pub fn stream_wrappers(&self) -> &StreamWrapperManager {
        &self.wrappers
    }

    /// The local path of a URI or path, for reading and writing. `None` for
    /// an unknown scheme or a URI outside its wrapper directory.
    pub fn local_path(&self, uri: &str) -> Option<PathBuf> {
        match StreamWrapperManager::get_scheme(uri) {
            Some(_) => self.wrappers.realpath(uri),
            None => Some(self.wrappers.app_root().join(uri)),
        }
    }

    fn exists(&self, uri: &str) -> bool {
        self.local_path(uri).is_some_and(|p| p.exists())
    }

    fn is_dir(&self, uri: &str) -> bool {
        self.local_path(uri).is_some_and(|p| p.is_dir())
    }

    /// `chmod()`: sets `mode`, or `file_chmod_directory` / `file_chmod_file`.
    pub fn chmod(&self, uri: &str, mode: Option<u32>) -> bool {
        let Some(path) = self.local_path(uri) else {
            return false;
        };
        let mode = mode.unwrap_or(if path.is_dir() {
            self.chmod_directory
        } else {
            self.chmod_file
        });
        fs::set_permissions(&path, fs::Permissions::from_mode(mode)).is_ok()
    }

    /// `unlink()`.
    pub fn unlink(&self, uri: &str) -> bool {
        self.local_path(uri)
            .is_some_and(|p| fs::remove_file(p).is_ok())
    }

    /// `rmdir()`.
    pub fn rmdir(&self, uri: &str) -> bool {
        self.local_path(uri)
            .is_some_and(|p| fs::remove_dir(p).is_ok())
    }

    /// `realpath()`: the absolute local path of a URI or path.
    pub fn realpath(&self, uri: &str) -> Option<PathBuf> {
        if self.wrappers.get_via_uri(uri).is_some() {
            return self.wrappers.realpath(uri);
        }
        fs::canonicalize(self.wrappers.app_root().join(uri)).ok()
    }

    /// `dirname()`: `public://a/b.txt` → `public://a`; PHP `dirname()` for
    /// other strings.
    pub fn dirname(&self, uri: &str) -> String {
        match StreamWrapperManager::get_scheme(uri) {
            Some(s) if self.wrappers.is_valid_scheme(s) => {
                StreamWrapperManager::wrapper_dirname(uri)
            }
            _ => php::dirname(uri),
        }
    }

    /// `basename()` (deprecated in Drupal 11.3): the last part of a URI or
    /// path; `suffix` is removed from its end.
    pub fn basename(uri: &str, suffix: Option<&str>) -> String {
        let trimmed = uri.trim_end_matches('/');
        let name = trimmed.rsplit('/').next().unwrap_or_default().to_owned();
        match suffix {
            Some(s) if !s.is_empty() && s != "0" => match name.strip_suffix(s) {
                Some(rest) => rest.to_owned(),
                None => name,
            },
            _ => name,
        }
    }

    /// `mkdir()`: `mode` defaults to `file_chmod_directory`. A recursive
    /// call on a path sets the mode of each new directory (not affected by
    /// the umask). The last directory must not exist.
    pub fn mkdir(&self, uri: &str, mode: Option<u32>, recursive: bool) -> bool {
        let mode = mode.unwrap_or(self.chmod_directory);
        if StreamWrapperManager::get_scheme(uri).is_some() {
            // LocalStream::mkdir(): a recursive call does not check the real path.
            let local = if recursive {
                self.wrappers.unchecked_local_path(uri)
            } else {
                self.wrappers.realpath(uri)
            };
            return local.is_some_and(|p| self.mkdir_path(&p.to_string_lossy(), mode, recursive));
        }
        let path = self.wrappers.app_root().join(uri);
        self.mkdir_path(&path.to_string_lossy(), mode, recursive)
    }

    fn mkdir_path(&self, uri: &str, mode: u32, recursive: bool) -> bool {
        if recursive {
            let trimmed = uri.trim_end_matches('/');
            let mut components: Vec<&str> = trimmed.split('/').collect();
            let mut recursive_path = String::new();
            if components.first() == Some(&"") {
                recursive_path.push('/');
                components.remove(0);
            }
            components.pop();
            for component in components {
                recursive_path.push_str(component);
                if !Path::new(&recursive_path).exists() {
                    let ok = fs::create_dir(&recursive_path).is_ok();
                    if !ok && !Path::new(&recursive_path).exists() {
                        return false;
                    }
                    if fs::set_permissions(&recursive_path, fs::Permissions::from_mode(mode))
                        .is_err()
                    {
                        return false;
                    }
                }
                recursive_path.push('/');
            }
        }
        if fs::create_dir(uri).is_err() {
            return false;
        }
        fs::set_permissions(uri, fs::Permissions::from_mode(mode)).is_ok()
    }

    /// `getTempDirectory()`.
    pub fn get_temp_directory(&self) -> &str {
        &self.temp_directory
    }

    /// `tempnam()`: creates a new empty file named `prefix` (at most 63
    /// characters) + 19 random characters, like PHP 8.5 (mode 0600), and
    /// returns its URI (`temporary://file5cb81t86nrmdfGbbLiO`) or path.
    pub fn tempnam(&self, directory: &str, prefix: &str) -> Option<String> {
        let scheme = StreamWrapperManager::get_scheme(directory);
        let (dir, scheme) = match scheme.and_then(|s| self.wrappers.get_via_scheme(s)) {
            Some(w) => (self.wrappers.directory_path(w), Some(w.scheme.clone())),
            None => (self.wrappers.app_root().join(directory), None),
        };
        let prefix: String = prefix.chars().take(63).collect();
        for _ in 0..100 {
            let name = format!("{prefix}{}", random_name(19));
            let path = dir.join(&name);
            let created = fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&path)
                .and_then(|_| fs::set_permissions(&path, fs::Permissions::from_mode(0o600)));
            if created.is_ok() {
                return Some(match scheme {
                    Some(s) => format!("{s}://{name}"),
                    None => path.to_string_lossy().into_owned(),
                });
            }
            if !dir.is_dir() {
                return None;
            }
        }
        None
    }

    /// `prepareDirectory()`: checks that the directory exists and is
    /// writable; with [`PrepareDirectory::CREATE_DIRECTORY`] it is created,
    /// with [`PrepareDirectory::MODIFY_PERMISSIONS`] it is made writable.
    /// A path (not a URI) loses its trailing slashes (PHP by reference).
    pub fn prepare_directory(&self, directory: &mut String, options: PrepareDirectory) -> bool {
        if !self.wrappers.is_valid_uri(directory) {
            let trimmed = directory.trim_end_matches(['/', '\\']).len();
            directory.truncate(trimmed);
        }
        if !self.is_dir(directory) {
            if !options.contains(PrepareDirectory::CREATE_DIRECTORY) {
                return false;
            }
            if self.mkdir(directory, None, true) {
                return true;
            }
            if !self.is_dir(directory) {
                return false;
            }
        }
        let writable = self
            .local_path(directory)
            .and_then(|p| fs::metadata(p).ok())
            .is_some_and(|m| !m.permissions().readonly());
        if !writable && options.contains(PrepareDirectory::MODIFY_PERMISSIONS) {
            return self.chmod(directory, None);
        }
        writable
    }

    /// `getDestinationFilename()`: the destination to use. `Ok(None)` for
    /// [`FileExists::Error`] when the file exists (PHP `FALSE`).
    pub fn get_destination_filename(
        &self,
        destination: &str,
        file_exists: FileExists,
    ) -> Result<Option<String>> {
        if !self.exists(destination) {
            return Ok(Some(destination.to_owned()));
        }
        match file_exists {
            FileExists::Replace => Ok(Some(destination.to_owned())),
            FileExists::Rename => {
                let basename = php::basename(destination).to_owned();
                let directory = self.dirname(destination);
                self.create_filename(&basename, &directory).map(Some)
            }
            FileExists::Error => Ok(None),
        }
    }

    /// `createFilename()`: `directory/basename`, or `name_0.ext`, `name_1.ext`,
    /// ... when it exists. Control characters become `_`.
    pub fn create_filename(&self, basename: &str, directory: &str) -> Result<String> {
        let basename: String = basename
            .chars()
            .map(|c| if (c as u32) < 0x20 { '_' } else { c })
            .collect();
        let separator = if directory.ends_with('/') { "" } else { "/" };
        let mut destination = format!("{directory}{separator}{basename}");
        if self.exists(&destination) {
            let (name, ext) = match basename.rfind('.') {
                Some(pos) => basename.split_at(pos),
                None => (basename.as_str(), ""),
            };
            let mut counter = 0u64;
            loop {
                destination = format!("{directory}{separator}{name}_{counter}{ext}");
                counter += 1;
                if !self.exists(&destination) {
                    break;
                }
            }
        }
        Ok(destination)
    }

    fn prepare_destination(
        &self,
        source: &str,
        destination: &mut String,
        file_exists: FileExists,
    ) -> Result<()> {
        if !self.exists(source) {
            return Err(FileError::NotExists(match self.realpath(source) {
                Some(real) => format!(
                    "File '{source}' ('{}') could not be copied because it does not exist.",
                    real.display()
                ),
                None => format!("File '{source}' could not be copied because it does not exist."),
            }));
        }
        if self.prepare_directory(destination, PrepareDirectory::MODIFY_PERMISSIONS) {
            *destination = self
                .wrappers
                .normalize_uri(&format!("{destination}/{}", php::basename(source)));
        } else {
            let mut dirname = self.dirname(destination);
            if !self.prepare_directory(&mut dirname, PrepareDirectory::MODIFY_PERMISSIONS) {
                return Err(FileError::DirectoryNotReady(format!(
                    "The specified file '{source}' could not be copied because the destination directory '{dirname}' is not properly configured. This may be caused by a problem with file or directory permissions."
                )));
            }
        }
        let original_destination = destination.clone();
        match self.get_destination_filename(destination, file_exists)? {
            Some(d) => *destination = d,
            None => {
                return Err(FileError::Exists(format!(
                    "File '{source}' could not be copied because a file by that name already exists in the destination directory ('{original_destination}')."
                )));
            }
        }
        let real_source = self.realpath(source);
        let real_destination = self.realpath(destination);
        if source == destination || (real_source.is_some() && real_source == real_destination) {
            return Err(FileError::File(format!(
                "File '{source}' could not be copied because it would overwrite itself."
            )));
        }
        Ok(())
    }

    /// `copy()`: copies a file and returns the destination used.
    pub fn copy(&self, source: &str, destination: &str, file_exists: FileExists) -> Result<String> {
        let mut destination = destination.to_owned();
        self.prepare_destination(source, &mut destination, file_exists)?;
        let copied = match (self.local_path(source), self.local_path(&destination)) {
            (Some(s), Some(d)) => fs::copy(s, d).is_ok(),
            _ => false,
        };
        if !copied {
            return Err(FileError::Write(format!(
                "The specified file '{source}' could not be copied to '{destination}'."
            )));
        }
        self.chmod(&destination, None);
        Ok(destination)
    }

    /// `move()`: moves (renames, or copies and deletes) a file and returns
    /// the destination used.
    pub fn move_file(
        &self,
        source: &str,
        destination: &str,
        file_exists: FileExists,
    ) -> Result<String> {
        let mut destination = destination.to_owned();
        self.prepare_destination(source, &mut destination, file_exists)?;
        let (Some(real_source), Some(real_destination)) =
            (self.local_path(source), self.local_path(&destination))
        else {
            return Err(FileError::Write(format!(
                "The specified file '{source}' could not be moved to '{destination}'."
            )));
        };
        if fs::rename(&real_source, &real_destination).is_err() {
            if fs::copy(&real_source, &real_destination).is_err() {
                return Err(FileError::Write(format!(
                    "The specified file '{source}' could not be moved to '{destination}'."
                )));
            }
            if fs::remove_file(&real_source).is_err() {
                return Err(FileError::File(format!(
                    "The source file '{source}' could not be unlinked after copying to '{destination}'."
                )));
            }
        }
        self.chmod(&destination, None);
        Ok(destination)
    }

    /// `moveUploadedFile()`: Rupal receives uploads as temporary files, so
    /// this is a move without the destination checks.
    pub fn move_uploaded_file(&self, filename: &Path, uri: &str) -> bool {
        let Some(dest) = self.local_path(uri) else {
            return false;
        };
        fs::rename(filename, &dest).is_ok()
            || (fs::copy(filename, &dest).is_ok() && fs::remove_file(filename).is_ok())
    }

    /// `saveData()`: writes `data` to a temporary file and moves it to
    /// `destination`.
    pub fn save_data(
        &self,
        data: &[u8],
        destination: &str,
        file_exists: FileExists,
    ) -> Result<String> {
        let temp_name = self
            .tempnam("temporary://", "file")
            .ok_or_else(|| FileError::Write("Temporary file '' could not be created.".into()))?;
        let written = self
            .local_path(&temp_name)
            .and_then(|p| fs::File::create(p).ok())
            .is_some_and(|mut f| f.write_all(data).is_ok());
        if !written {
            return Err(FileError::Write(format!(
                "Temporary file '{temp_name}' could not be created."
            )));
        }
        self.move_file(&temp_name, destination, file_exists)
    }

    /// `delete()`: deletes a file or a symbolic link. A missing file is
    /// success; a directory is an error (use [`Self::delete_recursive`]).
    pub fn delete(&self, path: &str) -> Result<()> {
        let local = self.local_path(path);
        let meta = local.as_ref().and_then(|p| fs::symlink_metadata(p).ok());
        let is_link = StreamWrapperManager::get_scheme(path).is_none()
            && meta.as_ref().is_some_and(|m| m.file_type().is_symlink());
        if is_link {
            if !self.unlink(path) && self.exists(path) {
                return Err(FileError::File(format!(
                    "Failed to unlink symlink '{path}'."
                )));
            }
            return Ok(());
        }
        let target = local.as_ref().and_then(|p| fs::metadata(p).ok());
        match target {
            Some(m) if m.is_file() => {
                if !self.unlink(path) {
                    return Err(FileError::File(format!("Failed to unlink file '{path}'.")));
                }
                Ok(())
            }
            Some(m) if m.is_dir() => Err(FileError::NotRegularFile(format!(
                "Cannot delete '{path}' because it is a directory. Use deleteRecursive() instead."
            ))),
            None => Ok(()),
            Some(_) => Err(FileError::NotRegularFile(format!(
                "The file '{path}' is not of a recognized type so it was not deleted."
            ))),
        }
    }

    /// `deleteRecursive()`: deletes a file or a directory tree. Symbolic
    /// links are deleted, not followed. `callback` gets each path first.
    pub fn delete_recursive(&self, path: &str, callback: &mut dyn FnMut(&str)) -> Result<bool> {
        let mut path = path.to_owned();
        if self.wrappers.is_valid_uri(&path)
            && let Some(real) = self.wrappers.realpath(&path)
        {
            path = real.to_string_lossy().into_owned();
        }
        callback(&path);
        let local = self.local_path(&path);
        let link_meta = local.as_ref().and_then(|p| fs::symlink_metadata(p).ok());
        let is_link = link_meta
            .as_ref()
            .is_some_and(|m| m.file_type().is_symlink());
        if !self.exists(&path) && !is_link {
            return Ok(true);
        }
        if self.is_dir(&path) && !is_link {
            let mut entries: Vec<String> = local
                .as_ref()
                .and_then(|p| fs::read_dir(p).ok())
                .into_iter()
                .flatten()
                .filter_map(|e| e.ok())
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .collect();
            entries.sort();
            for entry in entries {
                self.delete_recursive(&format!("{path}/{entry}"), callback)?;
            }
            return Ok(self.rmdir(&path));
        }
        self.delete(&path).map(|()| true)
    }
}

fn random_name(len: usize) -> String {
    use rand::Rng;
    const CHARS: &[u8] = b"abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789";
    let mut rng = rand::thread_rng();
    (0..len)
        .map(|_| char::from(CHARS[rng.gen_range(0..CHARS.len())]))
        .collect()
}

/// `Unicode::validateUtf8()` check of `getDestinationFilename()` and
/// `createFilename()` for names that come as bytes (uploads): the PHP error
/// for a name that is not UTF-8.
pub fn check_filename_bytes(name: &[u8]) -> Result<&str> {
    std::str::from_utf8(name).map_err(|_| {
        FileError::File(format!(
            "Invalid filename '{}'",
            String::from_utf8_lossy(php::basename_bytes(name))
        ))
    })
}
