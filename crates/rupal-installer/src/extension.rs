//! Extension discovery for the installer (`ExtensionDiscovery`): the declared
//! core extensions of `rupal-extension` (modules,
//! themes and profiles), the
//! dependency closure and the install order of `install_profile_modules()`.

use std::collections::BTreeMap;
use std::path::PathBuf;

use indexmap::IndexMap;
use rupal_component::graph::search_and_sort;

use crate::InstallError;

/// The kind of an extension.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExtensionKind {
    /// A module (`core/modules/<name>`).
    Module,
    /// A theme (`core/themes/<name>`).
    Theme,
    /// An install profile (`core/profiles/<name>`).
    Profile,
}

/// One extension: the parts of its info the installer reads.
#[derive(Debug, Clone)]
pub struct Extension {
    /// The machine name.
    pub name: String,
    /// The kind.
    pub kind: ExtensionKind,
    /// The extension's declared path (`core/modules/node`, PHP's
    /// `Extension::getPath()`; a data value, nothing is read below it).
    pub path: PathBuf,
    /// The path of the info file relative to the Drupal root
    /// (`Extension::getPathname()`, a data value).
    pub info_path: String,
    /// `required: true`.
    pub required: bool,
    /// `hidden: true`.
    pub hidden: bool,
    /// `dependencies` (module names, without `drupal:` and version constraints).
    pub dependencies: Vec<String>,
    /// Profiles: `install`.
    pub install: Vec<String>,
    /// Profiles: `themes` (default `[stark]`).
    pub themes: Vec<String>,
    /// `container_rebuild_required: true`.
    pub container_rebuild_required: bool,
    /// `name` (the human-readable name).
    pub label: String,
    /// The whole info file.
    pub info: rupal_php_compat::PhpArray,
}

use rupal_extension::dependency_name;

/// All declared extensions by machine name.
#[derive(Debug, Clone, Default)]
pub struct ExtensionList {
    extensions: BTreeMap<String, Extension>,
}

impl ExtensionList {
    /// The declared core extensions that
    /// `ExtensionDiscovery` finds while a profile installs
    /// (`core/{modules,themes,profiles}`, sub-modules of modules; not the
    /// extensions inside a profile's own folder, and not extensions outside
    /// core), with their declared paths. Nothing is read from a Drupal root.
    #[must_use]
    pub fn declared() -> Self {
        let mut extensions = BTreeMap::new();
        for e in rupal_extension::core() {
            // `core/profiles/demo_umami/themes/umami`: PHP scans a profile's
            // folder only for the active profile; the module graph (and so
            // the install order) of other profiles must not see them.
            if let rupal_extension::ExtensionPath::Core(p) = e.path
                && p.starts_with("profiles/")
                && p.matches('/').count() > 1
            {
                continue;
            }
            let kind = match e.kind {
                rupal_extension::ExtensionKind::Module => ExtensionKind::Module,
                rupal_extension::ExtensionKind::Theme => ExtensionKind::Theme,
                rupal_extension::ExtensionKind::Profile => ExtensionKind::Profile,
                rupal_extension::ExtensionKind::ThemeEngine => continue,
            };
            let names = |key: &str| -> Vec<String> {
                e.info_get(key)
                    .map(|v| v.strings().into_iter().map(dependency_name).collect())
                    .unwrap_or_default()
            };
            let themes = if kind == ExtensionKind::Profile && e.info_get("themes").is_none() {
                vec!["stark".to_owned()]
            } else {
                names("themes")
            };
            let rel = e.drupal_path();
            extensions.insert(
                e.name.to_owned(),
                Extension {
                    name: e.name.to_owned(),
                    kind,
                    path: PathBuf::from(&rel),
                    info_path: e.pathname(),
                    required: e.required(),
                    hidden: e.hidden(),
                    dependencies: names("dependencies"),
                    install: names("install"),
                    themes,
                    container_rebuild_required: e.info_flag("container_rebuild_required"),
                    label: e.label().to_owned(),
                    info: e.info_array(),
                },
            );
        }
        Self { extensions }
    }

    /// One extension.
    #[must_use]
    pub fn get(&self, name: &str) -> Option<&Extension> {
        self.extensions.get(name)
    }

    /// The extensions of one kind, sorted by name.
    pub fn of_kind(&self, kind: ExtensionKind) -> impl Iterator<Item = &Extension> {
        self.extensions.values().filter(move |e| e.kind == kind)
    }

    fn require(&self, name: &str) -> Result<&Extension, InstallError> {
        self.get(name)
            .ok_or_else(|| InstallError::Data(format!("unknown extension {name:?}")))
    }

    /// `ModuleHandler::buildModuleDependencies()` over the module list of an
    /// install of `profile`: the core modules in name order, then the profile
    /// (`ModuleExtensionList::doScanExtensions()`).
    #[must_use]
    pub fn module_graph(&self, profile: &str) -> ModuleGraph {
        let mut vertices: Vec<(String, Vec<String>)> = self
            .of_kind(ExtensionKind::Module)
            .map(|e| (e.name.clone(), e.dependencies.clone()))
            .collect();
        if let Some(p) = self.get(profile) {
            vertices.push((p.name.clone(), p.dependencies.clone()));
        }
        ModuleGraph::search_and_sort(&vertices)
    }

    /// The modules of `install_profile_modules()` for `profile`, in PHP's
    /// install order: `install_profile_info()` (`install`, then the required
    /// modules, then `dependencies`), the database driver module in front,
    /// each module's `requires` appended; required modules first, each group
    /// by descending graph weight (`arsort()`, stable).
    ///
    /// # Errors
    ///
    /// An unknown profile or module.
    pub fn profile_modules(
        &self,
        profile: &str,
        driver_module: Option<&str>,
    ) -> Result<Vec<String>, InstallError> {
        let p = self.require(profile)?;
        let mut info_install: Vec<String> = p.install.clone();
        info_install.extend(
            self.of_kind(ExtensionKind::Module)
                .filter(|e| e.required)
                .map(|e| e.name.clone()),
        );
        info_install.extend(p.dependencies.iter().cloned());
        let mut modules: Vec<String> = Vec::new();
        for m in info_install {
            if !modules.contains(&m) {
                modules.push(m);
            }
        }
        if let Some(d) = driver_module {
            modules.insert(0, d.to_owned());
        }
        let graph = self.module_graph(profile);
        let snapshot = modules.clone();
        for m in &snapshot {
            self.require(m)?;
            modules.extend(graph.requires(m).iter().cloned());
        }
        let mut required: Vec<String> = Vec::new();
        let mut non_required: Vec<String> = Vec::new();
        for m in modules {
            if required.contains(&m) || non_required.contains(&m) {
                continue;
            }
            if self.require(&m)?.required {
                required.push(m);
            } else {
                non_required.push(m);
            }
        }
        // arsort(): descending weight; PHP's sort is stable.
        required.sort_by_key(|m| std::cmp::Reverse(graph.weight(m)));
        non_required.sort_by_key(|m| std::cmp::Reverse(graph.weight(m)));
        let mut order = required;
        order.extend(non_required);
        if let Some(d) = driver_module
            && let Some(pos) = order.iter().position(|m| m == d)
        {
            let d = order.remove(pos);
            order.insert(0, d);
        }
        Ok(order)
    }

    /// The batches of `install_profile_modules()`: groups of up to
    /// `core.multi_module_install_batch_size` (20) modules; a module with
    /// `container_rebuild_required` is alone in its group.
    #[must_use]
    pub fn install_batches(&self, modules: &[String]) -> Vec<Vec<String>> {
        let mut groups: Vec<Vec<String>> = vec![Vec::new()];
        for m in modules {
            let rebuild = self.get(m).is_some_and(|e| e.container_rebuild_required);
            if rebuild && groups.last().is_some_and(|g| !g.is_empty()) {
                groups.push(Vec::new());
            }
            if let Some(g) = groups.last_mut() {
                g.push(m.clone());
                if g.len() == 20 || rebuild {
                    groups.push(Vec::new());
                }
            }
        }
        groups.retain(|g| !g.is_empty());
        groups
    }
}

/// The result of `Graph::searchAndSort()` on the module dependency graph:
/// `requires` (the `paths` of a vertex, in discovery order) and `sort` (the
/// vertex weight).
#[derive(Debug, Clone, Default)]
pub struct ModuleGraph {
    paths: BTreeMap<String, Vec<String>>,
    reverse_paths: BTreeMap<String, Vec<String>>,
    weights: BTreeMap<String, i64>,
}

impl ModuleGraph {
    /// `Graph::searchAndSort()` (`rupal_component::graph`) over
    /// `(vertex, edges)` in the given order.
    #[must_use]
    pub fn search_and_sort(vertices: &[(String, Vec<String>)]) -> Self {
        let mut graph: IndexMap<String, IndexMap<String, bool>> = IndexMap::new();
        for (v, edges) in vertices {
            graph.insert(v.clone(), edges.iter().map(|e| (e.clone(), true)).collect());
        }
        let sorted = search_and_sort(graph);
        let mut paths = BTreeMap::new();
        let mut reverse_paths = BTreeMap::new();
        let mut weights = BTreeMap::new();
        for (v, data) in sorted {
            paths.insert(v.clone(), data.paths.keys().cloned().collect());
            reverse_paths.insert(v.clone(), data.reverse_paths.keys().cloned().collect());
            weights.insert(v, data.weight);
        }
        Self {
            paths,
            reverse_paths,
            weights,
        }
    }

    /// `$module->requires`: all dependencies, direct and indirect.
    #[must_use]
    pub fn requires(&self, module: &str) -> &[String] {
        self.paths.get(module).map_or(&[], Vec::as_slice)
    }

    /// `$module->required_by`: all modules that need `module`, directly or
    /// indirectly (the reverse paths, in discovery order).
    #[must_use]
    pub fn required_by(&self, module: &str) -> &[String] {
        self.reverse_paths.get(module).map_or(&[], Vec::as_slice)
    }

    /// `$module->sort`.
    #[must_use]
    pub fn weight(&self, module: &str) -> i64 {
        self.weights.get(module).copied().unwrap_or(0)
    }
}
