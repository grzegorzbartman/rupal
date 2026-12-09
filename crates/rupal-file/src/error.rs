//! File errors (`Drupal\Core\File\Exception\*`). The messages are the PHP
//! messages.

/// An error of the file system (one variant for each PHP exception class).
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum FileError {
    /// `FileException`.
    #[error("{0}")]
    File(String),
    /// `FileNotExistsException`.
    #[error("{0}")]
    NotExists(String),
    /// `FileExistsException`.
    #[error("{0}")]
    Exists(String),
    /// `FileWriteException`.
    #[error("{0}")]
    Write(String),
    /// `DirectoryNotReadyException`.
    #[error("{0}")]
    DirectoryNotReady(String),
    /// `NotRegularFileException`.
    #[error("{0}")]
    NotRegularFile(String),
    /// `NotRegularDirectoryException`.
    #[error("{0}")]
    NotRegularDirectory(String),
    /// `InvalidStreamWrapperException`.
    #[error("{0}")]
    InvalidStreamWrapper(String),
}

impl FileError {
    /// The PHP exception class name (without namespace).
    pub fn php_class(&self) -> &'static str {
        match self {
            Self::File(_) => "FileException",
            Self::NotExists(_) => "FileNotExistsException",
            Self::Exists(_) => "FileExistsException",
            Self::Write(_) => "FileWriteException",
            Self::DirectoryNotReady(_) => "DirectoryNotReadyException",
            Self::NotRegularFile(_) => "NotRegularFileException",
            Self::NotRegularDirectory(_) => "NotRegularDirectoryException",
            Self::InvalidStreamWrapper(_) => "InvalidStreamWrapperException",
        }
    }
}

/// A result of the file system.
pub type Result<T, E = FileError> = std::result::Result<T, E>;
