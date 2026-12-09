//! The left sidebar: `NavigationRenderer::doBuildNavigation()` with the
//! section of `navigation.block_layout` (layout `navigation_layout`, the
//! blocks `navigation_menu:*`, `navigation_link`, `navigation_user`),
//! `navigation-menu.html.twig`, `block--navigation.html.twig` and the
//! layout template `navigation.html.twig`.

use rupal_menu::links::MenuLinkDefinition;
use rupal_menu::tree::{
    MenuTreeParameters, Tree, TreeElement, check_access, generate_index_and_sort, link_title,
    link_url,
};
use rupal_module_layout_builder::section::{SectionComponent, sections_from_config};
use rupal_page::{MenuContext, PageContext, PageError};
use rupal_php_compat::{ArrayKey, PhpArray, Value};
use rupal_routing::{Url, UrlGenerator, UrlTarget};
use rupal_theme::values::{attribute_value, url_value};

use crate::markup::{Icon, clean_class};

/// `NavigationMenuBlock::NAVIGATION_MAX_DEPTH` is for the form; the tree
/// depth limit is `MenuTreeStorage::maxDepth()`.
const MENU_MAX_DEPTH: usize = 9;

/// The `_controller` of admin block pages (`addSecondLevelOverviewLinks()`).
const ADMIN_BLOCK_PAGE: &str =
    "Drupal\\system\\Controller\\SystemController::systemAdminMenuBlockPage";

/// One item of a built menu (`MenuLinkTree::build()` `#items`).
#[derive(Debug, Clone)]
pub struct Item {
    /// `title`.
    pub title: String,
    /// `url`.
    pub url: Url,
    /// `original_link.pluginId` (`None`: the link block's item).
    pub plugin_id: Option<String>,
    /// `icon` (top-level items of navigation menus).
    pub icon: Option<Icon>,
    /// `below`.
    pub below: Vec<Item>,
}

/// URL strings and system paths of the request.
pub struct Urls<'a> {
    generator: UrlGenerator<'a>,
    /// CSRF placeholders of generated URLs (placeholder, path).
    pub csrf: std::cell::RefCell<Vec<(String, String)>>,
}

impl std::fmt::Debug for Urls<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Urls").finish_non_exhaustive()
    }
}

impl<'a> Urls<'a> {
    /// The generator of the page's routes and host.
    pub fn new(menu: &'a MenuContext, ctx: &PageContext) -> Self {
        Self {
            generator: UrlGenerator::new(
                &menu.routes,
                ctx.request.language.url_context(&ctx.request.host),
            ),
            csrf: std::cell::RefCell::default(),
        }
    }

    /// `$url->toString()`.
    pub fn string(&self, url: &Url) -> String {
        match self.generator.to_string(url) {
            Ok(g) => {
                self.csrf.borrow_mut().extend(g.csrf_placeholders);
                g.url
            }
            Err(_) => String::new(),
        }
    }

    /// `Url::getInternalPath()` for `data-drupal-link-system-path`.
    pub fn system_path(&self, url: &Url) -> Option<String> {
        let UrlTarget::Route { name, parameters } = &url.target else {
            return None;
        };
        if name == "<front>" {
            return Some("<front>".into());
        }
        self.generator
            .path_from_route(name, parameters)
            .ok()
            .map(|p| p.trim_start_matches('/').to_owned())
    }
}

fn enabled_and_accessible(e: &TreeElement) -> bool {
    e.link.enabled && e.access != Some(false)
}

/// `NavigationMenuLinkTreeManipulators::addSecondLevelOverviewLinks()`.
fn add_second_level_overview_links(tree: &mut Tree, menu: &MenuContext) {
    for (_, item) in tree.iter_mut() {
        if !enabled_and_accessible(item) {
            continue;
        }
        for (_, sub) in item.subtree.iter_mut() {
            if should_add_overview_link(sub, menu) {
                let mut link: MenuLinkDefinition = sub.link.clone();
                link.id = format!("{}.navigation_overview", sub.link.id);
                link.title = rupal_menu::title::Title::t("Overview");
                link.parent.clone_from(&sub.link.id);
                link.provider = "navigation".into();
                link.weight = -1000;
                let overview = TreeElement {
                    link,
                    has_children: false,
                    depth: sub.depth + 1,
                    in_active_trail: sub.in_active_trail,
                    subtree: Vec::new(),
                    access: sub.access,
                };
                sub.subtree
                    .push((format!("{}.navigation_overview", sub.link.id), overview));
            }
        }
    }
}

fn should_add_overview_link(e: &TreeElement, menu: &MenuContext) -> bool {
    if e.subtree.is_empty() || !enabled_and_accessible(e) {
        return false;
    }
    let route = &e.link.route_name;
    if route == "<nolink>" || route == "<button>" {
        return false;
    }
    let mut visible = false;
    for (_, sub) in &e.subtree {
        if enabled_and_accessible(sub) {
            visible = true;
        }
        if &sub.link.route_name == route {
            return false;
        }
    }
    if !visible {
        return false;
    }
    match menu.routes.route_by_name(route) {
        Some(entry) => {
            let controller = entry
                .route
                .default("_controller")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .trim_start_matches('\\');
            controller != ADMIN_BLOCK_PAGE
        }
        None => true,
    }
}

/// The `navigation` icon of a top-level link: the defaults of
/// `NavigationMenuLinkTree::build()` merged with the URL option `icon`.
fn link_icon(link: &MenuLinkDefinition) -> Icon {
    let mut icon = Icon::button(&clean_class(&link.id.replace('.', "_")));
    if let Some(Value::Array(option)) = link.options.get("icon") {
        if let Some(id) = option.get("icon_id").and_then(Value::as_str) {
            id.clone_into(&mut icon.id);
        }
        if let Some(Value::Array(settings)) = option.get("settings") {
            if let Some(class) = settings.get("class").and_then(Value::as_str) {
                class.clone_into(&mut icon.class);
            }
            if let Some(size) = settings.get("size") {
                icon.size = rupal_page::context::php_text(size)
                    .parse()
                    .unwrap_or(icon.size);
            }
        }
    }
    icon
}

/// `MenuLinkTree::build()` items (`buildItems()`): accessible links only.
fn build_items(tree: &Tree, menu: &MenuContext, top: bool) -> Vec<Item> {
    let mut items = Vec::new();
    for (_, e) in tree {
        if e.access == Some(false) {
            continue;
        }
        let mut url = link_url(&e.link, &menu.link, true);
        url.options.insert("set_active_class", Value::Bool(true));
        items.push(Item {
            title: link_title(&e.link, &menu.link),
            url,
            plugin_id: Some(e.link.id.clone()),
            icon: top.then(|| link_icon(&e.link)),
            below: build_items(&e.subtree, menu, false),
        });
    }
    items
}

/// The items of a `navigation_menu:<menu>` block (`NavigationMenuBlock::build()`).
///
/// # Errors
///
/// Access checks Rupal does not have.
pub fn menu_block_items(
    menu: &MenuContext,
    menu_name: &str,
    level: usize,
    depth: usize,
) -> Result<Vec<Item>, PageError> {
    let parameters = MenuTreeParameters {
        min_depth: Some(level.max(1)),
        max_depth: Some((level + depth).min(MENU_MAX_DEPTH)),
        only_enabled: true,
        ..MenuTreeParameters::default()
    };
    let mut tree = menu.storage.load_tree(menu_name, &parameters);
    check_access(&mut tree, menu.access.as_ref(), &menu.link)
        .map_err(rupal_page::context::menu_error)?;
    add_second_level_overview_links(&mut tree, menu);
    let mut tree = generate_index_and_sort(tree, &menu.link);
    // NavigationHooks::navigationMenuLinkTreeAlter().
    tree.retain(|(_, e)| {
        !(e.link.menu_name == "admin"
            && (e.link.id == "help.main" || e.link.id == "system.admin_content"))
    });
    Ok(build_items(&tree, menu, true))
}

/// The items of the user block (`NavigationUserBlock::buildLinks()`): a
/// wrapper link to `user.page` titled with the display name, with the links
/// of `navigation-user-links` below.
///
/// # Errors
///
/// Access checks Rupal does not have.
pub fn user_block_items(menu: &MenuContext, display_name: &str) -> Result<Vec<Item>, PageError> {
    let parameters = MenuTreeParameters {
        min_depth: Some(1),
        max_depth: Some(2),
        only_enabled: true,
        ..MenuTreeParameters::default()
    };
    let subtree = menu.storage.load_tree("navigation-user-links", &parameters);
    let mut link = MenuLinkDefinition::new("navigation.user_links.user.wrapper");
    link.menu_name = "navigation-user-links".into();
    link.route_name = "user.page".into();
    link.title = rupal_menu::title::Title::Plain(display_name.to_owned());
    link.provider = "navigation".into();
    link.enabled = true;
    let mut tree: Tree = vec![(
        link.id.clone(),
        TreeElement {
            link,
            has_children: true,
            depth: 1,
            in_active_trail: false,
            subtree,
            access: None,
        },
    )];
    check_access(&mut tree, menu.access.as_ref(), &menu.link)
        .map_err(rupal_page::context::menu_error)?;
    let tree = generate_index_and_sort(tree, &menu.link);
    Ok(build_items(&tree, menu, true))
}

/// `NavigationMenuLinkTree::build()` `#items` for `navigation-menu.html.twig`
/// (keyed by plugin ID; `original_link` is the link's `pluginId`, `icon` the
/// `navigation` pack icon of top-level items). Generating each URL here
/// collects its CSRF placeholders (attached by the caller).
pub fn items_array(items: &[Item], urls: &Urls<'_>) -> PhpArray {
    let mut out = PhpArray::new();
    for (i, item) in items.iter().enumerate() {
        let _ = urls.string(&item.url);
        let mut a = PhpArray::new();
        a.insert("is_expanded", Value::Bool(false));
        a.insert("is_collapsed", Value::Bool(!item.below.is_empty()));
        a.insert("in_active_trail", Value::Bool(false));
        a.insert("attributes", attribute_value(PhpArray::new()));
        a.insert("title", Value::str(&item.title));
        a.insert("url", url_value(&item.url));
        a.insert("below", Value::Array(items_array(&item.below, urls)));
        if let Some(id) = &item.plugin_id {
            let mut link = PhpArray::new();
            link.insert("pluginId", Value::str(id));
            a.insert("original_link", Value::Array(link));
        }
        if let Some(icon) = &item.icon {
            a.insert("icon", icon.to_php());
        }
        match &item.plugin_id {
            Some(id) => out.insert(id.as_str(), Value::Array(a)),
            None => out.insert(
                ArrayKey::Int(i64::try_from(i).unwrap_or(0)),
                Value::Array(a),
            ),
        };
    }
    out
}

/// The `navigation_menu` render array of a menu (`MenuLinkTree::build()`
/// with `NavigationMenuLinkTree`'s `#theme` suggestion and the block's `#title`).
pub fn menu_array(menu_name: &str, title: &str, items: PhpArray) -> PhpArray {
    let mut a = PhpArray::new();
    a.insert(
        "#theme",
        Value::str(&format!("navigation_menu__{}", menu_name.replace('-', "_"))),
    );
    a.insert("#menu_name", Value::str(menu_name));
    a.insert("#items", Value::Array(items));
    a.insert("#title", Value::str(title));
    a
}

/// `BlockComponentRenderArray::onBuildRender()` with `NavigationLayout`'s
/// `block__navigation` theme hook.
pub fn block_array(c: &SectionComponent, content: PhpArray) -> PhpArray {
    let id = conf(&c.configuration, "id");
    let (base, derivative) = match id.split_once(':') {
        Some((b, d)) => (b.to_owned(), Value::str(d)),
        None => (id.clone(), Value::Null),
    };
    let mut build = PhpArray::new();
    build.insert("#theme", Value::str("block__navigation"));
    build.insert("#configuration", Value::Array(c.configuration.clone()));
    build.insert("#plugin_id", Value::str(&id));
    build.insert("#base_plugin_id", Value::str(&base));
    build.insert("#derivative_plugin_id", derivative);
    build.insert("#in_preview", Value::Bool(false));
    build.insert("#weight", Value::Int(c.weight));
    build.insert("content", Value::Array(content));
    build
}

/// The regions of the `navigation` layout (`navigation.layouts.yml`).
const REGIONS: [&str; 2] = ["content", "footer"];

/// The components of section 0 of the navigation section storage
/// (`NavigationSectionStorage::getSections()`: config
/// `navigation.block_layout`, read with layout_builder's [`Section`]), by
/// region of the `navigation` layout, each in `getComponentsByRegion()`
/// order (by weight, stable).
///
/// # Errors
///
/// A section of the wrong shape.
pub fn section_components(
    ctx: &PageContext,
) -> Result<Vec<(String, Vec<SectionComponent>)>, PageError> {
    let sections = sections_from_config(ctx.config.value("navigation.block_layout", &["sections"]))
        .map_err(|e| PageError::Setup(e.to_string()))?;
    let section = sections.first();
    Ok(REGIONS
        .iter()
        .map(|region| {
            let components = section
                .map(|s| {
                    s.components_by_region(region)
                        .into_iter()
                        .cloned()
                        .collect()
                })
                .unwrap_or_default();
            ((*region).to_owned(), components)
        })
        .collect())
}

/// Text of a configuration value.
pub fn conf(c: &PhpArray, key: &str) -> String {
    c.get(key)
        .map(rupal_page::context::php_text)
        .unwrap_or_default()
}
