//! Extension definitions as Rust declarations.
//!
//! Drupal describes an extension with YAML files next to its code:
//! `*.info.yml`, `*.routing.yml`, `*.permissions.yml`, `*.links.*.yml`,
//! `*.breakpoints.yml`, `*.ckeditor5.yml`, `*.icons.yml`, SDC metadata and the
//! cache bins of `*.services.yml`. Rupal reads none of these files. Each
//! extension is one [`Extension`] constant:
//!
//! - the core extensions of Drupal 12.0.0-rc1 (75 modules, themes and
//!   profiles) are in this crate (`src/defs/<name>.rs`), with the same
//!   names and values as Drupal (route names, paths, requirements,
//!   permission machine names and titles, menu link IDs, parents and
//!   weights, extension names and dependencies);
//! - a module crate outside core registers its own with [`register!`].
//!
//! The readers ask the registry: [`find`], [`all`], [`of_kind`].
//!
//! Typed where the readers use the parts (names, paths, requirements,
//! permission titles); free-form PHP arrays (route defaults and options, link
//! definitions, info keys) are [`Val`] constants, so the readers keep PHP's
//! array semantics. The opt-in oracle test `tests/oracle.rs` compares every
//! declaration with Drupal's YAML when `RUPAL_DRUPAL_ROOT` is set.

// `Val` lives in rupal-php-compat (shared with other declarations); re-exported for the definitions.
pub use rupal_php_compat::val;

mod defs;

use std::sync::OnceLock;

use rupal_php_compat::PhpArray;
pub use val::{Pairs, Val};

#[doc(hidden)]
pub mod __private {
    pub use inventory;
}

/// The version that `version: VERSION` in an info file stands for
/// (`\Drupal::VERSION`).
pub const DRUPAL_VERSION: &str = "12.0.0-rc1";

/// Core modules that are not part of Rupal's product: they only serve a site that runs PHP Drupal.
/// `announcements_feed` shows drupal.org's announcements about PHP Drupal.
/// On a site on Rupal's themes they are not installed by `site:install`,
/// refused by `pm:install`, skipped by recipes and hidden on the module
/// list while not installed. The legacy Drupal-theme path keeps them
/// (parity with PHP).
pub const NOT_IN_RUPAL: &[&str] = &["announcements_feed"];

/// The kind of an extension (`type:` of the info file).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ExtensionKind {
    /// `type: module`.
    Module,
    /// `type: theme`.
    Theme,
    /// `type: profile` (an install profile is a module of the module list).
    Profile,
    /// `type: theme_engine`.
    ThemeEngine,
}

impl ExtensionKind {
    /// The `type:` value.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Module => "module",
            Self::Theme => "theme",
            Self::Profile => "profile",
            Self::ThemeEngine => "theme_engine",
        }
    }
}

/// Where Drupal keeps an extension. The path is data (PHP's
/// `Extension::getPath()`: URLs of assets, `system.*.files`); Rupal reads no
/// file there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExtensionPath {
    /// Below the `core` directory of the Drupal root (`modules/node`).
    Core(&'static str),
    /// Below the Drupal root (`modules/contrib/foo`).
    Root(&'static str),
}

/// Where a route comes from (the discovery that PHP's router builder uses).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RouteSource {
    /// The extension's routing file (`YamlRouteDiscovery`).
    #[default]
    Static,
    /// A `#[Route]` attribute of a controller or form class.
    Attribute,
    /// An entity route provider or a route callback (`RoutingEvents::DYNAMIC`).
    Dynamic,
}

/// One route (`Symfony\Component\Routing\Route` as `YamlRouteDiscovery`
/// builds it). Requirements are strings as PHP converts them.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Route {
    /// The route name (`entity.node.canonical`).
    pub name: &'static str,
    /// The path pattern (`/node/{node}`).
    pub path: &'static str,
    /// `defaults`.
    pub defaults: Pairs,
    /// `requirements`.
    pub requirements: &'static [(&'static str, &'static str)],
    /// `options`.
    pub options: Pairs,
    /// `host` (empty: none).
    pub host: &'static str,
    /// `schemes`.
    pub schemes: &'static [&'static str],
    /// `methods` (empty: all).
    pub methods: &'static [&'static str],
    /// `condition` (empty: none).
    pub condition: &'static str,
    /// The discovery.
    pub source: RouteSource,
}

impl Route {
    /// A route with no name and path; fill the rest with `..Route::DEFAULT`.
    pub const DEFAULT: Self = Self {
        name: "",
        path: "",
        defaults: &[],
        requirements: &[],
        options: &[],
        host: "",
        schemes: &[],
        methods: &[],
        condition: "",
        source: RouteSource::Static,
    };

    /// `defaults` as a PHP array.
    #[must_use]
    pub fn defaults_array(&self) -> PhpArray {
        val::to_array(self.defaults)
    }

    /// `options` as a PHP array.
    #[must_use]
    pub fn options_array(&self) -> PhpArray {
        val::to_array(self.options)
    }
}

/// A route alias (`alias:` entry of a routing file).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RouteAlias {
    /// The alias name.
    pub name: &'static str,
    /// The route it points to.
    pub target: &'static str,
    /// `deprecated: {package, version, message}`.
    pub deprecated: Option<(&'static str, &'static str, &'static str)>,
}

/// One static permission (`*.permissions.yml` entry).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Permission {
    /// The machine name (`access content`).
    pub name: &'static str,
    /// `title`.
    pub title: &'static str,
    /// `description`.
    pub description: Option<&'static str>,
    /// `restrict access: true`.
    pub restrict_access: bool,
}

impl Permission {
    /// The definition as `PermissionHandler::buildPermissionsYaml()` reads
    /// it: `title`, then `description` and `restrict access` when set.
    #[must_use]
    pub fn to_array(&self) -> PhpArray {
        let mut a = PhpArray::new();
        a.insert("title", rupal_php_compat::Value::str(self.title));
        if let Some(d) = self.description {
            a.insert("description", rupal_php_compat::Value::str(d));
        }
        if self.restrict_access {
            a.insert("restrict access", rupal_php_compat::Value::Bool(true));
        }
        a
    }
}

/// A plugin definition of a YAML discovery: menu links, local tasks and
/// actions, contextual links, breakpoints, CKEditor 5 plugins, icon packs.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Definition {
    /// The plugin ID (the top-level key of the YAML file).
    pub id: &'static str,
    /// The definition.
    pub def: Pairs,
}

impl Definition {
    /// The definition as a PHP array.
    #[must_use]
    pub fn to_array(&self) -> PhpArray {
        val::to_array(self.def)
    }
}

/// A single-directory component: its metadata (`*.component.yml`, without
/// `$schema`) and its folder.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Component {
    /// The machine name (`badge`).
    pub name: &'static str,
    /// The folder, relative to the extension (`components/badge`).
    pub dir: &'static str,
    /// The metadata.
    pub def: Pairs,
}

/// How an extension implements `hook_help()`
/// (`ModuleHandler::hasImplementations('help', $module)`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HelpHook {
    /// A `<module>_help()` function.
    Function,
    /// A `#[Hook('help')]` method of this class (short name).
    Class(&'static str),
}

/// A `#[RemoveHook]` attribute: the extension removes another module's hook
/// implementation while it is installed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RemovedHook {
    /// The hook (`help`).
    pub hook: &'static str,
    /// The class of the removed implementation (short name).
    pub class: &'static str,
    /// The method.
    pub method: &'static str,
}

/// All definitions of one extension.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Extension {
    /// The machine name.
    pub name: &'static str,
    /// The kind.
    pub kind: ExtensionKind,
    /// Where Drupal keeps it.
    pub path: ExtensionPath,
    /// The info file, keys in file order.
    pub info: Pairs,
    /// Routes: the routing file, then attribute and dynamic routes.
    pub routes: &'static [Route],
    /// Route aliases.
    pub route_aliases: &'static [RouteAlias],
    /// `route_callbacks` of the routing file (PHP callables; Rupal ports
    /// each one as a Rust route subscriber).
    pub route_callbacks: &'static [&'static str],
    /// Static permissions, in file order.
    pub permissions: &'static [Permission],
    /// `permission_callbacks` (PHP callables; each one is ported in Rust).
    pub permission_callbacks: &'static [&'static str],
    /// Menu links.
    pub menu_links: &'static [Definition],
    /// Local tasks.
    pub local_tasks: &'static [Definition],
    /// Local actions.
    pub local_actions: &'static [Definition],
    /// Contextual links.
    pub contextual_links: &'static [Definition],
    /// Breakpoints.
    pub breakpoints: &'static [Definition],
    /// CKEditor 5 plugin definitions.
    pub ckeditor5_plugins: &'static [Definition],
    /// Icon packs.
    pub icon_packs: &'static [Definition],
    /// Single-directory components.
    pub components: &'static [Component],
    /// Cache bins (services tagged `cache.bin`): `removeCacheBins()`.
    pub cache_bins: &'static [&'static str],
    /// The `hook_help()` implementation.
    pub help: Option<HelpHook>,
    /// `#[RemoveHook]` attributes.
    pub removed_hooks: &'static [RemovedHook],
}

impl Extension {
    /// An extension with info only; add the other parts with the `with_*`
    /// methods.
    #[must_use]
    pub const fn new(
        name: &'static str,
        kind: ExtensionKind,
        path: ExtensionPath,
        info: Pairs,
    ) -> Self {
        Self {
            name,
            kind,
            path,
            info,
            routes: &[],
            route_aliases: &[],
            route_callbacks: &[],
            permissions: &[],
            permission_callbacks: &[],
            menu_links: &[],
            local_tasks: &[],
            local_actions: &[],
            contextual_links: &[],
            breakpoints: &[],
            ckeditor5_plugins: &[],
            icon_packs: &[],
            components: &[],
            cache_bins: &[],
            help: None,
            removed_hooks: &[],
        }
    }

    /// Sets the routes.
    #[must_use]
    pub const fn with_routes(mut self, routes: &'static [Route]) -> Self {
        self.routes = routes;
        self
    }

    /// Sets the route aliases.
    #[must_use]
    pub const fn with_route_aliases(mut self, aliases: &'static [RouteAlias]) -> Self {
        self.route_aliases = aliases;
        self
    }

    /// Sets the route callbacks.
    #[must_use]
    pub const fn with_route_callbacks(mut self, callbacks: &'static [&'static str]) -> Self {
        self.route_callbacks = callbacks;
        self
    }

    /// Sets the permissions.
    #[must_use]
    pub const fn with_permissions(mut self, permissions: &'static [Permission]) -> Self {
        self.permissions = permissions;
        self
    }

    /// Sets the permission callbacks.
    #[must_use]
    pub const fn with_permission_callbacks(mut self, callbacks: &'static [&'static str]) -> Self {
        self.permission_callbacks = callbacks;
        self
    }

    /// Sets the menu links.
    #[must_use]
    pub const fn with_menu_links(mut self, links: &'static [Definition]) -> Self {
        self.menu_links = links;
        self
    }

    /// Sets the local tasks.
    #[must_use]
    pub const fn with_local_tasks(mut self, tasks: &'static [Definition]) -> Self {
        self.local_tasks = tasks;
        self
    }

    /// Sets the local actions.
    #[must_use]
    pub const fn with_local_actions(mut self, actions: &'static [Definition]) -> Self {
        self.local_actions = actions;
        self
    }

    /// Sets the contextual links.
    #[must_use]
    pub const fn with_contextual_links(mut self, links: &'static [Definition]) -> Self {
        self.contextual_links = links;
        self
    }

    /// Sets the breakpoints.
    #[must_use]
    pub const fn with_breakpoints(mut self, breakpoints: &'static [Definition]) -> Self {
        self.breakpoints = breakpoints;
        self
    }

    /// Sets the CKEditor 5 plugin definitions.
    #[must_use]
    pub const fn with_ckeditor5_plugins(mut self, plugins: &'static [Definition]) -> Self {
        self.ckeditor5_plugins = plugins;
        self
    }

    /// Sets the icon packs.
    #[must_use]
    pub const fn with_icon_packs(mut self, packs: &'static [Definition]) -> Self {
        self.icon_packs = packs;
        self
    }

    /// Sets the components.
    #[must_use]
    pub const fn with_components(mut self, components: &'static [Component]) -> Self {
        self.components = components;
        self
    }

    /// Sets the cache bins.
    #[must_use]
    pub const fn with_cache_bins(mut self, bins: &'static [&'static str]) -> Self {
        self.cache_bins = bins;
        self
    }

    /// Sets the `hook_help()` implementation.
    #[must_use]
    pub const fn with_help(mut self, help: HelpHook) -> Self {
        self.help = Some(help);
        self
    }

    /// Sets the `#[RemoveHook]` attributes.
    #[must_use]
    pub const fn with_removed_hooks(mut self, hooks: &'static [RemovedHook]) -> Self {
        self.removed_hooks = hooks;
        self
    }

    /// The path relative to the Drupal root (`core/modules/node`).
    #[must_use]
    pub fn drupal_path(&self) -> String {
        match self.path {
            ExtensionPath::Core(p) => ["core", p].join("/"),
            ExtensionPath::Root(p) => p.to_owned(),
        }
    }

    /// PHP's `Extension::getPathname()`: the info file's path relative to
    /// the Drupal root (a data value, for example in `system.*.files`).
    #[must_use]
    pub fn pathname(&self) -> String {
        format!("{}/{}.info.yml", self.drupal_path(), self.name)
    }

    /// One key of the info file.
    #[must_use]
    pub fn info_get(&self, key: &str) -> Option<&'static Val> {
        val::get(self.info, key)
    }

    /// A string key of the info file.
    #[must_use]
    pub fn info_str(&self, key: &str) -> Option<&'static str> {
        self.info_get(key).and_then(Val::as_str)
    }

    /// `name` (the human-readable name), or the machine name.
    #[must_use]
    pub fn label(&self) -> &'static str {
        self.info_str("name").unwrap_or(self.name)
    }

    /// True if `key` is `true`.
    #[must_use]
    pub fn info_flag(&self, key: &str) -> bool {
        self.info_get(key).and_then(Val::as_bool) == Some(true)
    }

    /// `required: true`.
    #[must_use]
    pub fn required(&self) -> bool {
        self.info_flag("required")
    }

    /// `hidden: true`.
    #[must_use]
    pub fn hidden(&self) -> bool {
        self.info_flag("hidden")
    }

    /// `dependencies` as written (`drupal:text`).
    #[must_use]
    pub fn dependencies(&self) -> Vec<&'static str> {
        self.info_get("dependencies")
            .map(Val::strings)
            .unwrap_or_default()
    }

    /// `dependencies` as machine names
    /// (`Dependency::createFromString()->getName()`: `drupal:text (>=8)` →
    /// `text`).
    #[must_use]
    pub fn dependency_names(&self) -> Vec<String> {
        self.dependencies()
            .into_iter()
            .map(dependency_name)
            .collect()
    }

    /// The info file as a PHP array.
    #[must_use]
    pub fn info_array(&self) -> PhpArray {
        val::to_array(self.info)
    }

    /// True if the extension declares static permissions.
    #[must_use]
    pub fn provides_permissions(&self) -> bool {
        !self.permissions.is_empty()
    }
}

/// `Dependency::createFromString()->getName()`: `drupal:text (>=8)` → `text`.
#[must_use]
pub fn dependency_name(d: &str) -> String {
    let d = d.split_once(':').map_or(d, |(_, n)| n);
    d.split(['(', ' '])
        .next()
        .unwrap_or_default()
        .trim()
        .to_owned()
}

/// A registration of an extension outside this crate (made by [`register!`]).
#[derive(Debug)]
pub struct Registration(pub &'static Extension);

inventory::collect!(Registration);

/// Registers the definitions of an extension that a crate outside core
/// provides. Put it once in the crate, next to `rupal_hook::module!`:
///
/// ```
/// use rupal_extension::{Extension, ExtensionKind, ExtensionPath, Val};
///
/// const MY_MODULE: Extension = Extension::new(
///     "my_module",
///     ExtensionKind::Module,
///     ExtensionPath::Root("modules/custom/my_module"),
///     &[("name", Val::Str("My module")), ("type", Val::Str("module"))],
/// );
/// rupal_extension::register!(MY_MODULE);
/// ```
///
/// A registration with the name of a core extension replaces it.
#[macro_export]
macro_rules! register {
    ($extension:expr) => {
        $crate::__private::inventory::submit! {
            $crate::Registration(&$extension)
        }
    };
}

/// All extensions: core, then the registered ones (a registration replaces
/// the core extension of the same name), sorted by machine name.
#[must_use]
pub fn all() -> &'static [&'static Extension] {
    static ALL: OnceLock<Vec<&'static Extension>> = OnceLock::new();
    ALL.get_or_init(|| {
        let mut all: Vec<&'static Extension> = defs::CORE.to_vec();
        for r in inventory::iter::<Registration> {
            all.retain(|e| e.name != r.0.name);
            all.push(r.0);
        }
        all.sort_by_key(|e| e.name);
        all
    })
}

/// The extensions of core only (Drupal 12.0.0-rc1), in name order.
#[must_use]
pub fn core() -> &'static [&'static Extension] {
    defs::CORE
}

/// One extension by machine name.
#[must_use]
pub fn find(name: &str) -> Option<&'static Extension> {
    let all = all();
    all.binary_search_by(|e| e.name.cmp(name))
        .ok()
        .and_then(|i| all.get(i).copied())
}

/// The extensions of one kind, in name order.
pub fn of_kind(kind: ExtensionKind) -> impl Iterator<Item = &'static Extension> {
    all().iter().copied().filter(move |e| e.kind == kind)
}

/// The path of an extension relative to the Drupal root
/// (`core/modules/node`).
#[must_use]
pub fn path(name: &str) -> Option<String> {
    find(name).map(Extension::drupal_path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn core_extensions_are_sorted_and_unique() {
        let names: Vec<&str> = core().iter().map(|e| e.name).collect();
        let mut sorted = names.clone();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(names, sorted);
        assert_eq!(names.len(), 75);
    }

    #[test]
    fn finds_extensions_and_paths() {
        let node = find("node").unwrap();
        assert_eq!(node.kind, ExtensionKind::Module);
        assert_eq!(node.drupal_path(), "core/modules/node");
        assert_eq!(node.label(), "Node");
        assert!(node.dependency_names().contains(&"text".to_owned()));
        assert_eq!(
            path("umami").as_deref(),
            Some("core/profiles/demo_umami/themes/umami")
        );
        assert!(find("no_such_module").is_none());
        assert!(of_kind(ExtensionKind::Profile).any(|e| e.name == "standard"));
    }

    #[test]
    fn dependency_names_drop_project_and_version() {
        assert_eq!(dependency_name("drupal:text (>=8)"), "text");
        assert_eq!(dependency_name("node"), "node");
    }
}
