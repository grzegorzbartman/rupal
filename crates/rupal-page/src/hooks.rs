//! The hooks of page assembly (`core/lib/Drupal/Core/Render/theme.api.php`
//! and `RenderEvents::SELECT_PAGE_DISPLAY_VARIANT`).

use rupal_php_compat::{PhpArray, Value};

use crate::context::PageContext;

/// What `hook_page_attachments()` and `hook_page_attachments_alter()` get:
/// `$page` with only `#attached` and `#cache` (both PHP arrays), and the
/// request facts.
#[derive(Debug)]
pub struct PageAttachmentsArgs<'a> {
    /// `$page['#attached']`.
    pub attached: PhpArray,
    /// `$page['#cache']['contexts']` added by the hooks.
    pub cache_contexts: Vec<String>,
    /// `$page['#cache']['tags']` added by the hooks.
    pub cache_tags: Vec<String>,
    /// The request and site facts.
    pub ctx: &'a PageContext,
}

impl PageAttachmentsArgs<'_> {
    /// `$page['#attached'][$key][] = $value`.
    pub fn push(&mut self, key: &str, value: rupal_php_compat::Value) {
        let list = match self.attached.get_mut(key) {
            Some(rupal_php_compat::Value::Array(a)) => a,
            _ => {
                self.attached
                    .insert(key, rupal_php_compat::Value::Array(PhpArray::new()));
                match self.attached.get_mut(key) {
                    Some(rupal_php_compat::Value::Array(a)) => a,
                    _ => return,
                }
            }
        };
        list.push(value);
    }

    /// `$page['#attached']['library'][] = $library`.
    pub fn library(&mut self, library: &str) {
        self.push("library", rupal_php_compat::Value::str(library));
    }
}

rupal_hook::declare_hook! {
    /// `hook_page_attachments(array &$attachments)`.
    pub struct PageAttachments: "page_attachments" {
        context<'a> = PageAttachmentsArgs<'a>;
        output = ();
    }
}

rupal_hook::declare_hook! {
    /// `hook_page_attachments_alter(array &$attachments)` (modules; the active
    /// theme's implementation is [`crate::themes`]).
    pub struct PageAttachmentsAlter: "page_attachments_alter" {
        context<'a> = PageAttachmentsArgs<'a>;
        output = ();
    }
}

/// What [`RequestCallbacks`] implementations get: the renderer's trusted
/// callbacks of one request, to add `#lazy_builder` callbacks that need the
/// request services (a form in a block).
pub struct RequestCallbacksArgs<'a> {
    /// The callbacks of the page renderer.
    pub callbacks: &'a mut rupal_render::CallbackRegistry,
    /// The page facts.
    pub ctx: &'a std::sync::Arc<PageContext>,
    /// The request and its services.
    pub request: &'a std::sync::Arc<crate::controller::ControllerRequest>,
}

impl std::fmt::Debug for RequestCallbacksArgs<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RequestCallbacksArgs")
            .field("request", &self.request)
            .finish_non_exhaustive()
    }
}

rupal_hook::declare_hook! {
    /// Rupal hook (no PHP equivalent: PHP lazy builders get services from the
    /// container): register request-bound `#lazy_builder` callbacks.
    pub struct RequestCallbacks: "rupal_request_callbacks" {
        context<'a> = RequestCallbacksArgs<'a>;
        output = ();
    }
}

/// What [`RegisterPreprocess`] gets: the preprocess registry of one
/// request and the page facts (Rupal: modules register their
/// `hook_preprocess_HOOK()` and `initial preprocess` callbacks by name).
pub struct PreprocessRegistration<'a> {
    /// The registry.
    pub registry: &'a mut rupal_theme::PreprocessRegistry,
    /// The page facts.
    pub ctx: std::sync::Arc<PageContext>,
}

impl std::fmt::Debug for PreprocessRegistration<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PreprocessRegistration")
            .finish_non_exhaustive()
    }
}

rupal_hook::declare_hook! {
    /// Rupal: registers the preprocess callbacks of a module for one page.
    pub struct RegisterPreprocess: "rupal_register_preprocess" {
        context<'a> = PreprocessRegistration<'a>;
        output = ();
    }
}

/// The page display variant selection (`PageDisplayVariantSelectionEvent`).
#[derive(Debug)]
pub struct VariantSelection<'a> {
    /// The plugin ID (`simple_page` by default).
    pub plugin_id: String,
    /// The request facts.
    pub ctx: &'a PageContext,
}

rupal_hook::declare_hook! {
    /// `RenderEvents::SELECT_PAGE_DISPLAY_VARIANT` subscribers (Rupal models
    /// the event as a hook; the block module selects `block_page`).
    pub struct SelectPageDisplayVariant: "select_page_display_variant" {
        context<'a> = VariantSelection<'a>;
        output = ();
    }
}

/// What module crates add to the renderer of one page request: theme
/// preprocess callbacks (PHP `preprocess` hooks and `initial preprocess`
/// callbacks of their `hook_theme()`), trusted render callbacks
/// (`#pre_render`, `#lazy_builder`), element types (`hook_element_info()`)
/// and theme suggestions (`hook_theme_suggestions_HOOK()`).
pub struct RenderSetupArgs<'a> {
    /// The preprocess callbacks by name.
    pub preprocess: &'a mut rupal_theme::PreprocessRegistry,
    /// The trusted render callbacks.
    pub callbacks: &'a mut rupal_render::CallbackRegistry,
    /// The element types.
    pub element_info: &'a mut rupal_render::ElementInfoManager,
    /// The theme suggestion hooks.
    pub suggestions: &'a mut rupal_theme::SuggestionsRegistry,
    /// The request and site facts.
    pub ctx: &'a std::sync::Arc<PageContext>,
    /// `Url::toString()` of the request (the page's URL generator), for
    /// callbacks that print URLs (views' `renderAsLink()`).
    pub urls: std::sync::Arc<UrlString>,
    /// The site's routes (`crate::path_validator::PagePathValidator`).
    pub routes: &'a std::sync::Arc<rupal_routing::RouteProvider>,
}

/// `Url::toString()` of a request: the generated URL, `None` for a URL the
/// generator refuses.
pub type UrlString = dyn Fn(&rupal_routing::Url) -> Option<String> + Send + Sync;

impl std::fmt::Debug for RenderSetupArgs<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RenderSetupArgs").finish_non_exhaustive()
    }
}

rupal_hook::declare_hook! {
    /// Rupal hook: module crates register their render-time callbacks for
    /// the page renderer (Drupal finds them through the container and the
    /// theme registry).
    pub struct RenderSetup: "rupal_render_setup" {
        context<'a> = RenderSetupArgs<'a>;
        output = ();
    }
}

/// What `hook_page_top()` gets: `$page_top` (render arrays by key, in
/// order) and the page facts.
pub struct PageTopArgs<'a> {
    /// `$page_top`.
    pub page_top: Vec<(String, rupal_render::Element)>,
    /// The page facts.
    pub ctx: &'a std::sync::Arc<PageContext>,
    /// The first error of an implementation (the page fails with it).
    pub error: Option<crate::PageError>,
}

impl std::fmt::Debug for PageTopArgs<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PageTopArgs")
            .field(
                "keys",
                &self.page_top.iter().map(|(k, _)| k).collect::<Vec<_>>(),
            )
            .finish_non_exhaustive()
    }
}

rupal_hook::declare_hook! {
    /// `hook_page_top(array &$page_top)` (`HtmlRenderer::buildPageTopAndBottom()`).
    pub struct PageTop: "page_top" {
        context<'a> = PageTopArgs<'a>;
        output = ();
    }
}

/// What [`RoutesAlter`] implementations get: the config objects of the
/// prefixes that modules asked for ([`RouteConfigPrefix`]) and the route
/// collection of the static, attribute and dynamic discoveries.
pub struct RoutesAlterArgs<'a> {
    /// Config objects by name (`views.view.content` => data).
    pub config: &'a std::collections::BTreeMap<String, PhpArray>,
    /// The routes (`RoutingEvents::DYNAMIC` adds, `ALTER` changes).
    pub collection: &'a mut rupal_routing::RouteCollection,
}

impl std::fmt::Debug for RoutesAlterArgs<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RoutesAlterArgs").finish_non_exhaustive()
    }
}

rupal_hook::declare_hook! {
    /// Rupal hook: route subscribers of the module crates
    /// (`RoutingEvents::DYNAMIC` and `ALTER`, `ViewsRouteSubscriber`), run
    /// once when the route table is built.
    pub struct RoutesAlter: "rupal_routes_alter" {
        context<'a> = RoutesAlterArgs<'a>;
        output = ();
    }
}

/// A config prefix whose objects [`RoutesAlter`] implementations read
/// (`views.view.`), registered with `inventory::submit!`.
#[derive(Debug)]
pub struct RouteConfigPrefix(pub &'static str);

inventory::collect!(RouteConfigPrefix);

/// A config change that makes the router stale: PHP's callers of
/// `router.builder`'s `setRebuildNeeded()` (`View::postSave()`,
/// `hook_entity_bundle_create()` of field_ui and jsonapi, the
/// `ConfigEvents::SAVE` subscribers of system, node and media, ...),
/// registered with `inventory::submit!` by the crate of the module that has
/// the subscriber. When `module` is enabled and a request saved or deleted
/// a config object of one of `prefixes` and `needs` answers true, rupal-http
/// rebuilds the route table and runs the `RoutingEvents::FINISHED`
/// subscribers when the request ends (`RouteBuilder::rebuildIfNeeded()` at
/// kernel terminate).
#[derive(Debug)]
pub struct RouterRebuildConfig {
    /// The module of the subscriber (`views`, `field_ui`).
    pub module: &'static str,
    /// Config name prefixes (`views.view.`) or full names (`system.theme`).
    pub prefixes: &'static [&'static str],
    /// `(name, old, new)` → rebuild needed (`old` `None`: a new object,
    /// `new` `None`: a delete).
    pub needs: fn(&str, Option<&Value>, Option<&Value>) -> bool,
}

inventory::collect!(RouterRebuildConfig);

impl RouterRebuildConfig {
    /// True when `name` is one of this registration's names.
    #[must_use]
    pub fn matches(&self, name: &str) -> bool {
        self.prefixes.iter().any(|p| name.starts_with(p))
    }

    /// `needs` for any save or delete.
    #[must_use]
    pub fn always(_: &str, _: Option<&Value>, _: Option<&Value>) -> bool {
        true
    }

    /// `needs` for a new object (`hook_entity_bundle_create()`).
    #[must_use]
    pub fn created(_: &str, old: Option<&Value>, new: Option<&Value>) -> bool {
        old.is_none() && new.is_some()
    }

    /// `needs` for a new or a deleted object (`hook_entity_bundle_create()`
    /// and `hook_entity_bundle_delete()`).
    #[must_use]
    pub fn created_or_deleted(_: &str, old: Option<&Value>, new: Option<&Value>) -> bool {
        old.is_none() != new.is_none()
    }

    /// `ConfigCrudEvent::isChanged($key)` of a save: the value at the
    /// `.`-separated `key` differs between `old` and `new` (a new object
    /// counts as changed when it has the key; a delete never).
    #[must_use]
    pub fn is_changed(key: &str, old: Option<&Value>, new: Option<&Value>) -> bool {
        let Some(new) = new else {
            return false;
        };
        let at = |v: &Value| key.split('.').try_fold(v, |v, k| v.get(k)).cloned();
        old.and_then(at) != at(new)
    }
}

/// The config prefixes of the bundle entity types (`bundle_of`): a new one
/// is `hook_entity_bundle_create()`, a deleted one
/// `hook_entity_bundle_delete()`.
pub const BUNDLE_CONFIG_PREFIXES: &[&str] = &[
    "node.type.",
    "taxonomy.vocabulary.",
    "block_content.type.",
    "comment.type.",
    "media.type.",
    "contact.form.",
    "shortcut.set.",
];
