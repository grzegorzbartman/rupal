//! The theme manager: `ThemeManager::render()` on the registry, the
//! preprocess callbacks and rupal-twig.

use std::collections::{BTreeSet, HashMap};
#[cfg(feature = "drupal-themes")]
use std::path::PathBuf;
use std::sync::{Arc, Mutex, RwLock};

use rupal_component::html::{HtmlIds, escape};
use rupal_component::nested_array::merge_deep;
use rupal_component::url_helper::AllowedProtocols;
use rupal_php_compat::{PhpArray, Value};
use rupal_render::markup::{markup_value, value_as_markup};
use rupal_render::{CallbackRegistry, Element, RenderContext, RenderError, Renderer, ThemeManager};
use rupal_twig::TwigEngine;

/// The loader of a Drupal theme's Twig files below the Drupal root that
/// `root` gets (the legacy Drupal-theme path).
#[cfg(feature = "drupal-themes")]
fn drupal_template_loader(
    root: Arc<std::sync::OnceLock<PathBuf>>,
    registry: Registry,
    extension_paths: HashMap<String, String>,
) -> Box<rupal_twig::engine::SourceLoader> {
    Box::new(move |name: &str| {
        let docroot = root.get()?;
        let path = if let Some(rest) = name.strip_prefix('@') {
            // FilesystemLoader: `<extension>/templates`, then the root of
            // the extension (`@announcements_feed/templates/...` of
            // default_admin).
            let (ext, file) = rest.split_once('/')?;
            let base = extension_paths.get(ext)?;
            let in_templates = format!("{base}/templates/{file}");
            if docroot.join(&in_templates).is_file() {
                in_templates
            } else {
                format!("{base}/{file}")
            }
        } else if name.contains('/') {
            name.to_owned()
        } else {
            let hook = strtr(name.trim_end_matches(".html.twig"), '-', '_');
            let info = registry.get(&hook)?;
            match info.path {
                Some(p) => format!("{p}/{name}"),
                None => name.to_owned(),
            }
        };
        std::fs::read_to_string(docroot.join(path)).ok()
    })
}

/// `RouteProcessorCsrf::renderPlaceholderCsrfToken()` (the lazy builder that
/// rupal-page registers as `rupal_page::CSRF_TOKEN_PLACEHOLDER`).
const CSRF_TOKEN_PLACEHOLDER: &str = "route_processor_csrf:renderPlaceholderCsrfToken";

use crate::bridge::{self, Bridge, BridgeGuard, InlineAttempt, Request};
#[cfg(feature = "drupal-themes")]
use crate::php::strtr;
use crate::php::{arr, empty, isset, to_string};
use crate::preprocess::{PreprocessContext, PreprocessRegistry, merge_attributes};
use crate::registry::{HookArguments, Registry};
use crate::suggestions::SuggestionsRegistry;
use crate::values::{
    Converter, UrlStringifier, attribute_array, attribute_value, is_attribute, url_from_value,
};

/// `Url::toString(TRUE)`: the generated URL with its cache contexts.
pub type UrlGenerated =
    dyn Fn(&rupal_routing::Url) -> Option<rupal_routing::GeneratedUrl> + Send + Sync;

/// The `format_date` callback of a page.
type DateSlot = Arc<RwLock<Option<Arc<rupal_twig::FormatDateCallback>>>>;

/// The active theme (`ActiveTheme`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActiveTheme {
    /// The theme name.
    pub name: String,
    /// The theme path (`core/themes/stark`).
    pub path: String,
    /// The region machine names of the theme.
    pub regions: Vec<String>,
}

/// The `ThemeManager` of rupal-render for one active theme.
pub struct TwigThemeManager {
    theme: ActiveTheme,
    registry: Registry,
    preprocess: PreprocessRegistry,
    suggestions: SuggestionsRegistry,
    module_list: Vec<String>,
    current_route: Option<String>,
    engine: Arc<TwigEngine>,
    urls: Arc<UrlStringifier>,
    generated: Arc<UrlGenerated>,
    /// The URL generator of `path()`/`url()` in templates (set by
    /// [`TwigThemeManager::with_urls`] after the engine is made).
    url_slot: Arc<RwLock<Arc<UrlGenerated>>>,
    /// `DateFormatter::format()` of the `format_date` filter (set by
    /// [`TwigThemeManager::with_format_date`]; `None`: unsupported).
    date_slot: DateSlot,
    internal_paths: Arc<UrlStringifier>,
    ids: Mutex<HtmlIds>,
    missing: Mutex<BTreeSet<String>>,
    icons: Option<Arc<crate::icon::IconPackManager>>,
    /// The templates of a Rupal theme: when set,
    /// every theme hook renders with a Rupal Jinja2 template, never a Twig
    /// file.
    rupal: Option<Arc<rupal_template::Templates>>,
    /// Theme hooks of a Rupal theme without a template.
    missing_templates: Mutex<BTreeSet<String>>,
    /// The renderer's allowed protocols, shared by the bridges of the
    /// templates (the `#markup` filter of printed arrays).
    protocols: Mutex<Option<Arc<AllowedProtocols>>>,
    /// How this manager's templates were rendered
    /// ([`TwigThemeManager::bridge_counts`]).
    counts: Arc<bridge::BridgeCounters>,
    /// The Drupal root of a Drupal theme's Twig templates (the legacy
    /// Drupal-theme path).
    #[cfg(feature = "drupal-themes")]
    drupal_root: Arc<std::sync::OnceLock<PathBuf>>,
}

/// The prefix of the "template" of a hook that a Rupal theme has no
/// template for.
const MISSING_TEMPLATE: &str = "\u{0}missing:";

impl std::fmt::Debug for TwigThemeManager {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TwigThemeManager")
            .field("theme", &self.theme)
            .finish_non_exhaustive()
    }
}

impl TwigThemeManager {
    /// A theme manager. Its templates are a Rupal theme's
    /// ([`Self::with_rupal_templates`]); with the `drupal-themes` feature, a
    /// Drupal theme's Twig files ([`Self::with_drupal_templates`]: a
    /// registry template path, `@extension/...` (from `extension_paths`,
    /// name => path) or a template name found through the registry,
    /// `ThemeRegistryLoader`).
    pub fn new(
        theme: ActiveTheme,
        registry: Registry,
        extension_paths: HashMap<String, String>,
        module_list: Vec<String>,
    ) -> Self {
        #[cfg(feature = "drupal-themes")]
        let drupal_root: Arc<std::sync::OnceLock<PathBuf>> = Arc::default();
        #[cfg(feature = "drupal-themes")]
        let loader =
            drupal_template_loader(Arc::clone(&drupal_root), registry.clone(), extension_paths);
        // No Twig file of a Drupal theme.
        #[cfg(not(feature = "drupal-themes"))]
        let loader: Box<rupal_twig::engine::SourceLoader> = {
            let _ = extension_paths;
            Box::new(|_: &str| None)
        };
        let mut engine = TwigEngine::new(loader);
        let url_slot: Arc<RwLock<Arc<UrlGenerated>>> = Arc::new(RwLock::new(Arc::new(|_| None)));
        configure_engine(&mut engine, &theme, url_slot.clone());
        let date_slot: DateSlot = Arc::new(RwLock::new(None));
        let slot = date_slot.clone();
        engine.set_format_date_callback(Arc::new(move |timestamp, kind, format, timezone| {
            let callback = slot.read().unwrap_or_else(|e| e.into_inner()).clone();
            match callback {
                Some(f) => f(timestamp, kind, format, timezone),
                None => Err("rupal-twig: unsupported filter 'format_date'".to_owned()),
            }
        }));
        Self {
            theme,
            registry,
            preprocess: PreprocessRegistry::with_core(),
            suggestions: SuggestionsRegistry::with_core(),
            module_list,
            current_route: None,
            engine: Arc::new(engine),
            urls: Arc::new(|_| None),
            generated: Arc::new(|_| None),
            url_slot,
            date_slot,
            internal_paths: Arc::new(|_| None),
            ids: Mutex::default(),
            missing: Mutex::default(),
            icons: None,
            rupal: None,
            missing_templates: Mutex::default(),
            protocols: Mutex::default(),
            counts: Arc::default(),
            #[cfg(feature = "drupal-themes")]
            drupal_root,
        }
    }

    /// Renders with the Twig templates of a Drupal theme below the Drupal
    /// root `root` (the legacy Drupal-theme path).
    #[cfg(feature = "drupal-themes")]
    #[must_use]
    pub fn with_drupal_templates(self, root: PathBuf) -> Self {
        let _ = self.drupal_root.set(root);
        self
    }

    /// Renders with the Jinja2 templates of a Rupal theme: a hook's template is the first of its suggestions (most
    /// specific first), the hook and its base hook that `templates` has
    /// (`page--admin.html.jinja`, `page.html.jinja`). A hook without one
    /// prints an HTML comment `<!-- rupal: no template for <hook> -->` and
    /// is listed by [`Self::missing_templates`]; Drupal's Twig templates are
    /// never loaded.
    pub fn with_rupal_templates(mut self, templates: Arc<rupal_template::Templates>) -> Self {
        let source = templates.clone();
        self.engine
            .set_jinja_loader(Arc::new(move |name: &str| source.source(name)));
        self.rupal = Some(templates);
        self
    }

    /// The theme hooks that the Rupal theme has no template for (so far).
    pub fn missing_templates(&self) -> Vec<String> {
        self.missing_templates
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .iter()
            .cloned()
            .collect()
    }

    /// Sets the single-directory components: templates named
    /// `provider:name` load through the registry.
    pub fn with_components(self, components: Arc<crate::component::ComponentRegistry>) -> Self {
        self.engine
            .set_component_loader(Arc::new(move |name: &str| components.template(name)));
        self
    }

    /// Sets the icon packs of `#type icon` (and of `icon()` in templates).
    pub fn with_icons(mut self, icons: Arc<crate::icon::IconPackManager>) -> Self {
        self.icons = Some(icons);
        self
    }

    /// Registers the `component` and `icon` element pre-renders
    /// (`ComponentElement::preRenderComponent()`, `Icon::preRenderIcon()`).
    pub fn register_component_callbacks(&self, callbacks: &mut CallbackRegistry) {
        callbacks.pre_render(rupal_render::element_info::COMPONENT_PRE_RENDER, |el, _| {
            crate::component::pre_render_component(el)
        });
        let icons = self.icons.clone();
        callbacks.pre_render(
            rupal_render::element_info::ICON_PRE_RENDER,
            move |el, _| match &icons {
                Some(icons) => icons.pre_render_icon(el),
                None => Ok(el),
            },
        );
    }

    /// Sets the preprocess callbacks.
    pub fn with_preprocess(mut self, preprocess: PreprocessRegistry) -> Self {
        self.preprocess = preprocess;
        self
    }

    /// Sets the suggestion hooks.
    pub fn with_suggestions(mut self, suggestions: SuggestionsRegistry) -> Self {
        self.suggestions = suggestions;
        self
    }

    /// Sets how `Url` objects become strings (`Url::toString(TRUE)`, the
    /// URL generator): the URL and its cache contexts.
    pub fn with_urls(
        mut self,
        urls: impl Fn(&rupal_routing::Url) -> Option<rupal_routing::GeneratedUrl>
        + Send
        + Sync
        + 'static,
    ) -> Self {
        let generated: Arc<UrlGenerated> = Arc::new(urls);
        let g = generated.clone();
        self.urls = Arc::new(move |u| g(u).map(|x| x.url));
        *self.url_slot.write().unwrap_or_else(|e| e.into_inner()) = generated.clone();
        self.generated = generated;
        self
    }

    /// Sets `DateFormatter::format()` for the `format_date` Twig filter
    /// (timestamp, type, custom format, time zone).
    pub fn with_format_date(
        self,
        f: impl Fn(i64, &str, &str, &str) -> Result<String, String> + Send + Sync + 'static,
    ) -> Self {
        *self.date_slot.write().unwrap_or_else(|e| e.into_inner()) = Some(Arc::new(f));
        self
    }

    /// Sets `Url::getInternalPath()` (for `set_active_class`).
    pub fn with_internal_paths(
        mut self,
        f: impl Fn(&rupal_routing::Url) -> Option<String> + Send + Sync + 'static,
    ) -> Self {
        self.internal_paths = Arc::new(f);
        self
    }

    /// Sets the current route name (for preprocess callbacks).
    pub fn with_current_route(mut self, route_name: Option<String>) -> Self {
        self.current_route = route_name;
        self
    }

    /// The registry.
    pub fn registry(&self) -> &Registry {
        &self.registry
    }

    /// `Html::setIsAjax()`: every `Html::getUniqueId()` of a preprocess
    /// gets a random suffix (an AJAX request, `_drupal_ajax`).
    pub fn set_is_ajax(&self, is_ajax: bool) {
        self.ids
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .set_is_ajax(is_ajax);
    }

    /// How this manager's templates were rendered so far. The counts belong to this manager only.
    pub fn bridge_counts(&self) -> crate::TemplateBridgeCounts {
        self.counts.snapshot()
    }

    /// `Html::resetSeenIds()`.
    pub fn reset_seen_ids(&self) {
        self.ids
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .reset_seen_ids();
    }

    /// Preprocess callback names that were called but have no Rust port.
    pub fn missing_preprocess(&self) -> Vec<String> {
        self.missing
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .iter()
            .cloned()
            .collect()
    }

    /// Registers the link element pre-render (`Link::preRenderLink()` with
    /// `#url` and the link generator) on a callback registry.
    pub fn register_link_callbacks(&self, callbacks: &mut CallbackRegistry) {
        let urls = self.generated.clone();
        let paths = self.internal_paths.clone();
        callbacks.pre_render(
            rupal_render::element_info::LINK_PRE_RENDER,
            move |el, _renderer| pre_render_link(el, urls.as_ref(), paths.as_ref()),
        );
    }

    fn call_preprocess(&self, name: &str, variables: &mut PhpArray, ctx: &PreprocessContext<'_>) {
        match self.preprocess.get(name) {
            Some(f) => f(variables, ctx),
            None if self.preprocess.is_stub(name) => {}
            None => {
                self.missing
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .insert(name.to_owned());
            }
        }
    }

    /// Variables, suggestions and preprocess: everything before the
    /// template. Returns the template file and the variables.
    fn prepare(
        &self,
        hook_in: &str,
        element: &Element,
    ) -> Result<Option<(String, PhpArray)>, RenderError> {
        let original = hook_in.to_owned();
        let mut hook = hook_in.to_owned();
        if !self.registry.has(&hook) {
            while let Some(pos) = hook.rfind("__").filter(|p| *p > 0) {
                hook.truncate(pos);
                if self.registry.has(&hook) {
                    break;
                }
            }
            if !self.registry.has(&hook) {
                return Ok(None);
            }
        }
        let Some(mut info) = self.registry.get(&hook) else {
            return Ok(None);
        };
        let el = element.to_php();
        let mut variables = PhpArray::new();
        match &info.arguments {
            Some(HookArguments::Variables(defaults)) => {
                for (k, _) in defaults.iter() {
                    let name = String::from_utf8_lossy(&k.to_php_string()).into_owned();
                    if let Some(v) = el.get(format!("#{name}").as_str()) {
                        variables.insert(k.clone(), v.clone());
                    }
                }
            }
            Some(HookArguments::RenderElement(name)) => {
                let mut e = el.clone();
                e.insert("#render_children", Value::Bool(true));
                variables.insert(name.as_str(), Value::Array(e));
            }
            None => {}
        }
        match &info.arguments {
            Some(HookArguments::Variables(defaults)) if !defaults.is_empty() => {
                for (k, v) in defaults.iter() {
                    if !variables.contains_key(k.clone()) {
                        variables.insert(k.clone(), v.clone());
                    }
                }
            }
            Some(HookArguments::RenderElement(name))
                if !name.is_empty() && !variables.contains_key(name.as_str()) =>
            {
                variables.insert(name.as_str(), Value::Array(PhpArray::new()));
            }
            _ => {}
        }
        if !variables.contains_key("theme_hook_original") {
            variables.insert("theme_hook_original", Value::str(&original));
        }
        let suggestions = self.suggestions.build(
            &hook,
            info.base_hook.as_deref(),
            &variables,
            &self.module_list,
            &self.theme.name,
        );
        for s in suggestions.iter().rev() {
            if let Some(i) = self.registry.get(s) {
                info = i;
                break;
            }
        }
        let mut theme_hook_suggestion = None;
        if let Some(base) = &info.base_hook
            && self
                .registry
                .get(base)
                .is_some_and(|b| !b.preprocess_functions.is_empty())
        {
            theme_hook_suggestion = Some(hook.clone());
        }
        for (k, v) in [
            ("attributes", Value::Array(PhpArray::new())),
            ("title_attributes", Value::Array(PhpArray::new())),
            ("content_attributes", Value::Array(PhpArray::new())),
            ("title_prefix", Value::Array(PhpArray::new())),
            ("title_suffix", Value::Array(PhpArray::new())),
            ("db_is_active", Value::Bool(true)),
            ("is_admin", Value::Bool(false)),
            ("logged_in", Value::Bool(false)),
            ("directory", Value::str(&self.theme.path)),
        ] {
            if !variables.contains_key(k) {
                variables.insert(k, v);
            }
        }
        if let Some(HookArguments::RenderElement(key)) = &info.arguments
            && let Some(attrs) = arr(&variables, key)
                .and_then(|e| e.get("#attributes"))
                .cloned()
            && !matches!(attrs, Value::Null)
        {
            let merged =
                merge_attributes(variables.get("attributes").unwrap_or(&Value::Null), &attrs);
            variables.insert("attributes", merged);
        }
        let urls = self.urls.clone();
        let error = Mutex::new(None);
        let ctx = PreprocessContext {
            hook: &hook,
            theme: &self.theme.name,
            theme_path: &self.theme.path,
            regions: &self.theme.regions,
            url: urls.as_ref(),
            internal_path: self.internal_paths.as_ref(),
            modules: &self.module_list,
            route_name: self.current_route.as_deref(),
            ids: &self.ids,
            error: &error,
        };
        if let Some(initial) = &info.initial_preprocess {
            self.call_preprocess(initial, &mut variables, &ctx);
        }
        let global = self.registry.global_preprocess();
        let mut global_called = false;
        for f in &info.preprocess_functions {
            if !global_called && !f.starts_with("template_") {
                global_called = true;
                for g in &global {
                    self.call_preprocess(g, &mut variables, &ctx);
                }
            }
            self.call_preprocess(f, &mut variables, &ctx);
        }
        if !global_called {
            for g in &global {
                self.call_preprocess(g, &mut variables, &ctx);
            }
        }
        for key in ["attributes", "title_attributes", "content_attributes"] {
            if let Some(v) = variables.get(key)
                && !matches!(v, Value::Null)
                && !is_attribute(v)
            {
                let a = if empty(Some(v)) {
                    PhpArray::new()
                } else {
                    attribute_array(v).unwrap_or_default()
                };
                variables.insert(key, attribute_value(a));
            }
        }
        if let Some(message) = error.into_inner().unwrap_or_else(|e| e.into_inner()) {
            return Err(RenderError::Theme(message));
        }
        // A Rupal theme has no `drupalSettings`: the client facts of the
        // element (AJAX, tabledrag, machine name ...) become attributes.
        if self.rupal.is_some() {
            crate::client::enhance(&hook, &el, &mut variables);
        }
        let template = match &self.rupal {
            Some(templates) => {
                let mut candidates: Vec<&str> =
                    suggestions.iter().rev().map(String::as_str).collect();
                // `links__dropbutton__operations`, then `links__dropbutton`.
                let mut rest = original.as_str();
                loop {
                    candidates.push(rest);
                    match rest.rfind("__").filter(|p| *p > 0) {
                        Some(p) => rest = &rest[..p],
                        None => break,
                    }
                }
                candidates.push(&hook);
                if let Some(base) = &info.base_hook {
                    candidates.push(base);
                }
                match templates.resolve(candidates) {
                    Some(name) => name,
                    None => {
                        let base = info.base_hook.clone().unwrap_or_else(|| hook.clone());
                        self.missing_templates
                            .lock()
                            .unwrap_or_else(|e| e.into_inner())
                            .insert(base.clone());
                        format!("{MISSING_TEMPLATE}{base}")
                    }
                }
            }
            #[cfg(feature = "drupal-themes")]
            None => match info.template_file() {
                Some(t) => t,
                None => return Ok(None),
            },
            // Without a Rupal theme there are no templates: the hook prints the missing-template comment.
            #[cfg(not(feature = "drupal-themes"))]
            None => {
                let base = info.base_hook.clone().unwrap_or_else(|| hook.clone());
                self.missing_templates
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .insert(base.clone());
                format!("{MISSING_TEMPLATE}{base}")
            }
        };
        let mut list = PhpArray::new();
        for s in &suggestions {
            list.push(Value::str(s));
        }
        variables.insert("theme_hook_suggestions", Value::Array(list));
        variables.insert(
            "theme_hook_suggestions__DEPRECATED",
            Value::Array(PhpArray::new()),
        );
        if let Some(s) = theme_hook_suggestion {
            variables.insert("theme_hook_suggestion", Value::str(&s));
        }
        Ok(Some((template, variables)))
    }
}

#[async_trait::async_trait]
impl ThemeManager for TwigThemeManager {
    async fn render(
        &self,
        hook: &str,
        element: &Element,
        renderer: &Renderer,
        context: &mut RenderContext,
    ) -> Result<Option<String>, RenderError> {
        let Some((template, variables)) = self.prepare(hook, element)? else {
            return Ok(None);
        };
        // `#attached` and `#cache` set by preprocess bubble like a render
        // array (ThemeManager::render()).
        let mut bubbleable = PhpArray::new();
        for key in ["#attached", "#cache"] {
            if let Some(v) = variables.get(key).filter(|v| !matches!(v, Value::Null)) {
                bubbleable.insert(key, v.clone());
            }
        }
        if let Some(Value::Array(cache)) = bubbleable.get_mut("#cache") {
            cache.remove("keys");
        }
        if !bubbleable.is_empty() {
            let mut el = Element::from_php(&bubbleable)?;
            renderer.render(&mut el, context).await?;
        }
        if let Some(hook) = template.strip_prefix(MISSING_TEMPLATE) {
            return Ok(Some(format!("<!-- rupal: no template for {hook} -->")));
        }
        self.render_template(template, variables, renderer, context)
            .await
            .map(Some)
    }

    /// `#type inline_template` with a scalar context (the string formatter's
    /// `{{ value|nl2br }}`). Render arrays in the context would need the
    /// template thread bridge: not supported here.
    fn render_inline(&self, template: &str, context: &PhpArray) -> Result<String, RenderError> {
        if context.iter().any(|(_, v)| matches!(v, Value::Array(_))) {
            return Err(RenderError::Theme(
                "inline templates with render arrays in the context".into(),
            ));
        }
        let converter = Converter::new(self.urls.clone()).with_paths(self.internal_paths.clone());
        let ctx = converter.context(context);
        self.engine
            .render_inline(template, ctx)
            .map_err(|e| RenderError::Theme(format!("inline template: {e:#}")))
    }

    async fn render_inline_template(
        &self,
        template: &str,
        context: &PhpArray,
        renderer: &Renderer,
        render_context: &mut RenderContext,
    ) -> Result<String, RenderError> {
        self.render_source(
            TemplateSource::Inline(template.to_owned()),
            context.clone(),
            renderer,
            render_context,
        )
        .await
    }

    /// A registered hook; in a Rupal theme also a suggestion `base__more`
    /// of a registered base hook that has its own template (Drupal's theme
    /// registry registers the suggestion templates of the theme, so a
    /// `#theme` list such as Views' `views_view_field__<view>__<field>`
    /// picks it).
    fn has_hook(&self, hook: &str) -> bool {
        if self.registry.has(hook) {
            return true;
        }
        let Some(templates) = &self.rupal else {
            return false;
        };
        let Some(base) = hook.split("__").next().filter(|b| *b != hook) else {
            return false;
        };
        self.registry.has(base) && templates.has(&rupal_template::template_name(hook))
    }

    fn active_theme(&self) -> &str {
        &self.theme.name
    }

    /// The seen HTML IDs are journaled while an in-place render runs.
    fn begin_attempt(&self) -> usize {
        self.ids
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .begin_attempt()
    }

    fn end_attempt(&self, mark: usize, undo: bool) {
        self.ids
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .end_attempt(mark, undo);
    }
}

impl TwigThemeManager {
    /// Runs the template on a template thread (the thread of the top-level
    /// render when this is a nested template); renders the arrays that it
    /// prints here, in print order ([`crate::bridge`]).
    async fn render_template(
        &self,
        template: String,
        variables: PhpArray,
        renderer: &Renderer,
        context: &mut RenderContext,
    ) -> Result<String, RenderError> {
        self.render_source(TemplateSource::Name(template), variables, renderer, context)
            .await
    }

    async fn render_source(
        &self,
        source: TemplateSource,
        variables: PhpArray,
        renderer: &Renderer,
        context: &mut RenderContext,
    ) -> Result<String, RenderError> {
        let template = match &source {
            TemplateSource::Name(n) => n.clone(),
            TemplateSource::Inline(_) => "inline template".to_owned(),
        };
        let protocols = self.shared_protocols(renderer.protocols());
        let shared = renderer.shared();
        if let Some((output, bubbled)) =
            self.render_here(&source, &template, &variables, &protocols, &shared)
        {
            for m in bubbled {
                rupal_render::apply_bubbled(context, m);
            }
            return output.map_err(RenderError::Theme);
        }
        // An in-place render starts no template thread: the printed array renders the normal way.
        if rupal_render::in_place::active() {
            return Err(RenderError::NotInPlace);
        }
        let converter = Converter::new(self.urls.clone()).with_paths(self.internal_paths.clone());
        let ctx = converter.context(&variables);
        let (requests, mut incoming) = tokio::sync::mpsc::unbounded_channel();
        let (done_tx, done_rx) = tokio::sync::oneshot::channel();
        let engine = self.engine.clone();
        let name = template.clone();
        let bridge = Bridge {
            requests: Some(requests),
            converter,
            protocols,
            renderer: Some(shared),
            pending: Vec::new(),
            counts: Arc::clone(&self.counts),
        };
        // The translation of the request goes with the template, and
        // the request's task-local values: the template's in-place renders
        // run `#pre_render` and preprocess callbacks.
        let translation = rupal_string_translation::current();
        let scope = rupal_kernel::thread_scope::capture();
        let job: bridge::Job = Box::new(move || {
            let failed = format!("{name}: the request scope was not entered");
            let output = scope
                .enter(move || {
                    let _translation = rupal_string_translation::enter_thread(translation);
                    let guard = BridgeGuard::push(bridge);
                    let result = match &source {
                        TemplateSource::Name(_) => engine.render(&name, ctx),
                        TemplateSource::Inline(twig) => engine.render_inline(twig, ctx),
                    }
                    .map_err(|e| format!("{name}: {e:#}"));
                    (result, guard.finish())
                })
                .unwrap_or_else(|| (Err(failed), Vec::new()));
            let _ = done_tx.send(output);
        });
        let thread = match bridge::current() {
            Some(thread) => {
                bridge::bump(&self.counts.thread_renders);
                thread.run_nested(job).map_err(RenderError::Theme)?;
                thread
            }
            None => {
                bridge::bump(&self.counts.thread_renders);
                bridge::start(job).await.map_err(RenderError::Theme)?
            }
        };
        // The first error of a printed array is the error of the template
        // (its kind matters to the caller, for example "not implemented").
        let mut first_error = None;
        while let Some(Request { id, array, bubbled }) = incoming.recv().await {
            // What the template rendered in place before this array.
            for m in bubbled {
                rupal_render::apply_bubbled(context, m);
            }
            let result = match Element::from_php(&array) {
                Ok(mut el) => {
                    bridge::scope(thread.clone(), renderer.render(&mut el, context)).await
                }
                Err(e) => Err(e),
            };
            let answer = match result {
                Ok(markup) => Ok(markup),
                Err(e) => {
                    let message = e.to_string();
                    first_error.get_or_insert(e);
                    Err(message)
                }
            };
            thread.answer(id, answer);
        }
        let (output, bubbled) = done_rx
            .await
            .map_err(|_| RenderError::Theme(format!("{template}: the template thread stopped")))?;
        if let Some(e) = first_error {
            return Err(e);
        }
        // What the template rendered in place after its last round trip.
        for m in bubbled {
            rupal_render::apply_bubbled(context, m);
        }
        output.map_err(RenderError::Theme)
    }

    /// The renderer's protocols as a shared value (one copy while they do
    /// not change).
    fn shared_protocols(&self, protocols: &AllowedProtocols) -> Arc<AllowedProtocols> {
        let mut slot = self.protocols.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(shared) = slot.as_ref().filter(|p| ***p == *protocols) {
            return Arc::clone(shared);
        }
        let shared = Arc::new(protocols.clone());
        *slot = Some(Arc::clone(&shared));
        shared
    }

    /// Renders the template on this thread (the async worker) when it needs
    /// no renderer: no thread hop ([`crate::bridge`]). `None`: it needs one (or the bridge expects so); the
    /// caller renders it on a template thread from the start.
    fn render_here(
        &self,
        source: &TemplateSource,
        template: &str,
        variables: &PhpArray,
        protocols: &Arc<AllowedProtocols>,
        renderer: &Arc<Renderer>,
    ) -> Option<(
        Result<String, String>,
        Vec<rupal_render::BubbleableMetadata>,
    )> {
        if !bridge::try_inline(template) {
            return None;
        }
        let converter = Converter::new(self.urls.clone()).with_paths(self.internal_paths.clone());
        let ctx = converter.context(variables);
        // The arrays that the attempt renders in place may use HTML IDs: a
        // stopped attempt runs again on a template thread and must get the
        // same IDs.
        let mark = self.begin_attempt();
        let attempt = InlineAttempt::start(
            converter,
            Arc::clone(protocols),
            Some(Arc::clone(renderer)),
            Arc::clone(&self.counts),
        );
        let result = match source {
            TemplateSource::Name(_) => self.engine.render(template, ctx),
            TemplateSource::Inline(twig) => self.engine.render_inline(twig, ctx),
        }
        .map_err(|e| format!("{template}: {e:#}"));
        let output = attempt.finish(template, result);
        self.end_attempt(mark, output.is_none());
        output
    }
}

/// A template by name or an inline template source.
enum TemplateSource {
    Name(String),
    Inline(String),
}

/// The embedder callbacks of rupal-twig: printed arrays, `attach_library()`,
/// the active theme, `path()` and `url()`.
fn configure_engine(
    engine: &mut TwigEngine,
    theme: &ActiveTheme,
    urls: Arc<RwLock<Arc<UrlGenerated>>>,
) {
    engine.set_render_callback(Arc::new(|v: &rupal_twig::Value| {
        let result = bridge::render_array(|c| match c.to_php(v) {
            Value::Array(a) => a,
            _ => PhpArray::new(),
        });
        match result {
            Some(Ok(markup)) => Ok(Some(markup)),
            Some(Err(e)) => Err(e),
            None => Ok(None),
        }
    }));
    // attach_library(): `['#attached' => ['library' => [$name]]]` rendered
    // at its place in the output (TwigExtension::attachLibrary()).
    engine.set_attach_library_callback(Arc::new(|name: &str| {
        let result = bridge::render_array(|_| {
            let mut libs = PhpArray::new();
            libs.push(Value::str(name));
            let mut attached = PhpArray::new();
            attached.insert("library", Value::Array(libs));
            let mut a = PhpArray::new();
            a.insert("#attached", Value::Array(attached));
            a
        });
        match result {
            Some(Err(e)) => Err(e),
            _ => Ok(String::new()),
        }
    }));
    engine.set_active_theme(&theme.name, &theme.path);
    // path(): getPath() (`absolute` FALSE); url(): getUrl() (`absolute`
    // TRUE, a render array with the URL's cache metadata).
    engine.set_url_callback(Arc::new(
        move |route: &str, params: &rupal_twig::Value, options: &rupal_twig::Value, absolute| {
            let plain = Converter::new(Arc::new(|_| None));
            let array = |v: &rupal_twig::Value| match plain.to_php(v) {
                Value::Array(a) => a,
                _ => PhpArray::new(),
            };
            let mut options = array(options);
            options.insert("absolute", Value::Bool(absolute));
            let url = rupal_routing::Url::from_route(route, array(params), options);
            let generator = urls.read().unwrap_or_else(|e| e.into_inner()).clone();
            let generated =
                generator(&url).ok_or_else(|| format!("Route \"{route}\" does not exist."))?;
            if !absolute {
                return Ok(generated.url);
            }
            let markup = generated.url.clone();
            let fallback = generated.url.clone();
            let contexts_of_url = generated.cache_contexts;
            let result = bridge::render_array(move |_| {
                let mut a = PhpArray::new();
                a.insert("#markup", Value::str(&markup));
                if !contexts_of_url.is_empty() {
                    let mut contexts = PhpArray::new();
                    for c in &contexts_of_url {
                        contexts.push(Value::str(c));
                    }
                    let mut cache = PhpArray::new();
                    cache.insert("contexts", Value::Array(contexts));
                    a.insert("#cache", Value::Array(cache));
                }
                a
            });
            match result {
                Some(r) => r,
                None => Ok(fallback),
            }
        },
    ));
}

/// `Link::preRenderLink()` with `LinkGenerator::generate()` for `#url`
/// objects (no `#ajax`, `#states`, `hook_link_alter()` or active class).
fn pre_render_link(
    mut el: Element,
    urls: &UrlGenerated,
    paths: &UrlStringifier,
) -> Result<Element, RenderError> {
    let php = el.to_php();
    let mut options = match php.get("#options") {
        Some(Value::Array(o)) => o.clone(),
        _ => PhpArray::new(),
    };
    if let Some(attrs) = php.get("#attributes").and_then(attribute_array) {
        let mut oa = arr(&options, "attributes").cloned().unwrap_or_default();
        let mut classes = PhpArray::new();
        for src in [oa.get("class").cloned(), attrs.get("class").cloned()]
            .into_iter()
            .flatten()
        {
            match src {
                Value::Array(c) => {
                    for (_, x) in c.iter() {
                        classes.push(x.clone());
                    }
                }
                other => {
                    classes.push(other);
                }
            }
        }
        oa.insert("class", Value::Array(classes));
        for (k, v) in attrs.iter() {
            if !oa.contains_key(k.clone()) {
                oa.insert(k.clone(), v.clone());
            }
        }
        options.insert("attributes", Value::Array(oa));
    }
    if let Some(id) = arr(&options, "attributes")
        .and_then(|a| a.get("id"))
        .cloned()
    {
        el.set_prop("#id", &id)?;
    } else if let Some(id) = php.get("#id").filter(|v| !matches!(v, Value::Null)) {
        let mut oa = arr(&options, "attributes").cloned().unwrap_or_default();
        oa.insert("id", id.clone());
        options.insert("attributes", Value::Array(oa));
    }
    let Some(mut url) = php.get("#url").and_then(url_from_value) else {
        return Ok(el);
    };
    url.options = merge_deep(&[url.options.clone(), options]);
    // LinkGenerator::generate(): hreflang from the URL's language option.
    if let Some(Value::String(lang)) = url.options.get("language").cloned() {
        let mut oa = arr(&url.options, "attributes").cloned().unwrap_or_default();
        if !oa.contains_key("hreflang") {
            oa.insert("hreflang", Value::String(lang));
            url.options.insert("attributes", Value::Array(oa));
        }
    }
    let title = php.get("#title").cloned().unwrap_or(Value::Null);
    // LinkGenerator::generate(): a render array title is rendered (and its
    // metadata bubbles). A pre-render callback cannot render, so the title
    // becomes a child between the opening `#markup` and a closing child.
    let title_element = match &title {
        Value::Array(a) => Some(Element::from_php(a)?),
        _ => None,
    };
    let text = match value_as_markup(&title) {
        Some(m) => m.to_owned(),
        None if title_element.is_some() => String::new(),
        None => escape(&to_string(&title)),
    };
    let external = matches!(
        &url.target,
        rupal_routing::UrlTarget::Unrouted { external: true, .. }
    );
    if !empty(url.options.get("set_active_class")) && !external {
        if let Some(Value::Array(q)) = url.options.get("query").cloned()
            && !q.is_empty()
        {
            let json = crate::preprocess::json_encode_sorted(&q);
            crate::preprocess::set_path(
                &mut url.options,
                &["attributes", "data-drupal-link-query"],
                Value::str(&json),
            );
        }
        let has = arr(&url.options, "attributes")
            .is_some_and(|a| isset(a, "data-drupal-link-system-path"));
        if let rupal_routing::UrlTarget::Route { name, .. } = &url.target
            && !has
        {
            let mut system_path = paths(&url).unwrap_or_default();
            if name == "<front>" {
                system_path = "<front>".to_owned();
            }
            if !system_path.is_empty() {
                crate::preprocess::set_path(
                    &mut url.options,
                    &["attributes", "data-drupal-link-system-path"],
                    Value::str(&system_path),
                );
            }
        }
    }
    let mut attributes = PhpArray::new();
    attributes.insert("href", Value::str(""));
    if let Some(a) = arr(&url.options, "attributes") {
        for (k, v) in a.iter() {
            attributes.insert(k.clone(), v.clone());
        }
    }
    url.options.remove("attributes");
    // LinkGenerator::generate(): strip_tags() of a title attribute with `<`.
    if let Some(t) = attributes.get("title").map(to_string)
        && t.contains('<')
    {
        attributes.insert("title", Value::str(&rupal_token::strip_tags(&t)));
    }
    let (tag, href) = match &url.target {
        rupal_routing::UrlTarget::Route { name, .. } if name == "<nolink>" => ("span", None),
        rupal_routing::UrlTarget::Route { name, .. } if name == "<button>" => ("button", None),
        _ => {
            let g = urls(&url).unwrap_or_default();
            // RouteProcessorCsrf: the token placeholders of the URL
            // (`comment.approve` in the comment links).
            if !g.csrf_placeholders.is_empty() {
                let attached = el.attached.get_or_insert_with(PhpArray::new);
                let mut placeholders = match attached.get("placeholders") {
                    Some(Value::Array(p)) => p.clone(),
                    _ => PhpArray::new(),
                };
                for (placeholder, path) in &g.csrf_placeholders {
                    let mut args = PhpArray::new();
                    args.push(Value::str(path));
                    let mut lb = PhpArray::new();
                    lb.push(Value::str(CSRF_TOKEN_PLACEHOLDER));
                    lb.push(Value::Array(args));
                    let mut ph = PhpArray::new();
                    ph.insert("#lazy_builder", Value::Array(lb));
                    placeholders.insert(placeholder.as_str(), Value::Array(ph));
                }
                attached.insert("placeholders", Value::Array(placeholders));
            }
            if !g.cache_contexts.is_empty() {
                // $generated_link->merge(<element metadata>): the URL's
                // contexts first.
                let existing = el.cache_mut().contexts.take().unwrap_or_default();
                let mut contexts = g.cache_contexts.clone();
                for c in existing {
                    if !contexts.contains(&c) {
                        contexts.push(c);
                    }
                }
                el.cache_mut().contexts = Some(contexts);
            }
            ("a", Some(g.url))
        }
    };
    match href {
        Some(h) => attributes.insert("href", Value::str(&h)),
        None => {
            attributes.remove("href");
            attributes.remove("hreflang");
            if tag == "button" {
                attributes.insert("type", Value::str("button"));
            }
        }
    }
    let converter = Converter::new(Arc::new(|_| None));
    let attr = rupal_twig::Attribute::from_value(&converter.context(&attributes));
    if let Some(title) = title_element {
        el.set_prop(
            "#markup",
            &markup_value(&format!("<{tag}{}>", attr.render_html())),
        )?;
        el.set_child("link_title", title);
        el.set_child("link_close", Element::markup(format!("</{tag}>")));
        return Ok(el);
    }
    let html = format!("<{tag}{}>{text}</{tag}>", attr.render_html());
    el.set_prop("#markup", &markup_value(&html))?;
    Ok(el)
}
