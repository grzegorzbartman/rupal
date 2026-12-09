//! Rupal port of the Drupal core module `layout_builder` (`docs/guides/modules/layout_builder.md`).
//!
//! - [`section`][]: `Section` and `SectionComponent`: the config array form
//!   and the PHP `serialize()` form of the `layout_section` field column
//!   (class allowlist `Section`, `SectionComponent`; byte-equal round trip).
//! - [`layouts`][]: `layout_twocol_section`, `layout_threecol_section`,
//!   `layout_fourcol_section`.
//! - [`storage`][]: the `overrides` and `defaults` section storages
//!   (`findByContext()`).
//! - [`render`][]: `LayoutBuilderEntityViewDisplay::buildSections()` for
//!   nodes: the lazy builder that the node view builder adds as
//!   `_layout_builder` when the display has Layout Builder enabled; the
//!   preview builds of the UI.
//! - [`tempstore`][]: `LayoutTempstoreRepository` rows in PHP's serialized
//!   format.
//! - [`ui`][]: the section storage of a request, `PrepareLayout`, the
//!   `LayoutBuilder` element, the layout pages and their confirm forms.
//! - [`section_forms`][]: the forms and controllers of sections and blocks
//!   (choose, add, configure, remove, move).
//! - [`display`][]: saves of display defaults and the revert of overrides.

rupal_hook::module!("layout_builder");

pub mod cron;
pub mod display;
pub mod layouts;
pub mod render;
pub mod section;
pub mod section_forms;
pub mod storage;
pub mod tempstore;
pub mod ui;

use std::sync::Arc;

use rupal_page::hooks::{RequestCallbacks, RequestCallbacksArgs};
use rupal_render::RenderError;

pub use rupal_module_node::view::LAYOUT_BUILDER_SECTIONS;

/// A public item that keeps this crate linked (`link_modules!`).
pub const MODULE: &str = "layout_builder";

/// Registers the sections lazy builder for the request.
#[rupal_hook::hook(RequestCallbacks)]
pub fn request_callbacks(args: &mut RequestCallbacksArgs<'_>) {
    if !args.ctx.module_exists("layout_builder") {
        return;
    }
    let ctx = Arc::clone(args.ctx);
    let request = Arc::clone(args.request);
    args.callbacks
        .lazy_builder(LAYOUT_BUILDER_SECTIONS, move |lazy_args| {
            let ctx = Arc::clone(&ctx);
            let request = Arc::clone(&request);
            Box::pin(async move {
                render::build_sections(&ctx, &request.services.conn, &lazy_args)
                    .await
                    .map_err(|e| RenderError::Callback {
                        name: LAYOUT_BUILDER_SECTIONS.to_owned(),
                        message: match e.not_implemented() {
                            Some(reason) => format!("rupal not implemented: {reason}"),
                            None => e.to_string(),
                        },
                    })
            })
        });
}

// Config schema and default config of the module.
mod config_schema;

// Update registrations of the module.
pub mod help;
mod updates;
