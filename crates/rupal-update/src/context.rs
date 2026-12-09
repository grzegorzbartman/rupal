//! What an update body gets: the database, config, state, settings, the
//! enabled modules and the batch sandbox (`&$sandbox`).

use std::sync::Arc;

use rupal_config::ConfigFactory;
use rupal_database::Connection;
use rupal_kernel::Settings;
use rupal_keyvalue::State;
use rupal_php_compat::PhpArray;

use crate::bookkeeping::{PhpKeyValue, SchemaStore};
use crate::registry::Registry;

/// `&$sandbox` of an update function.
#[derive(Debug, Clone, Default)]
pub struct Sandbox {
    /// The sandbox array (kept between the passes of one update).
    pub data: PhpArray,
    /// `$sandbox['#finished']`: `None` (not set) or a value below 1 asks the
    /// batch to call the update again (`update_invoke_post_update()`,
    /// `DatabaseUpdate::doOne()`).
    pub finished: Option<f64>,
}

/// The services an update body uses (`\Drupal::...` in PHP).
#[allow(missing_debug_implementations)]
pub struct UpdateContext<'c> {
    /// The database.
    pub conn: &'c Arc<Connection>,
    /// `config.factory` (with the config schema of the enabled extensions).
    pub config: &'c ConfigFactory<'c>,
    /// `state` (Rupal format).
    pub state: &'c State,
    /// `state` in PHP format, for keys that PHP reads at boot.
    pub php_state: PhpKeyValue<'c>,
    /// `update.update_hook_registry` (installed versions, equivalent updates).
    pub schema: SchemaStore<'c>,
    /// `settings`.
    pub settings: &'c Settings,
    /// The enabled modules (`core.extension`), in module list order.
    pub modules: &'c [String],
    /// The update registry.
    pub registry: &'c Registry,
    /// `$sandbox`.
    pub sandbox: Sandbox,
    /// The update that runs: `(module, N)` for `hook_update_N()`, else `None`.
    pub current_update: Option<(String, i64)>,
}

impl UpdateContext<'_> {
    /// `\Drupal::moduleHandler()->moduleExists($module)`.
    #[must_use]
    pub fn module_exists(&self, module: &str) -> bool {
        self.modules.iter().any(|m| m == module)
    }

    /// `$settings['entity_update_batch_size']` (default 50; Rupal's settings
    /// have no such key yet).
    #[must_use]
    pub fn entity_update_batch_size(&self) -> usize {
        50
    }
}
