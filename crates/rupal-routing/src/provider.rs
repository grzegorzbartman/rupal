//! The route provider: `Drupal\Core\Routing\RouteProvider` on the router
//! table, and `MatcherDumper::dump()` that fills it.

use std::collections::HashMap;

use crate::compiler::{CompiledRoute, compile, php_shl};
use crate::route::{Route, RouteName};
use crate::yaml::RouteAlias;
use crate::{RouteCollection, RoutingError};

/// One row of the router table.
#[derive(Debug, Clone)]
pub struct RouterEntry {
    /// The route name.
    pub name: RouteName,
    /// The route.
    pub route: Route,
    /// The compiled data (`fit`, `pattern_outline`, `number_parts`, regex).
    pub compiled: CompiledRoute,
}

/// The dumped router: all routes compiled and indexed by pattern outline, the
/// aliases, and the menu masks (state `routing.menu_masks.router`).
#[derive(Debug, Clone, Default)]
pub struct RouteProvider {
    entries: Vec<RouterEntry>,
    by_name: HashMap<RouteName, usize>,
    by_outline: HashMap<String, Vec<usize>>,
    aliases: HashMap<RouteName, RouteName>,
    masks: Vec<i64>,
}

impl RouteProvider {
    /// `MatcherDumper::dump()`: compiles each route; the masks are the fits
    /// of all routes, highest first.
    ///
    /// # Errors
    ///
    /// [`RoutingError::Compile`] if a route does not compile.
    pub fn build(routes: &RouteCollection, aliases: &[RouteAlias]) -> Result<Self, RoutingError> {
        let mut provider = Self::default();
        let mut masks = Vec::new();
        for (name, route) in routes.iter() {
            let compiled = compile(route)?;
            masks.push(compiled.fit);
            let index = provider.entries.len();
            provider
                .by_outline
                .entry(compiled.pattern_outline.clone())
                .or_default()
                .push(index);
            // RouteCollection names are unique.
            provider.by_name.insert(name.clone(), index);
            provider.entries.push(RouterEntry {
                name: name.clone(),
                route: route.clone(),
                compiled,
            });
        }
        masks.sort_unstable_by(|a, b| b.cmp(a));
        masks.dedup();
        provider.masks = masks;
        for alias in aliases {
            provider
                .aliases
                .insert(alias.name.clone(), alias.target.clone());
        }
        Ok(provider)
    }

    /// Replaces the menu masks. Drupal keeps the masks of earlier rebuilds in
    /// state (`MatcherDumper::dump()` merges them), so a site can have masks
    /// that no route has now.
    pub fn set_masks(&mut self, mut masks: Vec<i64>) {
        masks.sort_unstable_by(|a, b| b.cmp(a));
        masks.dedup();
        self.masks = masks;
    }

    /// The menu masks, highest first.
    pub fn masks(&self) -> &[i64] {
        &self.masks
    }

    /// All routes (no aliases), in dump order.
    pub fn entries(&self) -> &[RouterEntry] {
        &self.entries
    }

    /// One row by index.
    pub(crate) fn entry(&self, index: usize) -> &RouterEntry {
        &self.entries[index]
    }

    /// `getRouteByName()`: an alias resolves to its target.
    pub fn route_by_name(&self, name: &str) -> Option<&RouterEntry> {
        let mut name = RouteName::new(name);
        for _ in 0..16 {
            if let Some(&i) = self.by_name.get(&name) {
                return Some(&self.entries[i]);
            }
            name = self.aliases.get(&name)?.clone();
        }
        None
    }

    /// `getCandidateOutlines()`: the pattern outlines that can match the path
    /// parts (each part, or `%`, for each mask).
    pub fn candidate_outlines(&self, parts: &[String]) -> Vec<String> {
        let number_parts = parts.len();
        let mut ancestors = Vec::new();
        if number_parts == 0 {
            return ancestors;
        }
        let mut length = number_parts as i64 - 1;
        let end = php_shl(number_parts).wrapping_sub(1);
        let masks: Vec<i64> = if number_parts == 1 {
            vec![1]
        } else if number_parts <= 3 {
            (1..=end).rev().collect()
        } else {
            self.masks.clone()
        };
        for i in masks {
            if i > end {
                continue;
            }
            if length < 0 {
                // PHP: `1 << -1` is an ArithmeticError; no mask gets here.
                break;
            }
            if i < shl_i64(length) {
                length -= 1;
            }
            let mut current = String::new();
            let mut j = length;
            while j >= 0 {
                if i & shl_i64(j) != 0 {
                    let index = usize::try_from(length - j).unwrap_or(0);
                    current.push_str(parts.get(index).map_or("", String::as_str));
                } else {
                    current.push('%');
                }
                if j != 0 {
                    current.push('/');
                }
                j -= 1;
            }
            ancestors.push(format!("/{current}"));
        }
        ancestors
    }

    /// `getRoutesByPath()`: the candidate routes for a path, highest fit
    /// first, then by name (`strcmp`).
    ///
    /// The path is lower-cased and split on runs of `/` (empty parts dropped).
    /// A route is a candidate if its outline is a candidate outline and it
    /// has at least as many parts (optional trailing parts count).
    pub fn routes_by_path(&self, path: &[u8]) -> Vec<usize> {
        let lower = mb_strtolower(path);
        let parts: Vec<String> = lower
            .split('/')
            .filter(|p| !p.is_empty())
            .map(str::to_owned)
            .collect();
        let mut found: Vec<usize> = Vec::new();
        for outline in self.candidate_outlines(&parts) {
            if let Some(list) = self.by_outline.get(&outline) {
                for &i in list {
                    if self.entries[i].compiled.num_parts >= parts.len() && !found.contains(&i) {
                        found.push(i);
                    }
                }
            }
        }
        found.sort_by(|&a, &b| {
            let (ea, eb) = (&self.entries[a], &self.entries[b]);
            eb.compiled
                .fit
                .cmp(&ea.compiled.fit)
                .then_with(|| ea.name.as_str().as_bytes().cmp(eb.name.as_str().as_bytes()))
        });
        found
    }
}

fn shl_i64(n: i64) -> i64 {
    usize::try_from(n).map_or(0, php_shl)
}

/// `mb_strtolower()` on bytes: invalid UTF-8 bytes become `?`.
pub(crate) fn mb_strtolower(path: &[u8]) -> String {
    let mut out = String::with_capacity(path.len());
    for chunk in path.utf8_chunks() {
        out.push_str(&chunk.valid().to_lowercase());
        for _ in chunk.invalid() {
            out.push('?');
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parts(p: &[&str]) -> Vec<String> {
        p.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn short_paths_use_all_masks() {
        let p = RouteProvider::default();
        assert_eq!(p.candidate_outlines(&parts(&["node"])), ["/node"]);
        assert_eq!(
            p.candidate_outlines(&parts(&["node", "1"])),
            ["/node/1", "/node/%", "/node"]
        );
    }

    #[test]
    fn long_paths_use_the_masks() {
        let mut p = RouteProvider::default();
        p.set_masks(vec![30, 15, 3]);
        assert_eq!(
            p.candidate_outlines(&parts(&["a", "b", "c", "d", "e"])),
            ["/a/b/c/d/%", "/a/b/c/d", "/%/b/c"]
        );
    }
}
