//! Rupal port of the Drupal core module `views`, first part (`docs/guides/modules/views.md`).
//!
//! - [`config`][]: a `views.view.*` config object, its displays and the
//!   option lookup with the default display (`DisplayPluginBase::getOption()`).
//! - [`data`][]: `ViewsData` from typed `hook_views_data()` registrations
//!   (node, users, `views_field_default_views_data()` of base fields).
//! - [`query`][]: the `views_query` plugin (`Sql`): table queue, joins,
//!   relationships, where groups, order by, entity ID fields, substitutions,
//!   the `node_access` alter; builds a `rupal_database::Select`.
//! - [`handlers`][]: field, filter, sort, relationship and area handlers of
//!   the ported plugin IDs ([`plugins::PORTED`]).
//! - [`pager`][]: `none`, `some`, `mini`, `full`.
//! - [`executable`][]: `ViewExecutable::build()`/`execute()` with the
//!   exposed input, the table click sort and the pager.
//! - [`render`][]: the render arrays of the view (`views_view`, the table
//!   style, the exposed form, the bulk form) and the views preprocess
//!   callbacks.
//! - [`controller`][]: `ViewPageController::handle()` for the
//!   `view.<id>.<display>` routes.

rupal_hook::module!("views");

pub mod ajax;
pub mod arguments;
pub mod block;
pub mod block_content;
pub mod comment;
pub mod config;
pub mod controller;
pub mod data;
pub mod date_sql;
pub mod executable;
pub mod fields;
pub mod files;
pub mod handlers;
pub mod many_to_one;
pub mod media;
pub mod pager;
pub mod permissions;
pub mod plugins;
pub mod query;
pub mod render;
pub mod render_text;
pub mod revisions;
pub mod routes;
pub mod style;
pub mod term_revision;
pub mod terms;
pub mod watchdog;
pub mod workspaces;

pub use config::{DisplayConfig, ViewConfig};
pub use executable::{ViewContext, ViewExecutable, ViewResult};

/// A public item that keeps this crate linked (`link_modules!`).
pub const MODULE: &str = "views";

/// Errors of the views module.
#[derive(Debug, thiserror::Error)]
pub enum ViewsError {
    /// The view config is not usable (missing keys, unknown display).
    #[error("view config: {0}")]
    Config(String),
    /// A handler or plugin ID that Rupal does not port yet.
    #[error("not ported: {0}")]
    NotPorted(String),
    /// A database error.
    #[error("database: {0}")]
    Database(#[from] rupal_database::Error),
}

// Config schema and default config of the module.
mod config_schema;
rupal_config::default_config!("views", include_str!("../default_config/views.yml"));

// Update registrations of the module.
pub mod help;
mod updates;
