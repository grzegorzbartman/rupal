//! Rupal port of the Drupal core module `node`, view part (milestone M2, `docs/guides/modules/node.md`).
//!
//! - [`controller`][]: `EntityViewController::view()` for `_entity_view`
//!   routes (`entity.node.canonical`) with `buildTitle()` and the canonical
//!   and shortlink head links; the entity title callback.
//! - [`view`][]: loading a node and what its page shows (author, terms,
//!   files, displays), `NodeViewBuilder` (`EntityViewBuilder::view()`,
//!   `buildComponents()` with the `links` lazy builder).
//! - [`theme`][]: `NodeThemeHooks::preprocessNode()`,
//!   `preprocessFieldNode()`, `preprocessHtml()`, the user module's
//!   `preprocessUser()`/`preprocessUsername()` for real accounts,
//!   `DatePreprocess::preprocessTime()`, `NodeViewBuilder::renderLinks()`,
//!   `Link::preRenderLinks()`.
//! - [`list`][]: node's `RouteSubscriber` (`/admin/content` lists nodes)
//!   and `NodeListBuilder` (`entity_list.node`, a site without views).

rupal_hook::module!("node");

pub mod actions;
pub mod controller;
pub mod form;
pub mod help;
pub mod hook_theme;
pub mod list;
pub mod node_type;
pub mod rebuild;
pub mod revisions;
pub mod theme;
pub mod tokens;
pub mod translation;
pub mod updates;
pub mod view;

rupal_form::declare_form_alter! {
    /// `hook_form_node_form_alter()` (base form ID `node_form`). The form
    /// object is [`form::NodeForm`] (`args.form_object::<NodeForm>()`).
    pub struct FormNodeFormAlter: "form_node_form_alter";
}

rupal_form::declare_form_alter! {
    /// `hook_form_node_type_form_alter()`. The form object is
    /// [`node_type::NodeTypeForm`].
    pub struct FormNodeTypeFormAlter: "form_node_type_form_alter";
}

/// A public item that keeps this crate linked (`link_modules!`).
pub const MODULE: &str = "node";

// Config schema and default config of the module.
mod config_schema;
rupal_config::default_config!("node", include_str!("../default_config/node.yml"));

/// `NodeAdminRouteSubscriber::onConfigSave()`: `use_admin_theme`.
fn node_settings_need_router_rebuild(
    name: &str,
    old: Option<&rupal_php_compat::Value>,
    new: Option<&rupal_php_compat::Value>,
) -> bool {
    name == "node.settings"
        && rupal_page::hooks::RouterRebuildConfig::is_changed("use_admin_theme", old, new)
}

inventory::submit! {
    rupal_page::hooks::RouterRebuildConfig {
        module: "node",
        prefixes: &["node.settings"],
        needs: node_settings_need_router_rebuild,
    }
}
