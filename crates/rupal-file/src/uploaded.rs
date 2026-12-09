//! Uploaded files of a request (`$_FILES` as Symfony's `FileBag` shows it).
//!
//! rupal-http parses `multipart/form-data` bodies and writes each file to a
//! temporary file (PHP: `upload_tmp_dir`); the request carries an
//! [`UploadedFiles`] tree whose names follow PHP's variable rules
//! (`files[user_picture_0]` is the key path `files` → `user_picture_0`).
//! The temporary files are deleted when the request ends, unless a handler
//! moved them (PHP `move_uploaded_file()`).

use rupal_php_compat::{ArrayKey, PhpArray, Value};
use std::path::PathBuf;

/// PHP's `UPLOAD_ERR_*` codes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UploadError {
    /// `UPLOAD_ERR_OK` (0).
    Ok,
    /// `UPLOAD_ERR_INI_SIZE` (1): larger than `upload_max_filesize`.
    IniSize,
    /// `UPLOAD_ERR_FORM_SIZE` (2): larger than the form's `MAX_FILE_SIZE`.
    FormSize,
    /// `UPLOAD_ERR_PARTIAL` (3).
    Partial,
    /// `UPLOAD_ERR_NO_FILE` (4): the file input was empty.
    NoFile,
    /// `UPLOAD_ERR_NO_TMP_DIR` (6).
    NoTmpDir,
    /// `UPLOAD_ERR_CANT_WRITE` (7).
    CantWrite,
}

impl UploadError {
    /// The PHP code.
    pub fn code(self) -> i64 {
        match self {
            Self::Ok => 0,
            Self::IniSize => 1,
            Self::FormSize => 2,
            Self::Partial => 3,
            Self::NoFile => 4,
            Self::NoTmpDir => 6,
            Self::CantWrite => 7,
        }
    }
}

/// One uploaded file (`Symfony\Component\HttpFoundation\File\UploadedFile`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UploadedFile {
    /// `getClientOriginalName()`: the browser's file name (PHP keeps the
    /// part after the last `/` or `\`).
    pub original_name: String,
    /// `getClientMimeType()`: the part's `Content-Type`.
    pub client_mime_type: String,
    /// The temporary file; `None` when `error` is not [`UploadError::Ok`].
    pub tmp_path: Option<PathBuf>,
    /// `getSize()`: the size in bytes (0 on error).
    pub size: u64,
    /// `getError()`.
    pub error: UploadError,
}

impl UploadedFile {
    /// `isValid()`: uploaded without error.
    pub fn is_valid(&self) -> bool {
        self.error == UploadError::Ok && self.tmp_path.is_some()
    }

    /// `getErrorMessage()` of Symfony for the error code (the `%s` is the
    /// original name, `%d` the limit in KiB for `IniSize`).
    pub fn error_message(&self, upload_max_filesize: u64) -> String {
        let name = &self.original_name;
        match self.error {
            UploadError::Ok => {
                format!("The file \"{name}\" was not uploaded due to an unknown error.")
            }
            UploadError::IniSize => format!(
                "The file \"{name}\" exceeds your upload_max_filesize ini directive (limit is {} KiB).",
                upload_max_filesize / 1024
            ),
            UploadError::FormSize => {
                format!("The file \"{name}\" exceeds the upload limit defined in your form.")
            }
            UploadError::Partial => format!("The file \"{name}\" was only partially uploaded."),
            UploadError::NoFile => "No file was uploaded.".to_owned(),
            UploadError::NoTmpDir => {
                "File could not be uploaded: missing temporary directory.".to_owned()
            }
            UploadError::CantWrite => format!("The file \"{name}\" could not be written on disk."),
        }
    }
}

/// The uploaded files of a request: a tree of names (PHP variable rules) whose
/// leaves are indexes into the file list.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct UploadedFiles {
    tree: PhpArray,
    files: Vec<UploadedFile>,
}

impl UploadedFiles {
    /// No files.
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds a file under a form field name (`files[user_picture_0]`), like
    /// `php_register_variable_ex()`.
    pub fn add(&mut self, field_name: &[u8], file: UploadedFile) {
        let index = i64::try_from(self.files.len()).unwrap_or(i64::MAX);
        self.files.push(file);
        rupal_component::php::register_variable(&mut self.tree, field_name, Value::Int(index));
    }

    /// The file at a key path (`["files", "user_picture_0"]`). Symfony's
    /// `FileBag` gives `NULL` for an empty file input: so does this method.
    pub fn get(&self, path: &[&str]) -> Option<&UploadedFile> {
        let mut node = &self.tree;
        let (last, parents) = path.split_last()?;
        for key in parents {
            node = node.get(ArrayKey::php(key.as_bytes()))?.as_array()?;
        }
        match node.get(ArrayKey::php(last.as_bytes()))? {
            Value::Int(i) => self
                .files
                .get(usize::try_from(*i).ok()?)
                .filter(|f| f.error != UploadError::NoFile),
            _ => None,
        }
    }

    /// Every file, in the order of the body.
    pub fn all(&self) -> &[UploadedFile] {
        &self.files
    }

    /// No files at all.
    pub fn is_empty(&self) -> bool {
        self.files.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(name: &str, error: UploadError) -> UploadedFile {
        UploadedFile {
            original_name: name.into(),
            client_mime_type: "image/png".into(),
            tmp_path: (error == UploadError::Ok).then(|| PathBuf::from("/tmp/php1")),
            size: 3,
            error,
        }
    }

    #[test]
    fn names_follow_php_variable_rules() {
        let mut f = UploadedFiles::new();
        f.add(b"files[user_picture_0]", file("a.png", UploadError::Ok));
        f.add(b"files[field_image_0]", file("", UploadError::NoFile));
        f.add(b"my.file", file("b.png", UploadError::Ok));
        assert_eq!(
            f.get(&["files", "user_picture_0"])
                .map(|x| x.original_name.as_str()),
            Some("a.png")
        );
        // An empty input is NULL (FileBag), but it is in the list.
        assert!(f.get(&["files", "field_image_0"]).is_none());
        assert_eq!(f.all().len(), 3);
        // `.` becomes `_` before the first bracket.
        assert!(f.get(&["my_file"]).is_some());
        assert!(f.get(&["files"]).is_none());
    }
}
