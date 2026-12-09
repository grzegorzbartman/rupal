//! Module identity: the machine name of a module that is compiled into the binary.

use std::fmt;

/// Drupal `DRUPAL_EXTENSION_NAME_MAX_LENGTH` (core/includes/bootstrap.inc).
const MAX_LENGTH: usize = 50;

/// The machine name of a module that is compiled into the binary.
///
/// The name is a `&'static str` because each module declares it once with
/// [`module!`](crate::module). Names that come from config at runtime are
/// resolved with [`find_module`], which only returns compiled-in modules.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ModuleName(&'static str);

/// The error for a string that is not a valid module machine name.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error(
    "invalid module machine name {0:?}: use 1 to 50 characters a-z, 0-9 and _, start with a letter"
)]
pub struct InvalidModuleName(pub String);

impl ModuleName {
    /// The provider name `core` (Drupal: plugins and services of `core/lib`).
    /// It is not a module: it is always enabled and comes before all modules.
    /// Register a core item with `module = "core"` in `#[service]` or `#[plugin]`.
    pub const CORE: Self = Self("core");

    /// True for [`ModuleName::CORE`].
    #[must_use]
    pub const fn is_core(self) -> bool {
        let a = self.0.as_bytes();
        a.len() == 4 && a[0] == b'c' && a[1] == b'o' && a[2] == b'r' && a[3] == b'e'
    }

    /// Makes a module name from a static string. Usable in `const` items.
    ///
    /// # Errors
    ///
    /// Returns `Err(())` if `name` is not a valid machine name.
    #[allow(clippy::result_unit_err)]
    pub const fn from_static(name: &'static str) -> Result<Self, ()> {
        if is_machine_name(name) {
            Ok(Self(name))
        } else {
            Err(())
        }
    }

    /// The machine name.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        self.0
    }
}

impl fmt::Debug for ModuleName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(self.0, f)
    }
}

impl fmt::Display for ModuleName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.0)
    }
}

impl PartialEq<str> for ModuleName {
    fn eq(&self, other: &str) -> bool {
        self.0 == other
    }
}

/// Checks the Drupal machine name rule for extensions: `^[a-z][a-z0-9_]*$`,
/// at most 50 characters.
#[must_use]
pub const fn is_machine_name(name: &str) -> bool {
    let bytes = name.as_bytes();
    if bytes.is_empty() || bytes.len() > MAX_LENGTH || !bytes[0].is_ascii_lowercase() {
        return false;
    }
    let mut i = 1;
    while i < bytes.len() {
        let b = bytes[i];
        if !(b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_') {
            return false;
        }
        i += 1;
    }
    true
}

/// A module that is compiled into the binary (the Rust side of `*.info.yml`).
///
/// Made by [`module!`](crate::module). One for each module crate.
#[derive(Debug)]
pub struct ModuleInfo {
    /// The machine name.
    pub name: ModuleName,
    /// Machine names of the modules that this module needs (`dependencies:` in `*.info.yml`).
    pub dependencies: &'static [&'static str],
}

inventory::collect!(ModuleInfo);

/// All modules that are compiled into the binary, sorted by name.
#[must_use]
pub fn all_modules() -> &'static [&'static ModuleInfo] {
    static ALL: std::sync::OnceLock<Vec<&'static ModuleInfo>> = std::sync::OnceLock::new();
    ALL.get_or_init(|| {
        let mut all: Vec<_> = inventory::iter::<ModuleInfo>.into_iter().collect();
        all.sort_by_key(|m| m.name);
        all
    })
}

/// Finds a compiled-in module by machine name.
#[must_use]
pub fn find_module(name: &str) -> Option<&'static ModuleInfo> {
    let all = all_modules();
    all.binary_search_by(|m| m.name.as_str().cmp(name))
        .ok()
        .and_then(|i| all.get(i).copied())
}

/// The enabled modules of one registry snapshot, as the registries of
/// services and plugins filter them. [`ModuleName::CORE`] is always enabled
/// and comes first.
#[derive(Debug, Clone, Copy)]
pub struct ModuleFilter<'a> {
    module_list: &'a [ModuleName],
}

impl<'a> ModuleFilter<'a> {
    /// A filter for `module_list` (enabled modules in weight order).
    #[must_use]
    pub fn new(module_list: &'a [ModuleName]) -> Self {
        Self { module_list }
    }

    /// The rank of a provider: 0 for `core`, then 1 + the position in the
    /// module list. `None` if the module is not enabled.
    #[must_use]
    pub fn rank(&self, module: ModuleName) -> Option<usize> {
        if module.is_core() {
            return Some(0);
        }
        self.module_list
            .iter()
            .position(|m| *m == module)
            .map(|i| i + 1)
    }

    /// True if items of `module` are active.
    #[must_use]
    pub fn is_enabled(&self, module: ModuleName) -> bool {
        self.rank(module).is_some()
    }
}

/// Declares the module that this crate implements. Put it once in `lib.rs`.
///
/// ```
/// rupal_hook::module!("my_module", dependencies = ["node", "user"]);
/// ```
///
/// The `#[hook]` macro reads the module name from the constant that this
/// macro defines (`crate::__RUPAL_MODULE`). So a crate name and a Drupal
/// module name can differ (for example crate `rupal-node`, module `node`).
#[macro_export]
macro_rules! module {
    ($name:literal $(, dependencies = [$($dep:literal),* $(,)?])? $(,)?) => {
        #[doc(hidden)]
        #[allow(clippy::panic)]
        pub const __RUPAL_MODULE: $crate::ModuleName = match $crate::ModuleName::from_static($name) {
            ::core::result::Result::Ok(name) => name,
            ::core::result::Result::Err(()) => ::core::panic!(
                "rupal_hook::module!: invalid machine name (use a-z, 0-9, _; start with a letter; max 50)"
            ),
        };

        $crate::__private::inventory::submit! {
            $crate::ModuleInfo {
                name: __RUPAL_MODULE,
                dependencies: &[$($($dep),*)?],
            }
        }
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn machine_names() {
        assert!(is_machine_name("node"));
        assert!(is_machine_name("spike_a2"));
        assert!(!is_machine_name(""));
        assert!(!is_machine_name("2fa"));
        assert!(!is_machine_name("Node"));
        assert!(!is_machine_name("my-module"));
        assert!(!is_machine_name(&"a".repeat(51)));
        assert!(is_machine_name(&"a".repeat(50)));
    }
}
