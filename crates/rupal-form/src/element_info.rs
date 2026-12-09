//! Element info of the form element types (`#[FormElement]` plugins'
//! `getInfo()` plus the `#value_callback` that `ElementInfoManager` adds).
//!
//! The data is Rupal's declaration in `element_info_data.rs`, checked against PHP by `tests/element_info.rs`.

use rupal_php_compat::val::Val;
use rupal_php_compat::{PhpArray, Value};
use rupal_render::ElementInfoManager;

use crate::element_info_data::ELEMENT_INFO;

/// The form element types, in the order of the declaration.
pub fn types() -> Vec<(String, PhpArray)> {
    ELEMENT_INFO
        .pairs()
        .iter()
        .map(|(k, v): &(&str, Val)| ((*k).to_owned(), v.to_array()))
        .collect()
}

/// Registers the form element types (replaces the core `container` entry:
/// same data).
pub fn register(info: &mut ElementInfoManager) {
    for (name, data) in types() {
        info.register(&name, data);
    }
    crate::entity_elements::register_info(info);
    crate::admin_elements::register_info(info);
    crate::vertical_tabs::register_info(info);
    crate::field_ui_table::register_info(info);
}

/// `default_admin`'s `hook_element_info_alter()` (`ThemeHooks::elementInfoAlter()`):
/// a `container` pre-render first. The callback itself is a no-op for
/// elements without a `#group` of the node form sidebar.
pub fn default_admin_alter(info: &mut ElementInfoManager) {
    crate::admin_elements::default_admin_alter(info);
    crate::vertical_tabs::default_admin_alter(info);
    info.alter(|types| {
        if let Some(container) = types.get_mut("container") {
            let mut list = PhpArray::new();
            list.push(Value::str(DEFAULT_ADMIN_CONTAINER));
            if let Some(Value::Array(old)) = container.get("#pre_render") {
                for (_, v) in old.iter() {
                    list.push(v.clone());
                }
            }
            container.insert("#pre_render", Value::Array(list));
        }
    });
}

/// `Drupal\default_admin\Hook\ThemeHooks::container`.
pub const DEFAULT_ADMIN_CONTAINER: &str = "Drupal\\default_admin\\Hook\\ThemeHooks::container";
