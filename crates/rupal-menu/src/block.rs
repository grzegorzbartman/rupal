//! `SystemMenuBlock` (`system_menu_block:<menu>`): the menu tree of a
//! menu block with its `level`, `depth`, `expand_all_items` and
//! `ignore_active_trail` configuration, the active trail of the current
//! route (`MenuActiveTrail`), and the items of `MenuLinkTree::build()`.
//! The render array is made by the system module (`rupal-module-system`).

use rupal_php_compat::{PhpArray, Value};
use rupal_routing::Url;

use crate::MenuError;
use crate::links::{MAX_DEPTH, MenuLinkDefinition, MenuTreeRow};
use crate::tree::{
    LinkContext, MenuTreeParameters, MenuTreeStorage, RouteAccessChecker, Tree, TreeElement,
    generate_index_and_sort, link_title, link_url,
};

impl MenuTreeStorage {
    /// `MenuTreeStorage::getExpanded($menu_name, $parents)`: the parents
    /// plus, repeatedly, the enabled and expanded links with children below
    /// them.
    pub fn expanded(&self, menu_name: &str, parents: &[String]) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for p in parents {
            if !out.contains(p) {
                out.push(p.clone());
            }
        }
        loop {
            let found: Vec<String> = self
                .rows()
                .iter()
                .filter(|r| {
                    r.link.menu_name == menu_name
                        && r.link.expanded
                        && r.has_children
                        && r.link.enabled
                        && out.contains(&r.link.parent)
                        && !out.contains(&r.link.id)
                })
                .map(|r| r.link.id.clone())
                .collect();
            if found.is_empty() {
                return out;
            }
            out.extend(found);
        }
    }

    /// `MenuTreeStorage::getRootPathIds($id)` (`MenuLinkManager::getParentIds()`):
    /// the link and its parents, deepest first.
    pub fn root_path_ids(&self, id: &str) -> Vec<String> {
        let Some(row) = self.load(id) else {
            return Vec::new();
        };
        let mlids: Vec<i64> = row.p.iter().copied().filter(|m| *m != 0).collect();
        let mut rows: Vec<&MenuTreeRow> = self
            .rows()
            .iter()
            .filter(|r| mlids.contains(&r.mlid))
            .collect();
        rows.sort_by_key(|r| std::cmp::Reverse(r.depth));
        rows.iter().map(|r| r.link.id.clone()).collect()
    }

    /// `MenuActiveTrail::getActiveTrailIds($menu_name)`: the parent IDs of
    /// the first enabled link of the menu for the current route (and, on the
    /// front page, for `<front>`), deepest first, then `''` (the top level).
    pub fn active_trail_ids(
        &self,
        menu_name: &str,
        route_name: &str,
        raw_parameters: &PhpArray,
        is_front: bool,
    ) -> Vec<String> {
        let mut links: Vec<&MenuTreeRow> = if route_name.is_empty() {
            Vec::new()
        } else {
            self.load_by_route(route_name, raw_parameters, Some(menu_name))
        };
        if is_front {
            links.extend(self.load_by_route("<front>", &PhpArray::new(), Some(menu_name)));
        }
        let mut trail = links
            .iter()
            .find(|r| r.link.enabled)
            .map(|r| self.root_path_ids(&r.link.id))
            .unwrap_or_default();
        trail.push(String::new());
        trail
    }
}

/// The configuration of a `system_menu_block` (`defaultConfiguration()`:
/// level 1, depth `NULL`, not expanded).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MenuBlockConfig {
    /// `level`: the first level shown (1 = the top level).
    pub level: usize,
    /// `depth`: the number of levels shown (0 or `NULL`: all).
    pub depth: usize,
    /// `expand_all_items`.
    pub expand_all_items: bool,
    /// `ignore_active_trail`.
    pub ignore_active_trail: bool,
}

impl Default for MenuBlockConfig {
    fn default() -> Self {
        Self {
            level: 1,
            depth: 0,
            expand_all_items: false,
            ignore_active_trail: false,
        }
    }
}

fn setting_usize(v: Option<&Value>, default: usize) -> usize {
    match v {
        Some(Value::Int(i)) => usize::try_from(*i).unwrap_or(default),
        Some(Value::String(s)) => std::str::from_utf8(s)
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(default),
        Some(Value::Null) => 0,
        _ => default,
    }
}

fn setting_bool(v: Option<&Value>) -> bool {
    match v {
        Some(Value::Bool(b)) => *b,
        Some(Value::Int(i)) => *i != 0,
        Some(Value::String(s)) => !s.is_empty() && s.as_slice() != b"0",
        _ => false,
    }
}

impl MenuBlockConfig {
    /// The block plugin settings (`block.block.*:settings`).
    pub fn from_settings(settings: &PhpArray) -> Self {
        Self {
            level: setting_usize(settings.get("level"), 1),
            depth: setting_usize(settings.get("depth"), 0),
            expand_all_items: setting_bool(settings.get("expand_all_items")),
            ignore_active_trail: setting_bool(settings.get("ignore_active_trail")),
        }
    }

    /// `shouldSetActiveTrail()`.
    pub fn should_set_active_trail(&self) -> bool {
        !self.ignore_active_trail || self.level != 1 || (!self.expand_all_items && self.depth != 1)
    }

    /// `getCacheContexts()` of the block plugin.
    pub fn cache_contexts(&self, menu_name: &str) -> Vec<String> {
        if self.should_set_active_trail() {
            vec![format!("route.menu_active_trails:{menu_name}")]
        } else {
            Vec::new()
        }
    }

    /// `getCacheTags()` of the block plugin.
    pub fn cache_tags(menu_name: &str) -> Vec<String> {
        vec![format!("config:system.menu.{menu_name}")]
    }

    /// `SystemMenuBlock::build()` up to `MenuLinkTree::build()`: the tree
    /// after `checkAccess` and `generateIndexAndSort`, or `None` when the
    /// configured level is below the active trail (`build()` returns `[]`).
    /// `active_trail` is [`MenuTreeStorage::active_trail_ids`].
    ///
    /// # Errors
    ///
    /// From the access checker.
    pub fn tree(
        &self,
        storage: &MenuTreeStorage,
        menu_name: &str,
        active_trail: &[String],
        access: &dyn RouteAccessChecker,
        ctx: &LinkContext,
    ) -> Result<Option<Tree>, MenuError> {
        let mut params = MenuTreeParameters::default();
        if self.expand_all_items || (self.level == 1 && self.depth == 1) {
            if self.should_set_active_trail() {
                params.active_trail = active_trail.to_vec();
            }
        } else {
            // getCurrentRouteMenuTreeParameters().
            params.active_trail = active_trail.to_vec();
            params.expanded_parents = storage.expanded(menu_name, active_trail);
        }
        params.min_depth = Some(self.level.max(1));
        if self.depth > 0 {
            params.max_depth = Some((self.level + self.depth - 1).min(MAX_DEPTH));
        }
        if self.level > 1 {
            if params.active_trail.len() < self.level {
                return Ok(None);
            }
            let ids: Vec<&String> = params.active_trail.iter().rev().collect();
            params.root = ids
                .get(self.level - 1)
                .map(|s| (*s).clone())
                .unwrap_or_default();
            params.min_depth = Some(1);
            if self.depth > 0 {
                params.max_depth = Some((self.level - 1 + self.depth - 1).min(MAX_DEPTH));
            }
        }
        let mut tree = storage.load_tree(menu_name, &params);
        crate::tree::check_access(&mut tree, access, ctx)?;
        Ok(Some(generate_index_and_sort(tree, ctx)))
    }
}

/// One item of `MenuLinkTree::build()` (`#items`).
#[derive(Debug, Clone)]
pub struct MenuItem {
    /// The plugin ID (the key of `#items`).
    pub id: String,
    /// `title`.
    pub title: String,
    /// `url` (`getUrlObject()` with `set_active_class`).
    pub url: Url,
    /// `is_expanded`: the link has children and they are in the tree.
    pub is_expanded: bool,
    /// `is_collapsed`: the link has children that are not in the tree.
    pub is_collapsed: bool,
    /// `in_active_trail`.
    pub in_active_trail: bool,
    /// `below`.
    pub below: Vec<MenuItem>,
}

/// `MenuLinkTree::buildItems()`: the enabled and accessible links, and the
/// cache contexts of the links (`CacheableMetadata::createFromObject($link)`:
/// `LoginLogoutMenuLink` varies by `user.roles:authenticated`).
///
/// The access results' own cacheability is not collected: Rupal's route
/// access checker returns a boolean (gap).
pub fn build_items(
    tree: &[(String, TreeElement)],
    ctx: &LinkContext,
) -> (Vec<MenuItem>, Vec<String>) {
    let mut contexts = Vec::new();
    let items = build_items_inner(tree, ctx, &mut contexts);
    (items, contexts)
}

fn build_items_inner(
    tree: &[(String, TreeElement)],
    ctx: &LinkContext,
    contexts: &mut Vec<String>,
) -> Vec<MenuItem> {
    let mut items = Vec::new();
    for (_, data) in tree {
        let link: &MenuLinkDefinition = &data.link;
        if !link.enabled {
            continue;
        }
        if link.class == "Drupal\\user\\Plugin\\Menu\\LoginLogoutMenuLink" {
            let c = "user.roles:authenticated".to_owned();
            if !contexts.contains(&c) {
                contexts.push(c);
            }
        }
        if data.access == Some(false) {
            continue;
        }
        let mut url = link_url(link, ctx, true);
        url.options.insert("set_active_class", Value::Bool(true));
        items.push(MenuItem {
            id: link.id.clone(),
            title: link_title(link, ctx),
            url,
            is_expanded: data.has_children && !data.subtree.is_empty(),
            is_collapsed: data.has_children && data.subtree.is_empty(),
            in_active_trail: data.in_active_trail,
            below: build_items_inner(&data.subtree, ctx, contexts),
        });
    }
    items
}
