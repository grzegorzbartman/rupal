//! Config schema of Drupal core and of the core extensions that have no
//! crate of their own, as Rust declarations. The module crates
//! declare theirs in `src/config_schema.rs`.

mod core_types;
mod datetime;
mod datetime_range;
mod default_admin;
mod field;
mod options;
mod path;
mod stark;
mod syslog;
mod text;

/// The core extensions that declare config schema (the folders with a
/// `config/schema` in Drupal 12.0.0-rc1, without `package_manager`, which is
/// out of scope). [`SchemaRegistry::installed()`](super::SchemaRegistry::installed)
/// fails when one of them is installed and its crate is not linked.
pub const SCHEMA_PROVIDERS: &[&str] = &[
    "core",
    "announcements_feed",
    "automated_cron",
    "block",
    "block_content",
    "ckeditor5",
    "comment",
    "content_moderation",
    "content_translation",
    "contextual",
    "datetime",
    "datetime_range",
    "dblog",
    "editor",
    "field",
    "field_ui",
    "file",
    "filter",
    "image",
    "jsonapi",
    "language",
    "layout_builder",
    "link",
    "locale",
    "media",
    "media_library",
    "menu_ui",
    "navigation",
    "node",
    "options",
    "path",
    "responsive_image",
    "rest",
    "syslog",
    "system",
    "taxonomy",
    "text",
    "update",
    "user",
    "views",
    "workflows",
    "workspaces",
    "default_admin",
    "stark",
];
