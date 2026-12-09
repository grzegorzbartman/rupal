//! The site a migration runs on: the database, the Drupal root, the
//! installed modules and their folders, the request time, and the drush
//! listener of the running command.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use rupal_database::Connection;
use rupal_kernel::TimeInterface;
use rupal_php_compat::{PhpArray, Value};

use crate::error::{MigrateError, Result};

/// The key/value collections of migrate, in PHP's serialized format (the
/// PHP site reads them: `drush migrate:status`).
pub mod kv {
    /// `MigrationInterface::setStatus()`.
    pub const STATUS: &str = "migrate_status";
    /// drush's last import time (milliseconds, a PHP float).
    pub const LAST_IMPORTED: &str = "migrate_last_imported";
    /// `SourcePluginBase::saveHighWater()`.
    pub const HIGH_WATER: &str = "migrate:high_water";
    /// `MigrationInterface::interruptMigration()`.
    pub const INTERRUPTION: &str = "migrate_interruption_result";
}

/// The drush counters and options of the running `migrate:import` or
/// `migrate:rollback` (`Drush\Drupal\Migrate\MigrateExecutable`'s event
/// listeners).
#[derive(Debug, Clone, Default)]
pub struct Listener {
    /// The map table of the migration the command runs.
    pub map_table: String,
    /// Saves by `source_row_status` (imported, needs update, ignored,
    /// failed).
    pub saves: [i64; 4],
    /// `MAP_DELETE` events.
    pub deletes: i64,
    /// `onPreRowSave()`: the row had a destination ID.
    pub pre_existing: bool,
    /// `--idlist`: the source ID values to process.
    pub idlist: Vec<Vec<String>>,
    /// `--limit`.
    pub limit: Option<i64>,
    /// Rows seen by `onPrepareRow()`.
    pub counter: i64,
    /// The migration to interrupt when the limit is reached.
    pub migration: String,
}

/// A site that runs migrations.
pub struct MigrateSite<'c> {
    /// The database.
    pub conn: &'c Connection,
    /// The site root: the folder of the settings' relative file paths and of
    /// the site's own modules (`modules/`, `profiles/`); relative paths of
    /// plugins are relative to the process' working directory, like PHP's.
    pub root: PathBuf,
    /// `public://`.
    pub public_files: Option<PathBuf>,
    /// `private://`.
    pub private_files: Option<PathBuf>,
    /// `temporary://`.
    pub temp_files: Option<PathBuf>,
    /// `datetime.time` (the request time of entity saves).
    pub time: Arc<dyn TimeInterface>,
    /// The installed modules, in `core.extension` order.
    pub modules: Vec<String>,
    /// The folders of the installed modules.
    pub module_dirs: Vec<(String, PathBuf)>,
    /// `system.site:default_langcode`.
    pub default_langcode: String,
    /// `system.date:timezone.default` (PHP's `date_default_timezone_get()`
    /// under Drupal).
    pub default_timezone: String,
    /// The running drush command's listener.
    pub listener: Mutex<Option<Listener>>,
    /// The `file_system` service (`file_copy`, file rollbacks).
    pub fs: Option<rupal_file::FileSystem>,
    /// The keys of `$databases` in `settings.php` (`SqlBase::getDatabase()`).
    pub database_keys: Vec<String>,
    /// The hooks of the compiled-in modules that are installed
    /// (`hook_migration_plugins_alter()`, `hook_migrate_prepare_row()`).
    pub hooks: rupal_hook::HookRegistry,
}

impl std::fmt::Debug for MigrateSite<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MigrateSite")
            .field("root", &self.root)
            .field("modules", &self.modules)
            .finish_non_exhaustive()
    }
}

/// The name of a module folder with migrations (`<name>/migrations/`).
fn migrations_folder_name(dir: &Path) -> Option<String> {
    let name = dir.file_name()?.to_string_lossy().into_owned();
    dir.join("migrations").is_dir().then_some(name)
}

fn scan_modules(dir: &Path, depth: usize, out: &mut Vec<(String, PathBuf)>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut dirs: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .collect();
    dirs.sort();
    for d in dirs {
        let hidden = d
            .file_name()
            .is_some_and(|n| n.to_string_lossy().starts_with('.'));
        if hidden
            || d.file_name()
                .is_some_and(|n| n == "tests" || n == "node_modules")
        {
            continue;
        }
        if let Some(name) = migrations_folder_name(&d) {
            out.push((name, d.clone()));
        }
        if depth > 0 {
            scan_modules(&d, depth - 1, out);
        }
    }
}

/// The folders with migrations of the site's own extensions below `root`:
/// `profiles`, `modules` (the first one found wins, like the extension
/// discovery's precedence of later folders is not needed for the installed
/// modules of one site). Core modules have no migrations in Drupal 12, and
/// Rupal reads no Drupal file.
pub fn extension_dirs(root: &Path) -> Vec<(String, PathBuf)> {
    let mut out = Vec::new();
    for (dir, depth) in [("profiles", 3), ("modules", 4)] {
        scan_modules(&root.join(dir), depth, &mut out);
    }
    out
}

impl<'c> MigrateSite<'c> {
    /// The site on `conn` with the site root `root`.
    ///
    /// # Errors
    ///
    /// A database error reading `core.extension`, `system.site`,
    /// `system.date`.
    pub async fn new(
        conn: &'c Connection,
        root: &Path,
        time: Arc<dyn TimeInterface>,
    ) -> Result<Self> {
        let storage = rupal_config::DatabaseStorage::without_caches(conn);
        let read = |name: &'static str| {
            let storage = &storage;
            async move {
                match storage.read("", name).await {
                    Ok(Some(Value::Array(a))) => Ok(a),
                    Ok(_) => Ok(PhpArray::new()),
                    Err(e) => Err(MigrateError::from(e)),
                }
            }
        };
        let ext = read("core.extension").await?;
        let mut modules: Vec<String> = match ext.get("module") {
            Some(Value::Array(m)) => m.iter().map(|(k, _)| crate::php::key_text(k)).collect(),
            _ => Vec::new(),
        };
        if let Some(Value::String(p)) = ext.get("profile") {
            let p = String::from_utf8_lossy(p).into_owned();
            if !modules.contains(&p) {
                modules.push(p);
            }
        }
        let site = read("system.site").await?;
        let default_langcode = site
            .get("default_langcode")
            .and_then(Value::as_str)
            .unwrap_or("en")
            .to_owned();
        let date = read("system.date").await?;
        let default_timezone = date
            .get("timezone")
            .and_then(Value::as_array)
            .and_then(|t| t.get("default"))
            .and_then(Value::as_str)
            .filter(|t| !t.is_empty())
            .unwrap_or("UTC")
            .to_owned();
        let all = extension_dirs(root);
        let module_dirs = modules
            .iter()
            .filter_map(|m| all.iter().find(|(n, _)| n == m).cloned())
            .collect();
        Ok(Self {
            conn,
            root: root.to_path_buf(),
            public_files: None,
            private_files: None,
            temp_files: None,
            time,
            modules,
            module_dirs,
            default_langcode,
            default_timezone,
            listener: Mutex::new(None),
            fs: None,
            database_keys: Vec::new(),
            hooks: rupal_hook::HookRegistry::default(),
        })
    }

    /// The hooks of the site's kernel snapshot.
    #[must_use]
    pub fn with_hooks(mut self, hooks: rupal_hook::HookRegistry) -> Self {
        self.hooks = hooks;
        self
    }

    /// The file system and the database keys of `settings`.
    #[must_use]
    pub fn with_settings(mut self, settings: &rupal_kernel::Settings) -> Self {
        let wrappers = Arc::new(rupal_file::StreamWrapperManager::from_settings(
            settings,
            self.root.clone(),
        ));
        self.fs = Some(rupal_file::FileSystem::new(wrappers, settings));
        self.public_files = Some(self.root.join(settings.public_files()));
        self.private_files = settings
            .file_private_path
            .as_ref()
            .map(|p| self.root.join(p));
        self.temp_files = settings.file_temp_path.as_ref().map(|p| self.root.join(p));
        self.database_keys = settings.databases.keys().cloned().collect();
        self
    }

    /// `moduleExists()`.
    pub fn module_exists(&self, module: &str) -> bool {
        self.modules.iter().any(|m| m == module)
    }

    /// The key/value writer (PHP format).
    pub fn kv(&self) -> rupal_installer::keyvalue::KeyValueWriter<'c> {
        rupal_installer::keyvalue::KeyValueWriter::new(self.conn)
    }

    /// `\Drupal::keyValue($collection)->get($name)`.
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn kv_get(&self, collection: &str, name: &str) -> Result<Option<Value>> {
        Ok(self.kv().get(collection, name).await?)
    }

    /// `\Drupal::keyValue($collection)->set($name, $value)`.
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn kv_set(&self, collection: &str, name: &str, value: &Value) -> Result<()> {
        Ok(self.kv().set(collection, name, value).await?)
    }

    /// `\Drupal::keyValue($collection)->delete($name)`.
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn kv_delete(&self, collection: &str, name: &str) -> Result<()> {
        Ok(self.kv().delete(collection, name).await?)
    }

    /// Runs `f` on the listener, if a drush command runs.
    pub fn with_listener<T>(&self, f: impl FnOnce(&mut Listener) -> T) -> Option<T> {
        let mut guard = self.listener.lock().ok()?;
        guard.as_mut().map(f)
    }

    /// The local path of a stream wrapper URI or a plain path.
    pub fn realpath(&self, uri: &str) -> Option<PathBuf> {
        let (scheme, target) = match uri.split_once("://") {
            Some((s, t)) => (Some(s), t),
            None => (None, uri),
        };
        let base = match scheme {
            None => return Some(PathBuf::from(uri)),
            Some("public") => self.public_files.clone()?,
            Some("private") => self.private_files.clone()?,
            Some("temporary") => self.temp_files.clone().unwrap_or_else(std::env::temp_dir),
            Some(_) => return None,
        };
        Some(if target.is_empty() {
            base
        } else {
            base.join(target)
        })
    }
}
