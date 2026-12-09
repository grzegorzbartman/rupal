//! `Renderer` (service `renderer`): `renderRoot()`, `renderInIsolation()`,
//! `render()`, `renderPlaceholder()`.
//!
//! Same steps and order as `Drupal\Core\Render\Renderer::doRender()`; the
//! render context is passed explicitly instead of the per-request
//! `SplObjectStorage` of PHP. Rendering is async because the render cache
//! backends and lazy builders are async.

use crate::element::Access;
use crate::markup::{RenderString, php_empty, php_empty_str, scalar_to_string};
use crate::metadata::{
    BubbleableMetadata, RenderContext, apply_cacheability, cacheability_of, merge_bubbleable,
};
use crate::placeholder::{
    AutoPlaceholderConditions, can_create_placeholder, create_placeholder,
    should_automatically_placeholder,
};
use crate::render_cache::RenderCache;
use crate::theme::{NullTheme, ThemeManager};
use crate::{CallbackRegistry, Element, ElementInfoManager, RenderError};
use futures::future::BoxFuture;
use rupal_cache::{CacheContextsManager, merge_contexts};
use rupal_component::url_helper::AllowedProtocols;
use rupal_component::{html, xss};
use rupal_php_compat::{PhpArray, Value};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock, Weak};

/// `renderer.config` (container parameter).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RendererConfig {
    /// `required_cache_contexts`.
    pub required_cache_contexts: Vec<String>,
    /// `auto_placeholder_conditions`.
    pub auto_placeholder_conditions: AutoPlaceholderConditions,
    /// `debug` (render cache debug comments; not ported).
    pub debug: bool,
}

impl Default for RendererConfig {
    /// The `core.services.yml` defaults.
    fn default() -> Self {
        Self {
            required_cache_contexts: vec![
                "languages:language_interface".into(),
                "theme".into(),
                "user.permissions".into(),
            ],
            auto_placeholder_conditions: AutoPlaceholderConditions::default(),
            debug: false,
        }
    }
}

/// The `system.filter:protocols` default list (`UrlHelper::setAllowedProtocols()`).
pub fn default_filter_protocols() -> AllowedProtocols {
    AllowedProtocols::new([
        "http", "https", "ftp", "news", "nntp", "tel", "telnet", "mailto", "irc", "ssh", "sftp",
        "webcal", "rtsp",
    ])
}

/// The renderer.
#[derive(Debug)]
pub struct Renderer {
    callbacks: Arc<CallbackRegistry>,
    element_info: Arc<ElementInfoManager>,
    theme: Arc<dyn ThemeManager>,
    contexts: Arc<CacheContextsManager>,
    render_cache: Option<Arc<RenderCache>>,
    config: RendererConfig,
    protocols: AllowedProtocols,
    method_cacheable: bool,
    /// Whether printed arrays may render in place.
    in_place: bool,
    is_rendering_root: AtomicBool,
    /// The shared copy of this renderer ([`Renderer::shared`]).
    shared: OnceLock<Arc<Renderer>>,
    /// This renderer when it is a shared copy.
    this: Weak<Renderer>,
}

/// A builder for [`Renderer`].
#[derive(Debug)]
pub struct RendererBuilder {
    callbacks: CallbackRegistry,
    element_info: ElementInfoManager,
    theme: Arc<dyn ThemeManager>,
    contexts: Arc<CacheContextsManager>,
    render_cache: Option<RenderCache>,
    shared_render_cache: Option<Arc<RenderCache>>,
    config: RendererConfig,
    protocols: AllowedProtocols,
    method_cacheable: bool,
    in_place: bool,
}

impl RendererBuilder {
    /// The callbacks.
    pub fn callbacks(mut self, callbacks: CallbackRegistry) -> Self {
        self.callbacks = callbacks;
        self
    }

    /// Changes the callbacks.
    pub fn callbacks_mut(&mut self) -> &mut CallbackRegistry {
        &mut self.callbacks
    }

    /// The element info.
    pub fn element_info(mut self, info: ElementInfoManager) -> Self {
        self.element_info = info;
        self
    }

    /// The theme layer.
    pub fn theme(mut self, theme: Arc<dyn ThemeManager>) -> Self {
        self.theme = theme;
        self
    }

    /// The cache contexts.
    pub fn contexts(mut self, contexts: Arc<CacheContextsManager>) -> Self {
        self.contexts = contexts;
        self
    }

    /// The render cache.
    pub fn render_cache(mut self, cache: RenderCache) -> Self {
        self.render_cache = Some(cache);
        self
    }

    /// A render cache that several renderers of one request share (the
    /// `render_cache` service of PHP is one per request: its placeholder
    /// results and the cache tag checksums). Its HTTP method flag is set by
    /// its creator ([`RenderCache::with_method_cacheable`]).
    pub fn shared_render_cache(mut self, cache: Arc<RenderCache>) -> Self {
        self.shared_render_cache = Some(cache);
        self
    }

    /// `renderer.config`.
    pub fn config(mut self, config: RendererConfig) -> Self {
        self.config = config;
        self
    }

    /// The allowed URL protocols for XSS filtering.
    pub fn protocols(mut self, protocols: AllowedProtocols) -> Self {
        self.protocols = protocols;
        self
    }

    /// `Request::isMethodCacheable()` of the current request.
    pub fn method_cacheable(mut self, cacheable: bool) -> Self {
        self.method_cacheable = cacheable;
        self
    }

    /// Whether the templates of this renderer's theme layer may render the
    /// arrays they print in place (default: on). Off, every printed array that is not markup only takes
    /// the round trip (revision 3): the comparison of the two paths.
    pub fn in_place(mut self, on: bool) -> Self {
        self.in_place = on;
        self
    }

    /// Builds the renderer.
    pub fn build(self) -> Renderer {
        let render_cache = self
            .render_cache
            .map(|c| Arc::new(c.with_method_cacheable(self.method_cacheable)))
            .or(self.shared_render_cache);
        Renderer {
            callbacks: Arc::new(self.callbacks),
            element_info: Arc::new(self.element_info),
            theme: self.theme,
            contexts: self.contexts,
            render_cache,
            config: self.config,
            protocols: self.protocols,
            method_cacheable: self.method_cacheable,
            in_place: self.in_place,
            is_rendering_root: AtomicBool::new(false),
            shared: OnceLock::new(),
            this: Weak::new(),
        }
    }
}

type Fut<'a, T> = BoxFuture<'a, Result<T, RenderError>>;

impl Renderer {
    /// A builder with the core elements and callbacks, no theme, no render
    /// cache, no cache contexts and the default `renderer.config`.
    pub fn builder() -> RendererBuilder {
        RendererBuilder {
            callbacks: CallbackRegistry::with_core(),
            element_info: ElementInfoManager::with_core(),
            theme: Arc::new(NullTheme),
            contexts: Arc::new(CacheContextsManager::new()),
            render_cache: None,
            shared_render_cache: None,
            config: RendererConfig::default(),
            protocols: default_filter_protocols(),
            method_cacheable: true,
            in_place: true,
        }
    }

    /// A copy of this renderer that other threads can hold (the same
    /// callbacks, element info, theme layer, render cache and settings),
    /// made once: a template thread renders printed arrays in place with it.
    /// The copy of a copy is itself.
    pub fn shared(&self) -> Arc<Renderer> {
        if let Some(this) = self.this.upgrade() {
            return this;
        }
        Arc::clone(self.shared.get_or_init(|| {
            Arc::new_cyclic(|this| Renderer {
                callbacks: Arc::clone(&self.callbacks),
                element_info: Arc::clone(&self.element_info),
                theme: Arc::clone(&self.theme),
                contexts: Arc::clone(&self.contexts),
                render_cache: self.render_cache.clone(),
                config: self.config.clone(),
                protocols: self.protocols.clone(),
                method_cacheable: self.method_cacheable,
                in_place: self.in_place,
                is_rendering_root: AtomicBool::new(false),
                shared: OnceLock::new(),
                this: this.clone(),
            })
        }))
    }

    /// Whether printed arrays may render in place
    /// ([`RendererBuilder::in_place`]).
    pub fn in_place(&self) -> bool {
        self.in_place
    }

    /// The theme layer.
    pub fn theme(&self) -> &Arc<dyn ThemeManager> {
        &self.theme
    }

    /// The allowed protocols for XSS filtering.
    pub fn protocols(&self) -> &AllowedProtocols {
        &self.protocols
    }

    /// The element info manager.
    pub fn element_info(&self) -> &ElementInfoManager {
        &self.element_info
    }

    /// The cache contexts manager.
    pub fn contexts(&self) -> &CacheContextsManager {
        &self.contexts
    }

    /// `renderer.config`.
    pub fn config(&self) -> &RendererConfig {
        &self.config
    }

    /// The render cache, if any.
    pub fn render_cache(&self) -> Option<&RenderCache> {
        self.render_cache.as_deref()
    }

    /// `renderRoot(&$elements)`: renders, replaces placeholders, returns
    /// `#markup`. Must not be nested.
    pub async fn render_root(&self, el: &mut Element) -> Result<String, RenderError> {
        if el.is_empty() {
            return Ok(String::new());
        }
        if self.is_rendering_root.swap(true, Ordering::SeqCst) {
            self.is_rendering_root.store(false, Ordering::SeqCst);
            return Err(RenderError::StrayRenderRoot);
        }
        let result = self.render_in_isolation(el).await;
        self.is_rendering_root.store(false, Ordering::SeqCst);
        let output = result?;
        if output.is_empty() {
            return Ok(String::new());
        }
        Ok(el
            .markup
            .as_ref()
            .map(|m| m.as_str().to_owned())
            .unwrap_or_default())
    }

    /// `renderInIsolation(&$elements)`: renders in a new render context and
    /// replaces placeholders. The bubbled metadata stays on the element.
    pub fn render_in_isolation<'a>(&'a self, el: &'a mut Element) -> Fut<'a, String> {
        Box::pin(async move {
            let mut context = RenderContext::new();
            self.do_render_root(el, &mut context).await
        })
    }

    /// `render(&$elements)` inside a render context (no placeholder
    /// replacement).
    pub fn render<'a>(
        &'a self,
        el: &'a mut Element,
        context: &'a mut RenderContext,
    ) -> Fut<'a, String> {
        self.do_render(el, context)
    }

    /// `renderPlaceholder($placeholder, $elements)`.
    pub async fn render_placeholder(
        &self,
        placeholder: &str,
        mut el: Element,
    ) -> Result<Element, RenderError> {
        let Some(value) = el
            .attached
            .as_ref()
            .and_then(|a| a.get("placeholders"))
            .and_then(Value::as_array)
            .and_then(|p| p.get(placeholder))
            .cloned()
        else {
            return Ok(el);
        };
        let mut ph = Element::from_value(&value)?;
        let markup = self.do_render_placeholder(&mut ph).await?;
        self.do_replace_placeholder(placeholder, &markup, &mut el, &ph);
        Ok(el)
    }

    async fn do_render_placeholder(&self, ph: &mut Element) -> Result<String, RenderError> {
        ph.set_prop("#create_placeholder", &Value::Bool(false))?;
        self.render_in_isolation(ph).await
    }

    fn do_replace_placeholder(
        &self,
        placeholder: &str,
        markup: &str,
        el: &mut Element,
        ph: &Element,
    ) {
        let current = el
            .markup
            .as_ref()
            .map(|m| m.as_str().to_owned())
            .unwrap_or_default();
        el.markup = Some(RenderString::markup(current.replace(placeholder, markup)));
        merge_bubbleable(el, ph);
        if let Some(Value::Array(p)) = el.attached.as_mut().and_then(|a| a.get_mut("placeholders"))
        {
            p.remove(placeholder);
        }
    }

    fn do_render_root<'a>(
        &'a self,
        el: &'a mut Element,
        context: &'a mut RenderContext,
    ) -> Fut<'a, String> {
        Box::pin(async move {
            if el.is_empty() {
                return Ok(String::new());
            }
            let required = &self.config.required_cache_contexts;
            let cache = el.cache_mut();
            cache.contexts = Some(match &cache.contexts {
                Some(c) => merge_contexts([c.as_slice(), required.as_slice()]),
                None => required.clone(),
            });
            let output = self.do_render(el, context).await?;
            if output.is_empty() {
                return Ok(output);
            }
            self.replace_placeholders(el).await?;
            Ok(el
                .markup
                .as_ref()
                .map(|m| m.as_str().to_owned())
                .unwrap_or_default())
        })
    }

    /// `replacePlaceholders(&$elements)`: renders each placeholder in
    /// isolation (status messages last) and replaces it.
    async fn replace_placeholders(&self, el: &mut Element) -> Result<bool, RenderError> {
        let placeholders = match el.attached.as_ref().and_then(|a| a.get("placeholders")) {
            Some(Value::Array(p)) if !p.is_empty() => p.clone(),
            _ => return Ok(false),
        };
        let mut messages = Vec::new();
        for (key, value) in placeholders.iter() {
            let placeholder = String::from_utf8_lossy(&key.to_php_string()).into_owned();
            let is_messages = value
                .get("#lazy_builder")
                .and_then(|lb| lb.as_array()?.get(0)?.as_str().map(str::to_owned))
                .is_some_and(|c| c == crate::element_info::STATUS_MESSAGES_RENDER);
            if is_messages {
                messages.push(placeholder);
                continue;
            }
            let mut ph = Element::from_value(value)?;
            let markup = self.do_render_placeholder(&mut ph).await?;
            self.do_replace_placeholder(&placeholder, &markup, el, &ph);
        }
        for placeholder in messages {
            let taken = std::mem::take(el);
            *el = self.render_placeholder(&placeholder, taken).await?;
        }
        Ok(true)
    }

    fn load_element_defaults(&self, el: &mut Element) -> Result<(), RenderError> {
        if let Some(t) = el.type_.clone()
            && el.props.get("#defaults_loaded").is_none_or(php_empty)
        {
            el.add_defaults(&self.element_info.get_info(&t))?;
        }
        Ok(())
    }

    fn xss_filter_admin_if_unsafe(&self, s: &RenderString) -> String {
        match s {
            RenderString::Markup(m) => m.clone(),
            RenderString::Plain(p) => xss::filter_admin(p, &self.protocols),
        }
    }

    fn ensure_markup_is_safe(&self, el: &mut Element) {
        if let Some(text) = &el.plain_text {
            el.markup = Some(RenderString::markup(html::escape(text.as_str())));
        } else if let Some(RenderString::Plain(m)) = &el.markup {
            let filtered = match el.props.get("#allowed_tags").and_then(Value::as_array) {
                Some(tags) => {
                    let tags: Vec<String> = tags
                        .iter()
                        .filter_map(|(_, t)| scalar_to_string(t))
                        .collect();
                    let refs: Vec<&str> = tags.iter().map(String::as_str).collect();
                    xss::filter(m, Some(&refs), &self.protocols)
                }
                None => xss::filter_admin(m, &self.protocols),
            };
            el.markup = Some(RenderString::markup(filtered));
        }
    }

    /// `doRender(&$elements, $context)`.
    fn do_render<'a>(
        &'a self,
        el: &'a mut Element,
        context: &'a mut RenderContext,
    ) -> Fut<'a, String> {
        Box::pin(async move {
            if el.is_empty() {
                return Ok(String::new());
            }
            // An in-place render does no async work: the array renders the normal way.
            if crate::in_place::active()
                && (el.lazy_builder.is_some()
                    || el.create_placeholder == Some(true)
                    || (el.cache_keys().is_some() && self.render_cache.is_some()))
            {
                return Err(RenderError::NotInPlace);
            }
            // Access.
            match el.access.clone() {
                Some(Access::Result(result)) => {
                    let meta = cacheability_of(el).merge(&result.cacheability);
                    apply_cacheability(&meta, el);
                    if !result.is_allowed() {
                        context.push(BubbleableMetadata::default());
                        context.update(el);
                        context.bubble();
                        return Ok(String::new());
                    }
                }
                Some(Access::Bool(false)) => return Ok(String::new()),
                _ => {}
            }
            if el.printed == Some(true) {
                return Ok(String::new());
            }
            context.push(BubbleableMetadata::default());

            if el.cache_keys().is_some() {
                let required = &self.config.required_cache_contexts;
                let cache = el.cache_mut();
                cache.contexts = Some(match &cache.contexts {
                    Some(c) => merge_contexts([c.as_slice(), required.as_slice()]),
                    None => required.clone(),
                });
            }
            if el.cache_keys().is_some()
                && (el.create_placeholder != Some(true) || !self.method_cacheable)
                && let Some(cache) = &self.render_cache
                && let Some(mut cached) = cache
                    .get(el, &self.config.auto_placeholder_conditions)
                    .await?
            {
                if let Some(RenderString::Plain(m)) = &cached.markup {
                    cached.markup = Some(RenderString::markup(m.clone()));
                }
                *el = cached;
                context.update(el);
                context.bubble();
                return Ok(el
                    .markup
                    .as_ref()
                    .map(|m| m.as_str().to_owned())
                    .unwrap_or_default());
            }

            let pre_bubbling = pre_bubbling_subset(el);
            self.load_element_defaults(el)?;

            if el.lazy_builder.is_some() && !el.children.is_empty() {
                let names: Vec<String> = el
                    .children
                    .iter()
                    .map(|(k, _)| String::from_utf8_lossy(&k.to_php_string()).into_owned())
                    .collect();
                return Err(RenderError::LazyBuilderWithChildren(names.join(", ")));
            }

            if can_create_placeholder(el)
                && should_automatically_placeholder(
                    el,
                    &self.config.auto_placeholder_conditions,
                    &self.contexts,
                )?
            {
                el.set_prop("#create_placeholder", &Value::Bool(true))?;
            }
            if el.create_placeholder == Some(true) && self.method_cacheable {
                if el.lazy_builder.is_none() {
                    return Err(RenderError::PlaceholderWithoutLazyBuilder);
                }
                *el = create_placeholder(el);
            }

            if let Some(lb) = el.lazy_builder.clone() {
                let builder = self.callbacks.get_lazy_builder(&lb.callback)?.clone();
                let mut new = builder(lb.args.clone()).await?;
                self.load_element_defaults(&mut new)?;
                // Rupal renders some PHP `#pre_render` elements (the entity
                // view of `EntityViewBuilder::view()`) with a lazy builder.
                // When such an element sits in a form, `FormBuilder` gives it
                // `#attributes` (`data-drupal-selector`) as PHP does to the
                // view array; they go first into the built element's
                // attributes (PHP: the view array keeps them).
                if let Some(outer) = &el.attributes {
                    let mut attributes = outer.clone();
                    if let Some(inner) = &new.attributes {
                        for (k, v) in inner.iter() {
                            attributes.insert(k.clone(), v.clone());
                        }
                    }
                    new.attributes = Some(attributes);
                }
                let meta = cacheability_of(el).merge(&cacheability_of(&new));
                apply_cacheability(&meta, &mut new);
                if let Some(keys) = el.cache_keys() {
                    new.cache_mut().keys = Some(keys.to_vec());
                }
                *el = new;
                el.set_prop("#lazy_builder_built", &Value::Bool(true))?;
            }

            if let Some(callbacks) = el.pre_render.clone() {
                for id in &callbacks {
                    // InlineTemplate::preRenderInlineTemplate() through the
                    // theme layer's async path: what the template prints and
                    // attaches bubbles into this element.
                    if id.as_str() == crate::element_info::INLINE_TEMPLATE_PRE_RENDER {
                        let template = el
                            .props
                            .get("#template")
                            .and_then(scalar_to_string)
                            .unwrap_or_default();
                        let ctx = el
                            .props
                            .get("#context")
                            .and_then(Value::as_array)
                            .cloned()
                            .unwrap_or_default();
                        let markup = self
                            .theme
                            .render_inline_template(&template, &ctx, self, context)
                            .await?;
                        el.markup = Some(RenderString::markup(markup));
                        continue;
                    }
                    let f = self.callbacks.get_pre_render(id)?.clone();
                    let taken = std::mem::take(el);
                    *el = f(taken, self)?;
                }
            }

            if el.markup.is_some() || el.plain_text.is_some() {
                self.ensure_markup_is_safe(el);
            }

            {
                let cache = el.cache_mut();
                cache.tags.get_or_insert_with(Vec::new);
                cache.max_age.get_or_insert_with(Default::default);
            }
            if el.attached.is_none() {
                el.attached = Some(PhpArray::new());
            }

            if el.printed == Some(true) {
                context.update(el);
                context.bubble();
                return Ok(String::new());
            }

            let children = el.child_keys(true);
            let mut out_children = el
                .children_markup
                .as_ref()
                .map(|c| c.as_str().to_owned())
                .unwrap_or_default();
            if el.children_markup.is_none() {
                el.children_markup = Some(RenderString::plain(""));
            }

            for key in ["#description", "#field_prefix", "#field_suffix"] {
                if let Some(v) = el.props.get(key).cloned()
                    && !php_empty(&v)
                    && matches!(
                        v,
                        Value::Bool(_) | Value::Int(_) | Value::Float(_) | Value::String(_)
                    )
                {
                    let s = scalar_to_string(&v).unwrap_or_default();
                    let filtered = xss::filter_admin(&s, &self.protocols);
                    el.props.insert(key, crate::markup::markup_value(&filtered));
                }
            }

            let render_children = el
                .props
                .get("#render_children")
                .is_some_and(|v| !matches!(v, Value::Null));
            let mut theme_is_implemented = el.theme.is_some();
            // ThemeManager::render() with an array of candidate hooks: the
            // first one in the registry, else the last.
            let hook = match &el.theme_candidates {
                Some(list) => list
                    .iter()
                    .find(|h| self.theme.has_hook(h))
                    .or(list.last())
                    .cloned(),
                None => el.theme.clone(),
            };
            if let Some(hook) = hook
                && !render_children
            {
                let snapshot = el.clone();
                match self.theme.render(&hook, &snapshot, self, context).await? {
                    Some(markup) => out_children = markup,
                    None => theme_is_implemented = false,
                }
            }

            if (!theme_is_implemented || render_children) && php_empty_str(&out_children) {
                for key in &children {
                    if let Some(child) = el.child_mut(key.clone()) {
                        let rendered = self.do_render(child, context).await?;
                        out_children.push_str(&rendered);
                    }
                }
            }
            if !theme_is_implemented && let Some(markup) = &el.markup {
                out_children = format!("{}{out_children}", markup.as_str());
            }
            el.children_markup = Some(RenderString::markup(out_children.clone()));

            if let Some(wrappers) = el.theme_wrappers.clone()
                && !render_children
            {
                for wrapper in wrappers {
                    let mut wrapper_el = el.clone();
                    if let Some(overrides) = &wrapper.overrides {
                        for (k, v) in overrides.iter() {
                            let name = String::from_utf8_lossy(&k.to_php_string()).into_owned();
                            wrapper_el.set_prop(&name, v)?;
                        }
                    }
                    out_children = self
                        .theme
                        .render(&wrapper.hook, &wrapper_el, self, context)
                        .await?
                        .unwrap_or_default();
                    el.children_markup = Some(RenderString::markup(out_children.clone()));
                }
            }

            if let Some(callbacks) = el.post_render.clone() {
                for id in &callbacks {
                    let f = self.callbacks.get_post_render(id)?.clone();
                    out_children = f(out_children, el)?;
                    el.children_markup = Some(RenderString::plain(out_children.clone()));
                }
            }

            let markup = if render_children {
                out_children
            } else {
                let prefix = el
                    .prefix
                    .as_ref()
                    .map(|p| self.xss_filter_admin_if_unsafe(p))
                    .unwrap_or_default();
                let suffix = el
                    .suffix
                    .as_ref()
                    .map(|s| self.xss_filter_admin_if_unsafe(s))
                    .unwrap_or_default();
                format!("{prefix}{out_children}{suffix}")
            };
            el.markup = Some(RenderString::markup(markup));

            context.update(el);

            if let (Some(pre_keys), Some(keys)) = (
                pre_bubbling.cache_keys().map(<[String]>::to_vec),
                el.cache_keys().map(<[String]>::to_vec),
            ) {
                if pre_keys != keys {
                    return Err(RenderError::CacheKeysChanged);
                }
                if let Some(cache) = &self.render_cache {
                    cache
                        .set(el, &pre_bubbling, &self.config.auto_placeholder_conditions)
                        .await?;
                }
                context.pop();
                context.push(BubbleableMetadata::default());
                context.update(el);
            }
            context.bubble();
            el.set_prop("#printed", &Value::Bool(true))?;
            Ok(el
                .markup
                .as_ref()
                .map(|m| m.as_str().to_owned())
                .unwrap_or_default())
        })
    }
}

/// `Renderer::render()` of a render array that has nothing but a `#markup`
/// or a `#plain_text` scalar (`['#markup' => $s]`, the most printed array of
/// a page: views fields, cells, labels). `None` for every other array.
///
/// Such an element has no `#cache` and no `#attached`: its render merges
/// empty metadata into the parent frame, which changes nothing
/// (`BubbleableMetadata::merge()` with an empty side returns the other
/// side), so the result is only the markup, with the filter of
/// `ensureMarkupIsSafe()`. The template bridge of rupal-theme uses it to skip
/// the round trip to the async renderer.
pub fn render_markup_only(array: &PhpArray, protocols: &AllowedProtocols) -> Option<String> {
    if array.len() != 1 {
        return None;
    }
    let (key, value) = array.iter().next()?;
    let rupal_php_compat::ArrayKey::Str(name) = key else {
        return None;
    };
    if matches!(value, Value::Null | Value::Array(_)) {
        return None;
    }
    let s = RenderString::from_value(value)?;
    match name.as_slice() {
        b"#plain_text" => Some(html::escape(s.as_str())),
        b"#markup" => Some(match s {
            RenderString::Markup(m) => m,
            RenderString::Plain(p) => xss::filter_admin(&p, protocols),
        }),
        _ => None,
    }
}

/// `array_intersect_key($elements, ['#cache', '#lazy_builder',
/// '#lazy_builder_preview', '#placeholder_strategy_denylist',
/// '#create_placeholder'])`, in the element's order.
fn pre_bubbling_subset(el: &Element) -> Element {
    let mut out = Element::new();
    for name in el.property_names() {
        if matches!(
            name.as_str(),
            "#cache"
                | "#lazy_builder"
                | "#lazy_builder_preview"
                | "#placeholder_strategy_denylist"
                | "#create_placeholder"
        ) && let Some(v) = el.get_prop(&name)
        {
            // Values came from this element: they are valid.
            let _ = out.set_prop(&name, &v);
        }
    }
    out
}
