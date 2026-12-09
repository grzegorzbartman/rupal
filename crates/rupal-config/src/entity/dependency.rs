//! `ConfigDependencyManager` and `ConfigEntityDependency`.

use crate::Result;
use crate::factory::ConfigFactory;
use indexmap::IndexMap;
use rupal_component::graph::{SortedVertex, search_and_sort};
use rupal_component::nested_array::merge_deep;
use rupal_php_compat::{PhpArray, Value};
use std::cmp::Ordering;

/// `ConfigEntityDependency`: the dependencies of one config entity (enforced
/// dependencies merged in).
#[derive(Debug, Clone, PartialEq)]
pub struct ConfigEntityDependency {
    name: String,
    dependencies: PhpArray,
}

fn texts(v: Option<&Value>) -> Vec<String> {
    match v {
        Some(Value::Array(a)) => a
            .iter()
            .filter_map(|(_, v)| match v {
                Value::String(s) => Some(String::from_utf8_lossy(s).into_owned()),
                Value::Int(i) => Some(i.to_string()),
                _ => None,
            })
            .collect(),
        _ => Vec::new(),
    }
}

impl ConfigEntityDependency {
    /// From the config data (`$values['dependencies']`).
    pub fn new(name: &str, data: &Value) -> Self {
        let deps = match data {
            Value::Array(a) => match a.get("dependencies") {
                Some(Value::Array(d)) => d.clone(),
                _ => PhpArray::new(),
            },
            _ => PhpArray::new(),
        };
        let dependencies = match deps.get("enforced").cloned() {
            Some(enforced) => {
                let mut rest = deps.clone();
                rest.remove("enforced");
                match enforced {
                    Value::Array(e) => merge_deep(&[rest, e]),
                    _ => rest,
                }
            }
            None => deps,
        };
        Self {
            name: name.to_string(),
            dependencies,
        }
    }

    /// `getConfigDependencyName()`.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// `getDependencies($type)`: for `module`, the provider (the part of the
    /// name before the first dot) is added.
    pub fn get_dependencies(&self, kind: &str) -> Vec<String> {
        let mut out = texts(self.dependencies.get(kind));
        if kind == "module" {
            out.push(
                self.name
                    .split_once('.')
                    .map(|(p, _)| p.to_string())
                    .unwrap_or_default(),
            );
        }
        out
    }

    /// `hasDependency($type, $name)`.
    pub fn has_dependency(&self, kind: &str, name: &str) -> bool {
        if kind == "module" && self.name.starts_with(&format!("{name}.")) {
            return true;
        }
        texts(self.dependencies.get(kind)).iter().any(|n| n == name)
    }
}

/// `ConfigDependencyManager`.
#[derive(Debug, Clone, Default)]
pub struct ConfigDependencyManager {
    data: IndexMap<String, ConfigEntityDependency>,
    graph: Option<IndexMap<String, SortedVertex<String, bool>>>,
}

impl ConfigDependencyManager {
    /// `setData($data)`: config name → config data, in order.
    pub fn set_data<'v>(
        &mut self,
        data: impl IntoIterator<Item = (String, &'v Value)>,
    ) -> &mut Self {
        self.data = data
            .into_iter()
            .map(|(name, d)| {
                let dep = ConfigEntityDependency::new(&name, d);
                (name, dep)
            })
            .collect();
        self.graph = None;
        self
    }

    /// `updateData($name, $dependencies)`.
    pub fn update_data(&mut self, name: &str, dependencies: PhpArray) -> &mut Self {
        let mut data = PhpArray::new();
        data.insert("dependencies", Value::Array(dependencies));
        self.data.insert(
            name.to_string(),
            ConfigEntityDependency::new(name, &Value::Array(data)),
        );
        self.graph = None;
        self
    }

    /// `ConfigManager::getConfigDependencyManager()`: all config of the active
    /// storage with a `uuid` (config entities), with overrides.
    pub async fn from_factory(factory: &ConfigFactory<'_>) -> Result<Self> {
        let names = factory.list_all("").await?;
        let configs = factory.load_multiple(&names).await?;
        let mut data: Vec<(String, Value)> = Vec::new();
        for c in configs {
            let d = c.data();
            if d.get("uuid").is_some_and(|u| !matches!(u, Value::Null)) {
                data.push((c.name().to_string(), Value::Array(d.clone())));
            }
        }
        let mut m = Self::default();
        m.set_data(data.iter().map(|(n, v)| (n.clone(), v)));
        Ok(m)
    }

    /// The dependency data.
    pub fn data(&self) -> &IndexMap<String, ConfigEntityDependency> {
        &self.data
    }

    fn graph(&mut self) -> &IndexMap<String, SortedVertex<String, bool>> {
        if self.graph.is_none() {
            let mut graph: IndexMap<String, IndexMap<String, bool>> = IndexMap::new();
            for entity in self.data.values() {
                let key = entity.name().to_string();
                graph.entry(key.clone()).or_default();
                let mut deps = entity.get_dependencies("config");
                deps.extend(entity.get_dependencies("module"));
                deps.extend(entity.get_dependencies("theme"));
                for dep in deps {
                    graph.entry(dep).or_default().insert(key.clone(), true);
                }
            }
            // krsort($graph)
            graph.sort_by(|a, _, b, _| b.as_bytes().cmp(a.as_bytes()));
            self.graph = Some(search_and_sort(graph));
        }
        self.graph.get_or_insert_with(IndexMap::new)
    }

    /// The graph keys sorted with `array_multisort(weight, $weight_order,
    /// SORT_NUMERIC, name, SORT_ASC, SORT_NATURAL | SORT_FLAG_CASE)`.
    fn sorted_keys(&mut self, weight_desc: bool) -> Vec<String> {
        let graph = self.graph();
        let mut keys: Vec<(&String, i64)> = graph.iter().map(|(k, v)| (k, v.weight)).collect();
        keys.sort_by(|(ka, wa), (kb, wb)| {
            let w = if weight_desc { wb.cmp(wa) } else { wa.cmp(wb) };
            w.then_with(|| strnatcasecmp(ka.as_bytes(), kb.as_bytes()))
        });
        keys.into_iter().map(|(k, _)| k.clone()).collect()
    }

    /// `sortAll()`: the config entity names in dependency order.
    pub fn sort_all(&mut self) -> Vec<String> {
        let keys = self.sorted_keys(false);
        keys.into_iter()
            .filter(|k| self.data.contains_key(k))
            .collect()
    }

    /// `getDependentEntities($type, $name)`: the names of the config entities
    /// that depend on a `config`, `module`, `theme` or `content` dependency,
    /// most dependent first.
    pub fn get_dependent_entities(&mut self, kind: &str, name: &str) -> Vec<String> {
        let mut dependent: Vec<String> = Vec::new();
        let mut to_check: Vec<String> = Vec::new();
        if kind == "config" {
            to_check.push(name.to_string());
        } else {
            if matches!(kind, "module" | "theme" | "content") {
                dependent = self
                    .data
                    .values()
                    .filter(|e| e.has_dependency(kind, name))
                    .map(|e| e.name().to_string())
                    .collect();
            }
            to_check.extend(dependent.iter().cloned());
        }
        // createGraphConfigEntityDependencies()
        let mut found: Vec<String> = Vec::new();
        {
            let data_keys: Vec<String> = self.data.keys().cloned().collect();
            let graph = self.graph();
            for entity in &to_check {
                if let Some(v) = graph.get(entity) {
                    for dep in v.paths.keys() {
                        if data_keys.contains(dep) && !found.contains(dep) {
                            found.push(dep.clone());
                        }
                    }
                }
            }
        }
        for d in dependent {
            if !found.contains(&d) {
                found.push(d);
            }
        }
        let sorted = self.sorted_keys(true);
        let mut out: Vec<String> = sorted.into_iter().filter(|k| found.contains(k)).collect();
        for f in found {
            if !out.contains(&f) {
                out.push(f);
            }
        }
        out
    }
}

/// PHP `strnatcasecmp()` (`strnatcmp_ex(.., true)`): natural order, case
/// insensitive (ASCII `toupper`).
pub fn strnatcasecmp(a: &[u8], b: &[u8]) -> Ordering {
    strnatcmp_ex(a, b, true)
}

fn strnatcmp_ex(a: &[u8], b: &[u8], fold: bool) -> Ordering {
    if a.is_empty() || b.is_empty() {
        return a.len().cmp(&b.len());
    }
    let at = |s: &[u8], i: usize| s.get(i).copied().unwrap_or(0);
    let (mut ai, mut bi) = (0usize, 0usize);
    let mut leading = true;
    loop {
        let mut ca = at(a, ai);
        let mut cb = at(b, bi);
        // Skip over leading zeros.
        while leading && ca == b'0' && ai + 1 < a.len() && a[ai + 1].is_ascii_digit() {
            ai += 1;
            ca = at(a, ai);
        }
        while leading && cb == b'0' && bi + 1 < b.len() && b[bi + 1].is_ascii_digit() {
            bi += 1;
            cb = at(b, bi);
        }
        leading = false;
        // Skip consecutive whitespace.
        while is_space(ca) {
            ai += 1;
            ca = at(a, ai);
        }
        while is_space(cb) {
            bi += 1;
            cb = at(b, bi);
        }
        // Process a run of digits.
        if ca.is_ascii_digit() && cb.is_ascii_digit() {
            let fractional = ca == b'0' || cb == b'0';
            let result = if fractional {
                compare_left(a, &mut ai, b, &mut bi)
            } else {
                compare_right(a, &mut ai, b, &mut bi)
            };
            if result != Ordering::Equal {
                return result;
            } else if ai >= a.len() && bi >= b.len() {
                return Ordering::Equal;
            } else if ai >= a.len() {
                return Ordering::Less;
            } else if bi >= b.len() {
                return Ordering::Greater;
            }
            ca = at(a, ai);
            cb = at(b, bi);
        }
        if fold {
            ca = ca.to_ascii_uppercase();
            cb = cb.to_ascii_uppercase();
        }
        match ca.cmp(&cb) {
            Ordering::Equal => {}
            other => return other,
        }
        ai += 1;
        bi += 1;
        if ai >= a.len() && bi >= b.len() {
            return Ordering::Equal;
        } else if ai >= a.len() {
            return Ordering::Less;
        } else if bi >= b.len() {
            return Ordering::Greater;
        }
    }
}

fn is_space(c: u8) -> bool {
    matches!(c, b' ' | b'\t' | b'\n' | b'\r' | 0x0b | 0x0c)
}

fn digit_at(s: &[u8], i: usize) -> bool {
    s.get(i).is_some_and(u8::is_ascii_digit)
}

fn compare_right(a: &[u8], ai: &mut usize, b: &[u8], bi: &mut usize) -> Ordering {
    let mut bias = Ordering::Equal;
    loop {
        let (da, db) = (digit_at(a, *ai), digit_at(b, *bi));
        if !da && !db {
            return bias;
        } else if !da {
            return Ordering::Less;
        } else if !db {
            return Ordering::Greater;
        } else if bias == Ordering::Equal {
            bias = a[*ai].cmp(&b[*bi]);
        }
        *ai += 1;
        *bi += 1;
    }
}

fn compare_left(a: &[u8], ai: &mut usize, b: &[u8], bi: &mut usize) -> Ordering {
    loop {
        let (da, db) = (digit_at(a, *ai), digit_at(b, *bi));
        if !da && !db {
            return Ordering::Equal;
        } else if !da {
            return Ordering::Less;
        } else if !db {
            return Ordering::Greater;
        }
        match a[*ai].cmp(&b[*bi]) {
            Ordering::Equal => {}
            other => return other,
        }
        *ai += 1;
        *bi += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn natural_order_like_php() {
        // php -r 'var_dump(strnatcasecmp(..));'
        assert_eq!(strnatcasecmp(b"img12.png", b"img10.png"), Ordering::Greater);
        assert_eq!(strnatcasecmp(b"img2", b"IMG10"), Ordering::Less);
        assert_eq!(strnatcasecmp(b"a", b"A"), Ordering::Equal);
        assert_eq!(strnatcasecmp(b"x01", b"x1"), Ordering::Less);
        assert_eq!(strnatcasecmp(b"", b"a"), Ordering::Less);
        assert_eq!(strnatcasecmp(b"a_b", b"a.b"), Ordering::Greater);
    }
}
