//! Port of `Drupal\Component`: utilities with no dependency on Drupal.
//!
//! `Drupal\Component\Utility` classes are modules with free functions
//! (`Html::escape()` is [`html::escape`]). PHP static state (seen HTML IDs,
//! allowed URL protocols) is an explicit value: [`html::HtmlIds`],
//! [`url_helper::AllowedProtocols`]. PHP arrays are
//! [`rupal_php_compat::Value`] / [`rupal_php_compat::PhpArray`].
//!
//! The behavior is checked against golden fixtures from PHP Drupal 12.0.0-rc1
//! (`tests/fixtures/`). See `docs/guides/component-utility.md`.

pub mod crypt;
pub mod datetime;
pub mod diff;
pub mod gettext;
pub mod graph;
pub mod html;
mod html_dom;
mod html_entities;
pub mod nested_array;
pub mod php;
pub mod transliteration;
#[rustfmt::skip]
mod transliteration_data;
pub mod unicode;
pub mod url_helper;
pub mod uuid;
pub mod xss;
