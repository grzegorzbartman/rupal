//! Rupal port of the Drupal core module `media` (`docs/guides/modules/media.md`).
//!
//! - [`view`]: the media view builder (`EntityViewBuilder` for media), the
//!   `media` theme hook with its preprocess and suggestions, and the lazy
//!   builder of the `entity_reference_entity_view` formatter (rupal-field)
//!   for media targets.
//!
//! The entity type (`media`) is generated into rupal-entity
//! (`definitions.rs`, golden `tests/fixtures/definitions_media.json`), its
//! access handler is `rupal_entity::access` (`MediaAccessControlHandler`);
//! `media_install()` is in rupal-installer, the entity routes are
//! `crates/rupal-extension/src/defs/media.rs` (dynamic routes).
//! - [`media_form`]: `MediaForm` add/edit and `Media::prepareSave()`.
//! - [`oembed`]: the oEmbed provider database, resources and thumbnails of
//!   the `oembed:video` source.
//!
//! - [`type_form`]: `MediaTypeForm` (add and edit).

rupal_hook::module!("media");

pub mod filter_preview;
pub mod form;
pub mod iframe;
pub mod media_form;
pub mod oembed;
pub mod revision;
pub mod settings_form;
pub mod type_delete;
pub mod type_form;
pub mod types;
pub mod view;

use rupal_php_compat::{PhpArray, Value};

/// A public item that keeps this crate linked (`link_modules!`).
pub const MODULE: &str = "media";

pub(crate) fn arr(pairs: &[(&str, Value)]) -> PhpArray {
    let mut a = PhpArray::new();
    for (k, v) in pairs {
        a.insert(*k, v.clone());
    }
    a
}

pub(crate) fn list(items: &[&str]) -> Value {
    let mut a = PhpArray::new();
    for i in items {
        a.push(Value::str(i));
    }
    Value::Array(a)
}

// Config schema and default config of the module.
mod config_schema;
rupal_config::default_config!("media", include_str!("../default_config/media.yml"));

// Update registrations of the module.
pub mod help;
mod updates;

/// `MediaConfigSubscriber::onSave()`: `standalone_url`.
fn media_settings_need_router_rebuild(
    name: &str,
    old: Option<&rupal_php_compat::Value>,
    new: Option<&rupal_php_compat::Value>,
) -> bool {
    name == "media.settings"
        && rupal_page::hooks::RouterRebuildConfig::is_changed("standalone_url", old, new)
}

inventory::submit! {
    rupal_page::hooks::RouterRebuildConfig {
        module: "media",
        prefixes: &["media.settings"],
        needs: media_settings_need_router_rebuild,
    }
}
