//! Rupal port of the Drupal core module `media_library` (`docs/guides/modules/media_library.md`).
//!
//! - [`widget`]: the `media_library_widget` field widget
//!   (`MediaLibraryWidget::formElement()`, `massageFormValues()`,
//!   `preRenderWidget()`).
//! - The theme hooks of `MediaLibraryThemeHooks::theme()`
//!   (`media__media_library`, `media_library_wrapper`, `media_library_item`)
//!   with their preprocess callbacks, `preprocessMedia()` of the
//!   `media_library` view mode, and the default_admin preprocess hooks of
//!   the widget templates.
//!
//! `media_library_install()` writes config only on a standard site (the
//! profile ships the `media_library` displays). Not ported: see the guide.

rupal_hook::module!("media_library");

pub mod add;
pub mod open;
pub mod select;
pub mod settings_form;
pub mod state;
pub mod ui;
pub mod widget;

use rupal_page::hooks::{RenderSetup, RenderSetupArgs};
use rupal_php_compat::{PhpArray, Value};
use rupal_theme::hook_theme::{ExtensionTheme, ThemeHookDef};

/// A public item that keeps this crate linked (`link_modules!`).
pub const MODULE: &str = "media_library";

const PREPROCESS_WRAPPER: &str =
    "Drupal\\media_library\\Hook\\MediaLibraryThemeHooks:preprocessMediaLibraryWrapper";
const PREPROCESS_ITEM: &str =
    "Drupal\\media_library\\Hook\\MediaLibraryThemeHooks:preprocessMediaLibraryItem";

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

rupal_theme::register_extension_theme!(module "media_library", registration);

/// What the media_library module adds to the theme registry.
pub fn registration() -> ExtensionTheme {
    ExtensionTheme {
        hooks: vec![
            ThemeHookDef::new("media__media_library").base_hook("media"),
            ThemeHookDef::new("media_library_wrapper")
                .render_element("element")
                .initial_preprocess(PREPROCESS_WRAPPER),
            ThemeHookDef::new("media_library_item")
                .render_element("element")
                .initial_preprocess(PREPROCESS_ITEM),
        ],
        preprocess: vec![
            "preprocess_media".into(),
            "preprocess_views_view_fields".into(),
            "preprocess_views_view__media_library".into(),
        ],
        registry_alter: None,
    }
}

/// `$variables[$key]['#attributes']['class'][] = $class` on a render array
/// variable (or on `$variables['attributes']` with `key` empty).
fn add_class(target: &mut PhpArray, class: &str) {
    let mut attrs = match target.get("#attributes") {
        Some(Value::Array(a)) => a.clone(),
        _ => PhpArray::new(),
    };
    push_class(&mut attrs, class);
    target.insert("#attributes", Value::Array(attrs));
}

fn push_class(attrs: &mut PhpArray, class: &str) {
    let mut l = match attrs.get("class") {
        Some(Value::Array(a)) => a.clone(),
        Some(Value::String(s)) => {
            let mut l = PhpArray::new();
            l.push(Value::String(s.clone()));
            l
        }
        _ => PhpArray::new(),
    };
    l.push(Value::str(class));
    attrs.insert("class", Value::Array(l));
}

/// `$variables[$var][$child]['#attributes']['class'][] = ...` when the child
/// is set.
fn child_classes(v: &mut PhpArray, var: &str, child: &str, classes: &[&str]) {
    let Some(Value::Array(mut holder)) = v.get(var).cloned() else {
        return;
    };
    let Some(Value::Array(mut el)) = holder.get(child).cloned() else {
        return;
    };
    for c in classes {
        add_class(&mut el, c);
    }
    holder.insert(child, Value::Array(el));
    v.insert(var, Value::Array(holder));
}

/// `$variables['attributes']['class'][] = $class` (attributes as an array
/// or an `Attribute` object value).
fn attributes_class(v: &mut PhpArray, class: &str) {
    let mut attrs = match v.get("attributes") {
        Some(Value::Array(a)) => a.clone(),
        Some(other) => rupal_theme::values::attribute_array(other).unwrap_or_default(),
        None => PhpArray::new(),
    };
    push_class(&mut attrs, class);
    v.insert("attributes", Value::Array(attrs));
}

fn element(v: &PhpArray) -> PhpArray {
    match v.get("element") {
        Some(Value::Array(a)) => a.clone(),
        _ => PhpArray::new(),
    }
}

/// The preprocess callbacks of the module and of the default_admin widget
/// templates, and `preRenderWidget()`.
#[rupal_hook::hook(RenderSetup)]
pub fn render_setup(args: &mut RenderSetupArgs<'_>) {
    if !args.ctx.module_exists("media_library") {
        return;
    }
    args.callbacks
        .pre_render(widget::PRE_RENDER_WIDGET, |el, _| {
            widget::pre_render_widget(el)
        });
    args.preprocess
        .register(PREPROCESS_WRAPPER, |v, _| {
            let el = element(v);
            v.insert("menu", el.get("menu").cloned().unwrap_or(Value::Null));
            v.insert("content", el.get("content").cloned().unwrap_or(Value::Null));
        })
        .register(PREPROCESS_ITEM, |v, _| {
            let el = element(v);
            let mut content = match v.get("content") {
                Some(Value::Array(c)) => c.clone(),
                _ => PhpArray::new(),
            };
            for (k, child) in el.iter() {
                if !k.to_php_string().starts_with(b"#") {
                    content.insert(k.clone(), child.clone());
                }
            }
            v.insert("content", Value::Array(content));
        })
        // MediaLibraryThemeHooks::preprocessMedia().
        .register("media_library_preprocess_media", |v, _| {
            let view_mode = v
                .get("view_mode")
                .and_then(rupal_typed_data::php::to_string)
                .unwrap_or_default();
            if view_mode != "media_library" {
                return;
            }
            let (id, published) = match v.get("media") {
                Some(Value::Object(o)) => {
                    let methods = match o.props.get(rupal_theme::values::TWIG_METHODS) {
                        Some(Value::Array(m)) => m.clone(),
                        _ => PhpArray::new(),
                    };
                    (
                        methods
                            .get("id")
                            .and_then(rupal_typed_data::php::to_string)
                            .unwrap_or_default(),
                        methods
                            .get("isPublished")
                            .is_some_and(rupal_typed_data::php::to_bool),
                    )
                }
                _ => (String::new(), false),
            };
            v.insert("url", Value::str(&format!("/media/{id}/edit")));
            for key in ["preview_attributes", "metadata_attributes"] {
                if !v.contains_key(key) {
                    v.insert(key, rupal_theme::values::attribute_value(PhpArray::new()));
                }
            }
            v.insert("status", Value::Bool(published));
        })
        // default_admin PreprocessHooks::preprocessFieldsetMediaLibraryWidget().
        .register(
            "default_admin_preprocess_fieldset__media_library_widget",
            |v, _| {
                child_classes(
                    v,
                    "prefix",
                    "weight_toggle",
                    &[
                        "action-link",
                        "action-link--extrasmall",
                        "action-link--icon-show",
                        "media-library-widget__toggle-weight",
                    ],
                );
                child_classes(v, "suffix", "open_button", &["media-library-open-button"]);
            },
        )
        .register(
            "default_admin_preprocess_container__media_library_widget_selection",
            |v, _| attributes_class(v, "media-library-selection"),
        )
        .register(
            "default_admin_preprocess_media_library_item__widget",
            |v, _| {
                attributes_class(v, "media-library-item");
                child_classes(
                    v,
                    "content",
                    "remove_button",
                    &["media-library-item__remove", "icon-link"],
                );
            },
        );
}

// Config schema and default config of the module.
mod config_schema;
rupal_config::default_config!(
    "media_library",
    include_str!("../default_config/media_library.yml")
);

// Update registrations of the module.
pub mod help;
mod updates;
