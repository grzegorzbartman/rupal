//! Render callbacks: a registry of named Rust functions (the
//! `TrustedCallbackInterface` equivalent).
//!
//! A render array names a callback with a string, for example
//! `Drupal\Core\Render\Element\HtmlTag::preRenderHtmlTag` (PHP
//! `[HtmlTag::class, 'preRenderHtmlTag']` is read as the same name). The
//! renderer looks the name up in the [`CallbackRegistry`]; a name that is
//! not registered is an error (PHP `UntrustedCallbackException`). No string
//! is ever executed.

use crate::markup::scalar_to_string;
use crate::{Element, RenderError, Renderer};
use futures::future::BoxFuture;
use rupal_php_compat::Value;
use std::collections::HashMap;
use std::fmt;
use std::sync::Arc;

/// The name of a render callback.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct CallbackId(String);

impl CallbackId {
    /// A callback name (`Class::method`).
    pub fn new(name: impl Into<String>) -> Self {
        Self(name.into())
    }

    /// The name.
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Reads a PHP callable: `'Class::method'` or `['Class', 'method']`.
    pub fn from_value(v: &Value) -> Option<Self> {
        match v {
            Value::String(_) => scalar_to_string(v).map(Self),
            Value::Array(a) if a.len() == 2 => {
                let class = a.get(0).and_then(Value::as_str)?;
                let method = a.get(1).and_then(Value::as_str)?;
                Some(Self(format!("{class}::{method}")))
            }
            _ => None,
        }
    }
}

impl fmt::Display for CallbackId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl From<&str> for CallbackId {
    fn from(s: &str) -> Self {
        Self(s.to_owned())
    }
}

/// A `#pre_render` callback: takes the element, returns the new element.
pub type PreRenderFn =
    Arc<dyn Fn(Element, &Renderer) -> Result<Element, RenderError> + Send + Sync>;

/// A `#post_render` callback: takes the rendered children and the element,
/// returns the new children markup.
pub type PostRenderFn = Arc<dyn Fn(String, &Element) -> Result<String, RenderError> + Send + Sync>;

/// A `#lazy_builder` callback: takes the arguments, returns a render array.
pub type LazyBuilderFn =
    Arc<dyn Fn(Vec<Value>) -> BoxFuture<'static, Result<Element, RenderError>> + Send + Sync>;

/// The trusted render callbacks.
#[derive(Clone, Default)]
pub struct CallbackRegistry {
    pre_render: HashMap<String, PreRenderFn>,
    post_render: HashMap<String, PostRenderFn>,
    lazy_builders: HashMap<String, LazyBuilderFn>,
}

impl fmt::Debug for CallbackRegistry {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fn names<V>(m: &HashMap<String, V>) -> Vec<&String> {
            let mut v: Vec<&String> = m.keys().collect();
            v.sort();
            v
        }
        f.debug_struct("CallbackRegistry")
            .field("pre_render", &names(&self.pre_render))
            .field("post_render", &names(&self.post_render))
            .field("lazy_builders", &names(&self.lazy_builders))
            .finish()
    }
}

impl CallbackRegistry {
    /// An empty registry (no core element callbacks).
    pub fn new() -> Self {
        Self::default()
    }

    /// A registry with the callbacks of the core render elements.
    pub fn with_core() -> Self {
        let mut r = Self::new();
        crate::element_info::register_core_callbacks(&mut r);
        r
    }

    /// Registers a `#pre_render` callback.
    pub fn pre_render(
        &mut self,
        name: impl Into<String>,
        f: impl Fn(Element, &Renderer) -> Result<Element, RenderError> + Send + Sync + 'static,
    ) -> &mut Self {
        self.pre_render.insert(name.into(), Arc::new(f));
        self
    }

    /// The `#pre_render` callback registered under `name` (a later
    /// registration can chain it: `hook_element_info_alter()` appends
    /// callbacks to one list in Drupal).
    #[must_use]
    pub fn pre_render_callback(&self, name: &str) -> Option<PreRenderFn> {
        self.pre_render.get(name).cloned()
    }

    /// Registers a `#post_render` callback.
    pub fn post_render(
        &mut self,
        name: impl Into<String>,
        f: impl Fn(String, &Element) -> Result<String, RenderError> + Send + Sync + 'static,
    ) -> &mut Self {
        self.post_render.insert(name.into(), Arc::new(f));
        self
    }

    /// Registers an async `#lazy_builder` callback.
    pub fn lazy_builder(
        &mut self,
        name: impl Into<String>,
        f: impl Fn(Vec<Value>) -> BoxFuture<'static, Result<Element, RenderError>>
        + Send
        + Sync
        + 'static,
    ) -> &mut Self {
        self.lazy_builders.insert(name.into(), Arc::new(f));
        self
    }

    /// The `#lazy_builder` callback registered under `name` (a later
    /// registration can wrap it, like `hook_node_links_alter()` alters the
    /// node links that `NodeViewBuilder::renderLinks()` builds).
    #[must_use]
    pub fn lazy_builder_callback(&self, name: &str) -> Option<LazyBuilderFn> {
        self.lazy_builders.get(name).cloned()
    }

    /// Registers a synchronous `#lazy_builder` callback.
    pub fn lazy_builder_sync(
        &mut self,
        name: impl Into<String>,
        f: impl Fn(&[Value]) -> Result<Element, RenderError> + Send + Sync + 'static,
    ) -> &mut Self {
        let f = Arc::new(f);
        self.lazy_builder(name, move |args| {
            let result = f(&args);
            Box::pin(async move { result })
        })
    }

    pub(crate) fn get_pre_render(&self, id: &CallbackId) -> Result<&PreRenderFn, RenderError> {
        self.pre_render
            .get(id.as_str())
            .ok_or_else(|| RenderError::UntrustedCallback {
                kind: crate::error::CallbackKind::PreRender,
                name: id.to_string(),
            })
    }

    pub(crate) fn get_post_render(&self, id: &CallbackId) -> Result<&PostRenderFn, RenderError> {
        self.post_render
            .get(id.as_str())
            .ok_or_else(|| RenderError::UntrustedCallback {
                kind: crate::error::CallbackKind::PostRender,
                name: id.to_string(),
            })
    }

    pub(crate) fn get_lazy_builder(&self, id: &CallbackId) -> Result<&LazyBuilderFn, RenderError> {
        self.lazy_builders
            .get(id.as_str())
            .ok_or_else(|| RenderError::UntrustedCallback {
                kind: crate::error::CallbackKind::LazyBuilder,
                name: id.to_string(),
            })
    }
}
