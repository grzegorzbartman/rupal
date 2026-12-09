//! Preprocess callbacks of the form theme hooks (`FormPreprocess`) and of
//! default_admin, registered by name in rupal-theme's [`PreprocessRegistry`].

use rupal_php_compat::{ArrayKey, PhpArray, Value};
use rupal_theme::{PreprocessContext, PreprocessRegistry};

use crate::php::{self, get, to_str};

const FP: &str = "Drupal\\Core\\Form\\FormPreprocess:";

fn element(v: &PhpArray) -> PhpArray {
    php::arr(v, "element")
}

fn attributes_of(el: &PhpArray) -> PhpArray {
    php::arr(el, "#attributes")
}

/// `FormPreprocess::preprocessForm()` (`$settings['enable_html5_validation']`
/// FALSE: the default).
pub fn preprocess_form(v: &mut PhpArray, _: &PreprocessContext<'_>) {
    let el = element(v);
    let mut attrs = attributes_of(&el);
    if let Some(action) = get(&el, "#action").filter(|x| !matches!(x, Value::Null)) {
        let a = rupal_component::url_helper::strip_dangerous_protocols(
            &to_str(action),
            &rupal_render::default_filter_protocols(),
        );
        attrs.insert("action", Value::str(&a));
    }
    for (prop, attr) in [("#method", "method"), ("#id", "id")] {
        if let Some(x) = get(&el, prop).filter(|x| !matches!(x, Value::Null))
            && !php::isset(&attrs, attr)
        {
            attrs.insert(ArrayKey::str(attr), x.clone());
        }
    }
    if !php::truthy(&attrs, "accept-charset") {
        attrs.insert("accept-charset", Value::str("UTF-8"));
    }
    attrs.insert("novalidate", Value::Bool(true));
    v.insert("attributes", Value::Array(attrs));
    v.insert(
        "children",
        get(&el, "#children").cloned().unwrap_or(Value::str("")),
    );
}

/// `FormPreprocess::preprocessVerticalTabs()`.
pub fn preprocess_vertical_tabs(v: &mut PhpArray, _: &PreprocessContext<'_>) {
    let children = get(&element(v), "#children")
        .filter(|c| !rupal_render::markup::php_empty(c))
        .cloned()
        .unwrap_or(Value::str(""));
    v.insert("children", children);
}

/// `FormPreprocess::preprocessInput()`.
pub fn preprocess_input(v: &mut PhpArray, _: &PreprocessContext<'_>) {
    let el = element(v);
    let attrs = attributes_of(&el);
    // Element::setAttributes() and RenderElementBase::setAttributes() ran in
    // the element's pre-render; preprocessInput() only copies the attributes.
    v.insert("attributes", Value::Array(attrs));
    v.insert(
        "children",
        get(&el, "#children").cloned().unwrap_or(Value::str("")),
    );
}

/// `default_admin`'s `preprocessInput()`: `form-element` classes for text-like
/// inputs.
pub fn default_admin_preprocess_input(v: &mut PhpArray, _: &PreprocessContext<'_>) {
    let el = element(v);
    let ty = php::str_of(&el, "#type");
    let attr_type = php::str_of(&php::arr(v, "attributes"), "type");
    let text_types = [
        "textfield",
        "password",
        "email",
        "tel",
        "number",
        "search",
        "url",
        "date",
        "time",
        "color",
        "file",
        "entity_autocomplete",
        "path",
        "machine_name",
    ];
    if text_types.contains(&ty.as_str()) && attr_type != "hidden" {
        let attrs = php::arr_mut(v, "attributes");
        let classes = [
            "form-element".to_owned(),
            format!("form-element--type-{attr_type}"),
            format!("form-element--api-{ty}"),
        ];
        for c in classes {
            php::push(attrs, "class", Value::str(&c));
        }
    }
}

/// `default_admin`'s `preprocessFormElementPassword()`.
pub fn default_admin_preprocess_form_element_password(v: &mut PhpArray, _: &PreprocessContext<'_>) {
    let el = element(v);
    let parents = php::arr(&el, "#array_parents");
    let has = |k: &str| parents.iter().any(|(_, p)| p == &Value::str(k));
    for (key, class) in [
        ("pass1", "password-confirm__password"),
        ("pass2", "password-confirm__confirm"),
    ] {
        if has(key) {
            let attrs = php::arr_mut(v, "attributes");
            php::push(attrs, "class", Value::str(class));
        }
    }
}

/// Registers the form preprocess callbacks.
pub fn register_preprocess(r: &mut PreprocessRegistry) {
    r.register(format!("{FP}preprocessForm"), preprocess_form);
    r.register(
        "default_admin_preprocess_form_element__password",
        default_admin_preprocess_form_element_password,
    );
    r.register(format!("{FP}preprocessInput"), preprocess_input);
    r.register(
        format!("{FP}preprocessVerticalTabs"),
        preprocess_vertical_tabs,
    );
    r.register(
        "default_admin_preprocess_input",
        default_admin_preprocess_input,
    );
}
