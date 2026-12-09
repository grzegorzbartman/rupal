//! The block plugins of the system module.

use std::borrow::Cow;

use rupal_menu::block::{MenuBlockConfig, MenuItem, build_items};
use rupal_page::PageError;
use rupal_page::blocks::{Block, BlockBuildContext, BlockDefinition, BlockKind, BlockPlugin};
use rupal_php_compat::{PhpArray, Value};
use rupal_plugin::{CreateArgs, CreatePlugin, PluginError, plugin};
use rupal_render::Element;

macro_rules! simple_create {
    ($t:ty) => {
        impl CreatePlugin<Block> for $t {
            fn create(_args: CreateArgs<'_, Block>) -> Result<Self, PluginError> {
                Ok(Self)
            }
        }
    };
}

/// `SystemMainBlock` (`system_main_block`): the main content.
#[plugin(Block, id = "system_main_block", definition = BlockDefinition {
    admin_label: Cow::Borrowed("Main page content"),
    provider: Cow::Borrowed("system"),
    kind: BlockKind::MainContent,
})]
#[derive(Debug)]
pub struct SystemMainBlock;
simple_create!(SystemMainBlock);

impl BlockPlugin for SystemMainBlock {
    fn build(&self, ctx: &mut BlockBuildContext<'_>) -> Result<Element, PageError> {
        Ok(ctx.main_content.take().unwrap_or_default())
    }
}

/// `SystemMessagesBlock` (`system_messages_block`).
#[plugin(Block, id = "system_messages_block", definition = BlockDefinition {
    admin_label: Cow::Borrowed("Messages"),
    provider: Cow::Borrowed("system"),
    kind: BlockKind::Normal,
})]
#[derive(Debug)]
pub struct SystemMessagesBlock;
simple_create!(SystemMessagesBlock);

impl BlockPlugin for SystemMessagesBlock {
    fn build(&self, _ctx: &mut BlockBuildContext<'_>) -> Result<Element, PageError> {
        let mut el = Element::new();
        el.set_prop("#type", &Value::str("status_messages"))?;
        el.set_prop("#include_fallback", &Value::Bool(true))?;
        Ok(el)
    }
}

/// `SystemPoweredByBlock` (`system_powered_by_block`).
#[plugin(Block, id = "system_powered_by_block", definition = BlockDefinition {
    admin_label: Cow::Borrowed("Powered by Drupal"),
    provider: Cow::Borrowed("system"),
    kind: BlockKind::Normal,
})]
#[derive(Debug)]
pub struct SystemPoweredByBlock;
simple_create!(SystemPoweredByBlock);

impl BlockPlugin for SystemPoweredByBlock {
    fn build(&self, _ctx: &mut BlockBuildContext<'_>) -> Result<Element, PageError> {
        Ok(Element::markup(
            "<span>Powered by <a href=\"https://www.drupal.org\">Drupal</a></span>",
        ))
    }
}

/// `SystemBreadcrumbBlock` (`system_breadcrumb_block`):
/// `BreadcrumbManager::build()->toRenderable()`. The breadcrumb is built
/// per request by rupal-http (`ctx.breadcrumb`, rupal-menu's builders: term,
/// help, path-based, and the layout_builder/menu_ui alters).
#[plugin(Block, id = "system_breadcrumb_block", definition = BlockDefinition {
    admin_label: Cow::Borrowed("Breadcrumbs"),
    provider: Cow::Borrowed("system"),
    kind: BlockKind::Normal,
})]
#[derive(Debug)]
pub struct SystemBreadcrumbBlock;
simple_create!(SystemBreadcrumbBlock);

impl BlockPlugin for SystemBreadcrumbBlock {
    fn create_placeholder(&self) -> bool {
        true
    }

    fn build(&self, ctx: &mut BlockBuildContext<'_>) -> Result<Element, PageError> {
        let Some(breadcrumb) = ctx.page.breadcrumb.as_ref() else {
            return Err(PageError::NotImplemented(format!(
                "block system_breadcrumb_block on route {}: breadcrumb not built",
                ctx.page.request.route
            )));
        };
        breadcrumb_renderable(breadcrumb)
    }
}

/// `Breadcrumb::toRenderable()`: `#cache` always; `#theme breadcrumb` with
/// `#links` (each link as `text` and `url`, the values that
/// `BreadcrumbPreprocess::preprocessBreadcrumb()` reads from a `Link`) when
/// there are links.
///
/// # Errors
///
/// Invalid render array values (none in practice).
pub fn breadcrumb_renderable(
    breadcrumb: &rupal_menu::breadcrumb::Breadcrumb,
) -> Result<Element, PageError> {
    let mut el = Element::new();
    if !breadcrumb.is_empty() {
        let mut links = PhpArray::new();
        for link in &breadcrumb.links {
            let mut item = PhpArray::new();
            item.insert(
                "text",
                if link.markup {
                    rupal_render::markup::markup_value(&link.text)
                } else {
                    Value::str(&link.text)
                },
            );
            item.insert("url", Value::str(&link.url));
            links.push(Value::Array(item));
        }
        el.set_prop("#theme", &Value::str("breadcrumb"))?;
        el.set_prop("#links", &Value::Array(links))?;
    }
    let c = el.cache_mut();
    c.contexts = Some(breadcrumb.contexts.clone());
    c.tags = Some(breadcrumb.tags.clone());
    Ok(el)
}

/// `SystemBrandingBlock` (`system_branding_block`): the site logo (theme
/// setting `logo.url`), the site name and the slogan (`system.site`), each
/// with `#access` from the block configuration; `system_preprocess_block`
/// (rupal-theme) turns them into the `site_*` template variables.
#[plugin(Block, id = "system_branding_block", definition = BlockDefinition {
    admin_label: Cow::Borrowed("Site branding"),
    provider: Cow::Borrowed("system"),
    kind: BlockKind::Normal,
})]
#[derive(Debug)]
pub struct SystemBrandingBlock {
    use_site_logo: Value,
    use_site_name: Value,
    use_site_slogan: Value,
}

impl CreatePlugin<Block> for SystemBrandingBlock {
    fn create(args: CreateArgs<'_, Block>) -> Result<Self, PluginError> {
        // defaultConfiguration(): all three TRUE.
        let setting = |k: &str| {
            args.configuration
                .0
                .get(k)
                .cloned()
                .unwrap_or(Value::Bool(true))
        };
        Ok(Self {
            use_site_logo: setting("use_site_logo"),
            use_site_name: setting("use_site_name"),
            use_site_slogan: setting("use_site_slogan"),
        })
    }
}

impl BlockPlugin for SystemBrandingBlock {
    fn create_placeholder(&self) -> bool {
        true
    }

    fn build(&self, ctx: &mut BlockBuildContext<'_>) -> Result<Element, PageError> {
        let page = ctx.page;
        let site = |k: &str| {
            page.config
                .value("system.site", &[k])
                .cloned()
                .unwrap_or(Value::Null)
        };
        let mut build = PhpArray::new();
        let mut logo = PhpArray::new();
        logo.insert("#theme", Value::str("image"));
        logo.insert(
            "#uri",
            logo_url(page).map_or(Value::Null, |u| Value::str(&u)),
        );
        logo.insert("#alt", Value::str("Home"));
        logo.insert("#access", self.use_site_logo.clone());
        build.insert("site_logo", Value::Array(logo));
        for (key, value, access) in [
            ("site_name", site("name"), &self.use_site_name),
            ("site_slogan", site("slogan"), &self.use_site_slogan),
        ] {
            let mut item = PhpArray::new();
            item.insert("#markup", value);
            item.insert("#access", access.clone());
            build.insert(key, Value::Array(item));
        }
        let mut el = Element::from_php(&build)?;
        // getCacheTags(): the block's tags plus `config:system.site`.
        el.cache_mut().tags = Some(vec!["config:system.site".to_owned()]);
        Ok(el)
    }
}

/// `ThemeSettingsProvider::getSetting('logo.url')` of the active theme:
/// the theme's logo (`logo` of its info file, default `logo.svg`) when
/// `logo.use_default`, else `logo.path`; as a root-relative URL
/// (`FileUrlGenerator::generateString()`).
fn logo_url(page: &rupal_page::PageContext) -> Option<String> {
    let truthy = |path: &[&str]| {
        page.theme_setting(path)
            .is_some_and(|v| !rupal_render::markup::php_empty(v))
    };
    if truthy(&["logo", "use_default"]) {
        let theme_path = rupal_page::site::extension_path(&page.theme)?;
        let logo = rupal_extension::find(&page.theme)
            .and_then(|t| t.info_str("logo"))
            .unwrap_or("logo.svg");
        return Some(format!("/{theme_path}/{logo}"));
    }
    let path = page
        .theme_setting(&["logo", "path"])
        .map(rupal_page::context::php_text)
        .filter(|p| !p.is_empty())?;
    Some(match path.strip_prefix("public://") {
        Some(target) => format!(
            "/{}/{}",
            rupal_kernel::RequestContext::with(|c| c.settings.file_public_path.clone())
                .flatten()
                .map_or_else(
                    || "sites/default/files".to_owned(),
                    |p| p.to_string_lossy().trim_matches('/').to_owned()
                ),
            rupal_component::url_helper::encode_path(target)
        ),
        None if path.starts_with('/') || path.contains("://") => path,
        None => format!("/{path}"),
    })
}

/// `SystemMenuBlock` (`system_menu_block:<menu>`): the menu tree of the
/// derivative's menu with the block's `level`, `depth`, `expand_all_items`
/// and `ignore_active_trail` (rupal-menu [`MenuBlockConfig`]), rendered by
/// [`menu_build`].
///
/// The plugin has no deriver (the menus are config entities, and a deriver
/// has no config service): the block page variant makes the base plugin
/// for a placed `system_menu_block:<menu>` whose `system.menu.<menu>`
/// exists.
#[plugin(Block, id = "system_menu_block", definition = BlockDefinition {
    admin_label: Cow::Borrowed("Menu"),
    provider: Cow::Borrowed("system"),
    kind: BlockKind::Normal,
})]
#[derive(Debug)]
pub struct SystemMenuBlock {
    menu_name: String,
    config: MenuBlockConfig,
}

impl SystemMenuBlock {
    /// The block of `menu_name` with the block settings `settings`.
    pub fn new(menu_name: &str, settings: &PhpArray) -> Self {
        Self {
            menu_name: menu_name.to_owned(),
            config: MenuBlockConfig::from_settings(settings),
        }
    }
}

impl CreatePlugin<Block> for SystemMenuBlock {
    fn create(args: CreateArgs<'_, Block>) -> Result<Self, PluginError> {
        // getDerivativeId(): the menu name. The base plugin made for an
        // unknown derivative (rupal_module_block) reads the plugin ID
        // from the block settings (`settings.id`).
        let settings_id = args
            .configuration
            .0
            .get("id")
            .and_then(rupal_php_compat::Value::as_str)
            .map(str::to_owned);
        let menu_name = [Some(args.plugin_id.as_str().to_owned()), settings_id]
            .into_iter()
            .flatten()
            .find_map(|id| {
                id.split_once(':')
                    .map(|(_, d)| d.to_owned())
                    .filter(|d| !d.is_empty())
            })
            .unwrap_or_default();
        Ok(Self::new(&menu_name, &args.configuration.0))
    }
}

impl BlockPlugin for SystemMenuBlock {
    fn create_placeholder(&self) -> bool {
        true
    }

    fn cache_contexts(&self) -> Vec<String> {
        self.config.cache_contexts(&self.menu_name)
    }

    fn build(&self, ctx: &mut BlockBuildContext<'_>) -> Result<Element, PageError> {
        let Some(menu) = ctx.page.menu.as_ref() else {
            return Err(PageError::NotImplemented(format!(
                "block system_menu_block:{} on route {}: no menu context",
                self.menu_name, ctx.page.request.route
            )));
        };
        let trail = menu.storage.active_trail_ids(
            &self.menu_name,
            &ctx.page.request.route,
            &menu.raw_parameters,
            ctx.page.request.is_front,
        );
        let tree = self
            .config
            .tree(
                &menu.storage,
                &self.menu_name,
                &trail,
                menu.access.as_ref(),
                &menu.link,
            )
            .map_err(rupal_page::context::menu_error)?;
        let Some(tree) = tree else {
            return Ok(Element::new());
        };
        let (mut items, contexts) = build_items(&tree, &menu.link);
        views_link_titles(&mut items, &ctx.page.config);
        let mut el = menu_build(&self.menu_name, &items, &contexts)?;
        // MenuUiHooks::blockViewSystemMenuBlockAlter(): the "Edit menu"
        // contextual link (BlockViewBuilder merges the content's links after
        // the block's own; an empty block renders nothing either way).
        if ctx.page.module_exists("menu_ui") && !items.is_empty() {
            let mut params = PhpArray::new();
            params.insert("menu", Value::str(&self.menu_name));
            let mut link = PhpArray::new();
            link.insert("route_parameters", Value::Array(params));
            let mut links = PhpArray::new();
            links.insert("menu", Value::Array(link));
            el.set_prop("#contextual_links", &Value::Array(links))?;
        }
        Ok(el)
    }
}

/// `ViewsMenuLink::getTitle()`: the title of a `views_view:views.<view>.
/// <display>` link is the display's `menu.title` option as the request's
/// config has it (with the interface language's config overrides), not the
/// title the menu rebuild stored.
fn views_link_titles(items: &mut [MenuItem], config: &rupal_page::context::PageConfig) {
    for item in items {
        if let Some(rest) = item.id.strip_prefix("views_view:views.")
            && let Some((view, display)) = rest.split_once('.')
            && let Some(title) = config.string(
                &format!("views.view.{view}"),
                &["display", display, "display_options", "menu", "title"],
            )
            && !title.is_empty()
        {
            item.title = title;
        }
        views_link_titles(&mut item.below, config);
    }
}

/// `MenuLinkTree::build()`: `#theme` `menu__<menu>` (`-` as `_`),
/// `#menu_name`, `#items` (each with `attributes`, `title`, `url`, `below`,
/// `is_expanded`, `is_collapsed`, `in_active_trail`) and `#sorted` when
/// there are items; `#cache`: the links' contexts and the tag
/// `config:system.menu.<menu>` (only with items).
///
/// # Errors
///
/// Invalid render array values (none in practice).
pub fn menu_build(
    menu_name: &str,
    items: &[MenuItem],
    contexts: &[String],
) -> Result<Element, PageError> {
    let mut build = PhpArray::new();
    if !items.is_empty() {
        build.insert("#sorted", Value::Bool(true));
        build.insert(
            "#theme",
            Value::str(&format!("menu__{}", menu_name.replace('-', "_"))),
        );
        build.insert("#menu_name", Value::str(menu_name));
        build.insert("#items", Value::Array(menu_items(items)));
    }
    let mut el = Element::from_php(&build)?;
    let c = el.cache_mut();
    c.contexts = Some(contexts.to_vec());
    c.tags = Some(if items.is_empty() {
        Vec::new()
    } else {
        vec![format!("config:system.menu.{menu_name}")]
    });
    Ok(el)
}

fn menu_items(items: &[MenuItem]) -> PhpArray {
    let mut out = PhpArray::new();
    for item in items {
        let mut e = PhpArray::new();
        e.insert("is_expanded", Value::Bool(item.is_expanded));
        e.insert("is_collapsed", Value::Bool(item.is_collapsed));
        e.insert("in_active_trail", Value::Bool(item.in_active_trail));
        e.insert(
            "attributes",
            rupal_theme::values::attribute_value(PhpArray::new()),
        );
        e.insert("title", Value::str(&item.title));
        e.insert("url", rupal_theme::values::url_value(&item.url));
        e.insert("below", Value::Array(menu_items(&item.below)));
        out.insert(item.id.as_str(), Value::Array(e));
    }
    out
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use rupal_menu::breadcrumb::{Breadcrumb, Crumb};

    fn strings(v: Option<&Value>) -> Vec<String> {
        v.and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .map(|(_, x)| x.as_str().unwrap_or_default().to_owned())
                    .collect()
            })
            .unwrap_or_default()
    }

    /// `Breadcrumb::toRenderable()`: the 404 page of `/does-not-exist` has
    /// a Home link; the front page only cacheability (the block must
    /// build on every page instead of failing).
    #[test]
    fn breadcrumb_block_renders_links_and_cacheability() {
        let mut b = Breadcrumb::default();
        b.add_contexts(&["url.path.parent", "url.path.is_front", "route"]);
        let empty = breadcrumb_renderable(&b).unwrap().to_php();
        assert!(empty.get("#theme").is_none());
        let cache = empty.get("#cache").and_then(Value::as_array).unwrap();
        assert_eq!(
            strings(cache.get("contexts")),
            ["route", "url.path.is_front", "url.path.parent"]
        );
        b.links.push(Crumb {
            text: "Home".into(),
            url: "/".into(),
            route_name: "<front>".into(),
            markup: false,
        });
        let built = breadcrumb_renderable(&b).unwrap().to_php();
        assert_eq!(
            built.get("#theme").and_then(Value::as_str),
            Some("breadcrumb")
        );
        let links = built.get("#links").and_then(Value::as_array).unwrap();
        let first = links.iter().next().unwrap().1.as_array().unwrap();
        assert_eq!(first.get("url").and_then(Value::as_str), Some("/"));
    }

    /// `SystemBrandingBlock::build()` and `system_preprocess_block`: name and
    /// slogan from `system.site`, the logo from `logo.path`, `#access` from
    /// the block configuration.
    #[test]
    fn branding_block_reads_site_config_and_theme_settings() {
        let mut page = rupal_page::PageContext {
            theme: "olivero".into(),
            ..rupal_page::PageContext::default()
        };
        let mut site = PhpArray::new();
        site.insert("name", Value::str("Rupal ref"));
        site.insert("slogan", Value::str(""));
        page.config.objects.insert("system.site".into(), site);
        let mut logo = PhpArray::new();
        logo.insert("use_default", Value::Bool(false));
        logo.insert("path", Value::str("public://logo.png"));
        let mut global = PhpArray::new();
        global.insert("logo", Value::Array(logo));
        page.config
            .objects
            .insert("system.theme.global".into(), global);
        let block = SystemBrandingBlock {
            use_site_logo: Value::Bool(true),
            use_site_name: Value::Bool(true),
            use_site_slogan: Value::Bool(false),
        };
        let mut main = None;
        let mut ctx = BlockBuildContext {
            page: &page,
            main_content: &mut main,
            title: &Value::Null,
        };
        let el = block.build(&mut ctx).unwrap().to_php();
        let cache = el.get("#cache").and_then(Value::as_array).unwrap();
        assert_eq!(strings(cache.get("tags")), ["config:system.site"]);
        let mut vars = PhpArray::new();
        vars.insert("base_plugin_id", Value::str("system_branding_block"));
        vars.insert("content", Value::Array(el));
        let none = |_: &rupal_routing::Url| None;
        let ids = std::sync::Mutex::default();
        let error = std::sync::Mutex::default();
        rupal_theme::preprocess::system_preprocess_block(
            &mut vars,
            &rupal_theme::preprocess::PreprocessContext {
                hook: "block",
                theme: "olivero",
                theme_path: "core/themes/olivero",
                regions: &[],
                url: &none,
                internal_path: &none,
                modules: &[],
                route_name: None,
                ids: &ids,
                error: &error,
            },
        );
        assert_eq!(
            vars.get("site_logo").and_then(Value::as_str),
            Some("/sites/default/files/logo.png")
        );
        assert_eq!(
            vars.get("site_name").and_then(Value::as_str),
            Some("Rupal ref")
        );
        assert_eq!(vars.get("site_slogan").and_then(Value::as_str), Some(""));
    }
}
