//! Page display variants (`plugin.manager.display_variant`,
//! `PageVariantInterface`): they build the regions of `#type page` around
//! the main content.

use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use rupal_php_compat::Value;
use rupal_plugin::{CreateArgs, CreatePlugin, PluginError, plugin};
use rupal_render::Element;

use crate::context::PageContext;
use crate::error::PageError;

/// The definition of a display variant plugin.
#[derive(Debug, Clone)]
pub struct DisplayVariantDefinition {
    /// `admin_label`.
    pub admin_label: Cow<'static, str>,
}

/// A lazy build that needs the request ([`LazyContent::defer`]): it gives
/// the render array or the not-implemented reason.
pub type DeferredContent = Box<
    dyn FnOnce(
            Arc<PageContext>,
            Arc<crate::controller::ControllerRequest>,
        ) -> futures::future::BoxFuture<'static, Result<Element, String>>
        + Send,
>;

/// Content that a `#lazy_builder` renders later (block builds): key => the
/// render array or the not-implemented reason. Builds that need the
/// request ([`LazyContent::defer`]) run in [`LazyContent::resolve`].
#[derive(Clone, Default)]
pub struct LazyContent(
    Arc<Mutex<HashMap<String, Result<Element, String>>>>,
    Arc<Mutex<Vec<(String, DeferredContent)>>>,
);

impl std::fmt::Debug for LazyContent {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("LazyContent")
            .field(&self.0)
            .finish_non_exhaustive()
    }
}

/// The lazy builder that renders [`LazyContent`] (PHP:
/// `BlockViewBuilder::lazyBuilder`).
pub const LAZY_CONTENT_BUILDER: &str = "Drupal\\block\\BlockViewBuilder::lazyBuilder";

impl LazyContent {
    /// Stores a build under a key.
    pub fn put(&self, key: &str, build: Result<Element, String>) {
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .insert(key.to_owned(), build);
    }

    /// Stores a build that runs later with the request ([`LazyContent::resolve`]).
    pub fn defer(&self, key: &str, build: DeferredContent) {
        self.1
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .push((key.to_owned(), build));
    }

    /// Runs the deferred builds (in the order they were stored) and stores
    /// their results. Without a request, each fails with a reason.
    pub async fn resolve(
        &self,
        ctx: &Arc<PageContext>,
        request: Option<&Arc<crate::controller::ControllerRequest>>,
    ) {
        let deferred: Vec<(String, DeferredContent)> = std::mem::take(
            &mut *self
                .1
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner),
        );
        for (key, build) in deferred {
            let result = match request {
                Some(r) => build(Arc::clone(ctx), Arc::clone(r)).await,
                None => Err(format!("lazy build {key} without a request")),
            };
            self.put(&key, result);
        }
    }

    /// Takes a build.
    pub fn take(&self, key: &str) -> Option<Result<Element, String>> {
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .remove(key)
    }

    /// Takes all builds that were not rendered (sorted by key).
    pub fn drain(&self) -> Vec<(String, Result<Element, String>)> {
        let mut out: Vec<_> = self
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .drain()
            .collect();
        out.sort_by(|a, b| a.0.cmp(&b.0));
        out
    }

    /// A `#lazy_builder` element that renders the build stored under `key`.
    pub fn placeholder(&self, key: &str) -> Result<Element, PageError> {
        let mut el = Element::new();
        let mut lb = rupal_php_compat::PhpArray::new();
        lb.push(Value::str(LAZY_CONTENT_BUILDER));
        let mut args = rupal_php_compat::PhpArray::new();
        args.push(Value::str(key));
        args.push(Value::str("full"));
        args.push(Value::Null);
        lb.push(Value::Array(args));
        el.set_prop("#lazy_builder", &Value::Array(lb))?;
        Ok(el)
    }
}

/// What a variant's `build()` gets.
pub struct VariantBuildContext<'a> {
    /// The page facts.
    pub page: &'a PageContext,
    /// The main content (`setMainContent()`).
    pub main_content: Option<Element>,
    /// The title (`setTitle()`).
    pub title: Value,
    /// The registry snapshot (block plugins).
    pub snapshot: &'a rupal_kernel::RegistrySnapshot,
    /// Builds rendered later by `#lazy_builder`.
    pub lazy: LazyContent,
}

impl std::fmt::Debug for VariantBuildContext<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("VariantBuildContext")
            .field("title", &self.title)
            .finish_non_exhaustive()
    }
}

/// `PageVariantInterface::build()`.
pub trait PageVariant: Send + Sync + std::fmt::Debug {
    /// The page render array without `#type` (region keys => render arrays).
    ///
    /// # Errors
    ///
    /// Plugin and render errors.
    fn build(&self, ctx: &mut VariantBuildContext<'_>) -> Result<Element, PageError>;
}

rupal_plugin::declare_plugin_type! {
    /// `plugin.manager.display_variant`
    pub struct DisplayVariant: "display_variant" {
        definition = DisplayVariantDefinition;
        instance = dyn PageVariant;
        configuration = ();
    }
}

/// `SimplePageVariant` (`simple_page`): the main content and the status
/// messages in the `content` region.
#[plugin(DisplayVariant, id = "simple_page", module = "core", definition = DisplayVariantDefinition {
    admin_label: Cow::Borrowed("Simple page"),
})]
#[derive(Debug)]
pub struct SimplePageVariant;

impl CreatePlugin<DisplayVariant> for SimplePageVariant {
    fn create(_args: CreateArgs<'_, DisplayVariant>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

impl PageVariant for SimplePageVariant {
    fn build(&self, ctx: &mut VariantBuildContext<'_>) -> Result<Element, PageError> {
        let mut content = Element::new();
        content.set_child("system_main", ctx.main_content.take().unwrap_or_default());
        let mut messages = Element::new();
        messages.set_prop("#type", &Value::str("status_messages"))?;
        messages.set_prop("#weight", &Value::Int(-1000))?;
        messages.set_prop("#include_fallback", &Value::Bool(true))?;
        content.set_child("messages", messages);
        let mut page = Element::new();
        page.set_child("content", content);
        Ok(page)
    }
}
