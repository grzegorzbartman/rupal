//! Migration plugins (`MigrationPluginManager`, `Migration`): YAML discovery
//! of `<module>/migrations/*.yml` of the installed modules, the definitions
//! without a source plugin left out (`NoSourcePluginDecorator`), the process
//! normalization, the migration dependencies and the dependency order of
//! `createInstances()` (`buildDependencyMigration()`).

use std::cmp::Ordering;
use std::path::Path;

use indexmap::IndexMap;
use rupal_php_compat::{PhpArray, Value};

use crate::error::{MigrateError, Result};
use crate::php;
use crate::site::MigrateSite;

/// One migration (the plugin definition and its derived values).
#[derive(Debug, Clone)]
pub struct Migration {
    /// The plugin ID.
    pub id: String,
    /// `label`.
    pub label: String,
    /// The module that provides the YAML file.
    pub provider: String,
    /// `migration_tags`.
    pub tags: Vec<String>,
    /// `source` (the source plugin configuration).
    pub source: PhpArray,
    /// `process` (not normalized).
    pub process: PhpArray,
    /// `destination` (the destination plugin configuration).
    pub destination: PhpArray,
    /// `idMap` (the ID map plugin configuration).
    pub id_map: PhpArray,
    /// `migration_dependencies.required` (expanded).
    pub required: Vec<String>,
    /// `migration_dependencies.optional` (expanded, with the
    /// `migration_lookup` targets of the process).
    pub optional: Vec<String>,
    /// `requirements`: the required migrations (transitively) of
    /// `createInstances()`.
    pub requirements: Vec<String>,
    /// The whole YAML definition.
    pub definition: PhpArray,
}

fn strings(v: Option<&Value>) -> Vec<String> {
    match v {
        Some(Value::Array(a)) => a.iter().map(|(_, v)| php::strval(v)).collect(),
        Some(Value::String(s)) => vec![String::from_utf8_lossy(s).into_owned()],
        _ => Vec::new(),
    }
}

fn array(v: Option<&Value>) -> PhpArray {
    match v {
        Some(Value::Array(a)) => a.clone(),
        _ => PhpArray::new(),
    }
}

fn yml_files(dir: &Path, out: &mut Vec<std::path::PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut paths: Vec<_> = entries.flatten().map(|e| e.path()).collect();
    paths.sort();
    for p in paths {
        if p.is_dir() {
            yml_files(&p, out);
        } else if p.extension().is_some_and(|e| e == "yml") {
            out.push(p);
        }
    }
}

/// `getProcessNormalized()`: each destination's list of plugin
/// configurations.
///
/// # Errors
///
/// A process entry that is neither a string nor an array.
pub fn normalize_process(
    migration_id: &str,
    process: &PhpArray,
) -> Result<IndexMap<String, Vec<PhpArray>>> {
    let mut out = IndexMap::new();
    for (dest, conf) in process.iter() {
        let dest = php::key_text(dest);
        let list = match conf {
            Value::String(_) => {
                let mut c = PhpArray::new();
                c.insert("plugin", php::s("get"));
                c.insert("source", conf.clone());
                vec![c]
            }
            Value::Array(a) if a.contains_key("plugin") => vec![a.clone()],
            Value::Array(a) => a
                .iter()
                .map(|(_, v)| match v {
                    Value::Array(c) => c.clone(),
                    _ => PhpArray::new(),
                })
                .collect(),
            _ => {
                return Err(MigrateError::migrate(format!(
                    "Invalid process for destination '{dest}' in migration '{migration_id}'"
                )));
            }
        };
        out.insert(dest, list);
    }
    Ok(out)
}

/// `findMigrationDependencies()`.
fn lookup_dependencies(migration_id: &str, process: &PhpArray) -> Vec<String> {
    let mut out = Vec::new();
    let Ok(normalized) = normalize_process(migration_id, process) else {
        return out;
    };
    for pipeline in normalized.values() {
        for conf in pipeline {
            let plugin = conf.get("plugin").map(php::strval).unwrap_or_default();
            if plugin == "migration" || plugin == "migration_lookup" {
                out.extend(strings(conf.get("migration")));
            }
            if plugin == "iterator" || plugin == "sub_process" {
                out.extend(lookup_dependencies(
                    migration_id,
                    &array(conf.get("process")),
                ));
            }
        }
    }
    out
}

fn unique(list: Vec<String>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for s in list {
        if !out.contains(&s) {
            out.push(s);
        }
    }
    out
}

/// The migration definitions of the installed modules, by plugin ID.
///
/// # Errors
///
/// A YAML file that does not parse or has no `id`.
pub fn discover(site: &MigrateSite<'_>) -> Result<IndexMap<String, Migration>> {
    let mut raw_defs: IndexMap<String, (String, PhpArray)> = IndexMap::new();
    for (module, dir) in &site.module_dirs {
        let mut files = Vec::new();
        yml_files(&dir.join("migrations"), &mut files);
        for file in files {
            let raw = std::fs::read(&file)
                .map_err(|e| MigrateError::Other(format!("{}: {e}", file.display())))?;
            let data = rupal_yaml::decode(&raw)
                .map_err(|e| MigrateError::Other(format!("{}: {e}", file.display())))?;
            let Value::Array(def) = data else { continue };
            let Some(id) = def.get("id").map(php::strval).filter(|s| !s.is_empty()) else {
                return Err(MigrateError::Other(format!(
                    "The {} contains no data in the identifier key 'id'.",
                    file.display()
                )));
            };
            // NoSourcePluginDecorator.
            if php::empty(array(def.get("source")).get("plugin")) {
                continue;
            }
            raw_defs.insert(id, (module.clone(), def));
        }
    }
    // alterDefinitions(): the hook sees the definitions without the provider.
    let mut migrations: IndexMap<String, PhpArray> = raw_defs
        .iter()
        .map(|(id, (_, def))| (id.clone(), def.clone()))
        .collect();
    site.hooks
        .invoke_all::<crate::hooks::MigrationPluginsAlter>(
            &mut crate::hooks::MigrationPluginsAlterArgs {
                migrations: &mut migrations,
            },
        );
    let mut defs: IndexMap<String, Migration> = IndexMap::new();
    for (id, def) in migrations {
        let provider = raw_defs
            .get(&id)
            .map(|(m, _)| m.clone())
            .unwrap_or_default();
        defs.insert(id.clone(), from_definition(&id, &provider, def)?);
    }
    Ok(defs)
}

fn from_definition(id: &str, provider: &str, def: PhpArray) -> Result<Migration> {
    let deps = array(def.get("migration_dependencies"));
    let process = array(def.get("process"));
    let required = unique(strings(deps.get("required")));
    let mut optional = strings(deps.get("optional"));
    optional.extend(lookup_dependencies(id, &process));
    Ok(Migration {
        id: id.to_owned(),
        label: def.get("label").map(php::strval).unwrap_or_default(),
        provider: provider.to_owned(),
        tags: strings(def.get("migration_tags")),
        source: array(def.get("source")),
        process,
        destination: array(def.get("destination")),
        id_map: array(def.get("idMap")),
        required,
        optional: unique(optional),
        requirements: Vec::new(),
        definition: def,
    })
}

/// `strnatcmp()`.
pub fn strnatcmp(a: &str, b: &str) -> Ordering {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    let (mut i, mut j) = (0, 0);
    while i < a.len() && j < b.len() {
        if a[i].is_ascii_digit() && b[j].is_ascii_digit() {
            let si = i;
            while i < a.len() && a[i].is_ascii_digit() {
                i += 1;
            }
            let sj = j;
            while j < b.len() && b[j].is_ascii_digit() {
                j += 1;
            }
            let x = std::str::from_utf8(&a[si..i])
                .unwrap_or("0")
                .trim_start_matches('0');
            let y = std::str::from_utf8(&b[sj..j])
                .unwrap_or("0")
                .trim_start_matches('0');
            let o = x.len().cmp(&y.len()).then_with(|| x.cmp(y));
            if o != Ordering::Equal {
                return o;
            }
        } else {
            let o = a[i].cmp(&b[j]);
            if o != Ordering::Equal {
                return o;
            }
            i += 1;
            j += 1;
        }
    }
    (a.len() - i).cmp(&(b.len() - j))
}

/// `expandPluginIds()`: derivatives (`id:*`) and the ID itself.
pub fn expand_ids(defs: &IndexMap<String, Migration>, ids: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    for id in ids {
        let prefix = format!("{id}:");
        out.extend(defs.keys().filter(|k| k.starts_with(&prefix)).cloned());
        if defs.contains_key(id) {
            out.push(id.clone());
        }
    }
    out
}

/// `createInstances($ids)`: the migrations (all of them for an empty
/// list) in dependency order, with their `requirements`.
pub fn create_instances(defs: &IndexMap<String, Migration>, ids: &[String]) -> Vec<Migration> {
    let ids: Vec<String> = if ids.is_empty() {
        defs.keys().cloned().collect()
    } else {
        ids.to_vec()
    };
    let mut migrations: Vec<Migration> = expand_ids(defs, &ids)
        .iter()
        .filter_map(|id| defs.get(id).cloned())
        .collect();
    for m in &mut migrations {
        m.required = expand_ids(defs, &m.required)
            .into_iter()
            .chain(
                m.required
                    .iter()
                    .filter(|r| !defs.contains_key(*r))
                    .cloned(),
            )
            .collect();
        m.required = unique(m.required.clone());
        m.optional = unique(expand_ids(defs, &m.optional));
    }
    build_dependency_order(migrations)
}

/// `buildDependencyMigration()`.
pub fn build_dependency_order(mut migrations: Vec<Migration>) -> Vec<Migration> {
    let mut graph: IndexMap<String, IndexMap<String, bool>> = IndexMap::new();
    let mut required_graph: IndexMap<String, IndexMap<String, bool>> = IndexMap::new();
    let mut have_optional = false;
    for m in &migrations {
        graph.entry(m.id.clone()).or_default();
        for dep in &m.required {
            required_graph
                .entry(m.id.clone())
                .or_default()
                .insert(dep.clone(), true);
            graph
                .entry(m.id.clone())
                .or_default()
                .insert(dep.clone(), true);
        }
        if !m.optional.is_empty() {
            for dep in &m.optional {
                graph
                    .entry(m.id.clone())
                    .or_default()
                    .insert(dep.clone(), true);
            }
            have_optional = true;
        }
    }
    let sorted = rupal_component::graph::search_and_sort(graph);
    let required_sorted = if have_optional {
        rupal_component::graph::search_and_sort(required_graph)
    } else {
        sorted.clone()
    };
    for m in &mut migrations {
        if let Some(v) = required_sorted.get(&m.id)
            && !v.paths.is_empty()
        {
            m.requirements = v.paths.keys().cloned().collect();
        }
    }
    let weight = |id: &str| sorted.get(id).map_or(0, |v| v.weight);
    migrations.sort_by(|a, b| {
        weight(&b.id)
            .cmp(&weight(&a.id))
            .then_with(|| strnatcmp(&a.id, &b.id))
    });
    migrations
}

#[cfg(test)]
mod tests {
    use super::*;

    fn m(id: &str, required: &[&str], optional: &[&str]) -> Migration {
        Migration {
            id: id.into(),
            label: String::new(),
            provider: "x".into(),
            tags: vec![],
            source: PhpArray::new(),
            process: PhpArray::new(),
            destination: PhpArray::new(),
            id_map: PhpArray::new(),
            required: required.iter().map(|s| (*s).to_owned()).collect(),
            optional: optional.iter().map(|s| (*s).to_owned()).collect(),
            requirements: vec![],
            definition: PhpArray::new(),
        }
    }

    #[test]
    fn dependency_order_like_php() {
        // The rollback order of the parity test (reversed import order).
        let list = vec![
            m(
                "rmt_articles",
                &["rmt_users", "rmt_tags"],
                &["rmt_files", "rmt_users", "rmt_tags", "rmt_files"],
            ),
            m("rmt_files", &["rmt_users"], &["rmt_users"]),
            m("rmt_kitchen", &["rmt_vocabulary"], &[]),
            m("rmt_site", &[], &[]),
            m("rmt_sql_pages", &[], &[]),
            m("rmt_sql_tracked", &[], &[]),
            m("rmt_tags", &[], &["rmt_tags"]),
            m("rmt_users", &[], &[]),
            m("rmt_vocabulary", &[], &[]),
        ];
        let order: Vec<String> = build_dependency_order(list)
            .into_iter()
            .map(|m| m.id)
            .collect();
        let mut rollback = order.clone();
        rollback.reverse();
        assert_eq!(
            rollback,
            [
                "rmt_articles",
                "rmt_files",
                "rmt_tags",
                "rmt_kitchen",
                "rmt_vocabulary",
                "rmt_users",
                "rmt_sql_tracked",
                "rmt_sql_pages",
                "rmt_site"
            ]
        );
    }
}
