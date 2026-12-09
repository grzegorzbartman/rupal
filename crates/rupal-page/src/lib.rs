//! Page assembly: from a controller's main content to a full HTML page
//! (`docs/guides/page.md`).
//!
//! PHP Drupal 12.0.0-rc1 path:
//!
//! | Step | PHP | Rupal |
//! |---|---|---|
//! | Main content | `_controller` returns a render array | [`controller::Controller`] plugins |
//! | Page display variant | `RenderEvents::SELECT_PAGE_DISPLAY_VARIANT`, `PageVariantInterface` | [`hooks::SelectPageDisplayVariant`] hook, [`variant::DisplayVariant`] plugins (`simple_page`; `block_page` in the block module) |
//! | Blocks | `plugin.manager.block`, `BlockViewBuilder` | [`blocks::Block`] plugins, lazy builds ([`variant::LazyContent`]) |
//! | Regions | `HtmlRenderer::prepare()` adds `#theme_wrappers region` | [`PageSite::render_page`] |
//! | Attachments | `hook_page_attachments()`, `_alter()`, theme alter | [`hooks::PageAttachments`], [`hooks::PageAttachmentsAlter`], [`themes`] |
//! | HTML | `#type html`, `html.html.twig`, `ThemePreprocess::preprocessHtml()` | rupal-render + rupal-theme, [`themes`] |
//! | Response attachments | `HtmlResponseAttachmentsProcessor` (CSS, JS, `drupalSettings`, fonts, `<head>`) | [`PageSite::render_page`] (aggregation off) |
//!
//! The theme registry is built from the `hook_theme()` registrations of the
//! enabled modules (`rupal_theme::hook_theme`).
//! Controllers get the request and its services through
//! [`HtmlController::handle`].

pub mod active_link;
pub mod admin_list;
pub mod ajax;
pub mod api;
#[cfg(feature = "drupal-themes")]
pub mod legacy_theme;
/// The asset hooks of the legacy Drupal theme path (CKEditor 5, locale).
#[cfg(feature = "drupal-themes")]
pub use legacy_theme::asset_hooks;
pub mod auth;
pub mod big_pipe;
pub mod blocks;
pub mod config_entity;
pub mod config_form;
pub mod context;
pub mod controller;
pub mod custom_access;
pub mod entity_delete;
pub mod entity_route;
pub mod error;
pub mod exception_format;
pub mod form;
pub mod help;
pub mod hooks;
pub mod htmx;
pub mod json;
pub mod language;
pub mod locale;
pub mod pager;
pub mod path_alias;
pub mod path_validator;
pub mod permissions;
mod render;
pub mod requirements;
pub mod rss;
mod rupal_assets;
pub mod site;
pub mod tablesort;
mod theme_form_alters;
pub mod themes;
pub mod umami;
pub mod variant;

pub use context::{MenuContext, PageAccount, PageConfig, PageContext, PageRequest};
pub use controller::{
    Controller, ControllerDefinition, ControllerFuture, ControllerRequest, ControllerResponse,
    HtmlController, MainContent, RequestServices, SiteReload, controller_id, route_controller_id,
};
pub use error::PageError;

/// The lazy builder of route CSRF token placeholders
/// (`RouteProcessorCsrf::renderPlaceholderCsrfToken($path)`).
pub const CSRF_TOKEN_PLACEHOLDER: &str = "route_processor_csrf:renderPlaceholderCsrfToken";

/// A Rupal attachment (placeholder => path): CSRF token placeholders of
/// URLs in `drupalSettings` (the CKEditor 5 image upload URL). PHP renders
/// such a URL in isolation, so its settings hold the token; Rupal's page
/// replaces each placeholder in the settings strings with the token of
/// the path (the `CSRF_TOKEN_PLACEHOLDER` lazy builder) before the
/// settings are printed. Never printed.
pub const CSRF_SETTINGS_ATTACHMENT: &str = "rupal_csrf_settings";
pub use render::{
    PagePreload, PageResponse, PreloadFuture, PreparedPage, permissions_hash,
    required_cache_contexts, take_preload_messages,
};
pub use site::{DRUPAL_VERSION, ModuleInfo, PageSite, PageSiteInput};
