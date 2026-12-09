//! The menu system (`docs/guides/menu.md`).
//!
//! | PHP | Rupal |
//! |---|---|
//! | `plugin.manager.menu.link` (`*.links.menu.yml`, derivers, `hook_menu_links_discovered_alter()`, static overrides) | [`links::discover`] |
//! | `MenuTreeStorage::rebuild()` | [`links::rebuild_rows`] (an empty table), [`links::write_rebuild_in_place`] (a table with rows) |
//! | `MenuLinkContent::getPluginDefinition()`, `MenuLinkContentDeriver` | [`content`] |
//! | `menu_tree` rows | [`links::load_rows`], [`tree::MenuTreeStorage`] |
//! | `MenuLinkTree::load()`, `MenuTreeParameters` | [`tree::MenuTreeStorage::load_tree`], [`tree::MenuTreeParameters`] |
//! | `DefaultMenuLinkTreeManipulators` | [`tree::check_access`], [`tree::generate_index_and_sort`], [`tree::flatten`] |
//! | `MenuActiveTrail::getActiveLink()` | [`tree::MenuTreeStorage::load_by_route`] |
//! | `plugin.manager.menu.local_task` / `local_action` | [`tasks`] |
//! | `PathBasedBreadcrumbBuilder` | [`breadcrumb::path_based`] |
//! | `SystemMenuBlock::build()`, `MenuActiveTrail::getActiveTrailIds()`, `MenuLinkTree::buildItems()` | [`block`] |
//!
//! Rendering (`MenuLinkTree::build()`, the local task and action render
//! arrays, admin blocks) lives with the page code (`rupal-page`,
//! `modules/system`), which has the theme layer.

pub mod block;
pub mod breadcrumb;
pub mod config_translation;
pub mod content;
mod derived_data;
pub mod links;
mod rebuild;
pub mod tasks;
pub mod title;
pub mod tree;

pub use links::{Extension, LinkKind, MenuLinkDefinition, MenuTreeRow};
pub use title::Title;
pub use tree::{MenuTreeParameters, MenuTreeStorage, RouteAccessChecker, Tree, TreeElement};

/// Errors of the menu system.
#[derive(Debug, thiserror::Error)]
pub enum MenuError {
    /// A `*.links.*.yml` file is invalid.
    #[error("menu YAML: {0}")]
    Yaml(String),
    /// A database error.
    #[error("menu database: {0}")]
    Database(String),
    /// Stored data is invalid.
    #[error("menu data: {0}")]
    Data(String),
    /// A part that Rupal does not have yet (access check, deriver, title
    /// callback).
    #[error("not implemented: {0}")]
    NotImplemented(String),
}
