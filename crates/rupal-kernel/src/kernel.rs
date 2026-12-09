//! The kernel: holds the current registry snapshot and changes it when a
//! module is installed or uninstalled.

use crate::extension::CoreExtension;
use crate::services::SettingsService;
use crate::settings::Settings;
use arc_swap::ArcSwap;
use rupal_hook::{HookRegistry, HookRegistryError, ModuleName, find_module};
use rupal_plugin::{PluginManager, PluginRegistry, PluginRegistryError, PluginType};
use rupal_service::{ServiceContainer, ServiceRegistryError};
use std::sync::{Arc, Mutex};

/// An error of the kernel.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum KernelError {
    /// The module is not compiled into this binary.
    #[error(
        "module {0:?} is not compiled into this binary: add its crate as a dependency of the binary, name the crate once in the code (`rupal_kernel::link_modules!(crate_name)`), and build again"
    )]
    NotCompiledIn(String),
    /// The module needs a module that is not compiled into this binary.
    #[error(
        "module {module:?} needs module {dependency:?}, which is not compiled into this binary"
    )]
    MissingDependency {
        /// The module to install.
        module: String,
        /// The missing dependency.
        dependency: String,
    },
    /// Enabled modules depend on the module to uninstall.
    #[error("cannot uninstall {module:?}: required by {dependents:?}")]
    RequiredBy {
        /// The module to uninstall.
        module: String,
        /// The enabled modules that need it.
        dependents: Vec<String>,
    },
    /// The module is not installed.
    #[error("module {0:?} is not installed")]
    NotInstalled(String),
    /// The hook registry could not be built.
    #[error(transparent)]
    Hooks(#[from] HookRegistryError),
    /// The service registry could not be built.
    #[error(transparent)]
    Services(#[from] ServiceRegistryError),
    /// The plugin registry could not be built.
    #[error(transparent)]
    Plugins(#[from] PluginRegistryError),
}

/// All registries for one set of enabled modules. Immutable.
///
/// A request takes one snapshot at its start ([`Kernel::snapshot`]) and uses
/// it to the end. An install or uninstall makes a new snapshot; requests that
/// hold the old one are not affected.
#[derive(Debug)]
pub struct RegistrySnapshot {
    generation: u64,
    module_list: Vec<ModuleName>,
    hooks: HookRegistry,
    services: ServiceContainer,
    plugins: PluginRegistry,
}

impl RegistrySnapshot {
    /// Builds the snapshot for the enabled modules of `extension`.
    ///
    /// # Errors
    ///
    /// Returns an error if an enabled module is not compiled in, or if the
    /// hook, service or plugin registry cannot be built.
    pub fn build(extension: &CoreExtension, generation: u64) -> Result<Self, KernelError> {
        Self::build_with(extension, generation, &Arc::new(Settings::default()))
    }

    /// Builds the snapshot and sets the synthetic `settings` service.
    ///
    /// # Errors
    ///
    /// See [`RegistrySnapshot::build`].
    pub fn build_with(
        extension: &CoreExtension,
        generation: u64,
        settings: &Arc<Settings>,
    ) -> Result<Self, KernelError> {
        let module_list = resolve_modules(extension)?;
        let hooks = HookRegistry::build(&module_list)?;
        let services = ServiceContainer::build(&module_list)?;
        // A fresh container: the cell is empty, so this cannot fail.
        let _ = services.set_synthetic::<SettingsService>(Arc::clone(settings));
        let plugins = PluginRegistry::build(&module_list)?;
        Ok(Self {
            generation,
            module_list,
            hooks,
            services,
            plugins,
        })
    }

    /// The service container of this snapshot (Drupal `\Drupal::getContainer()`).
    /// Services are made on first use and live as long as the snapshot.
    #[must_use]
    pub fn services(&self) -> &ServiceContainer {
        &self.services
    }

    /// The plugin registry of this snapshot.
    #[must_use]
    pub fn plugin_registry(&self) -> &PluginRegistry {
        &self.plugins
    }

    /// The manager of plugin type `P` (Drupal `plugin.manager.*`).
    #[must_use]
    pub fn plugins<P: PluginType>(&self) -> PluginManager<'_, P> {
        PluginManager::new(&self.plugins, &self.hooks, &self.services)
    }

    /// A number that increases with each rebuild.
    #[must_use]
    pub fn generation(&self) -> u64 {
        self.generation
    }

    /// The enabled modules, in weight order (Drupal `ModuleHandler::getModuleList()`).
    #[must_use]
    pub fn module_list(&self) -> &[ModuleName] {
        &self.module_list
    }

    /// True if the module is enabled (Drupal `ModuleHandler::moduleExists()`).
    #[must_use]
    pub fn module_exists(&self, name: &str) -> bool {
        self.module_list.iter().any(|m| m.as_str() == name)
    }

    /// The hook registry (Drupal `ModuleHandler` invoke methods).
    #[must_use]
    pub fn hooks(&self) -> &HookRegistry {
        &self.hooks
    }
}

fn resolve_modules(extension: &CoreExtension) -> Result<Vec<ModuleName>, KernelError> {
    extension
        .modules()
        .iter()
        .map(|(name, _)| {
            find_module(name)
                .map(|info| info.name)
                .ok_or_else(|| KernelError::NotCompiledIn(name.clone()))
        })
        .collect()
}

/// The kernel. Share it between request tasks with `Arc<Kernel>`.
#[derive(Debug)]
pub struct Kernel {
    /// The source of truth for the enabled modules. The lock serializes
    /// install and uninstall. Readers never take it.
    extension: Mutex<CoreExtension>,
    snapshot: ArcSwap<RegistrySnapshot>,
    settings: Arc<Settings>,
}

impl Kernel {
    /// Boots the kernel with the enabled modules of `extension`.
    ///
    /// # Errors
    ///
    /// Returns an error if an enabled module is not compiled into the binary.
    pub fn boot(extension: CoreExtension) -> Result<Self, KernelError> {
        Self::boot_with_settings(extension, Arc::new(Settings::default()))
    }

    /// Boots the kernel with site settings. Each snapshot has them as the
    /// synthetic `settings` service ([`SettingsService`]).
    ///
    /// # Errors
    ///
    /// Returns an error if an enabled module is not compiled into the binary.
    pub fn boot_with_settings(
        extension: CoreExtension,
        settings: Arc<Settings>,
    ) -> Result<Self, KernelError> {
        let snapshot = RegistrySnapshot::build_with(&extension, 0, &settings)?;
        Ok(Self {
            extension: Mutex::new(extension),
            snapshot: ArcSwap::from_pointee(snapshot),
            settings,
        })
    }

    /// The site settings.
    #[must_use]
    pub fn settings(&self) -> &Arc<Settings> {
        &self.settings
    }

    /// The current snapshot. Take it once at the start of a request.
    #[must_use]
    pub fn snapshot(&self) -> Arc<RegistrySnapshot> {
        self.snapshot.load_full()
    }

    /// A copy of the current `core.extension` data (to save it to config storage).
    #[must_use]
    pub fn core_extension(&self) -> CoreExtension {
        self.lock().clone()
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, CoreExtension> {
        // The data changes only after a successful rebuild, so it is
        // consistent after a panic in another thread.
        self.extension
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Installs modules and their dependencies with weight 0 (Drupal
    /// `ModuleInstaller::install($modules, TRUE)`), then swaps in a new
    /// snapshot. Returns the new snapshot.
    ///
    /// # Errors
    ///
    /// Returns an error if a module or a dependency is not compiled in.
    /// Nothing changes on error.
    pub fn install(&self, modules: &[&str]) -> Result<Arc<RegistrySnapshot>, KernelError> {
        let mut extension = self.lock();
        let mut next = extension.clone();
        let mut queue: Vec<String> = modules.iter().map(|m| (*m).to_owned()).collect();
        while let Some(name) = queue.pop() {
            if next.has_module(&name) {
                continue;
            }
            let info =
                find_module(&name).ok_or_else(|| KernelError::NotCompiledIn(name.clone()))?;
            for dep in info.dependencies {
                if find_module(dep).is_none() {
                    return Err(KernelError::MissingDependency {
                        module: name.clone(),
                        dependency: (*dep).to_owned(),
                    });
                }
                queue.push((*dep).to_owned());
            }
            next.set_module(&name, 0);
        }
        self.commit(&mut extension, next)
    }

    /// Uninstalls modules (Drupal `ModuleInstaller::uninstall($modules, FALSE)`),
    /// then swaps in a new snapshot. Returns the new snapshot.
    ///
    /// # Errors
    ///
    /// Returns an error if a module is not installed or if an enabled module
    /// that stays needs it. Nothing changes on error.
    pub fn uninstall(&self, modules: &[&str]) -> Result<Arc<RegistrySnapshot>, KernelError> {
        let mut extension = self.lock();
        let mut next = extension.clone();
        for name in modules {
            if !next.remove_module(name) {
                return Err(KernelError::NotInstalled((*name).to_owned()));
            }
        }
        for name in modules {
            let dependents: Vec<String> = next
                .modules()
                .iter()
                .filter(|(other, _)| {
                    find_module(other).is_some_and(|info| info.dependencies.contains(name))
                })
                .map(|(other, _)| other.clone())
                .collect();
            if !dependents.is_empty() {
                return Err(KernelError::RequiredBy {
                    module: (*name).to_owned(),
                    dependents,
                });
            }
        }
        self.commit(&mut extension, next)
    }

    fn commit(
        &self,
        extension: &mut CoreExtension,
        next: CoreExtension,
    ) -> Result<Arc<RegistrySnapshot>, KernelError> {
        let generation = self.snapshot.load().generation + 1;
        let snapshot = Arc::new(RegistrySnapshot::build_with(
            &next,
            generation,
            &self.settings,
        )?);
        *extension = next;
        self.snapshot.store(Arc::clone(&snapshot));
        Ok(snapshot)
    }
}
