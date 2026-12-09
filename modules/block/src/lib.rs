//! Rupal port of the Drupal core module `block` (first part, `docs/guides/page.md`).
//!
//! - The page display variant `block_page` (`BlockPageVariant`) and its
//!   selection (`BlockPageDisplayVariantSubscriber`).
//! - `BlockRepository::getVisibleBlocksPerRegion()`: the enabled
//!   `block.block.*` config entities of the active theme, access
//!   (`BlockAccessControlHandler`: visibility conditions and the plugin's
//!   `blockAccess()`), sorted by weight and label.
//! - `BlockViewBuilder::viewMultiple()` / `preRender()`: the `#theme block`
//!   render array; main content and title blocks are built at once, other
//!   blocks through a `#lazy_builder`.
//! - Visibility conditions `request_path`, `user_role`, `response_status`.

rupal_hook::module!("block");

pub mod admin;
mod block_definitions;
pub mod category_autocomplete;
pub mod conditions;
pub mod demo;
pub mod help;
pub mod hook_theme;
pub mod updates;
pub mod visibility;

use std::borrow::Cow;
use std::cmp::Ordering;

use rupal_page::blocks::{Block, BlockBuildContext, BlockConfiguration, BlockKind};
use rupal_page::context::php_text;
use rupal_page::hooks::{SelectPageDisplayVariant, VariantSelection};
use rupal_page::variant::{
    DisplayVariant, DisplayVariantDefinition, PageVariant, VariantBuildContext,
};
use rupal_page::{PageContext, PageError};
use rupal_php_compat::{ArrayKey, PhpArray, Value};
use rupal_plugin::{CreateArgs, CreatePlugin, PluginError, plugin};
use rupal_render::Element;

/// `BlockPageDisplayVariantSubscriber::onSelectPageDisplayVariant()`.
#[rupal_hook::hook(SelectPageDisplayVariant)]
pub fn select_page_display_variant(selection: &mut VariantSelection<'_>) {
    selection.plugin_id = "block_page".into();
}

/// One `block.block.*` config entity.
#[derive(Debug, Clone)]
pub struct BlockEntity {
    /// `id`.
    pub id: String,
    /// `region`.
    pub region: String,
    /// `weight`.
    pub weight: i64,
    /// `plugin`.
    pub plugin: String,
    /// `settings` (the plugin configuration).
    pub settings: PhpArray,
    /// `visibility` (condition ID => configuration).
    pub visibility: PhpArray,
    /// `status`.
    pub status: bool,
    /// `theme`.
    pub theme: String,
}

impl BlockEntity {
    /// Reads a block config entity.
    pub fn from_config(data: &PhpArray) -> Self {
        let text = |k: &str| data.get(k).map(php_text).unwrap_or_default();
        let arr = |k: &str| match data.get(k) {
            Some(Value::Array(a)) => a.clone(),
            _ => PhpArray::new(),
        };
        Self {
            id: text("id"),
            region: text("region"),
            weight: match data.get("weight") {
                Some(Value::Int(i)) => *i,
                Some(v) => php_text(v).parse().unwrap_or(0),
                None => 0,
            },
            plugin: text("plugin"),
            settings: arr("settings"),
            visibility: arr("visibility"),
            status: !data
                .get("status")
                .is_none_or(rupal_render::markup::php_empty),
            theme: text("theme"),
        }
    }

    /// The label (`settings.label`).
    pub fn label(&self) -> String {
        self.settings.get("label").map(php_text).unwrap_or_default()
    }
}

/// `ConfigEntityBase::sort()`: weight, then label (`strnatcasecmp`).
fn sort_blocks(a: &BlockEntity, b: &BlockEntity) -> Ordering {
    a.weight
        .cmp(&b.weight)
        .then_with(|| a.label().to_lowercase().cmp(&b.label().to_lowercase()))
}

/// `BlockPageVariant` (`block_page`).
#[plugin(DisplayVariant, id = "block_page", definition = DisplayVariantDefinition {
    admin_label: Cow::Borrowed("Page with blocks"),
})]
#[derive(Debug)]
pub struct BlockPageVariant;

impl CreatePlugin<DisplayVariant> for BlockPageVariant {
    fn create(_args: CreateArgs<'_, DisplayVariant>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

/// `BlockRepository::getVisibleBlocksPerRegion()`.
pub fn visible_blocks(ctx: &PageContext) -> Result<Vec<(String, Vec<BlockEntity>)>, PageError> {
    let mut all: Vec<BlockEntity> = ctx
        .config
        .with_prefix("block.block.")
        .map(|(_, data)| BlockEntity::from_config(data))
        .filter(|b| b.theme == ctx.theme)
        .collect();
    all.sort_by(sort_blocks);
    let mut out: Vec<(String, Vec<BlockEntity>)> = ctx
        .regions
        .iter()
        .map(|r| (r.clone(), Vec::new()))
        .collect();
    for block in all {
        if !block.status || !conditions::visible(&block.visibility, ctx)? {
            continue;
        }
        if let Some((_, list)) = out.iter_mut().find(|(r, _)| *r == block.region) {
            list.push(block);
        }
    }
    Ok(out)
}

impl PageVariant for BlockPageVariant {
    fn build(&self, ctx: &mut VariantBuildContext<'_>) -> Result<Element, PageError> {
        let page_ctx = ctx.page;
        let mut page = Element::new();
        page.cache_mut().tags = Some(vec!["config:block_list".into()]);
        let mut main_displayed = false;
        let mut messages_displayed = false;
        let manager = ctx.snapshot.plugins::<Block>();
        for (region, blocks) in visible_blocks(page_ctx)? {
            let mut region_el = Element::new();
            for block in blocks {
                // A derivative that the snapshot cannot know (content
                // derivatives: `block_content:<uuid>`) is made
                // by its base plugin, which reads the ID from `settings.id`.
                let created = match manager
                    .create_instance(&block.plugin, BlockConfiguration(block.settings.clone()))
                {
                    Err(PluginError::NotFound { .. })
                        if config_derivative_exists(page_ctx, &block.plugin) =>
                    {
                        let base = block.plugin.split_once(':').map_or("", |(b, _)| b);
                        manager.create_instance(base, BlockConfiguration(block.settings.clone()))
                    }
                    other => other,
                };
                let plugin = match created {
                    Ok(p) => p,
                    // The menu of a `system_menu_block:<menu>` derivative does
                    // not exist (a theme block of navigation's `content` menu on
                    // a site without navigation): PHP's `broken` plugin, which
                    // renders nothing for users without "administer blocks"
                    // (Rupal leaves out its message for the others too).
                    Err(PluginError::NotFound { .. })
                        if block.plugin.starts_with("system_menu_block:") =>
                    {
                        continue;
                    }
                    Err(PluginError::NotFound { .. }) => {
                        // An unported block plugin: fails when the page renders it.
                        let key = block.id.clone();
                        ctx.lazy
                            .put(&key, Err(format!("block plugin {}", block.plugin)));
                        let mut el = ctx.lazy.placeholder(&key)?;
                        el.set_prop("#weight", &Value::Int(block.weight))?;
                        region_el.set_child(block.id.as_str(), el);
                        continue;
                    }
                    Err(e) => return Err(e.into()),
                };
                let access_contexts = plugin.access_cache_contexts(page_ctx);
                if !access_contexts.is_empty() {
                    let c = page.cache_mut().contexts.get_or_insert_with(Vec::new);
                    for x in access_contexts {
                        if !c.contains(&x) {
                            c.push(x);
                        }
                    }
                }
                if !plugin.access(page_ctx) {
                    continue;
                }
                if plugin.build_access_denied(page_ctx) {
                    let mut el = Element::new();
                    el.set_prop("#weight", &Value::Int(block.weight))?;
                    el.set_prop("#access", &Value::Bool(false))?;
                    region_el.set_child(block.id.as_str(), el);
                    continue;
                }
                let kind = manager
                    .get_definition(&block.plugin)
                    .map(|d| d.definition.kind)
                    .unwrap_or_default();
                if block.plugin == "system_messages_block" {
                    messages_displayed = true;
                }
                let mut contexts = plugin.page_cache_contexts(page_ctx);
                let el = match kind {
                    BlockKind::MainContent | BlockKind::Title => {
                        if kind == BlockKind::MainContent {
                            main_displayed = true;
                        }
                        let mut bctx = BlockBuildContext {
                            page: page_ctx,
                            main_content: &mut ctx.main_content,
                            title: &ctx.title,
                        };
                        let content = plugin.build(&mut bctx)?;
                        view_block(&block, content, &mut contexts)?
                    }
                    BlockKind::Normal => {
                        let lazy_contexts = plugin.page_cache_contexts(page_ctx);
                        if let Some(deferred) = plugin.deferred_build(page_ctx) {
                            // A build with async work (views blocks): it runs
                            // with the request before the page renders.
                            let entity = block.clone();
                            let mut contexts = contexts.clone();
                            ctx.lazy.defer(
                                &block.id,
                                Box::new(move |page, request| {
                                    Box::pin(async move {
                                        deferred(page, request)
                                            .await
                                            .and_then(|content| {
                                                view_block(&entity, content, &mut contexts)
                                            })
                                            .map_err(|e| match e {
                                                PageError::NotImplemented(s) => s,
                                                other => other.to_string(),
                                            })
                                    })
                                }),
                            );
                        } else {
                            let mut none = None;
                            let mut bctx = BlockBuildContext {
                                page: page_ctx,
                                main_content: &mut none,
                                title: &ctx.title,
                            };
                            let built = plugin
                                .build(&mut bctx)
                                .and_then(|content| view_block(&block, content, &mut contexts))
                                .map_err(|e| match e {
                                    PageError::NotImplemented(s) => s,
                                    other => other.to_string(),
                                });
                            ctx.lazy.put(&block.id, built);
                        }
                        let lazy = ctx.lazy.placeholder(&block.id)?;
                        // BlockViewBuilder::viewMultiple(): `#cache` (contexts,
                        // tags, max-age, keys) before `#lazy_builder`; the
                        // placeholder token and the BigPipe ID hash this array,
                        // and BigPipe's cached-strategy stand-in reads the keys.
                        let mut el = Element::new();
                        el.set_prop("#cache", &block_cache(&block.id, &lazy_contexts))?;
                        el.set_prop("#weight", &Value::Int(block.weight))?;
                        // hook_block_build_BASE_BLOCK_ID_alter() of block
                        // (`BlockHooks::blockBuildLocalActionsBlockAlter()`).
                        if block.plugin == "local_actions_block" {
                            el.set_prop("#lazy_builder_preview", &local_actions_preview())?;
                        }
                        if let Some(lb) = lazy.get_prop("#lazy_builder") {
                            el.set_prop("#lazy_builder", &lb)?;
                        }
                        if plugin.create_placeholder() {
                            el.set_prop("#create_placeholder", &Value::Bool(true))?;
                        }
                        el
                    }
                };
                region_el.set_child(block.id.as_str(), el);
            }
            if !region_el.is_empty() {
                region_el.sorted = Some(true);
                page.set_child(region.as_str(), region_el);
            }
        }
        if !main_displayed {
            let mut content = page.child("content").cloned().unwrap_or_default();
            content.set_child("system_main", ctx.main_content.take().unwrap_or_default());
            page.set_child("content", content);
        }
        if !messages_displayed {
            let mut content = page.child("content").cloned().unwrap_or_default();
            let mut messages = Element::new();
            messages.set_prop("#weight", &Value::Int(-1000))?;
            messages.set_prop("#type", &Value::str("status_messages"))?;
            messages.set_prop("#include_fallback", &Value::Bool(true))?;
            content.set_child("messages", messages);
            page.set_child("content", content);
        }
        Ok(page)
    }
}

/// `BlockHooks::blockBuildLocalActionsBlockAlter()`: the `#lazy_builder_preview`
/// of the local actions block, an invisible "Add" action (shown by BigPipe
/// until the block replaces it).
fn local_actions_preview() -> Value {
    let url = rupal_routing::Url::from_route("<none>", PhpArray::new(), PhpArray::new());
    let mut link = PhpArray::new();
    link.insert("title", rupal_form::php::t("Add", &[]));
    link.insert("url", rupal_theme::values::url_value(&url));
    let mut action = PhpArray::new();
    action.insert("#theme", Value::str("menu_local_action"));
    action.insert("#link", Value::Array(link));
    let mut class = PhpArray::new();
    class.push(Value::str("invisible"));
    let mut attributes = PhpArray::new();
    attributes.insert("class", Value::Array(class));
    let mut preview = PhpArray::new();
    preview.insert("#type", Value::str("container"));
    preview.insert("#attributes", Value::Array(attributes));
    preview.insert("actions", Value::Array(action));
    Value::Array(preview)
}

/// Base block plugins whose derivatives come from content
/// (`BlockContent` deriver): created by the base plugin when the snapshot's
/// definitions do not have the derivative.
pub const CONTENT_DERIVATIVE_BASES: &[&str] = &["block_content"];

/// Whether a derivative that the snapshot's definitions cannot know exists
/// on the site: a content derivative ([`CONTENT_DERIVATIVE_BASES`]), or a
/// `system_menu_block:<menu>` whose `system.menu.<menu>` config entity
/// exists (`SystemMenuBlock` deriver: one derivative per menu).
fn config_derivative_exists(ctx: &PageContext, plugin: &str) -> bool {
    match plugin.split_once(':') {
        Some(("system_menu_block", menu)) => {
            ctx.config.get(&format!("system.menu.{menu}")).is_some()
        }
        // ViewsBlock deriver: one derivative per block display
        // (`<view>-<display>`); the page config holds the views of the
        // placed views blocks.
        Some(("views_block", derivative)) => derivative
            .split_once('-')
            .is_some_and(|(view, _)| ctx.config.get(&format!("views.view.{view}")).is_some()),
        Some((base, _)) => CONTENT_DERIVATIVE_BASES.contains(&base),
        None => false,
    }
}

/// `BlockViewBuilder::buildPreRenderableBlock()` + `preRender()`: the
/// `#theme block` element with the plugin content, or an empty element
/// (`#markup ''`) when the content is empty.
pub fn view_block(
    block: &BlockEntity,
    mut content: Element,
    contexts: &mut Vec<String>,
) -> Result<Element, PageError> {
    let (base, derivative) = match block.plugin.split_once(':') {
        Some((b, d)) => (b.to_owned(), Value::str(d)),
        None => (block.plugin.clone(), Value::Null),
    };
    let mut cache_contexts: Vec<String> = Vec::new();
    for c in contexts.drain(..) {
        if !cache_contexts.contains(&c) {
            cache_contexts.push(c);
        }
    }
    let mut build = Element::new();
    {
        let c = build.cache_mut();
        c.contexts = Some(cache_contexts);
        // The block entity's cache tags are `getCacheTagsToInvalidate()`:
        // `config:block_list` (golden: `cache_render` rows).
        c.tags = Some(vec!["config:block_list".to_owned()]);
    }
    build.set_prop("#weight", &Value::Int(block.weight))?;
    let only_cache = {
        let mut c = content.clone();
        c.cache = None;
        c.is_empty()
    };
    if only_cache {
        // Element::isEmpty(): empty content (or only cacheability): render as ''.
        build.markup = Some(rupal_render::RenderString::markup(""));
        // `CacheableMetadata::createFromRenderArray($build)->merge(
        // ...($content))->applyTo($build)`: contexts, tags and max-age.
        if let Some(c) = content.cache.take() {
            let target = build.cache_mut();
            for x in c.contexts.unwrap_or_default() {
                let list = target.contexts.get_or_insert_with(Vec::new);
                if !list.contains(&x) {
                    list.push(x);
                }
            }
            for x in c.tags.unwrap_or_default() {
                let list = target.tags.get_or_insert_with(Vec::new);
                if !list.contains(&x) {
                    list.push(x);
                }
            }
            if let Some(m) = c.max_age {
                target.max_age = Some(match target.max_age {
                    Some(t) => t.merge(m),
                    None => m,
                });
            }
        }
        return Ok(build);
    }
    build.theme = Some("block".into());
    // Rupal themes: a menu in a region of the Navigation sidebar renders
    // with `menu__<menu>__navigation`;
    // the same menu elsewhere (the front theme's header) keeps its look.
    if let Some(hook) = content
        .theme
        .as_deref()
        .and_then(|h| rupal_template::navigation_menu_hook(&block.theme, &block.region, h))
    {
        content.theme = Some(hook);
    }
    let mut attributes = PhpArray::new();
    let mut contextual = PhpArray::new();
    let mut block_link = PhpArray::new();
    let mut params = PhpArray::new();
    params.insert("block", Value::str(&block.id));
    block_link.insert("route_parameters", Value::Array(params));
    contextual.insert("block", Value::Array(block_link));
    if let Some(Value::Array(extra)) = content.get_prop("#contextual_links") {
        for (k, v) in extra.iter() {
            if !contextual.contains_key(k.clone()) {
                contextual.insert(k.clone(), v.clone());
            }
        }
        content.remove_prop("#contextual_links");
    }
    if let Some(Value::Array(wrapper)) = content.get_prop("#wrapper_attributes") {
        for (k, v) in wrapper.iter() {
            if !attributes.contains_key(k.clone()) {
                attributes.insert(k.clone(), v.clone());
            }
        }
        content.remove_prop("#wrapper_attributes");
    } else if content.type_.is_none()
        && content.theme.is_none()
        && let Some(a) = content.attributes.take()
    {
        for (k, v) in a.iter() {
            if !attributes.contains_key(k.clone()) {
                attributes.insert(k.clone(), v.clone());
            }
        }
    }
    build.attributes = Some(attributes);
    // SystemHooks::blockViewSystemMainBlockAlter(): no contextual links on
    // the main content block (they would duplicate the local tasks).
    if base != "system_main_block" {
        build.set_prop("#contextual_links", &Value::Array(contextual))?;
    }
    build.set_prop("#configuration", &Value::Array(block.settings.clone()))?;
    build.set_prop("#plugin_id", &Value::str(&block.plugin))?;
    build.set_prop("#base_plugin_id", &Value::str(&base))?;
    build.set_prop("#derivative_plugin_id", &derivative)?;
    build.set_prop("#id", &Value::str(&block.id))?;
    build.set_child(ArrayKey::from("content"), content);
    Ok(build)
}

/// The `#cache` of a lazy block in `BlockViewBuilder::viewMultiple()`:
/// the plugin's contexts (the block entity has none of its own), the tag
/// `config:block_list` (`Block::getCacheTagsToInvalidate()`; PHP golden), max-age permanent and the
/// keys `entity_view`, `block`, `<id>`.
fn block_cache(id: &str, contexts: &[String]) -> Value {
    let mut cache = rupal_php_compat::PhpArray::new();
    let list = |items: &[String]| {
        let mut a = rupal_php_compat::PhpArray::new();
        for x in items {
            a.push(Value::str(x));
        }
        Value::Array(a)
    };
    let mut unique: Vec<String> = Vec::new();
    for c in contexts {
        if !unique.contains(c) {
            unique.push(c.clone());
        }
    }
    unique.sort();
    cache.insert("contexts", list(&unique));
    cache.insert("tags", list(&["config:block_list".to_owned()]));
    cache.insert("max-age", Value::Int(-1));
    cache.insert(
        "keys",
        list(&["entity_view".to_owned(), "block".to_owned(), id.to_owned()]),
    );
    Value::Array(cache)
}

// Config schema and default config of the module.
mod config_schema;
