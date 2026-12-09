//! Port of `Drupal\Component\Graph\Graph`: depth-first search and sort of a
//! directed graph (module dependencies, library dependencies, config
//! dependencies).
//!
//! The PHP class takes `$graph[$vertex]['edges'][$end] = $value` and fills in
//! `paths`, `reverse_paths`, `component` and `weight`. Here the input is an
//! ordered map of vertices to their ordered edges, and the output is a
//! [`SortedVertex`] for each input vertex, in input order.
//!
//! Order matters and is kept exactly: `paths` and `reverse_paths` are in the
//! order PHP builds them (Drupal copies them to `requires` / `required_by`).
//!
//! The search is iterative (no recursion), so long dependency chains cannot
//! overflow the stack.

use std::collections::HashMap;
use std::hash::Hash;

use indexmap::IndexMap;

/// The result for one vertex of [`search_and_sort`].
#[derive(Debug, Clone)]
pub struct SortedVertex<K, V> {
    /// The edges of the input, unchanged.
    pub edges: IndexMap<K, V>,
    /// Vertices reachable from this vertex (also edge targets that are not
    /// vertices of the graph), with the edge value that reached them.
    pub paths: IndexMap<K, V>,
    /// Vertices of the graph that have a path to this vertex.
    pub reverse_paths: IndexMap<K, V>,
    /// Vertices in the same (weakly connected) component have the same
    /// component; it is the key of one of its vertices.
    pub component: K,
    /// If there is a path from a vertex to another, the weight of the latter
    /// is higher. Each component's weights end at 0 and go down.
    pub weight: i64,
}

/// One frame of the explicit depth-first search stack.
struct Frame {
    vertex: usize,
    next_edge: usize,
    /// The edge target that is being visited (index into the graph).
    child: Option<usize>,
}

/// `Graph::searchAndSort()`.
///
/// `graph` maps each vertex to its edges (`$graph[$vertex]['edges']`).
/// The edge values are copied into `paths` and `reverse_paths` as PHP does.
///
/// Difference to PHP: two different keys are never the same component, while
/// PHP compares components with `!=` (loose): the string key `"1e1"` and the
/// integer key `10` are equal there. Vertex names are module, library or
/// config names, so this does not occur.
pub fn search_and_sort<K, V>(graph: IndexMap<K, IndexMap<K, V>>) -> IndexMap<K, SortedVertex<K, V>>
where
    K: Clone + Eq + Hash,
    V: Clone,
{
    let n = graph.len();
    let keys: Vec<K> = graph.keys().cloned().collect();
    let edges: Vec<IndexMap<K, V>> = graph.into_values().collect();
    let index: HashMap<&K, usize> = keys.iter().enumerate().map(|(i, k)| (k, i)).collect();
    // Edge targets as graph indexes (None: not a vertex of the graph).
    let targets: Vec<Vec<Option<usize>>> = edges
        .iter()
        .map(|e| e.keys().map(|k| index.get(k).copied()).collect())
        .collect();

    let mut paths: Vec<Option<IndexMap<K, V>>> = vec![None; n];
    let mut reverse_paths: Vec<IndexMap<K, V>> = vec![IndexMap::new(); n];
    let mut component: Vec<Option<usize>> = vec![None; n];
    let mut components: HashMap<usize, Vec<usize>> = HashMap::new();
    let mut last_visit_order: Vec<usize> = Vec::with_capacity(n);

    for start in 0..n {
        // `$component` is one variable per top-level call, passed by
        // reference to every recursive call.
        let mut current = start;
        let mut stack: Vec<Frame> = Vec::new();
        if paths[start].is_none() {
            enter(start, current, &mut paths, &mut component, &mut components);
            stack.push(Frame {
                vertex: start,
                next_edge: 0,
                child: None,
            });
        }
        while let Some(frame) = stack.last_mut() {
            let v = frame.vertex;
            if let Some(child) = frame.child.take() {
                // All vertices reachable by `child` are also reachable by `v`.
                if child != v {
                    let child_paths = paths[child].clone().unwrap_or_default();
                    if let Some(p) = paths[v].as_mut() {
                        for (k, val) in child_paths {
                            p.entry(k).or_insert(val);
                        }
                    }
                }
            }
            let Some((end_key, value)) = edges[v].get_index(frame.next_edge) else {
                // All edges done: add `v` to the reverse paths of its paths.
                if let Some(p) = &paths[v] {
                    for (end, val) in p {
                        if let Some(&e) = index.get(end) {
                            reverse_paths[e].insert(keys[v].clone(), val.clone());
                        }
                    }
                }
                last_visit_order.push(v);
                stack.pop();
                continue;
            };
            let end = targets[v][frame.next_edge];
            frame.next_edge += 1;
            if let Some(p) = paths[v].as_mut() {
                p.insert(end_key.clone(), value.clone());
            }
            if let Some(e) = end {
                if let Some(end_component) = component[e]
                    && end_component != current
                {
                    // Reassign all vertices explored so far to the component
                    // of `end`.
                    let moved = components.remove(&current).unwrap_or_default();
                    for &vertex in &moved {
                        component[vertex] = Some(end_component);
                    }
                    components.entry(end_component).or_default().extend(moved);
                    current = end_component;
                }
                frame.child = Some(e);
                if paths[e].is_none() {
                    enter(e, current, &mut paths, &mut component, &mut components);
                    stack.push(Frame {
                        vertex: e,
                        next_edge: 0,
                        child: None,
                    });
                }
            }
        }
    }

    // Number the vertices so that every component starts with 0.
    let mut weight = vec![0i64; n];
    let mut component_weights: HashMap<usize, i64> = HashMap::new();
    for &v in &last_visit_order {
        let c = component[v].unwrap_or(v);
        let w = component_weights.entry(c).or_insert(0);
        weight[v] = *w;
        *w -= 1;
    }

    keys.iter()
        .cloned()
        .zip(edges)
        .zip(paths.into_iter().zip(reverse_paths))
        .enumerate()
        .map(|(i, ((key, edges), (paths, reverse_paths)))| {
            let c = component[i].unwrap_or(i);
            (
                key,
                SortedVertex {
                    edges,
                    paths: paths.unwrap_or_default(),
                    reverse_paths,
                    component: keys[c].clone(),
                    weight: weight[i],
                },
            )
        })
        .collect()
}

/// Marks `v` as visited and assigns it to component `c`.
fn enter<K, V>(
    v: usize,
    c: usize,
    paths: &mut [Option<IndexMap<K, V>>],
    component: &mut [Option<usize>],
    components: &mut HashMap<usize, Vec<usize>>,
) {
    paths[v] = Some(IndexMap::new());
    component[v] = Some(c);
    components.entry(c).or_default().push(v);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn graph(
        spec: &[(&'static str, &[&'static str])],
    ) -> IndexMap<&'static str, IndexMap<&'static str, bool>> {
        spec.iter()
            .map(|(v, e)| (*v, e.iter().map(|t| (*t, true)).collect()))
            .collect()
    }

    #[test]
    fn long_chain_does_not_overflow() {
        // The search is iterative: depth is not limited by the stack.
        // `paths` is quadratic in the chain length, so keep it moderate.
        let n = 1_000;
        let g: IndexMap<usize, IndexMap<usize, ()>> = (0..n)
            .map(|i| {
                (
                    i,
                    if i + 1 < n {
                        [(i + 1, ())].into_iter().collect()
                    } else {
                        IndexMap::new()
                    },
                )
            })
            .collect();
        let r = search_and_sort(g);
        assert_eq!(r[&(n - 1)].weight, 0);
        assert_eq!(r[&0].weight, -(n as i64 - 1));
    }

    #[test]
    fn dependency_comes_first() {
        let r = search_and_sort(graph(&[
            ("node", &["user", "text"]),
            ("user", &["system"]),
            ("text", &[]),
            ("system", &[]),
        ]));
        assert!(r["system"].weight > r["user"].weight);
        assert!(r["user"].weight > r["node"].weight);
        let paths: Vec<_> = r["node"].paths.keys().copied().collect();
        assert_eq!(paths, ["user", "system", "text"]);
    }
}
