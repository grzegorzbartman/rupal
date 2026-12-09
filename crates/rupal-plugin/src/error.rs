//! Errors of the plugin registry and managers.

use rupal_service::ServiceError;

/// An error when the registry is built (a module install fails with it).
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PluginRegistryError {
    /// Two plugin types use the same ID.
    #[error("two plugin types declare the ID {0:?}")]
    DuplicatePluginType(&'static str),
    /// Two enabled plugins of one type use the same plugin ID.
    #[error("plugin type {plugin_type:?}: plugin ID {id:?} is registered by {providers:?}")]
    DuplicatePluginId {
        /// The plugin type ID.
        plugin_type: &'static str,
        /// The plugin ID.
        id: &'static str,
        /// The identifiers of the registrations.
        providers: Vec<&'static str>,
    },
    /// A plugin type has more plugins than a `u32` index can hold.
    #[error("plugin type {0:?} has too many plugins")]
    TooManyPlugins(&'static str),
}

/// An error of a plugin manager.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PluginError {
    /// No enabled module provides the plugin (Drupal `PluginNotFoundException`).
    #[error("the {plugin_type:?} plugin {id:?} does not exist")]
    NotFound {
        /// The plugin type ID.
        plugin_type: &'static str,
        /// The plugin ID.
        id: String,
    },
    /// The configuration is not valid for the plugin.
    #[error("plugin {plugin_id:?}: {message}")]
    Configuration {
        /// The plugin ID.
        plugin_id: String,
        /// What is wrong.
        message: String,
    },
    /// A deriver failed.
    #[error("deriver of plugin {base_id:?}: {message}")]
    Deriver {
        /// The base plugin ID.
        base_id: &'static str,
        /// What failed.
        message: String,
    },
    /// A service that the plugin needs is missing.
    #[error(transparent)]
    Service(#[from] ServiceError),
}
