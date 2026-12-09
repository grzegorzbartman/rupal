//! Rupal port of the Drupal core module `link` (Phase 0 task 11).
//!
//! - [`item`]: the `link` field type (`LinkItem`), registered in the
//!   `rupal-entity` field type registry.
//! - [`widget`]: `link_default` widget URI conversion and validation.
//! - [`constraints`]: the 5 link constraints.
//! - [`formatter`]: the `link` and `link_separate` formatters, the link
//!   generator and the `link_formatter_link_separate` theme hook.
//! - [`attribute_xss`]: the port of `AttributeXss`.
//!
//! URLs are rupal-routing's `Url`; the URL helpers are rupal-component's
//! (`UrlHelper`, `Html`, `Unicode`, PHP `parse_url()`/`parse_str()`).
//! Routing, access, tokens and entity labels come from a
//! [`url::LinkEnvironment`] that later phases implement.
//! Inventory and gaps: `docs/guides/modules/link.md`.

// `field` is a dependency of `link` in Drupal (its info file). Rupal has no
// `field` module crate yet, so the dependency is not declared (see the guide).
rupal_hook::module!("link");

pub mod attribute_xss;
pub mod constraints;
pub mod formatter;
pub mod help;
pub mod hook_theme;
pub mod hooks;
pub mod item;
pub mod plugins;
pub mod url;
pub mod widget;
pub mod widget_form;

pub use item::{LinkFieldDefinition, LinkFieldSettings, LinkItem, LinkTitleVisibility, LinkType};
pub use url::{
    InvalidUri, LinkEnvironment, LinkUrl, RouteError, RouteParams, Url, UrlError, UrlTarget,
};

// Config schema and default config of the module.
mod config_schema;
