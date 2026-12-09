//! Rupal port of the Drupal core module `content_moderation` (`docs/guides/modules/content_moderation.md`).
//!
//! The entity type (`content_moderation_state`) is generated into
//! rupal-entity (`definitions.rs`, golden
//! `tests/fixtures/definitions_content_moderation.json`), with the unique
//! lookup key of `ContentModerationStateStorageSchema` in
//! `storage_schema.rs`. The runtime: the
//! presave/insert/update hooks and the `ModerationState` constraint in
//! `rupal_entity::moderation`, the widget in `rupal_field::widget`, the
//! entity form parts and `EntityModerationForm` in
//! `rupal_entity_form::moderation`, the latest version page in the node
//! crate (`controller.rs`).

use rupal_theme::hook_theme::{ExtensionTheme, ThemeHookDef};

rupal_hook::module!("content_moderation");

rupal_theme::register_extension_theme!(module "content_moderation", registration);

/// A public item that keeps this crate linked (`link_modules!`).
pub const MODULE: &str = "content_moderation";

/// What the content_moderation module adds to the theme registry.
pub fn registration() -> ExtensionTheme {
    ExtensionTheme {
        hooks: hook_theme(),
        preprocess: Vec::new(),
        registry_alter: None,
    }
}

/// `content_moderation_theme()`.
pub fn hook_theme() -> Vec<ThemeHookDef> {
    vec![ThemeHookDef::new("entity_moderation_form").render_element("form")]
}

// Config schema and default config of the module.
mod config_schema;
rupal_config::default_config!(
    "content_moderation",
    include_str!("../default_config/content_moderation.yml")
);

// Update registrations of the module.
pub mod help;
mod updates;
