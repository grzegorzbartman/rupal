//! `HtmlRenderer` (the main content renderer for HTML) and
//! `HtmlResponseAttachmentsProcessor`.

use std::sync::Arc;

use rupal_cache::{CacheContextsManager, FixedCacheContext};
use rupal_php_compat::{ArrayKey, PhpArray, Value};
use rupal_render::metadata::merge_attachments;
use rupal_render::{
    CallbackRegistry, Element, ElementInfoManager, RenderError, Renderer, ThemeWrapper,
};
use rupal_routing::UrlGenerator;
use rupal_theme::{PreprocessRegistry, TwigThemeManager};

use crate::context::PageContext;
use crate::controller::{ControllerRequest, MainContent};
use crate::error::{NOT_IMPLEMENTED_MARK, PageError};
use crate::hooks::{
    PageAttachments, PageAttachmentsAlter, PageAttachmentsArgs, SelectPageDisplayVariant,
    VariantSelection,
};
use crate::site::PageSite;
use crate::variant::{DisplayVariant, LAZY_CONTENT_BUILDER, LazyContent, VariantBuildContext};

/// `StatusMessages::renderMessages()`: `status_messages` with the messages
/// of one type, or all; nothing without messages.
fn render_messages(
    messages: &[(String, Vec<Value>)],
    display: Option<&Value>,
) -> Result<Element, RenderError> {
    let display = display
        .filter(|d| !matches!(d, Value::Null))
        .map(crate::context::php_text);
    let mut list = PhpArray::new();
    for (kind, items) in messages {
        if display.as_ref().is_some_and(|d| d != kind) {
            continue;
        }
        let mut l = PhpArray::new();
        for m in items {
            l.push(m.clone());
        }
        list.insert(kind.as_str(), Value::Array(l));
    }
    if list.is_empty() {
        return Ok(Element::new());
    }
    let mut headings = PhpArray::new();
    headings.insert(
        "status",
        rupal_render::markup::markup_value("Status message"),
    );
    headings.insert("error", rupal_render::markup::markup_value("Error message"));
    headings.insert(
        "warning",
        rupal_render::markup::markup_value("Warning message"),
    );
    let mut a = PhpArray::new();
    a.insert("#theme", Value::str("status_messages"));
    a.insert("#message_list", Value::Array(list));
    a.insert("#status_headings", Value::Array(headings));
    Element::from_php(&a)
}

/// An HTML response.
#[derive(Debug, Clone)]
pub struct PageResponse {
    /// The status code.
    pub status: u16,
    /// Headers (name, value) in order.
    pub headers: Vec<(String, String)>,
    /// The body.
    pub body: String,
    /// The bubbled cache contexts of the page.
    pub cache_contexts: Vec<String>,
    /// The bubbled cache tags of the page.
    pub cache_tags: Vec<String>,
    /// The bubbled max-age of the page.
    pub max_age: rupal_cache::MaxAge,
    /// A `BigPipeResponse`: the body is streamed
    /// from this instead of `body`.
    pub big_pipe: Option<crate::big_pipe::BigPipeResponse>,
}

/// The future of a [`PagePreload`] step.
pub type PreloadFuture<'a> = futures::future::BoxFuture<'a, Result<Option<Value>, PageError>>;

/// An asynchronous step of [`PageSite::prepare_page`] before the main
/// content renders: preprocess callbacks are synchronous and cannot query
/// the database, so a module computes the value first and the callback
/// reads it from [`crate::PageRequest::preloaded`] (umami's
/// `preprocessNodeRecipeFull()` builds the `related_recipes` view and
/// shows nothing for an empty result). `run` returns `None` when the page
/// does not need the value.
#[derive(Debug)]
pub struct PagePreload {
    /// The key in [`crate::PageRequest::preloaded`].
    pub name: &'static str,
    /// Computes the value.
    pub run: for<'a> fn(&'a PageContext, &'a Arc<ControllerRequest>) -> PreloadFuture<'a>,
}

inventory::collect!(PagePreload);

/// Moves the messages that [`PagePreload`] steps added to the session
/// (update's `hook_page_top()` status messages) into `ctx.messages`, after
/// [`PageSite::prepare_page`] and before [`PageSite::finish_page`]: PHP adds
/// them while the page renders, before the messages placeholder, so they
/// show on this page. The messages of the controller were taken before.
pub fn take_preload_messages(ctx: &mut PageContext, session: &rupal_session::Session) {
    // The batch page shows no messages (`BatchController::batchPage()`
    // returns a `#type page`): they stay for the page after the batch.
    if ctx.request.route == "system.batch_page.html" {
        return;
    }
    let added = rupal_session::messenger::Messenger::new(session).delete_all();
    for (kind, list) in added {
        let values = list.into_iter().map(|m| match m {
            rupal_session::messenger::Message::Markup(s) => rupal_render::markup::markup_value(&s),
            rupal_session::messenger::Message::Plain(s) => Value::str(&s),
        });
        match ctx.messages.iter_mut().find(|(k, _)| *k == kind) {
            Some((_, existing)) => existing.extend(values),
            None => ctx.messages.push((kind, values.collect())),
        }
    }
}

/// A page from [`PageSite::prepare_page`]: the HTML with placeholders, its
/// attachments and cacheability, the upcast route parameters, and the
/// block builds that placeholders render later.
#[derive(Debug, Clone)]
pub struct PreparedPage {
    /// The HTML with placeholders.
    pub markup: String,
    /// `#attached` (placeholders, libraries, `drupalSettings`, ...).
    pub attached: PhpArray,
    /// Bubbled cache contexts (with the required contexts).
    pub contexts: Vec<String>,
    /// Bubbled cache tags.
    pub tags: Vec<String>,
    /// Bubbled max-age.
    pub max_age: rupal_cache::MaxAge,
    /// The upcast route parameters of the controller.
    pub parameters: Vec<(String, Value)>,
    /// Lazy block builds that were not rendered yet (placeholders).
    pub lazy: Vec<(String, Result<Element, String>)>,
    /// The page title (`PageRequest::title` of the placeholders rendered
    /// by [`PageSite::finish_page`]: umami's breadcrumb prints it).
    pub title: Value,
}

fn php_text_of(v: &Value) -> Option<String> {
    String::from_utf8(rupal_php_compat::serialize(v)).ok()
}

/// The PHP classes of the objects in a value (render arrays of a prepared
/// page hold `Markup` and entity host objects).
fn collect_classes(v: &Value, out: &mut Vec<String>) {
    match v {
        Value::Array(a) => a.iter().for_each(|(_, x)| collect_classes(x, out)),
        Value::Object(o) => {
            let c = o.class.as_str().to_owned();
            if !out.contains(&c) {
                out.push(c);
            }
            o.props.iter().for_each(|(_, x)| collect_classes(x, out));
        }
        _ => {}
    }
}

/// Unserializes a value of a prepared page. The row lists the classes it
/// holds (`classes`): Rupal wrote it, and the allowlist is that list.
fn php_value_of(v: &serde_json::Value, classes: &[String]) -> Option<Value> {
    let opts = rupal_php_compat::UnserializeOptions {
        allowlist: rupal_php_compat::ClassAllowlist::new(classes.iter().cloned()),
        ..Default::default()
    };
    rupal_php_compat::unserialize_with(v.as_str()?.as_bytes(), &opts).ok()
}

impl PreparedPage {
    /// A lazy block build failed (a not-implemented part or a render
    /// error). Such a page must not be stored in the dynamic page cache:
    /// every hit would replay the failure after the code was fixed or the
    /// failing condition was gone.
    ///
    /// Only builds whose placeholder the page uses count: a block of a
    /// region that the page template does not print (default_admin's
    /// `page.breadcrumb` on pages with the navigation top bar) is never
    /// rendered, in PHP neither.
    pub fn has_failed_builds(&self) -> bool {
        let used = String::from_utf8_lossy(&rupal_php_compat::serialize(&Value::Array(
            self.attached.clone(),
        )))
        .into_owned();
        self.lazy
            .iter()
            .any(|(key, build)| build.is_err() && used.contains(&format!("\"{key}\"")))
    }

    /// The page as JSON for a cache row (Rupal
    /// format). PHP values are PHP `serialize()` strings inside the JSON.
    /// `None` when a value is not UTF-8 (the page is then not cached).
    pub fn to_json(&self) -> Option<serde_json::Value> {
        let mut params = PhpArray::new();
        for (k, v) in &self.parameters {
            params.insert(k.as_str(), v.clone());
        }
        let mut classes = Vec::new();
        let attached = Value::Array(self.attached.clone());
        collect_classes(&attached, &mut classes);
        let params = Value::Array(params);
        collect_classes(&params, &mut classes);
        collect_classes(&self.title, &mut classes);
        let mut lazy = Vec::new();
        for (key, build) in &self.lazy {
            lazy.push(match build {
                Ok(el) => {
                    let v = Value::Array(el.to_php());
                    collect_classes(&v, &mut classes);
                    serde_json::json!([key, php_text_of(&v)?])
                }
                Err(reason) => serde_json::json!([key, null, reason]),
            });
        }
        Some(serde_json::json!({
            "classes": classes,
            "markup": self.markup,
            "attached": php_text_of(&attached)?,
            "contexts": self.contexts,
            "tags": self.tags,
            "max_age": self.max_age.to_php(),
            "parameters": php_text_of(&params)?,
            "lazy": lazy,
            "title": php_text_of(&self.title)?,
        }))
    }

    /// Reads [`PreparedPage::to_json`] output; `None` for other data.
    pub fn from_json(v: &serde_json::Value) -> Option<Self> {
        let strings = |k: &str| -> Option<Vec<String>> {
            v.get(k)?
                .as_array()?
                .iter()
                .map(|x| x.as_str().map(str::to_owned))
                .collect()
        };
        let classes = strings("classes")?;
        let Value::Array(attached) = php_value_of(v.get("attached")?, &classes)? else {
            return None;
        };
        let Value::Array(params) = php_value_of(v.get("parameters")?, &classes)? else {
            return None;
        };
        let mut lazy = Vec::new();
        for item in v.get("lazy")?.as_array()? {
            let key = item.get(0)?.as_str()?.to_owned();
            let build = match item.get(1)? {
                serde_json::Value::Null => Err(item.get(2)?.as_str()?.to_owned()),
                data => {
                    let Value::Array(a) = php_value_of(data, &classes)? else {
                        return None;
                    };
                    Ok(Element::from_php(&a).ok()?)
                }
            };
            lazy.push((key, build));
        }
        Some(Self {
            markup: v.get("markup")?.as_str()?.to_owned(),
            attached,
            contexts: strings("contexts")?,
            tags: strings("tags")?,
            max_age: rupal_cache::MaxAge::from_php(v.get("max_age")?.as_i64()?)?,
            parameters: params
                .iter()
                .map(|(k, v)| {
                    (
                        String::from_utf8_lossy(&k.to_php_string()).into_owned(),
                        v.clone(),
                    )
                })
                .collect(),
            lazy,
            // Rows written before the title was stored: no title.
            title: v
                .get("title")
                .and_then(|t| php_value_of(t, &classes))
                .unwrap_or(Value::Null),
        })
    }
}

/// The cache contexts that page assembly knows (values are not used: Rupal
/// has no render cache in the page pipeline yet).
const CACHE_CONTEXTS: [&str; 24] = [
    "cookies",
    "headers",
    "languages",
    "route",
    "route.name",
    // The entity views of a layout_builder site (`getBuildDefaults()`): the
    // media library widget looks its items up in the render cache.
    "route.name.is_layout_builder_ui",
    "route.menu_active_trails",
    "session",
    "session.exists",
    "theme",
    "timezone",
    "url",
    "url.path",
    "url.path.is_front",
    "url.path.parent",
    "url.query_args",
    "url.query_args.pagers",
    "url.site",
    "user",
    "user.node_grants",
    "user.permissions",
    "user.roles",
    "url.host",
    // WorkspaceCacheContext.
    "workspace",
];

/// `default_admin` `ThemeHooks::messagePlaceholder()`.
const DEFAULT_ADMIN_MESSAGE_PLACEHOLDER: &str =
    "Drupal\\default_admin\\Hook\\ThemeHooks::messagePlaceholder";

impl PageSite {
    /// Renders a full HTML page for the main content: `HtmlRenderer::
    /// renderResponse()` and the HTML response attachments processing.
    ///
    /// `title` is the title from the route (`_title`), used when the main
    /// content has no `#title`.
    ///
    /// # Errors
    ///
    /// [`PageError::NotImplemented`] for unported parts; render and plugin
    /// errors.
    pub async fn render_page(
        &self,
        snapshot: &rupal_kernel::RegistrySnapshot,
        ctx: PageContext,
        main: MainContent,
        title: Option<String>,
    ) -> Result<PageResponse, PageError> {
        self.render_page_for(snapshot, ctx, main, title, None).await
    }

    /// [`PageSite::render_page`] for a request with services: modules add
    /// request-bound lazy builders ([`crate::hooks::RequestCallbacks`]).
    ///
    /// # Errors
    ///
    /// As [`PageSite::render_page`].
    pub async fn render_page_for(
        &self,
        snapshot: &rupal_kernel::RegistrySnapshot,
        ctx: PageContext,
        main: MainContent,
        title: Option<String>,
        request: Option<Arc<ControllerRequest>>,
    ) -> Result<PageResponse, PageError> {
        let prepared = self
            .prepare_page(snapshot, ctx.clone(), main, title, request.clone())
            .await?;
        let mut ctx = ctx;
        if let Some(req) = &request {
            take_preload_messages(&mut ctx, &req.services.session);
        }
        self.finish_page(snapshot, ctx, prepared, request).await
    }

    /// The first half of [`PageSite::render_page`]: `HtmlRenderer::
    /// renderResponse()` without the placeholder replacement and the
    /// attachments processing (`HtmlResponseSubscriber`). This is what the
    /// dynamic page cache stores.
    ///
    /// # Errors
    ///
    /// [`PageError::NotImplemented`] for unported parts; render and plugin
    /// errors.
    pub async fn prepare_page(
        &self,
        snapshot: &rupal_kernel::RegistrySnapshot,
        ctx: PageContext,
        main: MainContent,
        title: Option<String>,
        request: Option<Arc<ControllerRequest>>,
    ) -> Result<PreparedPage, PageError> {
        let mut ctx = ctx;
        ctx.request
            .parameters
            .extend(main.parameters.iter().cloned());
        let title = main
            .title
            .clone()
            .or_else(|| title.map(|t| rupal_render::markup::markup_value(&t)))
            .unwrap_or(Value::Null);
        ctx.request.title = Some(title.clone());
        if let Some(req) = &request {
            let mut preloaded = Vec::new();
            for step in inventory::iter::<PagePreload> {
                if let Some(v) = (step.run)(&ctx, req).await? {
                    preloaded.push((step.name.to_owned(), v));
                }
            }
            ctx.request.preloaded = preloaded;
        }
        let ctx = Arc::new(ctx);

        // Page display variant: block_page when the block module is enabled.
        let mut selection = VariantSelection {
            plugin_id: "simple_page".into(),
            ctx: &ctx,
        };
        snapshot
            .hooks()
            .invoke_all::<SelectPageDisplayVariant>(&mut selection);
        let variant = snapshot
            .plugins::<DisplayVariant>()
            .create_instance(&selection.plugin_id, ())?;
        let lazy = LazyContent::default();
        let renderer = self.renderer(snapshot, &ctx, &lazy, request.as_ref());

        // HtmlRenderer::prepare(): the main content is rendered first
        // (`render($main_content, FALSE)`: placeholders stay) and replaced by
        // its cacheable render array (`#markup`, `#attached`, `#cache`), so
        // blocks see markup (a form's `#wrapper_attributes` stay on the form)
        // and the main content takes the first HTML IDs.
        let mut main_element = main.element;
        // A controller that returns `#type page` is the page itself
        // (`BlockController::demo()`):
        // no display variant; its `#attached` `page_top` goes to the top of
        // the HTML (`HtmlRenderer::renderResponse()`).
        let mut attached_page_top: Vec<(String, Element)> = Vec::new();
        let mut page = if main_element.type_.as_deref() == Some("page") {
            if let Some(attached) = main_element.attached.as_mut()
                && let Some(Value::Array(top)) = attached.remove("page_top")
            {
                for (k, v) in top.iter() {
                    if let Value::Array(a) = v {
                        attached_page_top.push((
                            String::from_utf8_lossy(&k.to_php_string()).into_owned(),
                            Element::from_php(a)?,
                        ));
                    }
                }
            }
            main_element
        } else {
            if !main_element.is_empty() {
                let mut context = rupal_render::RenderContext::new();
                renderer
                    .render(&mut main_element, &mut context)
                    .await
                    .map_err(render_error)?;
                let mut cacheable = Element::new();
                cacheable.markup = main_element.markup.take();
                cacheable.attached = main_element.attached.take();
                cacheable.cache = main_element.cache.take().map(|mut c| {
                    c.keys = None;
                    c
                });
                main_element = cacheable;
            }
            let mut vctx = VariantBuildContext {
                page: &ctx,
                main_content: Some(main_element),
                title: title.clone(),
                snapshot,
                lazy: lazy.clone(),
            };
            variant.build(&mut vctx)?
        };
        // The block builds that need the request (views blocks): before the page renders their placeholders.
        lazy.resolve(&ctx, request.as_ref()).await;
        page.type_ = Some("page".into());

        // Non-empty regions get the `region` theme wrapper.
        for region in &self.theme.regions {
            if let Some(r) = page.child_mut(region.as_str())
                && !r.is_empty()
            {
                r.theme_wrappers
                    .get_or_insert_with(Vec::new)
                    .push(ThemeWrapper {
                        hook: "region".into(),
                        overrides: None,
                    });
                r.set_prop("#region", &Value::str(region))?;
            }
        }

        // hook_page_attachments(), hook_page_attachments_alter(), the theme's alter.
        let mut args = PageAttachmentsArgs {
            attached: PhpArray::new(),
            cache_contexts: Vec::new(),
            cache_tags: Vec::new(),
            ctx: &ctx,
        };
        snapshot.hooks().invoke_all::<PageAttachments>(&mut args);
        snapshot
            .hooks()
            .invoke_all::<PageAttachmentsAlter>(&mut args);
        crate::themes::page_attachments_alter(&ctx, &mut args);
        let attached =
            merge_attachments(&page.attached.clone().unwrap_or_default(), &args.attached);
        page.attached = Some(attached);
        {
            let c = page.cache_mut();
            let contexts = c.contexts.get_or_insert_with(Vec::new);
            for x in &args.cache_contexts {
                if !contexts.contains(x) {
                    contexts.push(x.clone());
                }
            }
            let tags = c.tags.get_or_insert_with(Vec::new);
            for x in &args.cache_tags {
                if !tags.contains(x) {
                    tags.push(x.clone());
                }
            }
        }
        page.set_prop("#title", &title)?;

        let mut html = Element::new();
        html.type_ = Some("html".into());
        html.set_child("page", page);
        // HtmlRenderer::buildPageTopAndBottom(): hook_page_top().
        let mut top = crate::hooks::PageTopArgs {
            page_top: attached_page_top,
            ctx: &ctx,
            error: None,
        };
        snapshot
            .hooks()
            .invoke_all::<crate::hooks::PageTop>(&mut top);
        if let Some(e) = top.error {
            return Err(e);
        }
        if !top.page_top.is_empty() {
            let mut page_top = Element::new();
            for (key, el) in top.page_top {
                page_top.set_child(key.as_str(), el);
            }
            html.set_child("page_top", page_top);
        }

        // Renderer::renderRoot() without replacePlaceholders(): the
        // required cache contexts, then the render in a new context.
        {
            let required = renderer.config().required_cache_contexts.clone();
            let cache = html.cache_mut();
            cache.contexts = Some(match &cache.contexts {
                Some(c) => rupal_cache::merge_contexts([c.as_slice(), required.as_slice()]),
                None => required,
            });
        }
        let mut context = rupal_render::RenderContext::new();
        let markup = renderer
            .render(&mut html, &mut context)
            .await
            .map_err(render_error)?;
        let cache = html.cache.clone().unwrap_or_default();
        Ok(PreparedPage {
            markup,
            attached: html.attached.clone().unwrap_or_default(),
            contexts: cache.contexts.unwrap_or_default(),
            tags: cache.tags.unwrap_or_default(),
            max_age: cache.max_age.unwrap_or_default(),
            parameters: main.parameters,
            lazy: lazy.drain(),
            title: ctx.request.title.clone().unwrap_or(Value::Null),
        })
    }

    /// `Renderer::renderRoot()` of a render array that is not a page (the
    /// views feed: `Feed::buildResponse()`), with the page's renderer
    /// (preprocess callbacks, request lazy builders, render cache). With
    /// `html_response_attachment_placeholders` attached it is an
    /// `HtmlResponse` (the oEmbed iframe): `HtmlResponseAttachmentsProcessor`
    /// replaces them (CSS and JS of the attached libraries). Returns the body
    /// and the bubbled cacheability (`CacheableMetadata::createFromRenderArray()`
    /// of the response).
    ///
    /// # Errors
    ///
    /// [`PageError::NotImplemented`] for unported parts; render errors.
    pub async fn render_root(
        &self,
        snapshot: &rupal_kernel::RegistrySnapshot,
        ctx: PageContext,
        element: Element,
        request: Option<Arc<ControllerRequest>>,
    ) -> Result<(String, rupal_cache::CacheableMetadata), PageError> {
        let ctx = Arc::new(ctx);
        let lazy = LazyContent::default();
        let renderer = self.renderer(snapshot, &ctx, &lazy, request.as_ref());
        let mut element = element;
        let html = renderer
            .render_root(&mut element)
            .await
            .map_err(render_error)?;
        let cache = element.cache.clone().unwrap_or_default();
        let cacheability = rupal_cache::CacheableMetadata {
            tags: cache.tags.unwrap_or_default(),
            contexts: cache.contexts.unwrap_or_default(),
            max_age: cache.max_age.unwrap_or_default(),
        };
        let body = match element.attached {
            Some(attached) if attached.contains_key("html_response_attachment_placeholders") => {
                self.process_attachments(&ctx, &renderer, html, attached)
                    .await?
                    .body
            }
            _ => html,
        };
        Ok((body, cacheability))
    }

    /// [`PageSite::render_root`] that also returns the bubbled attachments
    /// (the main content renderers of AJAX requests).
    ///
    /// # Errors
    ///
    /// [`PageError::NotImplemented`] for unported parts; render errors.
    pub async fn render_root_attached(
        &self,
        snapshot: &rupal_kernel::RegistrySnapshot,
        ctx: PageContext,
        element: Element,
        request: Option<Arc<ControllerRequest>>,
    ) -> Result<(String, PhpArray), PageError> {
        let ctx = Arc::new(ctx);
        let lazy = LazyContent::default();
        let renderer = self.renderer(snapshot, &ctx, &lazy, request.as_ref());
        let mut element = element;
        let html = renderer
            .render_root(&mut element)
            .await
            .map_err(render_error)?;
        Ok((html, element.attached.unwrap_or_default()))
    }

    /// The second half of [`PageSite::render_page`] (`HtmlResponseSubscriber`:
    /// placeholders, then `HtmlResponseAttachmentsProcessor`) for a page from
    /// [`PageSite::prepare_page`] or from the dynamic page cache.
    ///
    /// # Errors
    ///
    /// [`PageError::NotImplemented`] for unported parts; render errors.
    pub async fn finish_page(
        &self,
        snapshot: &rupal_kernel::RegistrySnapshot,
        ctx: PageContext,
        prepared: PreparedPage,
        request: Option<Arc<ControllerRequest>>,
    ) -> Result<PageResponse, PageError> {
        let mut ctx = ctx;
        ctx.request
            .parameters
            .extend(prepared.parameters.iter().cloned());
        ctx.request.title = Some(prepared.title.clone());
        let ctx = Arc::new(ctx);
        let lazy = LazyContent::default();
        for (key, build) in prepared.lazy {
            lazy.put(&key, build);
        }
        let renderer = self.renderer(snapshot, &ctx, &lazy, request.as_ref());
        let mut html = Element::new();
        html.markup = Some(rupal_render::RenderString::markup(prepared.markup));
        html.attached = Some(prepared.attached);
        {
            let cache = html.cache_mut();
            cache.contexts = Some(prepared.contexts);
            cache.tags = Some(prepared.tags);
            cache.max_age = Some(prepared.max_age);
        }
        // HtmlResponsePlaceholderStrategySubscriber: the placeholder strategy
        // chain: CachedStrategy (render cache hits),
        // BigPipe for requests with a session, single
        // flush.
        let big_pipe_request = ctx.request.big_pipe;
        if let Some(Value::Array(p)) = html
            .attached
            .as_mut()
            .and_then(|a| a.get_mut("placeholders"))
        {
            let cached = match &ctx.render_cache {
                Some(cache) => crate::big_pipe::cached_strategy(cache, p)
                    .await
                    .map_err(render_error)?,
                None => Vec::new(),
            };
            crate::big_pipe::process_placeholders(p, &cached, big_pipe_request);
        }
        // Renderer::replacePlaceholders(): status messages last.
        let placeholders = match html.attached.as_ref().and_then(|a| a.get("placeholders")) {
            Some(Value::Array(p)) => p.clone(),
            _ => PhpArray::new(),
        };
        let mut messages = Vec::new();
        let mut order = Vec::new();
        for (key, value) in placeholders.iter() {
            let placeholder = String::from_utf8_lossy(&key.to_php_string()).into_owned();
            let is_messages = value
                .get("#lazy_builder")
                .and_then(|lb| lb.as_array()?.get(0)?.as_str().map(str::to_owned))
                .is_some_and(|c| c == rupal_render::element_info::STATUS_MESSAGES_RENDER);
            if is_messages {
                messages.push(placeholder);
            } else {
                order.push(placeholder);
            }
        }
        for placeholder in order.into_iter().chain(messages) {
            let taken = std::mem::take(&mut html);
            html = renderer
                .render_placeholder(&placeholder, taken)
                .await
                .map_err(render_error)?;
        }
        // BigPipeResponseAttachmentsProcessor: the BigPipe placeholders are
        // not attachments of the HTML response. No-JS placeholders are
        // rendered into the page here (`BigPipe::sendNoJsPlaceholders()`;
        // their assets join the page's).
        let mut attached = html.attached.take().unwrap_or_default();
        let js_placeholders = match attached.remove("big_pipe_placeholders") {
            Some(Value::Array(p)) => p,
            _ => PhpArray::new(),
        };
        let nojs_placeholders = match attached.remove("big_pipe_nojs_placeholders") {
            Some(Value::Array(p)) => p,
            _ => PhpArray::new(),
        };
        html.attached = Some(attached);
        for (key, value) in nojs_placeholders.iter() {
            let placeholder = String::from_utf8_lossy(&key.to_php_string()).into_owned();
            let attached = html.attached.get_or_insert_with(PhpArray::new);
            if !attached.contains_key("placeholders") {
                attached.insert("placeholders", Value::Array(PhpArray::new()));
            }
            if let Some(Value::Array(p)) = attached.get_mut("placeholders") {
                p.insert(placeholder.as_str(), value.clone());
            }
            let taken = std::mem::take(&mut html);
            html = renderer
                .render_placeholder(&placeholder, taken)
                .await
                .map_err(render_error)?;
        }
        let mut markup = html
            .markup
            .as_ref()
            .map(|m| m.as_str().to_owned())
            .unwrap_or_default();
        // HtmlResponseBigPipeSubscriber::onRespondEarly(): the scripts_bottom
        // placeholder between two markers, kept only with no-JS placeholders.
        if !nojs_placeholders.is_empty() {
            markup = wrap_scripts_bottom(&markup);
        }
        let page_attached = html.attached.clone().unwrap_or_default();
        let mut response = self
            .process_attachments(&ctx, &renderer, markup, page_attached.clone())
            .await?;
        if !js_placeholders.is_empty() || !nojs_placeholders.is_empty() {
            let order = rupal_render::bigpipe::placeholder_order(&response.body);
            let placeholders = order
                .into_iter()
                .filter_map(|id| {
                    js_placeholders
                        .get(id.as_str())
                        .and_then(Value::as_array)
                        .map(|a| (id, a.clone()))
                })
                .collect();
            // AttachedAssets::setLibraries(): array_unique() (one library
            // attached by several elements, like the comments of a page).
            let mut loaded: Vec<String> = Vec::new();
            if let Some(Value::Array(l)) = page_attached.get("library") {
                for (_, v) in l.iter() {
                    let name = crate::context::php_text(v);
                    if !loaded.contains(&name) {
                        loaded.push(name);
                    }
                }
            }
            let (mut pre_body, post_body) = rupal_render::bigpipe::split_body(&response.body);
            // BigPipe::sendPreBody() with no-JS placeholders: the page without
            // its scripts_bottom markup, then the scripts_bottom markup.
            let mut parts = pre_body.splitn(3, SCRIPTS_BOTTOM_MARKER);
            if let (Some(before), Some(scripts), Some(after)) =
                (parts.next(), parts.next(), parts.next())
            {
                pre_body = format!("{before}{after}{scripts}");
                response.body = response.body.replace(SCRIPTS_BOTTOM_MARKER, "");
            }
            response.big_pipe = Some(crate::big_pipe::BigPipeResponse {
                pre_body,
                post_body: format!("</body>{post_body}"),
                stream: crate::big_pipe::BigPipeStream {
                    renderer: Arc::new(renderer),
                    ctx: Arc::clone(&ctx),
                    #[cfg(feature = "drupal-themes")]
                    legacy: self.legacy.clone(),
                    placeholders,
                    loaded,
                },
            });
        }
        let cache = html.cache.clone().unwrap_or_default();
        response.cache_contexts = cache.contexts.unwrap_or_default();
        response.cache_tags = cache.tags.unwrap_or_default();
        response.max_age = cache.max_age.unwrap_or_default();
        response.status = ctx.request.status;
        Ok(response)
    }

    /// The renderer of one request: the theme manager with the
    /// request-dependent preprocess callbacks, the trusted callbacks.
    fn renderer(
        &self,
        snapshot: &rupal_kernel::RegistrySnapshot,
        ctx: &Arc<PageContext>,
        lazy: &LazyContent,
        request: Option<&Arc<ControllerRequest>>,
    ) -> Renderer {
        let mut preprocess = PreprocessRegistry::with_core();
        crate::themes::register_preprocess(&mut preprocess, Arc::clone(ctx));
        let mut registration = crate::hooks::PreprocessRegistration {
            registry: &mut preprocess,
            ctx: Arc::clone(ctx),
        };
        snapshot
            .hooks()
            .invoke_all::<crate::hooks::RegisterPreprocess>(&mut registration);
        let mut callbacks = CallbackRegistry::with_core();
        let mut info = ElementInfoManager::with_core();
        let mut suggestions = crate::themes::suggestions(ctx);
        let routes = Arc::clone(&self.routes);
        let url_context = ctx.request.language.url_context(&ctx.request.host);
        let routes2 = Arc::clone(&self.routes);
        let url_context2 = url_context.clone();
        // RouteProcessorCurrent: `<current>` is the route that renders the
        // content, with the raw parameters of the main route (none in an
        // exception sub-request).
        let current = self.routes.route_by_name(&ctx.request.route).map(|entry| {
            let mut raw_parameters = PhpArray::new();
            if ctx.request.main_route.as_deref() == Some(ctx.request.route.as_str()) {
                for (k, v) in &ctx.request.raw_parameters {
                    raw_parameters.insert(k.as_str(), Value::str(v));
                }
            }
            rupal_routing::CurrentRoute {
                route: entry.route.clone(),
                raw_parameters,
            }
        });
        let urls: Arc<crate::hooks::UrlString> = {
            let routes = Arc::clone(&self.routes);
            let url_context = url_context.clone();
            let current = current.clone();
            Arc::new(move |url| {
                let mut generator = UrlGenerator::new(&routes, url_context.clone());
                generator.set_current_route(current.clone());
                generator.to_string(url).ok().map(|g| g.url)
            })
        };
        snapshot.hooks().invoke_all::<crate::hooks::RenderSetup>(
            &mut crate::hooks::RenderSetupArgs {
                preprocess: &mut preprocess,
                callbacks: &mut callbacks,
                element_info: &mut info,
                suggestions: &mut suggestions,
                ctx,
                urls,
                routes: &self.routes,
            },
        );
        let theme = TwigThemeManager::new(
            self.theme.clone(),
            self.registry.clone(),
            self.extension_paths.clone(),
            self.modules.clone(),
        )
        .with_preprocess(preprocess)
        .with_suggestions(suggestions)
        .with_components(Arc::clone(&self.components))
        .with_icons(Arc::clone(&self.icons))
        .with_current_route(Some(ctx.request.route.clone()))
        .with_urls(move |url| {
            let mut generator = UrlGenerator::new(&routes, url_context.clone());
            generator.set_current_route(current.clone());
            generator.to_string(url).ok()
        })
        .with_format_date({
            let ctx = Arc::clone(ctx);
            move |timestamp, kind, format, timezone| {
                Ok(crate::context::format_date(
                    &ctx.config,
                    timestamp,
                    kind,
                    format,
                    timezone,
                ))
            }
        })
        .with_internal_paths(move |url| match &url.target {
            rupal_routing::UrlTarget::Route { name, parameters } => {
                UrlGenerator::new(&routes2, url_context2.clone())
                    .path_from_route(name, parameters)
                    .ok()
            }
            rupal_routing::UrlTarget::Unrouted { .. } => None,
        });
        // A Rupal theme renders every hook with its own Jinja2 templates.
        let theme = match &self.rupal_templates {
            Some(t) => theme.with_rupal_templates(Arc::clone(t)),
            // A Drupal theme (the legacy path): its
            // Twig files below the Drupal docroot.
            #[cfg(feature = "drupal-themes")]
            None => theme.with_drupal_templates(self.site_root.clone()),
            #[cfg(not(feature = "drupal-themes"))]
            None => theme,
        };
        // AjaxResponseSubscriber::onRequest(): `_drupal_ajax` in the body
        // sets Html::setIsAjax() (random suffixes of preprocess IDs).
        if request.is_some_and(|r| r.post.contains_key("_drupal_ajax")) {
            theme.set_is_ajax(true);
        }
        theme.register_link_callbacks(&mut callbacks);
        theme.register_component_callbacks(&mut callbacks);
        // The form element pre-renders of rupal-form (forms built by
        // FormBuilder), then the page's own (the error pages' forms).
        let mut form_info = ElementInfoManager::with_core();
        rupal_form::element_info::register(&mut form_info);
        if ctx.theme == "default_admin" {
            rupal_form::element_info::default_admin_alter(&mut form_info);
            callbacks.pre_render(
                rupal_form::element_info::DEFAULT_ADMIN_CONTAINER,
                |el, _| default_admin_container(el),
            );
            callbacks.pre_render(
                "Drupal\\default_admin\\Hook\\ThemeHooks::textFormat",
                |el, _| default_admin_text_format(el),
            );
        }
        // `drupal_static('tabledrag:...')`: one counter per request.
        rupal_form::elements::register_pre_render_with(&mut callbacks, &form_info, &ctx.tabledrag);
        // The text_format element's `#pre_render` list: editor's
        // Element::preRenderTextFormat() (registered by the editor module
        // crate's RenderSetup hook when the module is enabled), then default_admin's textFormat().
        let editor = callbacks.pre_render_callback(rupal_form::entity_elements::EDITOR_PRE_RENDER);
        let admin = ctx.theme == "default_admin";
        callbacks.pre_render(
            rupal_form::entity_elements::EDITOR_PRE_RENDER,
            move |el, renderer| {
                let el = match &editor {
                    Some(f) => f(el, renderer)?,
                    None => el,
                };
                if admin {
                    default_admin_text_format(el)
                } else {
                    Ok(el)
                }
            },
        );
        crate::form::register_form_callbacks(&mut callbacks);
        callbacks.pre_render(DEFAULT_ADMIN_MESSAGE_PLACEHOLDER, |mut el, _| {
            if let Some(fallback) = el.child_mut("fallback")
                && fallback.markup.is_some()
            {
                fallback.markup = Some(rupal_render::RenderString::markup(
                    "<div data-drupal-messages-fallback class=\"hidden messages-list\"></div>",
                ));
            }
            Ok(el)
        });
        // StatusMessages::renderMessages($type): the messages of the page.
        let messages = ctx.messages.clone();
        callbacks.lazy_builder_sync(
            "Drupal\\Core\\Render\\Element\\StatusMessages::renderMessages",
            move |args| render_messages(&messages, args.first()),
        );
        crate::form::register_form_action_builders(
            &mut callbacks,
            form_action(ctx),
            current_with_destination(ctx),
        );
        if let Some(request) = request {
            // FormBuilder::renderFormTokenPlaceholder() and
            // RouteProcessorCsrf::renderPlaceholderCsrfToken(): the CSRF
            // token of the placeholder value (form) or path (route) for the
            // session.
            for name in [
                rupal_form::builder::RENDER_FORM_TOKEN,
                crate::CSRF_TOKEN_PLACEHOLDER,
            ] {
                let services = request.services.clone();
                callbacks.lazy_builder(name, move |args| {
                    let services = services.clone();
                    Box::pin(async move {
                        let value = args
                            .first()
                            .map(crate::context::php_text)
                            .unwrap_or_default();
                        let token = services
                            .csrf
                            .get(services.session.as_ref(), &value)
                            .await
                            .map_err(|e| RenderError::Callback {
                                name: name.into(),
                                message: e.to_string(),
                            })?;
                        let mut el = Element::markup(token);
                        el.cache_mut().contexts = Some(vec!["session".into()]);
                        Ok(el)
                    })
                });
            }
            let mut args = crate::hooks::RequestCallbacksArgs {
                callbacks: &mut callbacks,
                ctx,
                request,
            };
            snapshot
                .hooks()
                .invoke_all::<crate::hooks::RequestCallbacks>(&mut args);
        }
        let lazy = lazy.clone();
        callbacks.lazy_builder_sync(LAZY_CONTENT_BUILDER, move |args| {
            let key = args
                .first()
                .map(crate::context::php_text)
                .unwrap_or_default();
            match lazy.take(&key) {
                Some(Ok(el)) => Ok(el),
                Some(Err(reason)) => Err(RenderError::Callback {
                    name: LAZY_CONTENT_BUILDER.into(),
                    message: format!("{NOT_IMPLEMENTED_MARK}{reason}"),
                }),
                None => Ok(Element::new()),
            }
        });
        let mut page_title = PhpArray::new();
        page_title.insert("#theme", Value::str("page_title"));
        page_title.insert("#title", Value::Null);
        info.register("page_title", page_title);
        // hook_element_info_alter(): system (off-canvas page wrapper) and the
        // default_admin theme (status messages placeholder markup).
        let system = ctx.module_exists("system");
        let default_admin = ctx.theme == "default_admin";
        info.alter(|types| {
            if system && let Some(page) = types.get_mut("page") {
                let mut wrappers = match page.get("#theme_wrappers") {
                    Some(Value::Array(w)) => w.clone(),
                    _ => PhpArray::new(),
                };
                let mut weight = PhpArray::new();
                weight.insert("#weight", Value::Int(-1000));
                wrappers.insert("off_canvas_page_wrapper", Value::Array(weight));
                page.insert("#theme_wrappers", Value::Array(wrappers));
            }
            if default_admin && let Some(messages) = types.get_mut("status_messages") {
                let mut list = match messages.get("#pre_render") {
                    Some(Value::Array(l)) => l.clone(),
                    _ => PhpArray::new(),
                };
                list.push(Value::str(DEFAULT_ADMIN_MESSAGE_PLACEHOLDER));
                messages.insert("#pre_render", Value::Array(list));
            }
        });
        let mut contexts = CacheContextsManager::new();
        for id in CACHE_CONTEXTS {
            contexts.register(id, Arc::new(FixedCacheContext::new("x")));
        }
        // `$request->isMethodCacheable()`: no placeholders on POST (a
        // submitted form's page renders its empty placeholder blocks as '').
        let cacheable = request.is_none_or(|r| matches!(r.method.as_str(), "GET" | "HEAD"));
        let mut builder = Renderer::builder()
            .callbacks(callbacks)
            .element_info(info)
            .contexts(Arc::new(contexts))
            .theme(Arc::new(theme))
            .method_cacheable(cacheable);
        // WorkspacesServiceProvider::alter(): `workspace` is a required cache
        // context of every render cached element.
        if ctx.module_exists("workspaces") {
            builder = builder.config(rupal_render::RendererConfig {
                required_cache_contexts: required_cache_contexts(ctx),
                ..Default::default()
            });
        }
        if let Some(cache) = &ctx.render_cache {
            builder = builder.shared_render_cache(Arc::clone(cache));
        }
        builder.build()
    }

    /// `HtmlResponseAttachmentsProcessor::processAttachments()` after the
    /// placeholders are replaced: assets, fonts, `<head>` elements.
    async fn process_attachments(
        &self,
        ctx: &PageContext,
        renderer: &Renderer,
        mut content: String,
        mut attached: PhpArray,
    ) -> Result<PageResponse, PageError> {
        let placeholders = match attached.remove("html_response_attachment_placeholders") {
            Some(Value::Array(p)) => p,
            _ => PhpArray::new(),
        };
        let libraries: Vec<String> = match attached.get("library") {
            Some(Value::Array(l)) => l.iter().map(|(_, v)| crate::context::php_text(v)).collect(),
            _ => Vec::new(),
        };
        let csrf = attached.remove(crate::CSRF_SETTINGS_ATTACHMENT);
        let mut variables: Vec<(&str, Element)> = Vec::new();
        // A Rupal theme: Rupal's own
        // libraries; the attached Drupal libraries resolve through Rupal's
        // library map. A Drupal theme: the legacy path (Drupal's libraries,
        // `drupalSettings`, fonts).
        let rupal_theme = self.rupal_templates.as_ref().map(|t| t.theme().name);
        if let Some(name) = rupal_theme {
            crate::rupal_assets::page_variables(
                ctx,
                name,
                &libraries,
                &placeholders,
                &mut variables,
            );
        } else {
            #[cfg(feature = "drupal-themes")]
            if let Some(legacy) = &self.legacy {
                legacy
                    .page_variables(
                        ctx,
                        renderer,
                        libraries,
                        csrf,
                        &placeholders,
                        &mut attached,
                        &mut variables,
                    )
                    .await?;
            }
            #[cfg(not(feature = "drupal-themes"))]
            let _ = (renderer, libraries, csrf);
        }

        let mut headers: Vec<(String, String)> = Vec::new();
        // A Rupal theme links no file of the Drupal docroot (the default
        // favicon `/core/misc/favicon.ico`); its own favicon is in the
        // stylesheet tags.
        if rupal_theme.is_some()
            && let Some(Value::Array(links)) = attached.get_mut("html_head_link")
        {
            let kept: Vec<Value> = links
                .iter()
                .filter(|(_, item)| {
                    let href = item
                        .as_array()
                        .and_then(|i| i.get(0))
                        .and_then(Value::as_array)
                        .and_then(|a| a.get("href"))
                        .map(crate::context::php_text)
                        .unwrap_or_default();
                    !href.starts_with("/core/")
                })
                .map(|(_, v)| v.clone())
                .collect();
            let mut list = PhpArray::new();
            for v in kept {
                list.push(v);
            }
            *links = list;
        }
        if placeholders.contains_key("head") {
            if let Some(Value::Array(links)) = attached.remove("html_head_link") {
                let mut extra = PhpArray::new();
                for (_, item) in links.iter() {
                    let Value::Array(item) = item else { continue };
                    let Some(Value::Array(attrs)) = item.get(0) else {
                        continue;
                    };
                    let mut element = PhpArray::new();
                    element.insert("#tag", Value::str("link"));
                    element.insert("#attributes", Value::Array(attrs.clone()));
                    let text = |k: &str| {
                        attrs
                            .get(k)
                            .map(crate::context::php_text)
                            .unwrap_or_default()
                    };
                    let key = match attrs.get("hreflang") {
                        Some(_) => format!(
                            "html_head_link:{}:{}:{}",
                            text("rel"),
                            text("hreflang"),
                            text("href")
                        ),
                        None => format!("html_head_link:{}:{}", text("rel"), text("href")),
                    };
                    let mut entry = PhpArray::new();
                    entry.push(Value::Array(element));
                    entry.push(Value::str(&key));
                    push(&mut extra, "html_head", Value::Array(entry));
                    if item
                        .get(1)
                        .is_some_and(|v| !rupal_render::markup::php_empty(v))
                    {
                        return Err(PageError::NotImplemented(
                            "html_head_link with a Link header".into(),
                        ));
                    }
                }
                attached = merge_attachments(&attached, &extra);
            }
            if let Some(Value::Array(head)) = attached.get("html_head") {
                let mut el = Element::new();
                for (_, item) in head.iter() {
                    let Value::Array(item) = item else { continue };
                    let (Some(Value::Array(data)), Some(key)) = (item.get(0), item.get(1)) else {
                        continue;
                    };
                    // A Rupal theme does not announce Drupal as the generator.
                    if rupal_theme.is_some()
                        && crate::context::php_text(key) == "system_meta_generator"
                    {
                        continue;
                    }
                    let mut data = data.clone();
                    if !data.contains_key("#type") {
                        data.insert("#type", Value::str("html_tag"));
                    }
                    let key = ArrayKey::php(crate::context::php_text(key).as_bytes());
                    el.set_child(key, Element::from_php(&data)?);
                }
                variables.push(("head", el));
            }
        }
        if let Some(Value::Array(h)) = attached.get("http_header")
            && !h.is_empty()
        {
            return Err(PageError::NotImplemented("#attached http_header".into()));
        }

        // renderHtmlResponseAttachmentPlaceholders(): in placeholder order.
        for (kind, placeholder) in placeholders.iter() {
            let kind = String::from_utf8_lossy(&kind.to_php_string()).into_owned();
            let placeholder = crate::context::php_text(placeholder);
            if let Some(pos) = variables.iter().position(|(k, _)| *k == kind) {
                let (_, mut el) = variables.remove(pos);
                let markup = renderer
                    .render_in_isolation(&mut el)
                    .await
                    .map_err(render_error)?;
                content = content.replace(&placeholder, &markup);
            }
        }

        headers.push(("Content-Type".into(), "text/html; charset=utf-8".into()));
        Ok(PageResponse {
            status: ctx.request.status,
            headers,
            body: content,
            cache_contexts: Vec::new(),
            cache_tags: Vec::new(),
            max_age: rupal_cache::MaxAge::default(),
            big_pipe: None,
        })
    }
}

pub(crate) fn render_error(e: RenderError) -> PageError {
    let text = e.to_string();
    match text.find(NOT_IMPLEMENTED_MARK) {
        Some(i) => PageError::NotImplemented(text[i + NOT_IMPLEMENTED_MARK.len()..].to_owned()),
        None => PageError::Render(e),
    }
}

pub(crate) fn push(a: &mut PhpArray, key: &str, v: Value) {
    match a.get_mut(key) {
        Some(Value::Array(list)) => {
            list.push(v);
        }
        _ => {
            let mut list = PhpArray::new();
            list.push(v);
            a.insert(key, Value::Array(list));
        }
    }
}

/// Replaces `from` with `to` in every string of `a` (recursively).
#[cfg(feature = "drupal-themes")]
pub(crate) fn replace_in_strings(a: &mut PhpArray, from: &str, to: &str) {
    for (_, v) in a.iter_mut() {
        if let Value::Array(inner) = v {
            replace_in_strings(inner, from, to);
        } else if v.as_str().is_some_and(|t| t.contains(from)) {
            let text = crate::context::php_text(v);
            *v = Value::str(&text.replace(from, to));
        }
    }
}

/// `renderer.config`'s `required_cache_contexts` of the request's
/// renderer: the default ones, plus `workspace` with the workspaces module
/// (`WorkspacesServiceProvider::alter()`). The
/// render cache preload of a view's rows
/// ([`rupal_render::RenderCache::preload`]) adds them like the renderer.
#[must_use]
pub fn required_cache_contexts(ctx: &PageContext) -> Vec<String> {
    let mut required = rupal_render::RendererConfig::default().required_cache_contexts;
    if ctx.module_exists("workspaces") {
        required.push("workspace".into());
    }
    required
}

/// `PermissionsHashGenerator::generate()`: `is-admin` for an account
/// whose calculated permissions are admin, else
/// `hash('sha256', $private_key . $hash_salt . serialize($sorted_permissions))`.
/// It is the `user.permissions` cache context value and
/// `drupalSettings.user.permissionsHash`.
#[must_use]
pub fn permissions_hash(ctx: &PageContext) -> String {
    if ctx.account.is_admin {
        return "is-admin".to_owned();
    }
    // BTreeSet: sorted by bytes like PHP sort() of non-numeric strings.
    let mut list = PhpArray::new();
    for p in &ctx.account.permissions {
        list.push(Value::str(p));
    }
    let mut data = Vec::new();
    data.extend_from_slice(ctx.config.private_key.as_bytes());
    data.extend_from_slice(ctx.config.hash_salt.as_bytes());
    data.extend_from_slice(&rupal_php_compat::serialize(&Value::Array(list)));
    rupal_component::crypt::sha256_hex(&data)
}

/// A `stdClass` object with these properties (`(object) $array`).
#[cfg(feature = "drupal-themes")]
pub(crate) fn stdclass(props: PhpArray) -> Value {
    let mut storage = PhpArray::new();
    storage.insert("storage", Value::Array(props));
    Value::Object(rupal_php_compat::PhpObject {
        class: rupal_php_compat::ClassName::new("stdClass"),
        props: storage,
    })
}

/// The action of forms on this page: `<current>` (the route of the
/// content) with the destination query.
/// `FormBuilder::buildFormAction()`: the request URI. In an exception
/// sub-request that is `/system/40x?destination=<path>`.
fn form_action(ctx: &PageContext) -> String {
    if ctx.request.status >= 400 {
        return current_with_destination(ctx);
    }
    let mut query = PhpArray::new();
    for (k, v) in &ctx.request.query {
        if k != "ajax_form" && k != "_wrapper_format" {
            query.insert(k.as_str(), Value::str(v));
        }
    }
    // `getRequestUri()`: the path before the inbound path processors
    // (`/de/node/1`).
    let path = if ctx.request.path_info.is_empty() {
        &ctx.request.path
    } else {
        &ctx.request.path_info
    };
    if query.is_empty() {
        return path.clone();
    }
    format!(
        "{}?{}",
        path,
        rupal_component::url_helper::build_query(&query)
    )
}

/// `Url::fromRoute('<current>', [], ['query' => destination])`
/// (`UserLoginBlock::renderPlaceholderFormAction()`).
fn current_with_destination(ctx: &PageContext) -> String {
    let mut query = PhpArray::new();
    query.insert("destination", Value::str(&ctx.request.destination));
    // `<current>`: the route path with the raw parameters of the route.
    let mut path = ctx.request.route_path.clone();
    // UrlGenerator::doGenerate(): trailing optional variables without a
    // value are left out (`comment.reply` without `{pid}`).
    while let Some(start) = path.rfind("/{")
        && path.ends_with('}')
    {
        let name = &path[start + 2..path.len() - 1];
        let empty = ctx
            .request
            .raw_parameters
            .iter()
            .find(|(n, _)| n == name)
            .is_none_or(|(_, v)| v.is_empty());
        if !empty {
            break;
        }
        path.truncate(start);
    }
    for (name, value) in &ctx.request.raw_parameters {
        path = path.replace(
            &format!("{{{name}}}"),
            &rupal_component::url_helper::encode_path(value),
        );
    }
    // The outbound path processors: the URL language's prefix.
    let path = ctx
        .request
        .language
        .path_in_language(&path, &ctx.request.language.url);
    format!(
        "{}?{}",
        path,
        rupal_component::url_helper::build_query(&query)
    )
}

/// `Drupal\default_admin\Hook\ThemeHooks::container()`: an `#accordion`
/// container (the node form's `advanced` group) marks its group members as
/// accordion items.
fn default_admin_container(el: Element) -> Result<Element, rupal_render::RenderError> {
    if el
        .get_prop("#accordion")
        .is_none_or(|v| php_empty_value(&v))
    {
        return Ok(el);
    }
    let mut a = el.to_php();
    let push_class = |attrs: &mut rupal_php_compat::PhpArray, class: &str| {
        rupal_form::php::push(attrs, "class", Value::str(class));
    };
    push_class(rupal_form::php::arr_mut(&mut a, "#attributes"), "accordion");
    if let Some(Value::Array(groups)) = a.get_mut("#groups")
        && let Some(Value::Array(advanced)) = groups.get_mut("advanced")
    {
        for key in rupal_form::php::children(advanced, true) {
            if let Some(Value::Array(child)) = advanced.get_mut(key) {
                push_class(
                    rupal_form::php::arr_mut(child, "#attributes"),
                    "accordion__item",
                );
                if rupal_form::php::get(child, "#type")
                    .map(rupal_form::php::to_str)
                    .as_deref()
                    == Some("details")
                {
                    child.insert("#accordion_item", Value::Bool(true));
                }
            }
        }
    }
    Element::from_php(&a)
}

fn php_empty_value(v: &Value) -> bool {
    rupal_render::markup::php_empty(v)
}

/// `Drupal\default_admin\Hook\ThemeHooks::textFormat()`.
fn default_admin_text_format(el: Element) -> Result<Element, rupal_render::RenderError> {
    let mut a = el.to_php();
    if !a.contains_key("format") {
        return Ok(el);
    }
    let format = rupal_form::php::arr_mut(&mut a, "format");
    rupal_form::php::push(
        rupal_form::php::arr_mut(format, "#attributes"),
        "class",
        Value::str("clearfix"),
    );
    let select = rupal_form::php::arr_mut(format, "format");
    rupal_form::php::push(
        rupal_form::php::arr_mut(select, "#wrapper_attributes"),
        "class",
        Value::str("form-item--editor-format"),
    );
    let attrs = rupal_form::php::arr_mut(select, "#attributes");
    rupal_form::php::push(attrs, "class", Value::str("form-element--extrasmall"));
    rupal_form::php::push(attrs, "class", Value::str("form-element--editor-format"));
    Element::from_php(&a)
}

/// `<drupal-big-pipe-scripts-bottom-marker>` (`HtmlResponseBigPipeSubscriber`).
const SCRIPTS_BOTTOM_MARKER: &str = "<drupal-big-pipe-scripts-bottom-marker>";

/// Puts [`SCRIPTS_BOTTOM_MARKER`] before and after the `js-bottom`
/// attachment placeholder of a page.
fn wrap_scripts_bottom(markup: &str) -> String {
    let Some(start) = markup.find("<js-bottom-placeholder token=\"") else {
        return markup.to_owned();
    };
    let Some(len) = markup[start..].find('>') else {
        return markup.to_owned();
    };
    let placeholder = &markup[start..=start + len];
    markup.replace(
        placeholder,
        &format!("{SCRIPTS_BOTTOM_MARKER}{placeholder}{SCRIPTS_BOTTOM_MARKER}"),
    )
}
