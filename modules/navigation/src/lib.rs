//! Rupal port of the Drupal core module `navigation`, render part: the left sidebar and the top bar of logged-in pages.
//!
//! - [`page_top()`]: `NavigationHooks::pageTop()`: two lazy builder
//!   placeholders (`NavigationRenderer::buildNavigation()`,
//!   `buildTopBar()`), denied to BigPipe, cached under the keys
//!   `navigation:navigation` and `navigation:top_bar`.
//! - [`request_callbacks()`]: the lazy builders: the section of
//!   `navigation.block_layout` (read as layout_builder `Section`s) with the blocks
//!   `navigation_menu:*`, `navigation_link`, `navigation_user` (a nested
//!   placeholder cached under `navigation_user_block`), and the top bar.
//!
//! The templates and single directory components are ported to Rust
//! ([`markup`]); `hook_navigation_content_top()`: the workspaces item and the
//! demo_umami profile warning (`DemoUmamiHooks::navigationContentTop()`).

rupal_hook::module!("navigation");

pub mod layout_page;
pub mod markup;
pub mod settings_form;
pub mod sidebar;
pub mod top_bar;

use std::sync::Arc;

use rupal_page::hooks::{
    PageTop, PageTopArgs, RenderSetup, RenderSetupArgs, RequestCallbacks, RequestCallbacksArgs,
};
use rupal_page::{PageContext, PageError};
use rupal_php_compat::{PhpArray, Value};
use rupal_render::{Element, RenderError};

use crate::markup::Icon;
use crate::sidebar::{Item, Urls, block_array, conf, items_array, menu_array, section_components};

/// `navigation.renderer:doBuildNavigation`.
pub const NAVIGATION_CALLBACK: &str = "navigation.renderer:doBuildNavigation";
/// `navigation.renderer:doBuildTopBar`.
pub const TOP_BAR_CALLBACK: &str = "navigation.renderer:doBuildTopBar";
/// `WorkspacesLazyBuilder::renderNavigationLinks`.
pub const WORKSPACES_CALLBACK: &str = "navigation.workspaces_lazy_builders:renderNavigationLinks";

/// `NavigationUserBlock::buildLinks`.
pub const USER_BLOCK_CALLBACK: &str =
    "Drupal\\navigation\\Plugin\\Block\\NavigationUserBlock::buildLinks";

fn strs(list: &[&str]) -> Value {
    let mut a = PhpArray::new();
    for s in list {
        a.push(Value::str(s));
    }
    Value::Array(a)
}

/// A `#lazy_builder` placeholder render array with cache keys, denied to
/// BigPipe when `no_big_pipe`.
fn lazy(
    callback: &str,
    args: &[&str],
    keys: &[&str],
    no_big_pipe: bool,
) -> Result<Element, RenderError> {
    let mut a = PhpArray::new();
    let mut cache = PhpArray::new();
    cache.insert("keys", strs(keys));
    cache.insert("max-age", Value::Int(-1));
    a.insert("#cache", Value::Array(cache));
    let mut lb = PhpArray::new();
    lb.push(Value::str(callback));
    lb.push(strs(args));
    a.insert("#lazy_builder", Value::Array(lb));
    a.insert("#create_placeholder", Value::Bool(true));
    if no_big_pipe {
        let mut deny = PhpArray::new();
        deny.insert(
            rupal_render::placeholder::BIG_PIPE_STRATEGY,
            Value::Bool(true),
        );
        a.insert("#placeholder_strategy_denylist", Value::Array(deny));
    }
    Element::from_php(&a)
}

/// The cache context that the generated URLs of a build bubble on a site
/// with language path prefixes (`LanguageNegotiationUrl::processOutbound()`
/// adds `languages:language_url`): the links of `/es/...` pages differ
/// from those of `/en/...` pages with the same interface language.
#[must_use]
pub fn url_language_contexts(ctx: &PageContext) -> Vec<String> {
    if ctx.module_exists("language") && ctx.request.language.multilingual {
        vec!["languages:language_url".to_owned()]
    } else {
        Vec::new()
    }
}

/// `NavigationHooks::pageTop()`.
#[rupal_hook::hook(PageTop)]
pub fn page_top(args: &mut PageTopArgs<'_>) {
    if !args.ctx.account.has_permission("access navigation") {
        return;
    }
    let navigation = lazy(
        NAVIGATION_CALLBACK,
        &[],
        &["navigation", "navigation"],
        true,
    );
    let top_bar = lazy(TOP_BAR_CALLBACK, &[], &["navigation", "top_bar"], true);
    match (navigation, top_bar) {
        (Ok(n), Ok(mut t)) => {
            args.page_top.push(("navigation".into(), n));
            // buildTopBar(): `user.permissions` bubbles from the top bar.
            t.cache_mut().contexts = Some(vec!["user.permissions".into()]);
            args.page_top.push(("top_bar".into(), t));
        }
        (Err(e), _) | (_, Err(e)) => {
            args.error = Some(PageError::Setup(format!("navigation: {e}")));
        }
    }
}

fn render_error(name: &str, e: &PageError) -> RenderError {
    RenderError::Callback {
        name: name.to_owned(),
        message: match e.not_implemented() {
            Some(reason) => format!("rupal not implemented: {reason}"),
            None => e.to_string(),
        },
    }
}

/// Registers the lazy builders of the sidebar, the top bar and the user
/// block for this request.
#[rupal_hook::hook(RequestCallbacks)]
pub fn request_callbacks(args: &mut RequestCallbacksArgs<'_>) {
    if !args.ctx.module_exists("navigation") {
        return;
    }
    let ctx = Arc::clone(args.ctx);
    args.callbacks
        .lazy_builder_sync(NAVIGATION_CALLBACK, move |_| {
            build_navigation(&ctx).map_err(|e| render_error(NAVIGATION_CALLBACK, &e))
        });
    let ctx = Arc::clone(args.ctx);
    let request = Arc::clone(args.request);
    args.callbacks.lazy_builder(TOP_BAR_CALLBACK, move |_| {
        let ctx = Arc::clone(&ctx);
        let request = Arc::clone(&request);
        Box::pin(async move {
            let entity = top_bar::load_route_entity(&ctx, &request.services.conn)
                .await
                .map_err(|e| render_error(TOP_BAR_CALLBACK, &e))?;
            top_bar::build(&ctx, entity.as_ref()).map_err(|e| render_error(TOP_BAR_CALLBACK, &e))
        })
    });
    let ctx = Arc::clone(args.ctx);
    args.callbacks
        .lazy_builder_sync(WORKSPACES_CALLBACK, move |_| {
            workspaces_links(&ctx).map_err(|e| render_error(WORKSPACES_CALLBACK, &e))
        });
    let ctx = Arc::clone(args.ctx);
    let request = Arc::clone(args.request);
    args.callbacks
        .lazy_builder(USER_BLOCK_CALLBACK, move |lb_args| {
            let ctx = Arc::clone(&ctx);
            let request = Arc::clone(&request);
            let label = lb_args
                .first()
                .map(rupal_page::context::php_text)
                .unwrap_or_default();
            Box::pin(async move {
                build_user_links(&ctx, &request, &label)
                    .await
                    .map_err(|e| render_error(USER_BLOCK_CALLBACK, &e))
            })
        });
}

/// `WorkspacesLazyBuilder::renderNavigationLinks()`: the active workspace
/// (or Live) as a `navigation_menu` item that opens the workspace list in
/// the top off-canvas dialog.
fn workspaces_links(ctx: &PageContext) -> Result<Element, PageError> {
    let active = rupal_entity::workspaces::active();
    let mut query = PhpArray::new();
    query.insert("destination", Value::str(&ctx.request.destination));
    let mut classes = PhpArray::new();
    classes.push(Value::str(if active.is_some() {
        "toolbar-button--workspaces"
    } else {
        "toolbar-button--workspaces--live"
    }));
    classes.push(Value::str("use-ajax"));
    let mut dialog_classes = PhpArray::new();
    dialog_classes.insert("ui-dialog", Value::str("workspaces-dialog"));
    let mut dialog = PhpArray::new();
    dialog.insert("height", Value::Int(161));
    dialog.insert("classes", Value::Array(dialog_classes));
    let mut attributes = PhpArray::new();
    attributes.insert("class", Value::Array(classes));
    attributes.insert("data-dialog-type", Value::str("dialog"));
    attributes.insert("data-dialog-renderer", Value::str("off_canvas_top"));
    attributes.insert(
        "data-dialog-options",
        Value::str(&rupal_page::json::encode(&Value::Array(dialog))),
    );
    let mut options = PhpArray::new();
    options.insert("query", Value::Array(query));
    options.insert("attributes", Value::Array(attributes));
    let url =
        rupal_routing::Url::from_route("entity.workspace.collection", PhpArray::new(), options);
    let title = match &active {
        Some(w) => Value::str(&w.label),
        None => Value::str(&rupal_string_translation::translate("Live", "")),
    };
    let mut icon = PhpArray::new();
    icon.insert("icon_id", Value::str("workspaces"));
    let mut item = PhpArray::new();
    item.insert("title", title);
    item.insert("url", rupal_theme::values::url_value(&url));
    item.insert("class", Value::str("workspaces"));
    item.insert("icon", Value::Array(icon));
    let mut items = PhpArray::new();
    items.push(Value::Array(item));
    let mut build = PhpArray::new();
    build.insert("#theme", Value::str("navigation_menu"));
    build.insert(
        "#title",
        Value::str(&rupal_string_translation::translate("Workspace", "")),
    );
    build.insert("#items", Value::Array(items));
    let mut attached = PhpArray::new();
    attached.insert(
        "library",
        strs(&[
            "navigation/internal.navigation-workspaces",
            "workspaces_ui/drupal.workspaces_ui.off-canvas",
        ]),
    );
    build.insert("#attached", Value::Array(attached));
    let mut cache = PhpArray::new();
    cache.insert("max-age", Value::Int(0));
    build.insert("#cache", Value::Array(cache));
    Element::from_php(&build).map_err(|e| PageError::Setup(e.to_string()))
}

/// `DemoUmamiHooks::navigationContentTop()`: the "intended for demonstration
/// purposes" warning of the demo_umami profile, linked to its help page when
/// the user may read it.
fn demo_umami_warning(ctx: &PageContext, urls: &Urls<'_>) -> PhpArray {
    let url = if ctx.module_exists("help") && ctx.account.has_permission("access help pages") {
        let mut params = PhpArray::new();
        params.insert("name", Value::str("demo_umami"));
        urls.string(&rupal_routing::Url::from_route(
            "help.page",
            params,
            PhpArray::new(),
        ))
    } else {
        "https://www.drupal.org/node/2941833".to_owned()
    };
    let mut props = PhpArray::new();
    props.insert("type", Value::str("warning"));
    props.insert("url", Value::str(&url));
    props.insert(
        "content",
        Value::str(&rupal_string_translation::translate(
            "This site is intended for demonstration purposes.",
            "",
        )),
    );
    let mut message = PhpArray::new();
    message.insert("#type", Value::str("component"));
    message.insert("#component", Value::str("navigation:message"));
    message.insert("#props", Value::Array(props));
    let mut list = PhpArray::new();
    list.push(Value::Array(message));
    let mut cache = PhpArray::new();
    cache.insert("contexts", strs(&["user.permissions"]));
    let mut item = PhpArray::new();
    item.insert("#weight", Value::Int(3400));
    item.insert("#cache", Value::Array(cache));
    item.insert("#theme", Value::str("navigation__messages"));
    item.insert("#message_list", Value::Array(list));
    item
}

/// `NavigationUserBlock::buildLinks()` rendered by `navigation-menu.html.twig`.
async fn build_user_links(
    ctx: &PageContext,
    request: &rupal_page::ControllerRequest,
    label: &str,
) -> Result<Element, PageError> {
    let Some(menu) = ctx.menu.as_ref() else {
        return Err(PageError::NotImplemented(
            "navigation user block: no menu context".into(),
        ));
    };
    let uid = i64::try_from(ctx.account.uid).unwrap_or(0);
    let Some(name) = top_bar::display_name(&request.services.conn, uid).await? else {
        let mut el = Element::new();
        el.cache_mut().contexts = Some(vec!["user".into()]);
        return Ok(el);
    };
    let items = sidebar::user_block_items(menu, &name)?;
    let urls = Urls::new(menu, ctx);
    let build = menu_array("navigation-user-links", label, items_array(&items, &urls));
    let mut el = Element::from_php(&build).map_err(|e| PageError::Setup(e.to_string()))?;
    let mut attached = PhpArray::new();
    top_bar::csrf_placeholders(&urls, &mut attached);
    el.attached = Some(attached);
    let c = el.cache_mut();
    let mut contexts = vec!["user.roles:authenticated".to_owned(), "user".to_owned()];
    contexts.extend(url_language_contexts(ctx));
    c.contexts = Some(contexts);
    // The menu, the account, and the access results of the links (the
    // access policies and the account's roles: `user.permissions`).
    let mut tags = vec![
        "config:system.menu.navigation-user-links".to_owned(),
        format!("user:{uid}"),
        "access_policies".to_owned(),
    ];
    for role in &ctx.account.roles {
        if role != "anonymous" {
            tags.push(format!("config:user.role.{role}"));
        }
    }
    c.tags = Some(tags);
    Ok(el)
}

/// The item of a `navigation_link` block, if its URL is accessible.
fn link_block_item(ctx: &PageContext, c: &PhpArray) -> Option<Item> {
    let menu = ctx.menu.as_ref()?;
    let uri = conf(c, "uri");
    let path = uri.strip_prefix("internal:")?;
    // Url::fromUri('internal:/...'): the routed URL of the path.
    let entry = menu
        .routes
        .entries()
        .iter()
        .find(|e| e.route.path() == path)?;
    let route = entry.name.as_str().to_owned();
    if !menu
        .access
        .check_named_route(&route, &PhpArray::new())
        .unwrap_or(false)
    {
        return None;
    }
    let class = conf(c, "icon_class");
    Some(Item {
        title: conf(c, "title"),
        url: rupal_routing::Url::from_route(&route, PhpArray::new(), PhpArray::new()),
        plugin_id: None,
        icon: Some(Icon::button(&class)),
        below: Vec::new(),
    })
}

/// `NavigationRenderer::doBuildNavigation()`: section 0 of
/// `navigation.block_layout` as the `navigation` layout render array
/// (`Section::toRenderArray()`, `NavigationLayout::build()`), rendered by
/// PHP's templates: `layouts/navigation.html.twig`,
/// `block--navigation.html.twig`, `navigation-menu.html.twig` and the
/// `navigation:toolbar-button` component.
fn build_navigation(ctx: &PageContext) -> Result<Element, PageError> {
    let Some(menu) = ctx.menu.as_ref() else {
        return Err(PageError::NotImplemented(
            "navigation: no menu context".into(),
        ));
    };
    let urls = Urls::new(menu, ctx);
    let mut layout = PhpArray::new();
    for (region, components) in section_components(ctx)? {
        let mut blocks = PhpArray::new();
        for c in components {
            let cfg = &c.configuration;
            let id = conf(cfg, "id");
            let label = conf(cfg, "label");
            let content = if let Some(menu_name) = id.strip_prefix("navigation_menu:") {
                let level = conf(cfg, "level").parse().unwrap_or(1);
                let depth = conf(cfg, "depth").parse().unwrap_or(0);
                let items = sidebar::menu_block_items(menu, menu_name, level, depth)?;
                if items.is_empty() {
                    continue;
                }
                menu_array(menu_name, &label, items_array(&items, &urls))
            } else if id == "navigation_link" {
                let Some(item) = link_block_item(ctx, cfg) else {
                    continue;
                };
                // NavigationLinkBlock::build(): one item without a plugin ID.
                let mut a = menu_array("link", &label, items_array(&[item], &urls));
                a.insert("#theme", Value::str("navigation_menu"));
                a
            } else if id == "navigation_user" {
                lazy(
                    USER_BLOCK_CALLBACK,
                    &[&label],
                    &["navigation_user_block"],
                    false,
                )
                .map_err(|e| PageError::Setup(e.to_string()))?
                .to_php()
            } else {
                continue;
            };
            blocks.insert(c.uuid.as_str(), Value::Array(block_array(&c, content)));
        }
        if !blocks.is_empty() {
            layout.insert(region.as_str(), Value::Array(blocks));
        }
    }
    // LayoutDefault::build() and doBuildNavigation()'s `#settings` defaults.
    let mut settings = PhpArray::new();
    settings.insert("label", Value::str(""));
    settings.insert("hide_logo", Value::Bool(false));
    layout.insert("#settings", Value::Array(settings));
    layout.insert("#layout", Value::Array(PhpArray::new()));
    layout.insert("#theme", Value::str("navigation"));
    let mut layout_attached = PhpArray::new();
    layout_attached.insert("library", strs(&["navigation/navigation.layout"]));
    layout.insert("#attached", Value::Array(layout_attached));
    // getContentTop(): `NavigationHooks::navigationWorkspaces()` is the
    // only core implementation of hook_navigation_content_top().
    let mut content_top = PhpArray::new();
    content_top.insert("#theme", Value::str("navigation_content_top"));
    let mut top_items = PhpArray::new();
    if ctx.module_exists("workspaces_ui")
        && [
            "administer workspaces",
            "view own workspace",
            "view any workspace",
        ]
        .iter()
        .any(|p| ctx.account.has_permission(p))
    {
        let mut lb = PhpArray::new();
        lb.push(Value::str(WORKSPACES_CALLBACK));
        lb.push(Value::Array(PhpArray::new()));
        let mut item = PhpArray::new();
        item.insert("#lazy_builder", Value::Array(lb));
        item.insert("#create_placeholder", Value::Bool(true));
        item.insert("#weight", Value::Int(-1000));
        top_items.insert("workspace", Value::Array(item));
    }
    // DemoUmamiHooks::navigationContentTop() (weight 3400, after the
    // workspace item: the `uasort()` by weight keeps this order).
    if ctx.module_exists("demo_umami") {
        top_items.insert(
            "experimental-profile-warning",
            Value::Array(demo_umami_warning(ctx, &urls)),
        );
    }
    content_top.insert("#items", Value::Array(top_items));
    layout.insert("content_top", Value::Array(content_top));
    let mut root = PhpArray::new();
    root.insert(0, Value::Array(layout));
    let mut el = Element::from_php(&root).map_err(|e| PageError::Setup(e.to_string()))?;
    let mut attached = PhpArray::new();
    top_bar::csrf_placeholders(&urls, &mut attached);
    el.attached = Some(attached);
    let c = el.cache_mut();
    let mut contexts = vec!["user.permissions".to_owned()];
    contexts.extend(url_language_contexts(ctx));
    c.contexts = Some(contexts);
    c.tags = Some(vec![
        "config:navigation.settings".into(),
        "config:navigation.block_layout".into(),
        "config:system.menu.admin".into(),
        "config:system.menu.content".into(),
        "config:node_type_list".into(),
    ]);
    Ok(el)
}

/// default_admin's `preprocess_navigation` (`PreprocessHooks::preprocessNavigation()`):
/// the navigation styles of the theme.
fn default_admin_preprocess_navigation(v: &mut PhpArray) {
    v.insert("icon_path", Value::str(""));
    v.insert("navigation", Value::Bool(true));
    v.insert("is_backend", Value::Bool(true));
    let mut attached = match v.get("#attached") {
        Some(Value::Array(a)) => a.clone(),
        _ => PhpArray::new(),
    };
    let mut libraries = match attached.get("library") {
        Some(Value::Array(l)) => l.clone(),
        _ => PhpArray::new(),
    };
    libraries.push(Value::str("default_admin/navigation"));
    attached.insert("library", Value::Array(libraries));
    v.insert("#attached", Value::Array(attached));
}

/// Registers default_admin's navigation preprocess (the registry lists it
/// only under default_admin).
#[rupal_hook::hook(RenderSetup)]
pub fn render_setup(args: &mut RenderSetupArgs<'_>) {
    if args.ctx.module_exists("navigation") {
        args.preprocess
            .register("default_admin_preprocess_navigation", |v, _| {
                default_admin_preprocess_navigation(v);
            });
        args.preprocess.register(
            "Drupal\\navigation\\Hook\\NavigationThemeHooks:preprocessTopBar",
            |v, _| top_bar::preprocess_top_bar(v),
        );
        args.preprocess
            .register("default_admin_preprocess_top_bar", |v, _| {
                top_bar::preprocess_top_bar_default_admin(v);
            });
    }
}

// Config schema and default config of the module.
mod config_schema;
rupal_config::default_config!(
    "navigation",
    include_str!("../default_config/navigation.yml")
);

// Update registrations of the module.
mod updates;
