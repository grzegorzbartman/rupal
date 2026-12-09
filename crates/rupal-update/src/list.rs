//! Pending updates and their order: `update_get_update_list()`,
//! `update_resolve_dependencies()` (`core/includes/update.inc`) and
//! `UpdateRegistry::getPendingUpdateFunctions()`.

use std::collections::BTreeSet;

use indexmap::IndexMap;
use rupal_component::graph::search_and_sort;

use crate::UpdateError;
use crate::bookkeeping::{CORE_MINIMUM_SCHEMA_VERSION, SCHEMA_UNINSTALLED};
use crate::registry::Registry;

/// The update list of one module (`update_get_update_list()[$module]`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ModuleUpdates {
    /// `pending`: N => `"N - description"`.
    pub pending: IndexMap<i64, String>,
    /// `start`: the first pending N.
    pub start: Option<i64>,
    /// `warning` (HTML).
    pub warning: Option<String>,
}

/// A notice of `update_get_update_list()` (PHP: messenger warning and a
/// `system` log notice).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListNotice {
    /// The module.
    pub module: String,
    /// The text (HTML, as PHP renders `%name`).
    pub message: String,
}

/// The site facts that the lists need.
#[derive(Debug, Clone)]
pub struct SiteExtensions {
    /// Enabled modules (`core.extension:module`, module list order; the
    /// profile is one of them).
    pub modules: Vec<String>,
    /// Enabled themes.
    pub themes: Vec<String>,
    /// Extensions that exist in the code base (enabled or not).
    pub known: BTreeSet<String>,
}

/// `update_get_update_list()`: `system` first, then the modules in
/// `system.schema` order.
#[must_use]
pub fn update_get_update_list(
    registry: &Registry,
    installed: &IndexMap<String, i64>,
    site: &SiteExtensions,
    notices: &mut Vec<ListNotice>,
) -> IndexMap<String, ModuleUpdates> {
    let mut ret: IndexMap<String, ModuleUpdates> = IndexMap::new();
    ret.insert("system".into(), ModuleUpdates::default());
    for (module, &schema_version) in installed {
        if schema_version == SCHEMA_UNINSTALLED {
            continue;
        }
        if !site.known.contains(module) {
            notices.push(ListNotice {
                module: module.clone(),
                message: format!("Module <em class=\"placeholder\">{module}</em> has an entry in the system.schema key/value storage, but is missing from your site. <a href=\"https://www.drupal.org/node/3137656\">More information about this error</a>."),
            });
            continue;
        }
        if !site.modules.iter().any(|m| m == module) {
            notices.push(ListNotice {
                module: module.clone(),
                message: format!("Module <em class=\"placeholder\">{module}</em> has an entry in the system.schema key/value storage, but is not installed. <a href=\"https://www.drupal.org/node/3137656\">More information about this error</a>."),
            });
            continue;
        }
        if schema_version < CORE_MINIMUM_SCHEMA_VERSION {
            ret.entry(module.clone()).or_default().warning = Some(format!(
                "<em>{module}</em> module cannot be updated. Its schema version is {schema_version}, which is from an earlier major release of Drupal. See the <a href=\"https://www.drupal.org/docs/upgrading-drupal\">Upgrading Drupal guide</a>."
            ));
            continue;
        }
        let updates = registry.available_updates(module);
        if updates.is_empty() {
            continue;
        }
        if updates.contains(&CORE_MINIMUM_SCHEMA_VERSION) {
            ret.entry(module.clone()).or_default().warning = Some(format!(
                "<em>{module}</em> module cannot be updated. It contains an update numbered as {CORE_MINIMUM_SCHEMA_VERSION} which is reserved for the earliest installation of a module in Drupal 8.x, before any updates. In order to update <em>{module}</em> module, you will need to download a version of the module with valid updates."
            ));
            continue;
        }
        for update in updates {
            if update > schema_version {
                let description = registry
                    .update(module, update)
                    .map_or("", |u| u.description);
                let entry = ret.entry(module.clone()).or_default();
                entry
                    .pending
                    .insert(update, format!("{update} - {description}"));
                if entry.start.is_none() {
                    entry.start = Some(update);
                }
            }
        }
    }
    if ret
        .get("system")
        .is_some_and(|s| s.pending.is_empty() && s.start.is_none() && s.warning.is_none())
    {
        ret.shift_remove("system");
    }
    ret
}

/// `DbUpdateController::getModuleUpdates()` / drush `getUpdateList()`:
/// module => start.
#[must_use]
pub fn starting_updates(list: &IndexMap<String, ModuleUpdates>) -> IndexMap<String, i64> {
    list.iter()
        .filter_map(|(m, u)| u.start.filter(|s| *s != 0).map(|s| (m.clone(), s)))
        .collect()
}

/// One update of the resolved order (`update_resolve_dependencies()`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedUpdate {
    /// `<module>_update_<number>`.
    pub function: String,
    /// The module.
    pub module: String,
    /// N.
    pub number: i64,
    /// `allowed`: FALSE when the update or one it depends on is missing.
    pub allowed: bool,
    /// `missing_dependencies`.
    pub missing_dependencies: Vec<String>,
    /// `reverse_paths` keys: the updates this one depends on (the batch's
    /// dependency map).
    pub depends_on: Vec<String>,
}

#[derive(Debug, Clone)]
struct Vertex {
    module: String,
    number: i64,
}

/// `update_get_update_function_list()`.
fn update_function_list(
    registry: &Registry,
    starting: &IndexMap<String, i64>,
) -> IndexMap<String, IndexMap<i64, String>> {
    let mut out = IndexMap::new();
    for (module, &version) in starting {
        let mut functions = IndexMap::new();
        let updates = registry.available_updates(module);
        if let Some(&max) = updates.iter().max()
            && version <= max
        {
            for u in updates {
                if u >= version {
                    functions.insert(u, format!("{module}_update_{u}"));
                }
            }
        }
        out.insert(module.clone(), functions);
    }
    out
}

type Graph = IndexMap<String, IndexMap<String, bool>>;

fn edge(graph: &mut Graph, from: &str, to: &str) {
    graph
        .entry(from.to_owned())
        .or_default()
        .insert(to.to_owned(), true);
}

/// `update_build_dependency_graph()`.
fn build_dependency_graph(
    registry: &Registry,
    installed_modules: &[String],
    functions: &IndexMap<String, IndexMap<i64, String>>,
) -> (Graph, IndexMap<String, Vertex>) {
    let mut graph: Graph = IndexMap::new();
    let mut data: IndexMap<String, Vertex> = IndexMap::new();
    let mut max_system_update = 0;
    let mut min_non_system: IndexMap<String, i64> = IndexMap::new();
    for (module, list) in functions {
        let mut previous: Option<&String> = None;
        for (&number, function) in list {
            if let Some(p) = previous {
                edge(&mut graph, p, function);
            }
            previous = Some(function);
            graph.entry(function.clone()).or_default();
            data.insert(
                function.clone(),
                Vertex {
                    module: module.clone(),
                    number,
                },
            );
            if module == "system" {
                max_system_update = max_system_update.max(number);
            } else {
                let m = min_non_system.entry(module.clone()).or_insert(i64::MAX);
                *m = (*m).min(number);
            }
        }
    }
    let mut system_depends_on_others = false;
    let deps = registry.retrieve_dependencies(installed_modules);
    let vertices: Vec<(String, Vertex)> =
        data.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
    for (function, v) in vertices {
        if let Some(list) = deps.get(&(v.module.clone(), v.number))
            && !list.is_empty()
        {
            if v.module == "system" {
                system_depends_on_others = true;
            }
            for (dm, &dn) in list {
                let dependency = format!("{dm}_update_{dn}");
                edge(&mut graph, &dependency, &function);
                data.insert(
                    dependency,
                    Vertex {
                        module: dm.clone(),
                        number: dn,
                    },
                );
            }
        }
    }
    if max_system_update == 0 {
        return (graph, data);
    }
    let last_system = format!("system_update_{max_system_update}");
    if !system_depends_on_others {
        for (module, min) in &min_non_system {
            edge(&mut graph, &last_system, &format!("{module}_update_{min}"));
        }
        return (graph, data);
    }
    let processed = search_and_sort(graph.clone());
    for (function, v) in &processed {
        let Some(meta) = data.get(function) else {
            continue;
        };
        if meta.module == "system" {
            continue;
        }
        let min_system = v
            .paths
            .keys()
            .filter_map(|d| d.strip_prefix("system_update_"))
            .filter_map(|n| n.parse::<i64>().ok())
            .min();
        match min_system {
            None => edge(&mut graph, &last_system, function),
            Some(n) => {
                let previous = format!("system_update_{}", n - 1);
                if graph.contains_key(&previous) {
                    edge(&mut graph, &previous, function);
                }
            }
        }
    }
    (graph, data)
}

/// `update_resolve_dependencies($starting_updates)`: the updates to run, in
/// order.
#[must_use]
pub fn update_resolve_dependencies(
    registry: &Registry,
    installed_modules: &[String],
    installed_versions: &IndexMap<String, i64>,
    starting: &IndexMap<String, i64>,
) -> Vec<ResolvedUpdate> {
    let functions = update_function_list(registry, starting);
    let (graph, data) = build_dependency_graph(registry, installed_modules, &functions);
    let sorted = search_and_sort(graph);
    // uasort(SortArray::sortByWeightElement): stable, ascending weight.
    let mut order: Vec<(String, i64)> = sorted.iter().map(|(k, v)| (k.clone(), v.weight)).collect();
    order.sort_by_key(|(_, w)| *w);
    // Missing updates disallow everything that depends on them.
    let mut disallowed: IndexMap<String, Vec<String>> = IndexMap::new();
    let mut out = Vec::new();
    for (function, _) in &order {
        let Some(v) = data.get(function) else {
            continue;
        };
        let mut r = ResolvedUpdate {
            function: function.clone(),
            module: v.module.clone(),
            number: v.number,
            allowed: true,
            missing_dependencies: Vec::new(),
            depends_on: Vec::new(),
        };
        let requested = functions
            .get(&r.module)
            .is_some_and(|f| f.contains_key(&r.number));
        let missing = !requested || registry.update(&r.module, r.number).is_none();
        let performed = r.number
            <= installed_versions
                .get(&r.module)
                .copied()
                .unwrap_or(SCHEMA_UNINSTALLED);
        let vertex = sorted.get(function);
        if let Some(missing_deps) = disallowed.get(function) {
            r.allowed = false;
            r.missing_dependencies = missing_deps.clone();
        }
        if missing && !performed {
            r.allowed = false;
            if let Some(v) = vertex {
                for dependent in v.paths.keys() {
                    disallowed
                        .entry(dependent.clone())
                        .or_default()
                        .push(function.clone());
                }
            }
        }
        r.depends_on = vertex
            .map(|v| v.reverse_paths.keys().cloned().collect())
            .unwrap_or_default();
        if requested {
            out.push(r);
        }
    }
    out
}

/// `UpdateRegistry::getPendingUpdateFunctions()` (post updates): the
/// registered post updates of the enabled extensions that are not in
/// `existing_updates`, sorted.
///
/// # Errors
///
/// [`UpdateError::RemovedPostUpdateName`] when a registered post update is
/// also listed in its extension's `hook_removed_post_updates()`.
pub fn pending_post_updates(
    registry: &Registry,
    site: &SiteExtensions,
    existing: &[String],
) -> Result<Vec<String>, UpdateError> {
    let enabled: BTreeSet<&str> = site
        .modules
        .iter()
        .chain(site.themes.iter())
        .map(String::as_str)
        .collect();
    let mut available = Vec::new();
    for p in registry.all_post_updates() {
        if !enabled.contains(p.extension) {
            continue;
        }
        let function = p.function();
        if registry
            .removed_post_updates(p.extension)
            .iter()
            .any(|(f, _)| *f == function)
        {
            return Err(UpdateError::RemovedPostUpdateName(function));
        }
        available.push(function);
    }
    available.sort();
    let existing: BTreeSet<&str> = existing.iter().map(String::as_str).collect();
    Ok(available
        .into_iter()
        .filter(|f| !existing.contains(f.as_str()))
        .collect())
}
