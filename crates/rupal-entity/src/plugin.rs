//! The field and validation plugin types: `FieldType`,
//! `FieldFormatter` and `Constraint`. Each is a Rust type named like the
//! Drupal attribute class, with a typed definition struct. The field widget
//! plugin type is `rupal_field::widget::FieldWidget` (it needs the field
//! definitions of rupal-field for `formElement()`).
//!
//! The instance traits are small for now: the Form API (phase 4), the render
//! pipeline (phase 4) and TypedData validation (phase 3) add methods.
//! `Constraint` is defined in `rupal-typed-data` and re-exported here.

use crate::field::{FieldTypeDefinition, RawItem};
use rupal_php_compat::PhpArray;
use std::borrow::Cow;
use std::fmt;

/// A field item made by the field type manager (Drupal `FieldItemInterface`).
pub trait FieldItem: fmt::Debug {
    /// `isEmpty()`.
    fn is_empty(&self) -> bool;
    /// The stored values (`getValue()`).
    fn to_raw(&self) -> RawItem;
}

rupal_plugin::declare_plugin_type! {
    /// Field types (`plugin.manager.field.field_type`, attribute `#[FieldType]`).
    /// Configuration: the stored values of one item.
    pub struct FieldType: "field.field_type" {
        definition = FieldTypeDefinition;
        instance = dyn FieldItem;
        configuration = RawItem;
    }
}

/// The configuration of a widget or formatter (Drupal: `settings`,
/// `third_party_settings`, `label`, `view_mode` of a display component).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct DisplayConfiguration {
    /// `settings`, as stored in config. Missing keys take the plugin defaults.
    pub settings: PhpArray,
    /// `third_party_settings`
    pub third_party_settings: PhpArray,
    /// `label` (formatters: `above`, `inline`, `hidden`, ...).
    pub label: String,
    /// `view_mode` or `form_mode`.
    pub view_mode: String,
}

/// The definition of a formatter (attribute `#[FieldFormatter]`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FieldFormatterDefinition {
    /// `label`
    pub label: Cow<'static, str>,
    /// `description`
    pub description: Cow<'static, str>,
    /// `field_types`
    pub field_types: &'static [&'static str],
    /// `weight`
    pub weight: Option<i32>,
}

impl FieldFormatterDefinition {
    /// Defaults of the attribute fields; use with `..FieldFormatterDefinition::DEFAULT`.
    pub const DEFAULT: Self = Self {
        label: Cow::Borrowed(""),
        description: Cow::Borrowed(""),
        field_types: &[],
        weight: None,
    };
}

/// A formatter instance (Drupal `FormatterInterface`).
pub trait Formatter: fmt::Debug {
    /// `settingsSummary()`.
    fn settings_summary(&self) -> Vec<String>;
}

rupal_plugin::declare_plugin_type! {
    /// Field formatters (`plugin.manager.field.formatter`, attribute `#[FieldFormatter]`).
    pub struct FieldFormatter: "field.formatter" {
        definition = FieldFormatterDefinition;
        instance = dyn Formatter;
        configuration = DisplayConfiguration;
    }
}

// The `Constraint` plugin type lives in `rupal-typed-data` (phase 3); the
// re-export keeps `rupal_entity::plugin::Constraint` working for modules.
pub use rupal_typed_data::{Constraint, ConstraintDefinition, ConstraintPlugin};
