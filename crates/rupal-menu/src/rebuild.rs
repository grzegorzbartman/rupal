//! `MenuTreeStorage::rebuild()` on a `menu_tree` table that has rows (the
//! rebuild of `drupal_flush_all_caches()` and of a module install or
//! uninstall): PHP's algorithm on the rows in memory, then written back by
//! [`crate::links::write_rebuild_in_place`].
//!
//! The parts that matter on a table with rows:
//!
//! - every definition is saved with `discovered = 1` (`doSave()`: an
//!   existing row keeps its `mlid` and, from the original row, its
//!   `has_children`; a new row is inserted);
//! - `findParent()` looks the parent up in the table, so a discovered link
//!   can stay under a row that is not discovered (a `menu_link_content`
//!   link that is not rediscovered), and an orphan whose parent is a row
//!   of the table keeps it;
//! - `moveChildren()` moves the subtree of a link whose parent or menu
//!   changed, `updateParentalStatus()` sets `has_children` of the old and
//!   the new parent;
//! - discovered rows that are no longer defined are purged
//!   (`findNoLongerExistingLinks()`, deepest first), their children
//!   re-attached to the purged link's parent (`purgeMultiple()`);
//! - rows that are not discovered and not defined stay.
//!
//! The originals of the defined links are the rows before the rebuild
//! (`$preloadedOriginals`), as in PHP: a link saved twice compares with its
//! row from before the rebuild.

use std::collections::HashMap;

use crate::links::{MAX_DEPTH, MenuLinkDefinition, MenuTreeRow, route_param_key, row_fields};

/// The rows after a rebuild.
#[derive(Debug, Clone)]
pub(crate) struct Plan {
    /// Every row of the table after the rebuild. A row that existed has
    /// its `mlid`; a new row has a negative placeholder (`-1` for the
    /// first insert, `-2`, ...), also in the materialized paths.
    pub rows: Vec<MenuTreeRow>,
    /// The IDs of the purged rows.
    pub purged: Vec<String>,
}

struct Sim {
    table: Vec<MenuTreeRow>,
    preloaded: Option<HashMap<String, MenuTreeRow>>,
    next_new: i64,
}

/// A link to save and its `discovered` flag.
type Link = (MenuLinkDefinition, bool);

/// `MenuTreeStorage::rebuild($definitions)` on `existing`.
pub(crate) fn plan(existing: &[MenuTreeRow], definitions: &[MenuLinkDefinition]) -> Plan {
    let defined: std::collections::HashSet<&str> =
        definitions.iter().map(|d| d.id.as_str()).collect();
    let preloaded = existing
        .iter()
        .filter(|r| defined.contains(r.link.id.as_str()))
        .map(|r| (r.link.id.clone(), r.clone()))
        .collect();
    let mut sim = Sim {
        table: existing.to_vec(),
        preloaded: (!definitions.is_empty()).then_some(preloaded),
        next_new: 0,
    };
    let mut links: HashMap<String, Link> = HashMap::new();
    let mut children: Vec<(String, Vec<String>)> = Vec::new();
    let mut top: Vec<String> = Vec::new();
    for d in definitions {
        let mut link = d.clone();
        if link.parent.is_empty() {
            top.push(link.id.clone());
            link.parent = String::new();
        } else {
            match children.iter_mut().find(|(p, _)| *p == link.parent) {
                Some((_, list)) => {
                    if !list.contains(&link.id) {
                        list.push(link.id.clone());
                    }
                }
                None => children.push((link.parent.clone(), vec![link.id.clone()])),
            }
        }
        links.insert(link.id.clone(), (link, true));
    }
    for id in &top {
        sim.save_recursive(id, &mut children, &mut links);
    }
    // `foreach ($children as $orphan_links)` iterates the array as it was
    // after the top-level pass.
    let snapshot = children.clone();
    for (_, group) in snapshot {
        for id in group {
            let Some(parent_id) = links.get(&id).map(|(l, _)| l.parent.clone()) else {
                continue;
            };
            // "Check for a parent that is not loaded above."
            match sim.by_id(&parent_id).cloned() {
                Some(parent) => {
                    links.insert(parent_id, (parent.link, parent.discovered));
                }
                None => {
                    if let Some((l, _)) = links.get_mut(&id) {
                        l.parent = String::new();
                    }
                }
            }
            sim.save_recursive(&id, &mut children, &mut links);
        }
    }
    // findNoLongerExistingLinks(): deepest first.
    let mut gone: Vec<(usize, String)> = sim
        .table
        .iter()
        .filter(|r| r.discovered && !defined.contains(r.link.id.as_str()))
        .map(|r| (r.depth, r.link.id.clone()))
        .collect();
    gone.sort_by_key(|g| std::cmp::Reverse(g.0));
    let purged: Vec<String> = if definitions.is_empty() {
        Vec::new()
    } else {
        gone.into_iter().map(|(_, id)| id).collect()
    };
    sim.purge_multiple(&purged);
    Plan {
        rows: sim.table,
        purged,
    }
}

impl Sim {
    fn by_id(&self, id: &str) -> Option<&MenuTreeRow> {
        self.table.iter().find(|r| r.link.id == id)
    }

    fn save_recursive(
        &mut self,
        id: &str,
        children: &mut Vec<(String, Vec<String>)>,
        links: &mut HashMap<String, Link>,
    ) {
        let Some((link, _)) = links.get(id) else {
            return;
        };
        // "Invalid parent ID, so remove it."
        if !link.parent.is_empty()
            && !links.contains_key(&link.parent)
            && let Some((l, _)) = links.get_mut(id)
        {
            l.parent = String::new();
        }
        if let Some((link, discovered)) = links.get(id).cloned() {
            self.do_save(link, discovered);
        }
        let next: Vec<String> = children
            .iter()
            .find(|(p, _)| p == id)
            .map(|(_, l)| l.clone())
            .unwrap_or_default();
        for n in next {
            self.save_recursive(&n, children, links);
        }
        children.retain(|(p, _)| p != id);
    }

    /// `doSave()`.
    fn do_save(&mut self, link: MenuLinkDefinition, discovered: bool) {
        let original = match &self.preloaded {
            Some(p) if p.contains_key(&link.id) => p.get(&link.id).cloned(),
            _ => self.by_id(&link.id).cloned(),
        };
        let mut row = MenuTreeRow {
            mlid: 0,
            route_param_key: String::new(),
            link,
            discovered,
            has_children: false,
            depth: 0,
            p: [0; MAX_DEPTH],
        };
        if let Some(o) = &original {
            row.mlid = o.mlid;
            row.has_children = o.has_children;
            self.pre_save(&mut row, Some(o));
            if row_fields(&row) == row_fields(o) {
                return;
            }
        } else {
            // The insert of `id` and `menu_name`, then the update.
            self.next_new -= 1;
            row.mlid = self.next_new;
            let mut stub = MenuLinkDefinition::new(&row.link.id);
            stub.menu_name.clone_from(&row.link.menu_name);
            stub.provider = "system".into();
            self.table.push(MenuTreeRow {
                mlid: row.mlid,
                route_param_key: String::new(),
                link: stub,
                discovered: false,
                has_children: false,
                depth: 0,
                p: [0; MAX_DEPTH],
            });
            self.pre_save(&mut row, None);
            if let Some(p) = &mut self.preloaded {
                p.insert(row.link.id.clone(), row.clone());
            }
        }
        let (menu, parent) = (row.link.menu_name.clone(), row.link.parent.clone());
        if let Some(slot) = self.table.iter_mut().find(|r| r.mlid == row.mlid) {
            *slot = row;
        }
        if let Some(o) = &original {
            self.update_parental_status(&o.link.menu_name, &o.link.parent);
        }
        self.update_parental_status(&menu, &parent);
    }

    /// `preSave()`: `findParent()`, `setParents()`, `moveChildren()`.
    fn pre_save(&mut self, row: &mut MenuTreeRow, original: Option<&MenuTreeRow>) {
        let parent = if row.link.parent.is_empty() {
            None
        } else {
            self.by_id(&row.link.parent).cloned()
        };
        match &parent {
            Some(p) => {
                row.link.parent.clone_from(&p.link.id);
                row.link.menu_name.clone_from(&p.link.menu_name);
            }
            None => row.link.parent = String::new(),
        }
        row.route_param_key = route_param_key(&row.link.route_parameters);
        let mut p = [0i64; MAX_DEPTH];
        match &parent {
            Some(parent) => {
                let depth = (parent.depth + 1).clamp(1, MAX_DEPTH);
                p[..depth - 1].copy_from_slice(&parent.p[..depth - 1]);
                p[depth - 1] = row.mlid;
                row.depth = depth;
            }
            None => {
                p[0] = row.mlid;
                row.depth = 1;
            }
        }
        row.p = p;
        if let Some(o) = original
            && (row.link.parent != o.link.parent || row.link.menu_name != o.link.menu_name)
        {
            self.move_children(row, o);
        }
    }

    /// `moveChildren()`: the rows of the original subtree get the new
    /// menu and materialized path.
    fn move_children(&mut self, fields: &MenuTreeRow, original: &MenuTreeRow) {
        let prefix: Vec<i64> = original.p.iter().copied().take_while(|p| *p != 0).collect();
        let shift =
            i64::try_from(fields.depth).unwrap_or(0) - i64::try_from(original.depth).unwrap_or(0);
        for r in &mut self.table {
            if r.link.menu_name != original.link.menu_name || !r.p.starts_with(&prefix) {
                continue;
            }
            let mut p = [0i64; MAX_DEPTH];
            p[..fields.depth].copy_from_slice(&fields.p[..fields.depth]);
            let (mut i, mut j) = (fields.depth, original.depth);
            while i < MAX_DEPTH && j < MAX_DEPTH {
                p[i] = r.p[j];
                i += 1;
                j += 1;
            }
            r.p = p;
            r.link.menu_name.clone_from(&fields.link.menu_name);
            let depth = i64::try_from(r.depth).unwrap_or(0) + shift;
            r.depth = usize::try_from(depth).unwrap_or(0);
        }
    }

    /// `updateParentalStatus()`.
    fn update_parental_status(&mut self, menu: &str, parent: &str) {
        if parent.is_empty() {
            return;
        }
        let has = self
            .table
            .iter()
            .any(|r| r.link.menu_name == menu && r.link.parent == parent && r.link.enabled);
        for r in &mut self.table {
            if r.link.id == parent {
                r.has_children = has;
            }
        }
    }

    /// `purgeMultiple()`: children of a purged link go to its parent.
    fn purge_multiple(&mut self, ids: &[String]) {
        for id in ids {
            let Some(link) = self.by_id(id).cloned() else {
                continue;
            };
            if link.has_children {
                let kids: Vec<MenuTreeRow> = self
                    .table
                    .iter()
                    .filter(|r| r.link.parent == *id)
                    .cloned()
                    .collect();
                for mut kid in kids {
                    kid.link.parent.clone_from(&link.link.parent);
                    self.do_save(kid.link, kid.discovered);
                }
            }
        }
        self.table.retain(|r| !ids.contains(&r.link.id));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::links::rebuild_rows;

    fn link(id: &str, parent: &str, menu: &str) -> MenuLinkDefinition {
        let mut l = MenuLinkDefinition::new(id);
        l.parent = parent.into();
        l.menu_name = menu.into();
        l.route_name = "<front>".into();
        l
    }

    #[test]
    fn on_an_empty_table_it_equals_rebuild_rows() {
        let defs = vec![
            link("a", "", "main"),
            link("b", "a", "admin"),
            link("c", "b", "main"),
            link("d", "missing", "main"),
            link("e", "d", "tools"),
        ];
        let expected = rebuild_rows(&defs);
        let plan = plan(&[], &defs);
        let rows: Vec<MenuTreeRow> = plan
            .rows
            .into_iter()
            .map(|mut r| {
                r.mlid = -r.mlid;
                for p in &mut r.p {
                    *p = -*p;
                }
                r
            })
            .collect();
        assert_eq!(rows, expected);
    }

    #[test]
    fn a_discovered_link_stays_under_a_row_that_is_not_discovered() {
        let mut existing = rebuild_rows(&[link("a", "", "main")]);
        // A menu_link_content row that is not rediscovered.
        let mut kept = existing[0].clone();
        kept.mlid = 2;
        kept.p = [2, 0, 0, 0, 0, 0, 0, 0, 0];
        kept.link.id = "content:x".into();
        kept.discovered = false;
        existing.push(kept);
        let defs = vec![link("a", "", "main"), link("child", "content:x", "main")];
        let plan = plan(&existing, &defs);
        let child = plan.rows.iter().find(|r| r.link.id == "child").cloned();
        let child = child.unwrap_or_else(|| panic!("no child"));
        assert_eq!((child.link.parent.as_str(), child.depth), ("content:x", 2));
        assert_eq!(&child.p[..2], &[2, -1]);
        let parent = plan.rows.iter().find(|r| r.link.id == "content:x");
        assert!(parent.is_some_and(|p| p.has_children));
        assert!(plan.purged.is_empty());
    }

    #[test]
    fn purged_links_hand_their_children_to_their_parent() {
        let existing = rebuild_rows(&[
            link("a", "", "main"),
            link("gone", "a", "main"),
            link("kid", "gone", "main"),
        ]);
        let mut existing = existing;
        // The child is a link that is not discovered.
        if let Some(k) = existing.iter_mut().find(|r| r.link.id == "kid") {
            k.discovered = false;
        }
        let plan = plan(&existing, &[link("a", "", "main")]);
        assert_eq!(plan.purged, vec!["gone".to_owned()]);
        let kid = plan.rows.iter().find(|r| r.link.id == "kid");
        assert!(kid.is_some_and(|k| k.link.parent == "a" && k.depth == 2 && k.p[..2] == [1, 3]));
        assert!(plan.rows.iter().all(|r| r.link.id != "gone"));
    }
}
