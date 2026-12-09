//! The hook registry for one set of enabled modules.

use crate::hook::{Hook, HookImplementation, definitions};
use crate::module::ModuleName;
use crate::order::{HookRule, order_implementations};
use std::collections::HashSet;

/// An error when the registry is built.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum HookRegistryError {
    /// Two hook types use the same Drupal hook name.
    #[error("two hook types declare the hook name {0:?}")]
    DuplicateHookName(&'static str),
    /// A hook has more implementations than a `u32` index can hold.
    #[error("hook {0:?} has too many implementations")]
    TooManyImplementations(&'static str),
}

/// The ordered implementations of all hooks for one list of enabled modules.
///
/// The registry is immutable. To change the enabled modules, build a new one.
/// It stores, for each hook, indices into [`Hook::__all`]. That slice does not
/// change for the life of the process, so the indices stay valid.
#[derive(Debug, Clone, Default)]
pub struct HookRegistry {
    /// Indexed by hook slot ([`Hook::__slot`]).
    lists: Box<[Box<[u32]>]>,
}

impl HookRegistry {
    /// Builds the registry for `module_list`: the enabled modules, sorted by
    /// weight, then name (the order of Drupal `container.modules`).
    ///
    /// # Errors
    ///
    /// Returns an error if two hook types use the same name.
    pub fn build(module_list: &[ModuleName]) -> Result<Self, HookRegistryError> {
        let enabled: HashSet<ModuleName> = module_list.iter().copied().collect();
        let mut all_rules: Vec<&'static HookRule> = inventory::iter::<HookRule>
            .into_iter()
            .filter(|r| enabled.contains(&r.declared_by))
            .collect();
        // Rules apply in module list order, then target order: not linker order.
        let position = |m: ModuleName| module_list.iter().position(|x| *x == m);
        all_rules.sort_by_key(|r| (position(r.declared_by), r.target));

        let defs = definitions();
        let mut lists = Vec::with_capacity(defs.len());
        let mut previous: Option<&str> = None;
        for def in defs {
            if previous == Some(def.name) {
                return Err(HookRegistryError::DuplicateHookName(def.name));
            }
            previous = Some(def.name);
            let rules: Vec<&HookRule> = all_rules
                .iter()
                .copied()
                .filter(|r| r.hook == def.name)
                .collect();
            let metas = (def.implementations)();
            let ordered = order_implementations(&metas, module_list, &rules);
            let ordered: Box<[u32]> = ordered
                .into_iter()
                .map(u32::try_from)
                .collect::<Result<_, _>>()
                .map_err(|_| HookRegistryError::TooManyImplementations(def.name))?;
            lists.push(ordered);
        }
        Ok(Self {
            lists: lists.into_boxed_slice(),
        })
    }

    fn indices<H: Hook>(&self) -> &[u32] {
        H::__slot()
            .and_then(|slot| self.lists.get(slot))
            .map_or(&[], |list| &list[..])
    }

    /// The implementations of `H` in call order.
    pub fn implementations<H: Hook>(
        &self,
    ) -> impl Iterator<Item = &'static HookImplementation<H>> + '_ {
        let all = H::__all();
        self.indices::<H>()
            .iter()
            .filter_map(move |&i| all.get(i as usize))
            .map(|item| item.implementation())
    }

    /// Calls all implementations of `H` in order (Drupal `invokeAll()` and
    /// `alter()`). Returns the outputs in call order.
    pub fn invoke_all<H: Hook>(&self, context: &mut H::Context<'_>) -> Vec<H::Output> {
        self.implementations::<H>()
            .map(|imp| H::call(imp.callback, context))
            .collect()
    }

    /// Calls all implementations of `H` and gives each output with its module
    /// to `f` (Drupal `invokeAllWith()`). Does not allocate.
    pub fn invoke_all_with<H: Hook>(
        &self,
        context: &mut H::Context<'_>,
        mut f: impl FnMut(ModuleName, H::Output),
    ) {
        for imp in self.implementations::<H>() {
            let output = H::call(imp.callback, context);
            f(imp.module, output);
        }
    }

    /// Calls the implementations of `H` of one module (Drupal `invoke()`).
    pub fn invoke<H: Hook>(
        &self,
        module: ModuleName,
        context: &mut H::Context<'_>,
    ) -> Vec<H::Output> {
        self.implementations::<H>()
            .filter(|imp| imp.module == module)
            .map(|imp| H::call(imp.callback, context))
            .collect()
    }

    /// True if an enabled module implements `H` (Drupal `hasImplementations()`).
    #[must_use]
    pub fn has_implementations<H: Hook>(&self) -> bool {
        !self.indices::<H>().is_empty()
    }

    /// The number of hooks (with and without implementations) in the registry.
    #[must_use]
    pub fn hook_count(&self) -> usize {
        self.lists.len()
    }
}
