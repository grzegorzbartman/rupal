//! The exceptions of the migrate module as one error type.

/// `MigrationInterface::MESSAGE_ERROR`.
pub const MESSAGE_ERROR: i64 = 1;
/// `MigrationInterface::MESSAGE_WARNING`.
pub const MESSAGE_WARNING: i64 = 2;
/// `MigrationInterface::MESSAGE_NOTICE`.
pub const MESSAGE_NOTICE: i64 = 3;
/// `MigrationInterface::MESSAGE_INFORMATIONAL`.
pub const MESSAGE_INFORMATIONAL: i64 = 4;

/// `MigrateIdMapInterface::STATUS_IMPORTED`.
pub const STATUS_IMPORTED: i64 = 0;
/// `MigrateIdMapInterface::STATUS_NEEDS_UPDATE`.
pub const STATUS_NEEDS_UPDATE: i64 = 1;
/// `MigrateIdMapInterface::STATUS_IGNORED`.
pub const STATUS_IGNORED: i64 = 2;
/// `MigrateIdMapInterface::STATUS_FAILED`.
pub const STATUS_FAILED: i64 = 3;

/// `MigrateIdMapInterface::ROLLBACK_DELETE`.
pub const ROLLBACK_DELETE: i64 = 0;
/// `MigrateIdMapInterface::ROLLBACK_PRESERVE`.
pub const ROLLBACK_PRESERVE: i64 = 1;

/// The exceptions that migrate code throws and catches.
#[derive(Debug, Clone, thiserror::Error)]
pub enum MigrateError {
    /// `MigrateException($message, 0, NULL, $level, $status)`.
    #[error("{message}")]
    Migrate {
        /// The message.
        message: String,
        /// The message level (`MESSAGE_*`).
        level: i64,
        /// The map status (`STATUS_*`).
        status: i64,
    },
    /// `MigrateSkipRowException($message, $save_to_map)`.
    #[error("{message}")]
    SkipRow {
        /// The message ('' for none).
        message: String,
        /// Whether the row is saved to the map as ignored.
        save_to_map: bool,
    },
    /// `RequirementsException`.
    #[error("{0}")]
    Requirements(String),
    /// `PluginNotFoundException` (an unknown migration or plugin).
    #[error("{0}")]
    PluginNotFound(String),
    /// A plugin or a part of one that Rupal does not have: the message names it.
    #[error("{0}")]
    NotPorted(String),
    /// Any other exception (`\Exception`, `\LogicException`, a database
    /// error): `MigrateExecutable::handleException()` saves its message.
    #[error("{0}")]
    Other(String),
}

impl MigrateError {
    /// `new MigrateException($message)`: level error, status failed.
    pub fn migrate(message: impl Into<String>) -> Self {
        Self::Migrate {
            message: message.into(),
            level: MESSAGE_ERROR,
            status: STATUS_FAILED,
        }
    }

    /// `new MigrateSkipRowException($message)`.
    pub fn skip(message: impl Into<String>) -> Self {
        Self::SkipRow {
            message: message.into(),
            save_to_map: true,
        }
    }

    /// A plugin that Rupal does not have.
    pub fn not_ported(what: impl Into<String>) -> Self {
        Self::NotPorted(format!("{} is not ported to Rupal.", what.into()))
    }
}

impl From<rupal_database::Error> for MigrateError {
    fn from(e: rupal_database::Error) -> Self {
        Self::Other(e.to_string())
    }
}

impl From<rupal_entity::sql::SqlStorageError> for MigrateError {
    fn from(e: rupal_entity::sql::SqlStorageError) -> Self {
        Self::Other(e.to_string())
    }
}

impl From<rupal_config::ConfigError> for MigrateError {
    fn from(e: rupal_config::ConfigError) -> Self {
        Self::Other(e.to_string())
    }
}

impl From<rupal_installer::InstallError> for MigrateError {
    fn from(e: rupal_installer::InstallError) -> Self {
        Self::Other(e.to_string())
    }
}

impl From<rupal_recipe::RecipeError> for MigrateError {
    fn from(e: rupal_recipe::RecipeError) -> Self {
        Self::Other(e.to_string())
    }
}

/// The result type of the crate.
pub type Result<T, E = MigrateError> = std::result::Result<T, E>;
