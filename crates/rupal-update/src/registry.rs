//! Typed registrations of update functions.
//!
//! Each module crate registers its `hook_update_N()`, `hook_post_update_NAME()`,
//! `hook_removed_post_updates()`, `hook_update_last_removed()` and
//! `hook_update_dependencies()` with the macros of this crate. The registrations
//! are `inventory` items: the binary must link the module crate
//! (`link_modules!`).
//!
//! A registration is the PHP function's data (name, number, description as PHP
//! computes it from the doc comment). Its body is either a Rust port
//! ([`Body::Ported`]) or [`Body::NotImplemented`]: the update is listed, ordered
//! and counted like in PHP, and running it fails loudly.

use std::collections::{BTreeMap, BTreeSet};
use std::future::Future;
use std::pin::Pin;

use crate::UpdateError;
use crate::context::UpdateContext;

/// The future of an update body.
pub type UpdateFuture<'a> = Pin<Box<dyn Future<Output = Result<Option<String>, UpdateError>> + 'a>>;

/// An update body: `function mymodule_update_N(&$sandbox)`. It returns the
/// message PHP prints (`$ret['results']['query']`), sets
/// `ctx.sandbox.finished` for a multi-pass (batch) update.
pub type UpdateBody = for<'a, 'c> fn(&'a mut UpdateContext<'c>) -> UpdateFuture<'a>;

/// What runs for an update function.
#[derive(Clone, Copy)]
pub enum Body {
    /// A Rust port of the PHP function.
    Ported(UpdateBody),
    /// Not ported: listed and ordered, but running it fails
    /// ([`UpdateError::NotImplemented`]).
    NotImplemented,
}

impl std::fmt::Debug for Body {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Ported(_) => f.write_str("Ported"),
            Self::NotImplemented => f.write_str("NotImplemented"),
        }
    }
}

/// `<module>_update_<number>()`.
#[derive(Debug)]
pub struct HookUpdateN {
    /// The module.
    pub module: &'static str,
    /// N.
    pub number: i64,
    /// The description PHP takes from the doc comment
    /// (`update_get_update_list()`), without the `N - ` prefix.
    pub description: &'static str,
    /// The body.
    pub body: Body,
}

/// `<extension>_post_update_<name>()`.
#[derive(Debug)]
pub struct PostUpdate {
    /// The extension (module, theme or profile).
    pub extension: &'static str,
    /// The part after `_post_update_`.
    pub name: &'static str,
    /// The description PHP takes from the doc comment
    /// (`UpdateRegistry::getPendingUpdateInformation()`).
    pub description: &'static str,
    /// The body.
    pub body: Body,
}

impl PostUpdate {
    /// The PHP function name.
    #[must_use]
    pub fn function(&self) -> String {
        format!("{}_post_update_{}", self.extension, self.name)
    }
}

/// `hook_removed_post_updates()`: function name => version.
#[derive(Debug)]
pub struct RemovedPostUpdates {
    /// The extension.
    pub extension: &'static str,
    /// Full function names and the version that removed them, in source order.
    pub removed: &'static [(&'static str, &'static str)],
}

/// `hook_update_last_removed()`.
#[derive(Debug)]
pub struct UpdateLastRemoved {
    /// The module.
    pub module: &'static str,
    /// The number it returns.
    pub number: i64,
}

/// One entry of `hook_update_dependencies()`:
/// `$dependencies[module][number][depends_on_module] = depends_on_number`.
#[derive(Debug)]
pub struct UpdateDependencies {
    /// The module that implements `hook_update_dependencies()`.
    pub declared_by: &'static str,
    /// `(module, number, depends_on_module, depends_on_number)` in source order.
    pub dependencies: &'static [(&'static str, i64, &'static str, i64)],
}

inventory::collect!(HookUpdateN);
inventory::collect!(PostUpdate);
inventory::collect!(RemovedPostUpdates);
inventory::collect!(UpdateLastRemoved);
inventory::collect!(UpdateDependencies);

/// Registers `hook_update_N()`:
/// `hook_update_n!("system", 12000, "Remove the deprecated sequences table.", my_fn);`
/// or `..., not_implemented);`.
#[macro_export]
macro_rules! hook_update_n {
    ($module:literal, $number:literal, $description:literal, not_implemented) => {
        $crate::inventory::submit! {
            $crate::HookUpdateN {
                module: $module,
                number: $number,
                description: $description,
                body: $crate::Body::NotImplemented,
            }
        }
    };
    ($module:literal, $number:literal, $description:literal, $body:path) => {
        $crate::inventory::submit! {
            $crate::HookUpdateN {
                module: $module,
                number: $number,
                description: $description,
                body: $crate::Body::Ported($body as $crate::UpdateBody),
            }
        }
    };
}

/// Registers `hook_post_update_NAME()`:
/// `post_update!("system", "remove_path_key", "Remove the path key.", my_fn);`
/// or `..., not_implemented);`.
#[macro_export]
macro_rules! post_update {
    ($extension:literal, $name:literal, $description:literal, not_implemented) => {
        $crate::inventory::submit! {
            $crate::PostUpdate {
                extension: $extension,
                name: $name,
                description: $description,
                body: $crate::Body::NotImplemented,
            }
        }
    };
    ($extension:literal, $name:literal, $description:literal, $body:path) => {
        $crate::inventory::submit! {
            $crate::PostUpdate {
                extension: $extension,
                name: $name,
                description: $description,
                body: $crate::Body::Ported($body as $crate::UpdateBody),
            }
        }
    };
}

/// Registers `hook_removed_post_updates()`:
/// `removed_post_updates!("block", [("block_post_update_x", "9.0.0"), ...]);`.
#[macro_export]
macro_rules! removed_post_updates {
    ($extension:literal, [$(($function:literal, $version:literal)),* $(,)?]) => {
        $crate::inventory::submit! {
            $crate::RemovedPostUpdates {
                extension: $extension,
                removed: &[$(($function, $version)),*],
            }
        }
    };
}

/// Registers `hook_update_last_removed()`: `update_last_removed!("user", 10000);`.
#[macro_export]
macro_rules! update_last_removed {
    ($module:literal, $number:literal) => {
        $crate::inventory::submit! {
            $crate::UpdateLastRemoved { module: $module, number: $number }
        }
    };
}

/// Registers `hook_update_dependencies()` of `declared_by`:
/// `update_dependencies!("node", [("node", 8001, "system", 8002)]);` means
/// `$dependencies['node'][8001]['system'] = 8002`.
#[macro_export]
macro_rules! update_dependencies {
    ($declared_by:literal, [$(($module:literal, $number:literal, $dep_module:literal, $dep_number:literal)),* $(,)?]) => {
        $crate::inventory::submit! {
            $crate::UpdateDependencies {
                declared_by: $declared_by,
                dependencies: &[$(($module, $number, $dep_module, $dep_number)),*],
            }
        }
    };
}

/// All registrations, checked: one registration per function and per hook.
#[derive(Debug, Default)]
pub struct Registry {
    updates: BTreeMap<String, BTreeMap<i64, &'static HookUpdateN>>,
    post_updates: BTreeMap<String, &'static PostUpdate>,
    removed: BTreeMap<String, &'static RemovedPostUpdates>,
    last_removed: BTreeMap<String, i64>,
    dependencies: Vec<&'static UpdateDependencies>,
}

impl Registry {
    /// The registrations of all linked crates.
    ///
    /// # Errors
    ///
    /// [`UpdateError::Registration`] for a function or hook registered twice.
    pub fn collect() -> Result<Self, UpdateError> {
        Self::from_parts(
            inventory::iter::<HookUpdateN>,
            inventory::iter::<PostUpdate>,
            inventory::iter::<RemovedPostUpdates>,
            inventory::iter::<UpdateLastRemoved>,
            inventory::iter::<UpdateDependencies>,
        )
    }

    /// A registry of the given registrations (tests, tools).
    ///
    /// # Errors
    ///
    /// [`UpdateError::Registration`] for a function or hook registered twice.
    pub fn from_parts(
        updates: impl IntoIterator<Item = &'static HookUpdateN>,
        post_updates: impl IntoIterator<Item = &'static PostUpdate>,
        removed: impl IntoIterator<Item = &'static RemovedPostUpdates>,
        last_removed: impl IntoIterator<Item = &'static UpdateLastRemoved>,
        dependencies: impl IntoIterator<Item = &'static UpdateDependencies>,
    ) -> Result<Self, UpdateError> {
        let mut r = Self::default();
        let dup = |what: String| UpdateError::Registration(format!("{what} is registered twice"));
        for u in updates {
            if r.updates
                .entry(u.module.to_owned())
                .or_default()
                .insert(u.number, u)
                .is_some()
            {
                return Err(dup(format!("{}_update_{}", u.module, u.number)));
            }
        }
        for p in post_updates {
            if r.post_updates.insert(p.function(), p).is_some() {
                return Err(dup(p.function()));
            }
        }
        for x in removed {
            if r.removed.insert(x.extension.to_owned(), x).is_some() {
                return Err(dup(format!("{}_removed_post_updates", x.extension)));
            }
        }
        for x in last_removed {
            if r.last_removed
                .insert(x.module.to_owned(), x.number)
                .is_some()
            {
                return Err(dup(format!("{}_update_last_removed", x.module)));
            }
        }
        r.dependencies.extend(dependencies);
        r.dependencies.sort_by_key(|d| d.declared_by);
        Ok(r)
    }

    /// `UpdateHookRegistry::getAvailableUpdates($module)`: the numbers, sorted.
    #[must_use]
    pub fn available_updates(&self, module: &str) -> Vec<i64> {
        self.updates
            .get(module)
            .map(|m| m.keys().copied().collect())
            .unwrap_or_default()
    }

    /// One `hook_update_N()`.
    #[must_use]
    pub fn update(&self, module: &str, number: i64) -> Option<&'static HookUpdateN> {
        self.updates
            .get(module)
            .and_then(|m| m.get(&number))
            .copied()
    }

    /// `<module>_update_last_removed()`.
    #[must_use]
    pub fn last_removed(&self, module: &str) -> Option<i64> {
        self.last_removed.get(module).copied()
    }

    /// `<extension>_removed_post_updates()` (empty when not implemented).
    #[must_use]
    pub fn removed_post_updates(&self, extension: &str) -> &'static [(&'static str, &'static str)] {
        self.removed.get(extension).map_or(&[], |r| r.removed)
    }

    /// One post update by function name.
    #[must_use]
    pub fn post_update(&self, function: &str) -> Option<&'static PostUpdate> {
        self.post_updates.get(function).copied()
    }

    /// `UpdateRegistry::getUpdateFunctions($extension)`: sorted function names.
    #[must_use]
    pub fn post_update_functions(&self, extension: &str) -> Vec<String> {
        // BTreeMap order is byte order, like PHP sort() of these names.
        let prefix = format!("{extension}_post_update_");
        self.post_updates
            .keys()
            .filter(|f| f.starts_with(&prefix))
            .cloned()
            .collect()
    }

    /// All registered post update function names (sorted).
    pub fn all_post_updates(&self) -> impl Iterator<Item = &'static PostUpdate> + '_ {
        self.post_updates.values().copied()
    }

    /// All modules with a `hook_update_N()`.
    #[must_use]
    pub fn modules_with_updates(&self) -> BTreeSet<&str> {
        self.updates.keys().map(String::as_str).collect()
    }

    /// `update_retrieve_dependencies()` over the implementations of
    /// `installed` modules (in that order): the highest dependency wins for
    /// the same (module, number, depends_on_module).
    #[must_use]
    pub fn retrieve_dependencies(
        &self,
        installed: &[String],
    ) -> BTreeMap<(String, i64), indexmap::IndexMap<String, i64>> {
        let mut out: BTreeMap<(String, i64), indexmap::IndexMap<String, i64>> = BTreeMap::new();
        for module in installed {
            for d in self.dependencies.iter().filter(|d| d.declared_by == module) {
                for &(m, n, dm, dn) in d.dependencies {
                    let slot = out.entry((m.to_owned(), n)).or_default();
                    match slot.get(dm) {
                        Some(&old) if old >= dn => {}
                        _ => {
                            slot.insert(dm.to_owned(), dn);
                        }
                    }
                }
            }
        }
        out
    }
}
