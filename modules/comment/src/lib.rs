//! Rupal port of the Drupal core module `comment` (`docs/guides/modules/comment.md`).
//!
//! - [`item`]: the `comment` field type (`CommentItem`, `CommentingStatus`).
//! - [`statistics`]: comment threads and `CommentStatistics::update()`.
//! - [`form`]: `CommentForm` on the shared `ContentEntityForm`
//!   (rupal-entity-form): post and reply (`comment.reply`), edit
//!   (`entity.comment.edit_form`), the delete form and `comment.approve`.
//! - [`view`]: the `comment_default` formatter, comment links and form.
//! - [`widget`]: the `comment_default` widget (comment settings on the
//!   host's form).
//!
//! The entity type (`comment`) and its access handler are in rupal-entity
//! (`checkFieldAccess()` is not ported: the form widgets are `subject` and
//! `comment_body`); `hook_schema()`/`hook_install()` in rupal-installer;
//! `hook_entity_insert()` (statistics rows of new hosts) in rupal-entity's
//! `post_save()`, `hook_entity_predelete()` in
//! `rupal_entity_form::delete_entity()`; the permalink
//! (`CommentController::commentPermalink()`) in rupal-http; the admin view
//! (`views.view.comment`) in the views crate. The comment types UI is
//! [`types`]; the preview and the bulk actions ([`actions`])

rupal_hook::module!("comment");

pub mod actions;
pub mod form;
pub mod item;
pub mod statistics;
pub mod types;
pub mod user_cancel;
pub mod view;
pub mod widget;

use rupal_php_compat::{PhpArray, Value};

/// A public item that keeps this crate linked (`link_modules!`).
pub const MODULE: &str = "comment";

pub(crate) fn arr(pairs: &[(&str, Value)]) -> PhpArray {
    rupal_entity_form::arr(pairs)
}

pub(crate) fn list(items: &[&str]) -> Value {
    rupal_form::php::list(items)
}

pub(crate) fn setup(e: impl std::fmt::Display) -> rupal_page::PageError {
    rupal_page::PageError::Setup(e.to_string())
}

pub(crate) fn form_err(e: impl std::fmt::Display) -> rupal_form::FormError {
    rupal_form::FormError::Database(e.to_string())
}

// Config schema and default config of the module.
mod config_schema;
rupal_config::default_config!("comment", include_str!("../default_config/comment.yml"));

// Update registrations of the module.
pub mod help;
mod updates;
