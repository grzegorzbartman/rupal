//! PHP data compatibility for Rupal.
//!
//! Drupal stores PHP `serialize()` data in the `config` table, in some field
//! columns (`link` options, `map` fields, Layout Builder sections) and in
//! runtime tables (`key_value`, `cache_*`).6
//! say which data Rupal keeps in PHP format.
//!
//! - [`unserialize`] / [`unserialize_with`] parse bytes into a [`Value`].
//!   Objects need a [`ClassAllowlist`]; unknown classes are an error.
//! - [`serialize`] writes a [`Value`] back. For PHP output, the round trip
//!   is byte-exact (golden fixtures in `tests/fixtures/`).
//!
//! PHP references (`R:`, `r:`) are kept as slot numbers. They are not resolved.
//!
//! [`val`]: PHP values declared in Rust source ([`val::Val`], constant data).

mod serialize;
mod settings_php;
mod unserialize;
pub mod val;
mod value;

pub use serialize::{float_to_string, format_php_float, serialize};
pub use settings_php::{SettingsPhp, Skipped, read_settings_php};
pub use unserialize::{
    ClassAllowlist, UnserializeError, UnserializeOptions, unserialize, unserialize_with,
};
pub use value::{ArrayKey, AsArrayKey, ClassName, KeyRef, PhpArray, PhpObject, Value};
