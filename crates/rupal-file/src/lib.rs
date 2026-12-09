//! Rupal file system (`Drupal\Core\File`,
//! `Drupal\Core\StreamWrapper`, the upload name rules of the `file` and
//! `system` modules).
//!
//! - [`StreamWrapperManager`]: URI schemes `public://`, `private://`,
//!   `temporary://`, `assets://` → local directory and external URL.
//! - [`FileSystem`]: `file_system` (copy, move, delete, `saveData`,
//!   `prepareDirectory`, `getDestinationFilename`, `createFilename`, ...).
//! - [`FileUrlGenerator`]: `file_url_generator` string URLs.
//! - [`upload`]: filename sanitization (`FileUploadSanitizeNameEvent`
//!   listeners), validation constraints, `ByteSizeMarkup`.
//!
//! Checked against golden fixtures from PHP Drupal 12.0.0-rc1
//! (`tests/fixtures/file.json`). See `docs/guides/files-tempstore.md`.

pub mod error;
pub mod file_system;
pub mod htaccess;
pub mod image_info;
pub mod mime_type_map;
mod php;
pub mod services;
pub mod stream_wrapper;
pub mod upload;
pub mod uploaded;
pub mod url;

pub use error::FileError;
pub use file_system::{FileExists, FileSystem, PrepareDirectory};
pub use services::{FileSystemService, StreamWrapperManagerService};
pub use stream_wrapper::{
    StreamWrapper, StreamWrapperKind, StreamWrapperManager, StreamWrapperType, UrlContext,
};
pub use url::FileUrlGenerator;
