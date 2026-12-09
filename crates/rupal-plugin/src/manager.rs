//! The plugin registry (enabled plugins of each type for one module list)
//! and the plugin manager (Drupal `DefaultPluginManager`).

use crate::error::{PluginError, PluginRegistryError};
use crate::plugin::{
    CreateArgs, Definitions, DeriveArgs, PluginDefinition, PluginId, PluginType,
    PluginTypeDefinition, plugin_types,
};
use rupal_hook::{HookRegistry, ModuleFilter, ModuleName};
use rupal_service::ServiceContainer;
use std::any::Any;
use std::collections::HashMap;
use std::fmt;
use std::marker::PhantomData;
use std::sync::{Arc, RwLock};

type Cached = Arc<dyn Any + Send + Sync>;

/// The enabled plugins of all plugin types for one module list.
///
/// It stores, for each plugin type, indices into [`PluginType::__all`] (the
/// registrations of enabled modules, in that order), and a cache of the
/// derived and altered definitions.
pub struct PluginRegistry {
    /// Indexed by plugin type slot ([`PluginType::__slot`]).
    lists: Box<[Box<[u32]>]>,
    /// Cached `Arc<Definitions<P>>` for each slot (type-erased).
    cache: Box<[RwLock<Option<Cached>>]>,
}

impl fmt::Debug for PluginRegistry {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PluginRegistry")
            .field("lists", &self.lists)
            .finish_non_exhaustive()
    }
}

impl Default for PluginRegistry {
    fn default() -> Self {
        Self {
            lists: Box::new([]),
            cache: Box::new([]),
        }
    }
}

fn enabled_list(
    def: &PluginTypeDefinition,
    filter: ModuleFilter<'_>,
) -> Result<Box<[u32]>, PluginRegistryError> {
    let metas = (def.registrations)();
    let mut seen: HashMap<&'static str, Vec<&'static str>> = HashMap::new();
    let mut list = Vec::new();
    for (i, meta) in metas.iter().enumerate() {
        if !filter.is_enabled(meta.module) {
            continue;
        }
        seen.entry(meta.id).or_default().push(meta.identifier);
        list.push(u32::try_from(i).map_err(|_| PluginRegistryError::TooManyPlugins(def.id))?);
    }
    let mut duplicates: Vec<_> = seen.into_iter().filter(|(_, v)| v.len() > 1).collect();
    duplicates.sort();
    if let Some((id, providers)) = duplicates.into_iter().next() {
        return Err(PluginRegistryError::DuplicatePluginId {
            plugin_type: def.id,
            id,
            providers,
        });
    }
    Ok(list.into_boxed_slice())
}

impl PluginRegistry {
    /// Selects the plugins of `module_list` (enabled modules in weight
    /// order). Plugins of `core` are always enabled.
    ///
    /// # Errors
    ///
    /// Returns an error if two plugin types share an ID, or if two enabled
    /// plugins of one type share a plugin ID.
    pub fn build(module_list: &[ModuleName]) -> Result<Self, PluginRegistryError> {
        let filter = ModuleFilter::new(module_list);
        let types = plugin_types();
        let mut lists = Vec::with_capacity(types.len());
        let mut previous: Option<&str> = None;
        for def in types {
            if previous == Some(def.id) {
                return Err(PluginRegistryError::DuplicatePluginType(def.id));
            }
            previous = Some(def.id);
            lists.push(enabled_list(def, filter)?);
        }
        let cache = lists.iter().map(|_| RwLock::new(None)).collect();
        Ok(Self {
            lists: lists.into_boxed_slice(),
            cache,
        })
    }

    fn indices<P: PluginType>(&self) -> &[u32] {
        P::__slot()
            .and_then(|slot| self.lists.get(slot))
            .map_or(&[], |list| &list[..])
    }

    /// The IDs of all plugin types, sorted.
    pub fn plugin_type_ids(&self) -> impl Iterator<Item = &'static str> {
        plugin_types().iter().map(|d| d.id)
    }
}

/// The manager of plugin type `P` for one snapshot (Drupal
/// `plugin.manager.*` services).
pub struct PluginManager<'a, P: PluginType> {
    registry: &'a PluginRegistry,
    hooks: &'a HookRegistry,
    services: &'a ServiceContainer,
    plugin_type: PhantomData<fn() -> P>,
}

impl<P: PluginType> fmt::Debug for PluginManager<'_, P> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PluginManager")
            .field("plugin_type", &P::ID)
            .finish_non_exhaustive()
    }
}

impl<'a, P: PluginType> PluginManager<'a, P> {
    /// The manager of `P` with the registries of one snapshot.
    #[must_use]
    pub fn new(
        registry: &'a PluginRegistry,
        hooks: &'a HookRegistry,
        services: &'a ServiceContainer,
    ) -> Self {
        Self {
            registry,
            hooks,
            services,
            plugin_type: PhantomData,
        }
    }

    fn cache_cell(&self) -> Option<&'a RwLock<Option<Cached>>> {
        P::__slot().and_then(|slot| self.registry.cache.get(slot))
    }

    /// All definitions (Drupal `getDefinitions()`): the static definitions of
    /// enabled modules, base plugins with a deriver replaced by their
    /// derivatives, then the alter hook. Cached until
    /// [`clear_cached_definitions`](Self::clear_cached_definitions).
    ///
    /// # Errors
    ///
    /// The error of a deriver.
    pub fn definitions(&self) -> Result<Arc<Definitions<P>>, PluginError> {
        let cell = self.cache_cell();
        if let Some(cell) = cell {
            let cached = cell
                .read()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .clone();
            if let Some(found) = cached.and_then(|c| c.downcast::<Definitions<P>>().ok()) {
                return Ok(found);
            }
        }
        let definitions = Arc::new(self.discover()?);
        if let Some(cell) = cell {
            let stored: Cached = definitions.clone();
            *cell
                .write()
                .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(stored);
        }
        Ok(definitions)
    }

    fn discover(&self) -> Result<Definitions<P>, PluginError> {
        let all = P::__all();
        let mut definitions = Definitions::<P>::new();
        for &i in self.registry.indices::<P>() {
            let Some(item) = all.get(i as usize) else {
                continue;
            };
            let reg = item.registration();
            match reg.deriver {
                None => {
                    definitions.insert(
                        PluginId::from_static(reg.id),
                        PluginDefinition {
                            id: PluginId::from_static(reg.id),
                            base: i,
                            provider: reg.module,
                            definition: reg.definition.clone(),
                        },
                    );
                }
                Some(deriver) => {
                    let derivatives = deriver(DeriveArgs {
                        base_id: reg.id,
                        base: &reg.definition,
                        services: self.services,
                    })?;
                    for derivative in derivatives {
                        let id = PluginId::derivative(reg.id, &derivative.id);
                        definitions.insert(
                            id.clone(),
                            PluginDefinition {
                                id,
                                base: i,
                                provider: reg.module,
                                definition: derivative.definition,
                            },
                        );
                    }
                }
            }
        }
        P::alter(self.hooks, &mut definitions);
        Ok(definitions)
    }

    /// Forgets the cached definitions (Drupal `clearCachedDefinitions()`):
    /// call it when the config or content that a deriver reads changes.
    pub fn clear_cached_definitions(&self) {
        if let Some(cell) = self.cache_cell() {
            *cell
                .write()
                .unwrap_or_else(std::sync::PoisonError::into_inner) = None;
        }
    }

    /// One definition (Drupal `getDefinition()`).
    ///
    /// # Errors
    ///
    /// [`PluginError::NotFound`], or the error of a deriver.
    pub fn get_definition(&self, id: &str) -> Result<PluginDefinition<P>, PluginError> {
        self.definitions()?
            .get(id)
            .cloned()
            .ok_or_else(|| PluginError::NotFound {
                plugin_type: P::ID,
                id: id.to_owned(),
            })
    }

    /// True if the plugin exists (Drupal `hasDefinition()`).
    ///
    /// # Errors
    ///
    /// The error of a deriver.
    pub fn has_definition(&self, id: &str) -> Result<bool, PluginError> {
        Ok(self.definitions()?.contains_key(id))
    }

    /// Makes a plugin instance (Drupal `createInstance()`).
    ///
    /// # Errors
    ///
    /// [`PluginError::NotFound`], or the error of the plugin's factory.
    pub fn create_instance(
        &self,
        id: &str,
        configuration: P::Configuration,
    ) -> Result<Box<P::Instance>, PluginError> {
        let definitions = self.definitions()?;
        let not_found = || PluginError::NotFound {
            plugin_type: P::ID,
            id: id.to_owned(),
        };
        let definition = definitions.get(id).ok_or_else(not_found)?;
        let registration = definition.registration().ok_or_else(not_found)?;
        (registration.create)(CreateArgs {
            plugin_id: &definition.id,
            definition: &definition.definition,
            configuration,
            services: self.services,
        })
    }
}
