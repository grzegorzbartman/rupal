//! Rupal Form API (`Drupal\Core\Form`, Drupal 12.0.0-rc1).
//!
//! - [`FormBuilder`]: `getForm()`, `buildForm()`, `submitForm()`
//!   (programmatic), `prepareForm()` (build ID, CSRF token element, form ID,
//!   `#action` placeholder), `processForm()` (`doBuildForm()`: element info,
//!   `#tree`/`#parents`/`#array_parents`, input and value callbacks,
//!   `#process`, triggering element by button `#name`/`#value`), validation
//!   (`FormValidator`), submission and redirect (`FormSubmitter`), rebuild and
//!   the form cache (`key_value_expire`, collections `form` and `form_state`,
//!   Rust format).
//! - [`FormState`]: values, input, storage, errors, flags.
//! - [`elements`] and [`element_info`]: the core form element types.
//! - [`user`]: `user_login_form` and `user_pass`.
//! - [`theme`]: preprocess callbacks of the form theme hooks.
//! - [`alter`]: `hook_form_alter()` and the form-specific alters as typed
//!   hooks, then the active theme's alters.
//!
//! See `docs/guides/form.md`.

pub mod admin_elements;
pub mod ajax;
pub mod alter;
pub mod builder;
pub mod datelist;
pub mod element_info;
mod element_info_data;
pub mod elements;
pub mod entity_elements;
pub mod error_handler;
pub mod field_ui_table;
pub mod php;
pub mod state;
pub mod theme;
pub mod timezone;
pub mod user;
pub mod vertical_tabs;

pub use alter::{FormAlter, FormAlterArgs};
pub use builder::{
    AjaxBuildResult, BuildContext, BuildResult, Csrf, FormBuilder, FormCache, FormCallbacks,
    FormContext, FormInterface, FormRequest, Input, KeyValueWrite, MemoryMessenger, Messenger,
    SessionMessenger,
};
pub use state::{FileDownload, FormResponse, FormState};

#[doc(hidden)]
pub use inventory as __inventory;
#[doc(hidden)]
pub use rupal_hook as __rupal_hook;

/// Form API errors (PHP exceptions).
#[derive(Debug, thiserror::Error)]
pub enum FormError {
    /// A callback name that is not registered (PHP: not callable).
    #[error("unknown form callback: {0}")]
    UnknownCallback(String),
    /// PHP `LogicException`.
    #[error("{0}")]
    Logic(String),
    /// Key/value storage.
    #[error(transparent)]
    KeyValue(#[from] rupal_keyvalue::Error),
    /// Sessions and authentication.
    #[error(transparent)]
    Session(#[from] rupal_session::Error),
    /// Database.
    #[error("database: {0}")]
    Database(String),
    /// A part of the Form API that Rupal does not have yet. The text carries
    /// rupal-page's `NOT_IMPLEMENTED_MARK`, so a caller that passes it on as a
    /// setup error still answers 501.
    #[error("rupal not implemented: {0}")]
    NotImplemented(String),
}

/// Result type of this crate.
pub type Result<T> = std::result::Result<T, FormError>;
