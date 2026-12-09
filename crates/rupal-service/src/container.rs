//! The service registry (which provider makes each service, for one set of
//! enabled modules) and the container (lazy instances for one snapshot).

use crate::error::{ServiceError, ServiceRegistryError};
use crate::service::{
    Instance, ProviderKind, ProviderMeta, ProviderRole, Service, ServiceDefinition, definitions,
};
use rupal_hook::{ModuleFilter, ModuleName};
use std::any::Any;
use std::cell::RefCell;
use std::fmt;
use std::ops::Deref;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering};

/// How one service is made: the definition and the decorators, as indices
/// into [`Service::__all`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Plan {
    definition: Option<u32>,
    /// Innermost first.
    decorators: Box<[u32]>,
}

/// The resolved providers of all services for one module list. Immutable.
#[derive(Debug, Clone, Default)]
pub struct ServiceRegistry {
    /// Indexed by service slot ([`Service::__slot`]).
    plans: Box<[Plan]>,
}

fn index(i: usize, service: &'static str) -> Result<u32, ServiceRegistryError> {
    u32::try_from(i).map_err(|_| ServiceRegistryError::TooManyProviders(service))
}

fn plan_for(
    def: &ServiceDefinition,
    filter: ModuleFilter<'_>,
) -> Result<Plan, ServiceRegistryError> {
    let metas: Vec<ProviderMeta> = (def.providers)();
    let enabled: Vec<(usize, usize, &ProviderMeta)> = metas
        .iter()
        .enumerate()
        .filter_map(|(i, m)| filter.rank(m.module).map(|rank| (i, rank, m)))
        .collect();

    // Definition: one plain definition, or the replacement of the latest module.
    let plain: Vec<_> = enabled
        .iter()
        .filter(|(_, _, m)| m.role == ProviderRole::Define { replace: false })
        .collect();
    let replacements: Vec<_> = enabled
        .iter()
        .filter(|(_, _, m)| m.role == ProviderRole::Define { replace: true })
        .collect();
    let ambiguous =
        |list: Vec<&(usize, usize, &ProviderMeta)>| ServiceRegistryError::AmbiguousDefinition {
            service: def.id,
            providers: list.iter().map(|(_, _, m)| m.identifier).collect(),
        };
    if plain.len() > 1 {
        return Err(ambiguous(plain));
    }
    let definition = match replacements.iter().map(|(_, rank, _)| *rank).max() {
        Some(last) => {
            let latest: Vec<_> = replacements
                .iter()
                .filter(|(_, rank, _)| *rank == last)
                .copied()
                .collect();
            if latest.len() > 1 {
                return Err(ambiguous(latest));
            }
            latest.first().map(|(i, _, _)| *i)
        }
        None => plain.first().map(|(i, _, _)| *i),
    };

    // Decorators: priority high to low, then module order, then identifier.
    let mut decorators: Vec<(i32, usize, &'static str, usize)> = enabled
        .iter()
        .filter_map(|(i, rank, m)| match m.role {
            ProviderRole::Decorate { priority } => Some((priority, *rank, m.identifier, *i)),
            ProviderRole::Define { .. } => None,
        })
        .collect();
    decorators.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)).then(a.2.cmp(b.2)));

    Ok(Plan {
        definition: definition.map(|i| index(i, def.id)).transpose()?,
        decorators: decorators
            .into_iter()
            .map(|(_, _, _, i)| index(i, def.id))
            .collect::<Result<_, _>>()?,
    })
}

impl ServiceRegistry {
    /// Resolves the providers of all services for `module_list` (enabled
    /// modules in weight order). Providers of `core` are always enabled.
    ///
    /// # Errors
    ///
    /// Returns an error if two service types share an ID, or if a service has
    /// two definitions and neither replaces the other.
    pub fn build(module_list: &[ModuleName]) -> Result<Self, ServiceRegistryError> {
        let filter = ModuleFilter::new(module_list);
        let defs = definitions();
        let mut plans = Vec::with_capacity(defs.len());
        let mut previous: Option<&str> = None;
        for def in defs {
            if previous == Some(def.id) {
                return Err(ServiceRegistryError::DuplicateServiceId(def.id));
            }
            previous = Some(def.id);
            plans.push(plan_for(def, filter)?);
        }
        Ok(Self {
            plans: plans.into_boxed_slice(),
        })
    }

    fn plan<S: Service>(&self) -> Option<&Plan> {
        S::__slot().and_then(|slot| self.plans.get(slot))
    }

    /// True if an enabled module defines `S`.
    #[must_use]
    pub fn has<S: Service>(&self) -> bool {
        self.plan::<S>().is_some_and(|p| p.definition.is_some())
    }

    /// The providers of `S` that apply, definition first, then the
    /// decorators from inner to outer.
    pub fn providers<S: Service>(&self) -> Vec<&'static crate::ServiceProvider<S>> {
        let all = S::__all();
        self.plan::<S>()
            .map(|plan| {
                plan.definition
                    .iter()
                    .chain(plan.decorators.iter())
                    .filter_map(|&i| all.get(i as usize))
                    .map(|item| item.provider())
                    .collect()
            })
            .unwrap_or_default()
    }

    /// The IDs of all services that an enabled module defines, sorted
    /// (Drupal `container:debug`).
    pub fn service_ids(&self) -> impl Iterator<Item = &'static str> + '_ {
        definitions()
            .iter()
            .zip(self.plans.iter())
            .filter(|(_, plan)| plan.definition.is_some())
            .map(|(def, _)| def.id)
    }
}

static NEXT_CONTAINER: AtomicU64 = AtomicU64::new(1);

thread_local! {
    /// Services under construction on this thread: (container, slot, ID).
    static BUILDING: RefCell<Vec<(u64, usize, &'static str)>> = const { RefCell::new(Vec::new()) };
}

struct BuildGuard;

impl BuildGuard {
    fn enter(container: u64, slot: usize, id: &'static str) -> Result<Self, ServiceError> {
        BUILDING.with_borrow_mut(|stack| {
            if let Some(start) = stack
                .iter()
                .position(|(c, s, _)| *c == container && *s == slot)
            {
                let mut path: Vec<&'static str> = stack[start..].iter().map(|e| e.2).collect();
                path.push(id);
                return Err(ServiceError::Circular(path));
            }
            stack.push((container, slot, id));
            Ok(Self)
        })
    }
}

impl Drop for BuildGuard {
    fn drop(&mut self) {
        BUILDING.with_borrow_mut(|stack| {
            stack.pop();
        });
    }
}

/// The service container of one registry snapshot (Drupal `container`).
///
/// Services are made on first use and shared for the life of the snapshot
/// (Drupal: shared services of one container). A module install makes a new
/// snapshot and so a new container: services of an uninstalled module are
/// gone, as after a Drupal container rebuild.
///
/// Instances are stored type-erased, one cell per service slot. `get::<S>()`
/// reads the cell of `S` and downcasts it to `Arc<S::Target>`. The downcast
/// cannot fail, because only `get::<S>()` writes that cell.
pub struct ServiceContainer {
    registry: ServiceRegistry,
    cells: Box<[OnceLock<Box<dyn Any + Send + Sync>>]>,
    /// Instances set by the kernel (Drupal `synthetic: true`), before decoration.
    synthetic: Box<[OnceLock<Box<dyn Any + Send + Sync>>]>,
    id: u64,
}

impl fmt::Debug for ServiceContainer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let created = self.cells.iter().filter(|c| c.get().is_some()).count();
        f.debug_struct("ServiceContainer")
            .field("services", &self.registry.service_ids().count())
            .field("created", &created)
            .finish_non_exhaustive()
    }
}

impl ServiceContainer {
    /// Builds the registry for `module_list` and an empty container.
    ///
    /// # Errors
    ///
    /// See [`ServiceRegistry::build`].
    pub fn build(module_list: &[ModuleName]) -> Result<Self, ServiceRegistryError> {
        Ok(Self::new(ServiceRegistry::build(module_list)?))
    }

    /// An empty container for a resolved registry.
    #[must_use]
    pub fn new(registry: ServiceRegistry) -> Self {
        let cells = registry.plans.iter().map(|_| OnceLock::new()).collect();
        let synthetic = registry.plans.iter().map(|_| OnceLock::new()).collect();
        Self {
            registry,
            cells,
            synthetic,
            id: NEXT_CONTAINER.fetch_add(1, Ordering::Relaxed),
        }
    }

    /// The resolved providers.
    #[must_use]
    pub fn registry(&self) -> &ServiceRegistry {
        &self.registry
    }

    /// True if an enabled module defines `S` or the kernel set it
    /// (Drupal `$container->has()`).
    #[must_use]
    pub fn has<S: Service>(&self) -> bool {
        self.registry.has::<S>() || self.synthetic_base::<S>().is_some()
    }

    /// Sets a synthetic service (Drupal `synthetic: true` and
    /// `$container->set()`): an instance that the kernel makes from runtime
    /// data, such as `settings`. It takes the place of a definition; the
    /// decorators of enabled modules still wrap it. Call it before the first
    /// `get` of the service.
    ///
    /// # Errors
    ///
    /// [`ServiceError::AlreadySet`] if the service was set or made before.
    pub fn set_synthetic<S: Service>(&self, instance: Instance<S>) -> Result<(), ServiceError> {
        let slot = S::__slot().ok_or(ServiceError::NotProvided(S::ID))?;
        let made = self.cells.get(slot).is_some_and(|c| c.get().is_some());
        let cell = self
            .synthetic
            .get(slot)
            .ok_or(ServiceError::NotProvided(S::ID))?;
        if made || cell.set(Box::new(instance)).is_err() {
            return Err(ServiceError::AlreadySet(S::ID));
        }
        Ok(())
    }

    fn synthetic_base<S: Service>(&self) -> Option<Instance<S>> {
        let stored = self.synthetic.get(S::__slot()?)?.get()?;
        downcast::<S>(stored.as_ref()).ok()
    }

    /// The service `S` (Drupal `$container->get()`). Made on first use, with
    /// its decorators applied.
    ///
    /// # Errors
    ///
    /// [`ServiceError::NotProvided`] if no enabled module defines it,
    /// [`ServiceError::Circular`] for a dependency cycle, or the error of a
    /// constructor.
    pub fn get<S: Service>(&self) -> Result<Instance<S>, ServiceError> {
        let slot = S::__slot().ok_or(ServiceError::NotProvided(S::ID))?;
        let cell = self
            .cells
            .get(slot)
            .ok_or(ServiceError::NotProvided(S::ID))?;
        if let Some(stored) = cell.get() {
            return downcast::<S>(stored.as_ref());
        }
        let instance = self.create::<S>(slot)?;
        // Another thread can win the race: then both return its instance.
        let _ = cell.set(Box::new(instance));
        match cell.get() {
            Some(stored) => downcast::<S>(stored.as_ref()),
            None => Err(ServiceError::NotProvided(S::ID)),
        }
    }

    fn create<S: Service>(&self, slot: usize) -> Result<Instance<S>, ServiceError> {
        let plan = self
            .registry
            .plans
            .get(slot)
            .ok_or(ServiceError::NotProvided(S::ID))?;
        let _guard = BuildGuard::enter(self.id, slot, S::ID)?;
        let all = S::__all();
        let provider = |i: u32| {
            all.get(i as usize)
                .map(|item| item.provider())
                .ok_or(ServiceError::NotProvided(S::ID))
        };
        let mut instance = match self.synthetic_base::<S>() {
            Some(base) => base,
            None => {
                let definition = plan.definition.ok_or(ServiceError::NotProvided(S::ID))?;
                match provider(definition)?.kind {
                    ProviderKind::Define { create, .. } => create(self)?,
                    ProviderKind::Decorate { .. } => return Err(ServiceError::NotProvided(S::ID)),
                }
            }
        };
        for &i in &plan.decorators {
            if let ProviderKind::Decorate { create, .. } = provider(i)?.kind {
                instance = create(self, instance)?;
            }
        }
        Ok(instance)
    }
}

fn downcast<S: Service>(stored: &(dyn Any + Send + Sync)) -> Result<Instance<S>, ServiceError> {
    stored
        .downcast_ref::<Instance<S>>()
        .cloned()
        .ok_or(ServiceError::NotProvided(S::ID))
}

/// A dependency of a service constructor: `#[service]` fetches it from the
/// container (Drupal `arguments: ['@id']`).
pub struct Inject<S: Service>(pub Instance<S>);

impl<S: Service> Deref for Inject<S> {
    type Target = S::Target;
    fn deref(&self) -> &S::Target {
        &self.0
    }
}

impl<S: Service> Clone for Inject<S> {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}

impl<S: Service> fmt::Debug for Inject<S> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Inject({:?})", S::ID)
    }
}

/// A constructor argument that comes from the container.
pub trait FromContainer: Sized {
    /// Fetches the argument.
    ///
    /// # Errors
    ///
    /// The error of [`ServiceContainer::get`].
    fn from_container(container: &ServiceContainer) -> Result<Self, ServiceError>;
}

impl<S: Service> FromContainer for Inject<S> {
    fn from_container(container: &ServiceContainer) -> Result<Self, ServiceError> {
        container.get::<S>().map(Inject)
    }
}

/// An optional dependency (Drupal `@?id`): `None` if no enabled module defines it.
impl<S: Service> FromContainer for Option<Inject<S>> {
    fn from_container(container: &ServiceContainer) -> Result<Self, ServiceError> {
        if container.has::<S>() {
            container.get::<S>().map(|i| Some(Inject(i)))
        } else {
            Ok(None)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: ModuleName = match ModuleName::from_static("a") {
        Ok(m) => m,
        Err(()) => ModuleName::CORE,
    };
    const B: ModuleName = match ModuleName::from_static("b") {
        Ok(m) => m,
        Err(()) => ModuleName::CORE,
    };

    fn meta(module: ModuleName, identifier: &'static str, role: ProviderRole) -> ProviderMeta {
        ProviderMeta {
            module,
            identifier,
            role,
        }
    }

    fn plan(
        providers: fn() -> Vec<ProviderMeta>,
        modules: &[ModuleName],
    ) -> Result<Plan, ServiceRegistryError> {
        let def = ServiceDefinition {
            id: "x",
            type_name: || "X",
            providers,
        };
        plan_for(&def, ModuleFilter::new(modules))
    }

    const DEFINE: ProviderRole = ProviderRole::Define { replace: false };
    const REPLACE: ProviderRole = ProviderRole::Define { replace: true };

    #[test]
    fn two_plain_definitions_are_ambiguous() {
        let providers = || vec![meta(A, "a::x", DEFINE), meta(B, "b::x", DEFINE)];
        assert_eq!(
            plan(providers, &[A, B]),
            Err(ServiceRegistryError::AmbiguousDefinition {
                service: "x",
                providers: vec!["a::x", "b::x"],
            })
        );
        // With one of the modules disabled there is no conflict.
        assert_eq!(plan(providers, &[B]).map(|p| p.definition), Ok(Some(1)));
    }

    #[test]
    fn the_replacement_of_the_last_module_wins() {
        let providers = || {
            vec![
                meta(ModuleName::CORE, "core::x", DEFINE),
                meta(A, "a::x", REPLACE),
                meta(B, "b::x", REPLACE),
            ]
        };
        assert_eq!(plan(providers, &[A, B]).map(|p| p.definition), Ok(Some(2)));
        assert_eq!(plan(providers, &[B, A]).map(|p| p.definition), Ok(Some(1)));
        // `core` is always enabled.
        assert_eq!(plan(providers, &[]).map(|p| p.definition), Ok(Some(0)));
    }

    #[test]
    fn decorators_sort_by_priority_then_module_order() {
        let providers = || {
            vec![
                meta(A, "a::d0", ProviderRole::Decorate { priority: 0 }),
                meta(B, "b::d5", ProviderRole::Decorate { priority: 5 }),
                meta(B, "b::d0", ProviderRole::Decorate { priority: 0 }),
                meta(A, "a::x", DEFINE),
            ]
        };
        let plan = plan(providers, &[A, B]).unwrap();
        assert_eq!(plan.definition, Some(3));
        assert_eq!(&*plan.decorators, &[1, 0, 2]);
    }
}
