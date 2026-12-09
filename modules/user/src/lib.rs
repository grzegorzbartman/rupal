//! Rupal port of the Drupal core module `user` (first part, `docs/guides/modules/user.md`).
//!
//! - [`controllers`]: the routes `user.login` (`UserLoginForm`), `user.pass`
//!   (`UserPasswordForm`), `user.logout.confirm` (`UserLogoutConfirm`),
//!   `user.logout` and `user.page` (`UserController`), and
//!   `entity.user.canonical` (`EntityViewController` with the `full` view
//!   mode, [`view`]).
//! - [`block`]: the `user_login_block` plugin (`UserLoginBlock`).
//! - [`logout`]: `UserLogoutConfirm` and `LogoutFinalizer`.
//! - [`forms`]: running a form with the services of a request.
//! - [`list`]: `UserListBuilder` (`entity_list.user`, `/admin/people` without
//!   views).
//!
//! The form classes `user_login_form` and `user_pass` are in rupal-form
//! (`rupal_form::user`).

rupal_hook::module!("user");

pub mod account_form;
pub mod block;
pub mod cancel;
pub mod controllers;
pub mod help;
pub mod hook_theme;
pub mod list;
pub mod log;
pub mod logout;
pub mod mail;
pub mod permissions;
pub mod reset;
pub mod roles;
pub mod settings_forms;
pub mod tokens;
pub mod updates;
pub mod view;

use rupal_page::hooks::{RenderSetup, RenderSetupArgs};

/// Registers the preprocess callbacks of the user module (they replace the
/// `preprocessUser` that modules/node registers for node pages: `user` runs
/// after `node` in module order).
#[rupal_hook::hook(RenderSetup)]
pub fn render_setup(args: &mut RenderSetupArgs<'_>) {
    view::register_preprocess(args.preprocess, args.ctx);
}

// Config schema and default config of the module.
mod config_schema;
rupal_config::default_config!("user", include_str!("../default_config/user.yml"));
