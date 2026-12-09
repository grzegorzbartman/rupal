//! `MenuLinkTree` (`menu.link_tree`): `load()` with [`MenuTreeParameters`]
//! over the `menu_tree` rows, the default manipulators (`checkAccess`,
//! `generateIndexAndSort`, `flatten`), the active link of a route, and the
//! link URL (`MenuLinkBase::getUrlObject()`).

use rupal_php_compat::{PhpArray, Value};
use rupal_routing::Url;

use crate::MenuError;
use crate::links::{MAX_DEPTH, MenuLinkDefinition, MenuTreeRow, route_param_key};

/// `MenuTreeParameters`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MenuTreeParameters {
    /// `setRoot()`: plugin ID of the root (`''`: the whole menu).
    pub root: String,
    /// `setMinDepth()` (relative to the root when a root is set).
    pub min_depth: Option<usize>,
    /// `setMaxDepth()` (relative to the root when a root is set).
    pub max_depth: Option<usize>,
    /// `addExpandedParents()`: only links whose parent is listed.
    pub expanded_parents: Vec<String>,
    /// `setActiveTrail()`.
    pub active_trail: Vec<String>,
    /// `onlyEnabledLinks()`.
    pub only_enabled: bool,
}

impl MenuTreeParameters {
    /// `setRoot($id)`.
    #[must_use]
    pub fn root(mut self, id: &str) -> Self {
        self.root = id.to_owned();
        self
    }

    /// `excludeRoot()`: `setMinDepth(1)`.
    #[must_use]
    pub fn exclude_root(mut self) -> Self {
        self.min_depth = Some(1);
        self
    }

    /// `setTopLevelOnly()`: `setMaxDepth(1)`.
    #[must_use]
    pub fn top_level_only(mut self) -> Self {
        self.max_depth = Some(1);
        self
    }

    /// `onlyEnabledLinks()`.
    #[must_use]
    pub fn only_enabled_links(mut self) -> Self {
        self.only_enabled = true;
        self
    }

    /// `setMaxDepth()`.
    #[must_use]
    pub fn max_depth(mut self, depth: usize) -> Self {
        self.max_depth = Some(depth.min(MAX_DEPTH));
        self
    }
}

/// `MenuLinkTreeElement`.
#[derive(Debug, Clone, PartialEq)]
pub struct TreeElement {
    /// The link.
    pub link: MenuLinkDefinition,
    /// `hasChildren`.
    pub has_children: bool,
    /// `depth`.
    pub depth: usize,
    /// `inActiveTrail`.
    pub in_active_trail: bool,
    /// `subtree`.
    pub subtree: Tree,
    /// `access` (`None` until `checkAccess`): TRUE when allowed.
    pub access: Option<bool>,
}

/// A menu tree level: elements by key (plugin ID after `load()`, the sort
/// index after `generateIndexAndSort`), in order.
pub type Tree = Vec<(String, TreeElement)>;

/// The `menu_tree` table of a site (all rows), the tree storage.
#[derive(Debug, Clone, Default)]
pub struct MenuTreeStorage {
    rows: Vec<MenuTreeRow>,
    /// `WorkspacesMenuTreeStorage::loadLinks()`: the plugin definitions of
    /// the `menu_link_content` revisions of the active workspace, by plugin
    /// ID.
    workspace_definitions: Vec<MenuLinkDefinition>,
}

impl MenuTreeStorage {
    /// The storage over the given rows.
    pub fn new(rows: Vec<MenuTreeRow>) -> Self {
        Self {
            rows,
            workspace_definitions: Vec::new(),
        }
    }

    /// The storage of a workspace: [`Self::load_tree`] replaces the
    /// `title`, `description`, `enabled`, `url`, `route_name`,
    /// `route_parameters` and `options` of the loaded links with those of
    /// the workspace's revisions (`WorkspacesMenuTreeStorage::loadLinks()`,
    /// after the conditions of the query: a link that Live disables stays
    /// out of a tree of enabled links).
    #[must_use]
    pub fn with_workspace_definitions(mut self, definitions: Vec<MenuLinkDefinition>) -> Self {
        self.workspace_definitions = definitions;
        self
    }

    /// The link of a loaded row with the workspace's revision applied.
    fn workspace_link(&self, row: &MenuTreeRow) -> Option<MenuTreeRow> {
        let d = self
            .workspace_definitions
            .iter()
            .rev()
            .find(|d| d.id == row.link.id)?;
        let mut row = row.clone();
        row.link.title = d.title.clone();
        row.link.description = d.description.clone();
        row.link.enabled = d.enabled;
        row.link.url.clone_from(&d.url);
        row.link.route_name.clone_from(&d.route_name);
        row.link.route_parameters = d.route_parameters.clone();
        row.link.options = d.options.clone();
        Some(row)
    }

    /// All rows.
    pub fn rows(&self) -> &[MenuTreeRow] {
        &self.rows
    }

    /// `loadFull()` of one link.
    pub fn load(&self, id: &str) -> Option<&MenuTreeRow> {
        self.rows.iter().find(|r| r.link.id == id)
    }

    /// `getSubtreeHeight($id)` (`MenuLinkManager::getChildDepth()`): 1 for
    /// a link without children, 0 for an unknown link.
    pub fn child_depth(&self, id: &str) -> usize {
        let Some(o) = self.load(id) else {
            return 0;
        };
        let Some(slot) = o.depth.checked_sub(1) else {
            return 0;
        };
        let max = self
            .rows
            .iter()
            .filter(|r| r.link.menu_name == o.link.menu_name && r.p.get(slot) == Some(&o.mlid))
            .map(|r| r.depth)
            .max()
            .unwrap_or(0);
        max.saturating_sub(o.depth) + 1
    }

    /// `MenuTreeStorage::loadByRoute()`: links of a route with these
    /// parameters (in one menu, if given), ordered by depth, weight, id.
    pub fn load_by_route(
        &self,
        route_name: &str,
        params: &PhpArray,
        menu_name: Option<&str>,
    ) -> Vec<&MenuTreeRow> {
        let key = route_param_key(params);
        let mut out: Vec<&MenuTreeRow> = self
            .rows
            .iter()
            .filter(|r| {
                r.link.route_name == route_name
                    && r.route_param_key == key
                    && menu_name.is_none_or(|m| r.link.menu_name == m)
            })
            .collect();
        out.sort_by(|a, b| {
            a.depth
                .cmp(&b.depth)
                .then(a.link.weight.cmp(&b.link.weight))
                .then_with(|| a.link.id.cmp(&b.link.id))
        });
        out
    }

    /// `MenuLinkTree::load($menu_name, $parameters)` (`loadTreeData()` and
    /// `createInstances()`).
    pub fn load_tree(&self, menu_name: &str, parameters: &MenuTreeParameters) -> Tree {
        let mut menu_name = menu_name.to_owned();
        let mut min_depth = parameters.min_depth;
        let mut max_depth = parameters.max_depth;
        let mut root_p: Option<(usize, [i64; MAX_DEPTH])> = None;
        if !parameters.root.is_empty() {
            let Some(root) = self.load(&parameters.root) else {
                return Vec::new();
            };
            root_p = Some((root.depth, root.p));
            menu_name.clone_from(&root.link.menu_name);
            min_depth = Some(min_depth.map_or(root.depth, |m| m + root.depth));
            max_depth = max_depth.map(|m| m + root.depth);
        }
        let min_depth = min_depth.unwrap_or(1);
        let mut links: Vec<&MenuTreeRow> = self
            .rows
            .iter()
            .filter(|r| {
                if r.link.menu_name != menu_name {
                    return false;
                }
                if let Some((depth, p)) = &root_p
                    && r.p[..*depth] != p[..*depth]
                {
                    return false;
                }
                if !parameters.expanded_parents.is_empty()
                    && !parameters.expanded_parents.contains(&r.link.parent)
                {
                    return false;
                }
                if min_depth > 1 && r.depth < min_depth {
                    return false;
                }
                if max_depth.is_some_and(|m| r.depth > m) {
                    return false;
                }
                !(parameters.only_enabled && !r.link.enabled)
            })
            .collect();
        links.sort_by_key(|r| r.p);
        // WorkspacesMenuTreeStorage::loadLinks().
        let replaced: Vec<MenuTreeRow>;
        if !self.workspace_definitions.is_empty() {
            replaced = links
                .iter()
                .map(|r| self.workspace_link(r).unwrap_or_else(|| (*r).clone()))
                .collect();
            links = replaced.iter().collect();
        }
        // doBuildTreeData(): array_reverse + array_pop.
        links.reverse();
        tree_data_recursive(&mut links, &parameters.active_trail, min_depth)
    }
}

fn tree_data_recursive(links: &mut Vec<&MenuTreeRow>, parents: &[String], depth: usize) -> Tree {
    let mut tree: Tree = Vec::new();
    while let Some(row) = links.pop() {
        let mut element = TreeElement {
            link: row.link.clone(),
            has_children: row.has_children,
            depth: row.depth,
            in_active_trail: parents.contains(&row.link.id),
            subtree: Vec::new(),
            access: None,
        };
        let mut next = links.last().map(|r| r.depth);
        if let Some(d) = next
            && d > depth
        {
            element.subtree = tree_data_recursive(links, parents, d);
            next = links.last().map(|r| r.depth);
        }
        let id = row.link.id.clone();
        match tree.iter_mut().find(|(k, _)| *k == id) {
            Some(slot) => slot.1 = element,
            None => tree.push((id, element)),
        }
        match next {
            None => break,
            Some(d) if d < depth => break,
            Some(_) => {}
        }
    }
    tree
}

/// What the access manipulator needs: `AccessManager::checkNamedRoute()`.
pub trait RouteAccessChecker: Send + Sync + std::fmt::Debug {
    /// TRUE when the current user may access the route.
    ///
    /// # Errors
    ///
    /// [`MenuError::NotImplemented`] when the route has access checks that
    /// Rupal does not have.
    fn check_named_route(&self, route_name: &str, params: &PhpArray) -> Result<bool, MenuError>;
}

/// `DefaultMenuLinkTreeManipulators::checkAccess()`: inaccessible links
/// lose their subtree. The route is the one of the link's URL object
/// (`$link->getUrlObject()`, [`link_route_name`]): the
/// `LoginLogoutMenuLink` of the account menu has no stored route and checks
/// `user.logout` (authenticated) or `user.login` (anonymous).
///
/// # Errors
///
/// From the access checker.
pub fn check_access(
    tree: &mut Tree,
    access: &dyn RouteAccessChecker,
    ctx: &LinkContext,
) -> Result<(), MenuError> {
    for (_, element) in tree.iter_mut() {
        if element.access.is_none() {
            let allowed = if element.link.url.is_empty() {
                access.check_named_route(
                    &link_route_name(&element.link, ctx),
                    &element.link.route_parameters,
                )?
            } else {
                true
            };
            element.access = Some(allowed);
        }
        if element.access == Some(true) {
            check_access(&mut element.subtree, access, ctx)?;
        } else {
            element.subtree.clear();
        }
    }
    Ok(())
}

/// `DefaultMenuLinkTreeManipulators::generateIndexAndSort()`: keys
/// `(50000 + weight) . ' ' . title . ' ' . id`, sorted (`ksort()`: these keys
/// are never numeric strings, so byte order).
pub fn generate_index_and_sort(tree: Tree, ctx: &LinkContext) -> Tree {
    let mut out: Tree = tree
        .into_iter()
        .map(|(_, mut e)| {
            e.subtree = generate_index_and_sort(std::mem::take(&mut e.subtree), ctx);
            let key = format!(
                "{} {} {}",
                50000 + e.link.weight,
                link_title(&e.link, ctx),
                e.link.id
            );
            (key, e)
        })
        .collect();
    out.sort_by(|a, b| a.0.as_bytes().cmp(b.0.as_bytes()));
    out
}

/// `DefaultMenuLinkTreeManipulators::flatten()`.
pub fn flatten(tree: Tree) -> Tree {
    let mut out = Vec::new();
    for (k, mut e) in tree {
        let sub = std::mem::take(&mut e.subtree);
        out.push((k, e));
        out.extend(flatten(sub));
    }
    out
}

/// Facts that link plugin classes read (`LoginLogoutMenuLink` reads the
/// current user).
#[derive(Debug, Clone, Copy, Default)]
pub struct LinkContext {
    /// `currentUser()->isAuthenticated()`.
    pub authenticated: bool,
}

/// `MenuLinkInterface::getTitle()` of the link's plugin class.
pub fn link_title(link: &MenuLinkDefinition, ctx: &LinkContext) -> String {
    match link.class.as_str() {
        "Drupal\\user\\Plugin\\Menu\\LoginLogoutMenuLink" => rupal_string_translation::translate(
            if ctx.authenticated {
                "Log out"
            } else {
                "Log in"
            },
            "",
        )
        .into_owned(),
        _ => link.title.translated(),
    }
}

/// `MenuLinkInterface::getRouteName()` of the link's plugin class.
pub fn link_route_name(link: &MenuLinkDefinition, ctx: &LinkContext) -> String {
    match link.class.as_str() {
        "Drupal\\user\\Plugin\\Menu\\LoginLogoutMenuLink" => if ctx.authenticated {
            "user.logout"
        } else {
            "user.login"
        }
        .to_owned(),
        _ => link.route_name.clone(),
    }
}

/// `MenuLinkBase::getUrlObject($title_attribute)`: the link options, the
/// description as the `title` attribute.
pub fn link_url(link: &MenuLinkDefinition, ctx: &LinkContext, title_attribute: bool) -> Url {
    let mut options = link.options.clone();
    if title_attribute && !link.description.is_empty() {
        let mut attrs = match options.get("attributes") {
            Some(Value::Array(a)) => a.clone(),
            _ => PhpArray::new(),
        };
        attrs.insert("title", Value::str(&link.description.translated()));
        options.insert("attributes", Value::Array(attrs));
    }
    if link.url.is_empty() {
        Url::from_route(
            &link_route_name(link, ctx),
            link.route_parameters.clone(),
            options,
        )
    } else {
        Url {
            target: rupal_routing::UrlTarget::Unrouted {
                uri: link.url.clone(),
                external: link.url.contains("://"),
            },
            options,
        }
    }
}

/// The route requirements that `SystemAdminMenuBlockAccessCheck` handles
/// (added by `AccessRouteAlterSubscriber` to the routes of
/// `SystemController::systemAdminMenuBlockPage` and `::overview`).
pub const ADMIN_BLOCK_REQUIREMENTS: [&str; 2] = [
    "_access_admin_menu_block_page",
    "_access_admin_overview_page",
];

/// `SystemAdminMenuBlockAccessCheck::access()`: `None` (neutral) when no
/// link of the `admin` menu has the route; else whether the user can reach
/// a child link (recursively through child block pages).
///
/// `has_block_requirement(route)` says whether a route has one of
/// [`ADMIN_BLOCK_REQUIREMENTS`]; `url_access(link)` is
/// `$link->getUrlObject()->access()` (the full route access check).
///
/// # Errors
///
/// From `url_access`.
pub fn admin_menu_block_access(
    storage: &MenuTreeStorage,
    route_name: &str,
    params: &PhpArray,
    ctx: &LinkContext,
    has_block_requirement: &dyn Fn(&str) -> bool,
    url_access: &dyn Fn(&MenuLinkDefinition) -> Result<bool, MenuError>,
) -> Result<Option<bool>, MenuError> {
    let links = storage.load_by_route(route_name, params, Some("admin"));
    let Some(link) = links.first() else {
        return Ok(None);
    };
    Ok(Some(has_access_to_child_menu_items(
        storage,
        &link.link,
        ctx,
        has_block_requirement,
        url_access,
    )?))
}

fn has_access_to_child_menu_items(
    storage: &MenuTreeStorage,
    link: &MenuLinkDefinition,
    ctx: &LinkContext,
    has_block_requirement: &dyn Fn(&str) -> bool,
    url_access: &dyn Fn(&MenuLinkDefinition) -> Result<bool, MenuError>,
) -> Result<bool, MenuError> {
    if !link.url.is_empty() {
        return Ok(false);
    }
    if !has_block_requirement(&link_route_name(link, ctx)) {
        return Ok(true);
    }
    let params = MenuTreeParameters::default()
        .root(&link.id)
        .exclude_root()
        .top_level_only()
        .only_enabled_links();
    for (_, element) in storage.load_tree("", &params) {
        if !url_access(&element.link)? {
            continue;
        }
        if has_access_to_child_menu_items(
            storage,
            &element.link,
            ctx,
            has_block_requirement,
            url_access,
        )? {
            return Ok(true);
        }
    }
    Ok(false)
}

/// `MenuParentFormSelector::getParentSelectOptions()`: per menu
/// `<menu>:` => `<label>`, then its links (`checkAccess`,
/// `generateIndexAndSort`; `--` per depth, titles truncated to 30
/// characters, `(disabled)`) down to `depth_limit`, without `exclude` and
/// its subtree.
///
/// # Errors
///
/// From the access checker.
pub fn parent_select_options(
    storage: &MenuTreeStorage,
    access: &dyn RouteAccessChecker,
    ctx: &LinkContext,
    menus: &[(String, String)],
    exclude: &str,
    depth_limit: usize,
) -> Result<Vec<(String, String)>, MenuError> {
    let mut out = Vec::new();
    for (menu, label) in menus {
        out.push((format!("{menu}:"), format!("<{label}>")));
        let parameters = MenuTreeParameters {
            max_depth: Some(depth_limit),
            ..MenuTreeParameters::default()
        };
        let mut tree = storage.load_tree(menu, &parameters);
        check_access(&mut tree, access, ctx)?;
        let tree = generate_index_and_sort(tree, ctx);
        let walk = ParentWalk {
            menu,
            exclude,
            depth_limit,
            ctx,
        };
        walk.walk(&tree, "--", &mut out);
    }
    Ok(out)
}

/// `MenuParentFormSelector::parentSelectOptionsTreeWalk()`.
struct ParentWalk<'a> {
    menu: &'a str,
    exclude: &'a str,
    depth_limit: usize,
    ctx: &'a LinkContext,
}

impl ParentWalk<'_> {
    fn walk(&self, tree: &Tree, indent: &str, out: &mut Vec<(String, String)>) {
        for (_, element) in tree {
            if element.depth > self.depth_limit {
                break;
            }
            if element.access != Some(true) {
                continue;
            }
            let link = &element.link;
            if link.id == self.exclude {
                continue;
            }
            let mut title = format!(
                "{indent} {}",
                rupal_component::unicode::truncate(&link_title(link, self.ctx), 30, true, false, 1)
            );
            if !link.enabled {
                title.push_str(" (disabled)");
            }
            out.push((format!("{}:{}", self.menu, link.id), title));
            self.walk(&element.subtree, &format!("{indent}--"), out);
        }
    }
}
