//! Recipes, config actions and default content (guide `docs/guides/recipes.md`): ports of
//! `Drupal\Core\Recipe` (`Recipe::createFromDirectory()`, the configurators,
//! `RecipeRunner`), `Drupal\Core\Config\Action` (`ConfigActionManager` and the
//! core action plugins) and `Drupal\Core\DefaultContent` (`Finder`,
//! `Importer`) of Drupal 12.0.0-rc1.
//!
//! - [`recipe`]: `recipe.yml` parsing and validation with PHP's messages,
//!   the recipe, install and config configurators.
//! - [`action`]: `ConfigActionManager::applyAction()` with the core plugins
//!   (`simpleConfigUpdate`, `entity_create`, `entity_method` derivatives,
//!   `setProperties`, `permissions_per_bundle`, `placeBlock`, ...).
//! - [`runner`]: `RecipeRunner::toBatchOperations()` and its steps on a
//!   site database, with the config checkpoint of `drush recipe`.
//! - [`content`]: the default content `Finder` and `Importer`.
//!
//! What is not ported answers an error with PHP's message where PHP has one,
//! otherwise [`RecipeError::NotPorted`] names the missing part.

pub mod action;
pub mod checkpoint;
pub mod content;
pub mod entity;
pub mod permissions;
pub mod plugins;
pub mod presave;
pub mod recipe;
pub mod runner;
pub mod storage;
pub mod validate;

use rupal_installer::InstallError;

/// An error of a recipe run. The display text is PHP's exception message.
#[derive(Debug, thiserror::Error)]
pub enum RecipeError {
    /// `RecipeFileException`: a missing or invalid `recipe.yml`.
    #[error("{0}")]
    File(String),
    /// `UnknownRecipeException`.
    #[error("{0}")]
    UnknownRecipe(String),
    /// `RecipeMissingExtensionsException`.
    #[error("{0}")]
    MissingExtensions(String),
    /// `RecipePreExistingConfigException`.
    #[error("{0}")]
    PreExistingConfig(String),
    /// `ConfigActionException`, `EntityMethodException`,
    /// `PluginNotFoundException` of a config action.
    #[error("{0}")]
    Action(String),
    /// `InvalidConfigException`: config of a `FullyValidatable` schema
    /// with violations after an action or the recipe's config install.
    #[error("{0}")]
    InvalidConfig(String),
    /// `ImportException`, `InvalidEntityException` of the content import.
    #[error("{0}")]
    Content(String),
    /// A module or theme install that PHP or this binary refuses.
    #[error("{0}")]
    Install(#[from] InstallError),
    /// A config error.
    #[error("config: {0}")]
    Config(#[from] rupal_config::ConfigError),
    /// A database error.
    #[error("database: {0}")]
    Database(#[from] rupal_database::Error),
    /// A part of the recipe system that Rupal does not have yet.
    #[error("{0} is not ported to Rupal yet")]
    NotPorted(String),
    /// Invalid data or an I/O error.
    #[error("{0}")]
    Data(String),
}

impl From<rupal_entity::sql::SqlStorageError> for RecipeError {
    fn from(e: rupal_entity::sql::SqlStorageError) -> Self {
        Self::Data(format!("entity storage: {e}"))
    }
}

/// A `Result` with [`RecipeError`].
pub type Result<T> = std::result::Result<T, RecipeError>;
