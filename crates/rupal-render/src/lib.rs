//! Rupal Render API (`Drupal\Core\Render`, Drupal 12.0.0-rc1).
//!
//! - [`Element`]: a render array. Known properties (`#markup`, `#cache`,
//!   `#lazy_builder`, ...) are typed fields; other `#` properties are in a
//!   PHP property map; children keep their order and sort by `#weight` like
//!   `Element::children($elements, TRUE)`.
//! - [`CallbackRegistry`]: `#pre_render`, `#post_render` and `#lazy_builder`
//!   callbacks are names of registered Rust functions (no dynamic calls).
//! - [`Renderer`]: `renderRoot()`, `renderInIsolation()`, `render()`:
//!   access, `#printed`, pre-render, children, `#theme` and
//!   `#theme_wrappers` through the [`ThemeManager`] trait, post-render,
//!   prefix/suffix, XSS filtering, cacheability and attachment bubbling,
//!   render cache, auto-placeholdering and placeholder replacement.
//! - [`RenderCache`]: `PlaceholderingRenderCache` on rupal-cache's
//!   `VariationCache` (same cache IDs as PHP).
//! - [`ElementInfoManager`]: `#type` defaults of the core render elements.
//! - [`placeholder`]: `PlaceholderGenerator` and placeholder strategies
//!   (single flush, BigPipe); [`bigpipe`]: the BigPipe streaming response.
//!
//! See `docs/guides/render.md`.

pub mod ajax;
pub mod bigpipe;
mod callbacks;
pub mod element;
pub mod element_info;
mod error;
pub mod in_place;
pub mod markup;
pub mod metadata;
pub mod php_json;
pub mod placeholder;
pub mod render_cache;
mod renderer;
pub mod theme;

pub use callbacks::{CallbackId, CallbackRegistry, LazyBuilderFn, PostRenderFn, PreRenderFn};
pub use element::{
    Access, AccessKind, AccessResult, CacheProps, Element, LazyBuilder, ThemeWrapper,
};
pub use element_info::ElementInfoManager;
pub use error::{CallbackKind, RenderError};
pub use in_place::{apply_bubbled, render_in_place};
pub use markup::RenderString;
pub use metadata::{BubbleableMetadata, RenderContext};
pub use render_cache::RenderCache;
pub use renderer::{
    Renderer, RendererBuilder, RendererConfig, default_filter_protocols, render_markup_only,
};
pub use theme::{NullTheme, ThemeManager};
