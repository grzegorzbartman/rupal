//! The core extensions of Drupal 12.0.0-rc1: one
//! module per extension. The first source was drafted from Drupal's YAML by
//! `scripts/drafts/defs` (once); this source is the definition now.

mod announcements_feed;
mod automated_cron;
mod basic_auth;
mod big_pipe;
mod block;
mod block_content;
mod breakpoint;
mod ckeditor5;
mod comment;
mod config;
mod config_translation;
mod content_moderation;
mod content_translation;
mod contextual;
mod datetime;
mod datetime_range;
mod dblog;
mod default_admin;
mod demo_umami;
mod demo_umami_content;
mod dynamic_page_cache;
mod editor;
mod field;
mod field_ui;
mod file;
mod filter;
mod help;
mod image;
mod inline_form_errors;
mod jsonapi;
mod language;
mod layout_builder;
mod layout_builder_expose_all_field_blocks;
mod layout_discovery;
mod link;
mod locale;
mod mailer;
mod media;
mod media_library;
mod menu_link_content;
mod menu_ui;
mod migrate;
mod migrate_drupal;
mod migrate_drupal_ui;
mod minimal;
mod mysql;
mod mysqli;
mod navigation;
mod node;
mod options;
mod package_manager;
mod page_cache;
mod path;
mod path_alias;
mod pgsql;
mod phpass;
mod responsive_image;
mod rest;
mod serialization;
mod sqlite;
mod standard;
mod stark;
mod starterkit_theme;
mod syslog;
mod system;
mod taxonomy;
mod text;
mod umami;
mod update;
mod user;
mod views;
mod views_ui;
mod workflows;
mod workspaces;
mod workspaces_ui;

/// All core extensions, sorted by machine name.
pub(crate) static CORE: &[&crate::Extension] = &[
    &announcements_feed::EXTENSION,
    &automated_cron::EXTENSION,
    &basic_auth::EXTENSION,
    &big_pipe::EXTENSION,
    &block::EXTENSION,
    &block_content::EXTENSION,
    &breakpoint::EXTENSION,
    &ckeditor5::EXTENSION,
    &comment::EXTENSION,
    &config::EXTENSION,
    &config_translation::EXTENSION,
    &content_moderation::EXTENSION,
    &content_translation::EXTENSION,
    &contextual::EXTENSION,
    &datetime::EXTENSION,
    &datetime_range::EXTENSION,
    &dblog::EXTENSION,
    &default_admin::EXTENSION,
    &demo_umami::EXTENSION,
    &demo_umami_content::EXTENSION,
    &dynamic_page_cache::EXTENSION,
    &editor::EXTENSION,
    &field::EXTENSION,
    &field_ui::EXTENSION,
    &file::EXTENSION,
    &filter::EXTENSION,
    &help::EXTENSION,
    &image::EXTENSION,
    &inline_form_errors::EXTENSION,
    &jsonapi::EXTENSION,
    &language::EXTENSION,
    &layout_builder::EXTENSION,
    &layout_builder_expose_all_field_blocks::EXTENSION,
    &layout_discovery::EXTENSION,
    &link::EXTENSION,
    &locale::EXTENSION,
    &mailer::EXTENSION,
    &media::EXTENSION,
    &media_library::EXTENSION,
    &menu_link_content::EXTENSION,
    &menu_ui::EXTENSION,
    &migrate::EXTENSION,
    &migrate_drupal::EXTENSION,
    &migrate_drupal_ui::EXTENSION,
    &minimal::EXTENSION,
    &mysql::EXTENSION,
    &mysqli::EXTENSION,
    &navigation::EXTENSION,
    &node::EXTENSION,
    &options::EXTENSION,
    &package_manager::EXTENSION,
    &page_cache::EXTENSION,
    &path::EXTENSION,
    &path_alias::EXTENSION,
    &pgsql::EXTENSION,
    &phpass::EXTENSION,
    &responsive_image::EXTENSION,
    &rest::EXTENSION,
    &serialization::EXTENSION,
    &sqlite::EXTENSION,
    &standard::EXTENSION,
    &stark::EXTENSION,
    &starterkit_theme::EXTENSION,
    &syslog::EXTENSION,
    &system::EXTENSION,
    &taxonomy::EXTENSION,
    &text::EXTENSION,
    &umami::EXTENSION,
    &update::EXTENSION,
    &user::EXTENSION,
    &views::EXTENSION,
    &views_ui::EXTENSION,
    &workflows::EXTENSION,
    &workspaces::EXTENSION,
    &workspaces_ui::EXTENSION,
];
