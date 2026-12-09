//! Block plugins (`plugin.manager.block`, `Drupal\Core\Block`) and the core
//! block plugins `page_title_block`, `local_tasks_block` and
//! `local_actions_block`.

use std::borrow::Cow;

use rupal_php_compat::{PhpArray, Value};
use rupal_plugin::{CreateArgs, CreatePlugin, PluginError, plugin};
use rupal_render::Element;

use crate::context::PageContext;
use crate::error::PageError;

/// What kind of block a plugin is (`MainContentBlockPluginInterface`,
/// `TitleBlockPluginInterface` or neither).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BlockKind {
    /// A normal block: built lazily (`#lazy_builder`).
    #[default]
    Normal,
    /// The main content block: gets the main content of the page.
    MainContent,
    /// The page title block: gets the title of the page.
    Title,
}

/// The `#[Block]` attribute of a block plugin.
#[derive(Debug, Clone)]
pub struct BlockDefinition {
    /// `admin_label`.
    pub admin_label: Cow<'static, str>,
    /// The PHP provider (`system`, `core`, `user`): `#configuration['provider']`.
    pub provider: Cow<'static, str>,
    /// Main content, title or normal block.
    pub kind: BlockKind,
}

/// The configuration of a block plugin: the `settings` of a `block.block.*`
/// config entity (`id`, `label`, `label_display`, `provider`, plugin keys).
#[derive(Debug, Clone, Default)]
pub struct BlockConfiguration(pub PhpArray);

/// What a block's `build()` gets.
#[derive(Debug)]
pub struct BlockBuildContext<'a> {
    /// The page facts.
    pub page: &'a PageContext,
    /// The main content (`setMainContent()`): the main content block takes it.
    pub main_content: &'a mut Option<Element>,
    /// The page title (`setTitle()`): a string or a markup object.
    pub title: &'a Value,
}

/// The future of a request-bound block build ([`BlockPlugin::deferred_build`]).
pub type BlockBuildFuture = futures::future::BoxFuture<'static, Result<Element, PageError>>;

/// A block build that needs the request (the database: a views block runs
/// its query). The page builder runs it after the display
/// variant, before the page is rendered (`LazyContent::resolve()`).
pub type DeferredBlockBuild = Box<
    dyn FnOnce(
            std::sync::Arc<PageContext>,
            std::sync::Arc<crate::controller::ControllerRequest>,
        ) -> BlockBuildFuture
        + Send,
>;

/// `BlockPluginInterface`.
pub trait BlockPlugin: Send + Sync + std::fmt::Debug {
    /// `build()` with async work (database queries): when this returns a
    /// build, the block page variant uses it instead of [`BlockPlugin::build`].
    /// Only normal (lazy) blocks use it.
    fn deferred_build(&self, _ctx: &PageContext) -> Option<DeferredBlockBuild> {
        None
    }

    /// `getCacheContexts()` with the page facts (a views block reads its
    /// display's cache metadata from the page config). Default:
    /// [`BlockPlugin::cache_contexts`].
    fn page_cache_contexts(&self, _ctx: &PageContext) -> Vec<String> {
        self.cache_contexts()
    }

    /// `BlockPluginTrait::access()` → `blockAccess()`: TRUE when allowed.
    fn access(&self, _ctx: &PageContext) -> bool {
        true
    }

    /// A `hook_block_build_BASE_BLOCK_ID_alter()` that sets `#access` FALSE
    /// on the block's build: the block stays in its region (the region is
    /// not empty for the page template) but renders nothing.
    fn build_access_denied(&self, _ctx: &PageContext) -> bool {
        false
    }

    /// `build()`: the content render array. An empty element is an empty
    /// block (rendered as `''`).
    ///
    /// # Errors
    ///
    /// [`PageError::NotImplemented`] when the content needs code that is not
    /// ported yet. The error is raised only when the block is rendered.
    fn build(&self, ctx: &mut BlockBuildContext<'_>) -> Result<Element, PageError>;

    /// `getCacheContexts()` of the plugin.
    fn cache_contexts(&self) -> Vec<String> {
        Vec::new()
    }

    /// The cache contexts of the access result of `blockAccess()`: they
    /// bubble to the page (`BlockRepository::getVisibleBlocksPerRegion()`),
    /// not into the block's `#cache`.
    fn access_cache_contexts(&self, _ctx: &PageContext) -> Vec<String> {
        Vec::new()
    }

    /// `createPlaceholder()`: the block is rendered as a placeholder (its
    /// region then holds the placeholder markup, so the region prints even
    /// when the block turns out empty).
    fn create_placeholder(&self) -> bool {
        false
    }
}

rupal_plugin::declare_plugin_type! {
    /// `plugin.manager.block`
    pub struct Block: "block" {
        definition = BlockDefinition;
        instance = dyn BlockPlugin;
        configuration = BlockConfiguration;
    }
}

/// `PageTitleBlock` (`page_title_block`): `#type page_title` with the title.
#[plugin(Block, id = "page_title_block", module = "core", definition = BlockDefinition {
    admin_label: Cow::Borrowed("Page title"),
    provider: Cow::Borrowed("core"),
    kind: BlockKind::Title,
})]
#[derive(Debug)]
pub struct PageTitleBlock;

impl CreatePlugin<Block> for PageTitleBlock {
    fn create(_args: CreateArgs<'_, Block>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

impl BlockPlugin for PageTitleBlock {
    fn build(&self, ctx: &mut BlockBuildContext<'_>) -> Result<Element, PageError> {
        let mut el = Element::new();
        el.set_prop("#type", &Value::str("page_title"))?;
        el.set_prop("#title", ctx.title)?;
        Ok(el)
    }
}

/// `LocalTasksBlock` (`local_tasks_block`): the primary and secondary
/// tabs of the current route (`LocalTaskManager::getLocalTasks()`); a level
/// with only one visible tab is not shown.
#[plugin(Block, id = "local_tasks_block", module = "core", definition = BlockDefinition {
    admin_label: Cow::Borrowed("Tabs"),
    provider: Cow::Borrowed("core"),
    kind: BlockKind::Normal,
})]
#[derive(Debug)]
pub struct LocalTasksBlock {
    primary: bool,
    secondary: bool,
}

impl CreatePlugin<Block> for LocalTasksBlock {
    fn create(args: CreateArgs<'_, Block>) -> Result<Self, PluginError> {
        let level = |k: &str| {
            args.configuration
                .0
                .get(k)
                .is_none_or(|v| !rupal_render::markup::php_empty(v))
        };
        Ok(Self {
            primary: level("primary"),
            secondary: level("secondary"),
        })
    }
}

impl BlockPlugin for LocalTasksBlock {
    fn build_access_denied(&self, ctx: &PageContext) -> bool {
        // `NavigationHooks::blockBuildLocalTasksBlockAlter()` sets `#access`
        // FALSE when the navigation top bar shows the tabs as page actions
        // (content entity routes); umami's page
        // template still prints its `layout-tabs` wrapper for the region.
        crate::entity_route::navigation_shows_local_tasks(ctx)
    }

    fn create_placeholder(&self) -> bool {
        true
    }

    fn build(&self, ctx: &mut BlockBuildContext<'_>) -> Result<Element, PageError> {
        // Exception pages have no tabs (`$request->attributes->has('exception')`).
        if routes_without_tasks(&ctx.page.request.route) || ctx.page.request.status >= 400 {
            return Ok(empty_with_contexts(&["route"]));
        }
        if single_tab_for_anonymous(ctx.page) {
            let mut el = Element::new();
            local_tasks_cacheability(ctx.page, &mut el);
            return Ok(el);
        }
        let Some(menu) = ctx.page.menu.as_ref() else {
            return Err(PageError::NotImplemented(format!(
                "block local_tasks_block on route {}: no menu context",
                ctx.page.request.route
            )));
        };
        let levels = menu.local_task_tabs(&ctx.page.request.route)?;
        let visible = |tabs: &PhpArray| {
            tabs.iter()
                .filter(|(_, t)| {
                    !t.as_array()
                        .and_then(|a| a.get("#access"))
                        .is_some_and(|a| matches!(a, Value::Bool(false)))
                })
                .count()
        };
        let mut tabs = PhpArray::new();
        tabs.insert("#theme", Value::str("menu_local_tasks"));
        let mut any = false;
        for (key, enabled, level) in [
            ("#primary", self.primary, 0),
            ("#secondary", self.secondary, 1),
        ] {
            if !enabled {
                continue;
            }
            let list = levels.get(level).cloned().unwrap_or_default();
            if visible(&list) > 1 {
                any = true;
                tabs.insert(key, Value::Array(list));
            } else {
                tabs.insert(key, Value::Array(PhpArray::new()));
            }
        }
        let mut el = if any {
            Element::from_php(&tabs)?
        } else {
            Element::new()
        };
        local_tasks_cacheability(ctx.page, &mut el);
        Ok(el)
    }

    // No getCacheContexts() in PHP's LocalTasksBlock: `route` bubbles from
    // the build only (the lazy block's `#cache` hashes into the BigPipe
    // ID).
}

/// The cacheability that `LocalTasksBlock::build()` applies to its build:
/// the `route` context of `LocalTaskManager::getLocalTasks()`, the tag
/// `local_task` of the manager, the cache tags of an entity route
/// parameter (`node:<nid>`), and the context of the access check of
/// layout_builder's "Layout" task on node routes
/// (`layout_builder_is_active:node`, bubbled for anonymous users too). It is
/// part of the render cache item and its cache ID (golden: `cache_render` of the reference site).
fn local_tasks_cacheability(page: &PageContext, el: &mut Element) {
    let node = page
        .request
        .route
        .starts_with("entity.node.")
        .then(|| page.request.raw_parameter("node"))
        .flatten();
    let mut contexts = vec!["route".to_owned()];
    if node.is_some() && page.module_exists("layout_builder") {
        contexts.push("layout_builder_is_active:node".to_owned());
    }
    let mut tags = vec!["local_task".to_owned()];
    if let Some(nid) = node {
        tags.push(format!("node:{nid}"));
    }
    tags.extend(display_route_tags(page));
    let c = el.cache_mut();
    c.contexts = Some(contexts);
    c.tags = Some(tags);
}

/// The cache tags that the tasks' access results and upcast parameters add
/// on the view display routes of a node type (golden: the `cache_render`
/// rows of the local tasks blocks of the reference site): the display of the route (`default` on the Manage
/// display page and the defaults layout), the display list and the node
/// type on the Field UI pages. Saving the display invalidates the tabs.
fn display_route_tags(page: &PageContext) -> Vec<String> {
    let route = page.request.route.as_str();
    let field_ui = matches!(
        route,
        "entity.entity_view_display.node.default"
            | "entity.entity_view_display.node.view_mode"
            | "entity.entity_view_display_overview.node"
    );
    if !field_ui && route != "layout_builder.defaults.node.view" {
        return Vec::new();
    }
    let Some(bundle) = page.request.raw_parameter("node_type") else {
        return Vec::new();
    };
    let mut tags = Vec::new();
    let mode = page
        .request
        .raw_parameter("view_mode_name")
        .or_else(|| page.request.route_default("view_mode_name"));
    if route != "entity.entity_view_display_overview.node"
        && let Some(mode) = mode
    {
        tags.push(format!(
            "config:core.entity_view_display.node.{bundle}.{mode}"
        ));
    }
    if field_ui {
        tags.push("config:entity_view_display_list".to_owned());
        tags.push(format!("config:node.type.{bundle}"));
    }
    tags
}

/// `LocalActionsBlock` (`local_actions_block`): the actions that appear on
/// the current route (`LocalActionManager::getActionsForRoute()`).
#[plugin(Block, id = "local_actions_block", module = "core", definition = BlockDefinition {
    admin_label: Cow::Borrowed("Primary admin actions"),
    provider: Cow::Borrowed("core"),
    kind: BlockKind::Normal,
})]
#[derive(Debug)]
pub struct LocalActionsBlock;

impl CreatePlugin<Block> for LocalActionsBlock {
    fn create(_args: CreateArgs<'_, Block>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

impl BlockPlugin for LocalActionsBlock {
    fn create_placeholder(&self) -> bool {
        true
    }

    fn build(&self, ctx: &mut BlockBuildContext<'_>) -> Result<Element, PageError> {
        // Exception pages have no tabs (`$request->attributes->has('exception')`).
        if routes_without_tasks(&ctx.page.request.route) || ctx.page.request.status >= 400 {
            return Ok(empty_with_contexts(&["route"]));
        }
        if single_tab_for_anonymous(ctx.page) {
            let mut el = Element::new();
            local_tasks_cacheability(ctx.page, &mut el);
            return Ok(el);
        }
        let Some(menu) = ctx.page.menu.as_ref() else {
            return Err(PageError::NotImplemented(format!(
                "block local_actions_block on route {}: no menu context",
                ctx.page.request.route
            )));
        };
        let actions = menu.local_actions_for(
            &ctx.page.request.route,
            &ctx.page.request.destination,
            &ctx.page.request.query,
        )?;
        if actions.is_empty() {
            return Ok(empty_with_contexts(&["route"]));
        }
        let mut el = Element::from_php(&actions)?;
        el.cache_mut().contexts = Some(vec!["route".into()]);
        Ok(el)
    }

    // No getCacheContexts() in PHP's LocalActionsBlock (see LocalTasksBlock).
}

/// Routes that have no local tasks or actions in core (`*.links.task.yml`,
/// `*.links.action.yml` of the standard profile's modules name none of them).
fn routes_without_tasks(route: &str) -> bool {
    matches!(
        route,
        "system.403" | "system.404" | "system.4xx" | "system.401"
    )
}

/// Entity view pages for anonymous users: of the entity's tabs (`View`,
/// `Edit`, `Delete`, `Revisions`) only `View` is accessible, and
/// `LocalTasksBlock::build()` does not display single tabs; entity view
/// routes have no local actions.
fn single_tab_for_anonymous(page: &crate::PageContext) -> bool {
    !page.account.is_authenticated()
        && !page.account.is_admin
        && matches!(
            page.request.route.as_str(),
            "entity.node.canonical" | "entity.taxonomy_term.canonical"
        )
}

/// An empty build that only carries cache contexts.
pub fn empty_with_contexts(contexts: &[&str]) -> Element {
    let mut el = Element::new();
    let c = el.cache_mut();
    c.contexts = Some(contexts.iter().map(|s| (*s).to_owned()).collect());
    el
}
