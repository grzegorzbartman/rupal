//! Theme hooks that page assembly invokes for the active theme
//! (`ThemeManager::alter()`), and the preprocess callbacks of `html`,
//! `form` and `input` that need the page request.
//!
//! Ported: `default_admin` (`ThemeHooks::pageAttachmentsAlter()`,
//! `PreprocessHooks::preprocessHtml()` and `::preprocessInput()`), core
//! `ThemePreprocess::preprocessHtml()`, `FormPreprocess::preprocessForm()`
//! and `::preprocessInput()`.

use std::sync::Arc;

use rupal_component::html::get_class;
use rupal_php_compat::{PhpArray, Value};
use rupal_render::markup::{markup_value, php_empty, value_as_markup};
use rupal_theme::PreprocessRegistry;
use rupal_theme::values::{attribute_array, attribute_value};

use crate::context::PageContext;
use crate::hooks::PageAttachmentsArgs;

/// `default_admin\Helper::accentColors()`.
const ACCENT_COLORS: [(&str, &str, &str); 12] = [
    ("blue", "Blue (Default)", "#015efe"),
    ("light_blue", "Light Blue", "#2f6dd0"),
    ("dark_purple", "Dark Purple", "#4300bf"),
    ("purple", "Purple", "#5b00ff"),
    ("teal", "Teal", "#0e7772"),
    ("green", "Green", "#02742d"),
    ("pink", "Pink", "#d12f70"),
    ("red", "Red", "#d8002f"),
    ("orange", "Orange", "#c55228"),
    ("yellow", "Yellow", "#966705"),
    ("neutral", "Neutral", "#111111"),
    ("custom", "Custom", "#000"),
];

fn str_value(v: Option<&Value>) -> Option<String> {
    match v? {
        Value::String(s) => Some(String::from_utf8_lossy(s).into_owned()),
        Value::Int(i) => Some(i.to_string()),
        _ => None,
    }
}

/// `default_admin\Settings::get()` for anonymous users (no user override):
/// the admin theme's settings.
fn admin_setting(ctx: &PageContext, name: &str) -> Value {
    let admin = ctx
        .config
        .string("system.theme", &["admin"])
        .unwrap_or_else(|| ctx.theme.clone());
    ctx.config
        .value(&format!("{admin}.settings"), &[name])
        .cloned()
        .unwrap_or(Value::Null)
}

/// The active theme's `hook_page_attachments_alter()`.
pub fn page_attachments_alter(ctx: &PageContext, args: &mut PageAttachmentsArgs<'_>) {
    if ctx.theme == "default_admin" {
        default_admin_page_attachments_alter(ctx, args);
    }
}

fn head_item(
    tag: &str,
    noscript: bool,
    attributes: &[(&str, &str)],
    value: Option<Value>,
    key: &str,
) -> Value {
    let mut data = PhpArray::new();
    data.insert("#tag", Value::str(tag));
    if noscript {
        data.insert("#noscript", Value::Bool(true));
    }
    let mut attrs = PhpArray::new();
    for (k, v) in attributes {
        attrs.insert(*k, Value::str(v));
    }
    data.insert("#attributes", Value::Array(attrs));
    if let Some(v) = value {
        data.insert("#value", v);
    }
    let mut item = PhpArray::new();
    item.push(Value::Array(data));
    item.push(Value::str(key));
    Value::Array(item)
}

fn default_admin_page_attachments_alter(ctx: &PageContext, args: &mut PageAttachmentsArgs<'_>) {
    let theme_path = format!("/{}", ctx.theme_path);
    let qs = &ctx.config.asset_query_string;
    args.push(
        "html_head",
        head_item(
            "link",
            true,
            &[
                ("rel", "stylesheet"),
                (
                    "href",
                    &format!("{theme_path}/css/components/dropbutton-noscript.css?{qs}"),
                ),
            ],
            None,
            "dropbutton_noscript",
        ),
    );
    args.push(
        "html_head",
        head_item(
            "link",
            true,
            &[
                ("rel", "stylesheet"),
                (
                    "href",
                    &format!("{theme_path}/css/components/views-ui-noscript.css?{qs}"),
                ),
            ],
            None,
            "views_ui_noscript",
        ),
    );
    for lib in ["init", "breadcrumb", "accent", "sticky"] {
        args.library(&format!("default_admin/{lib}"));
    }
    let mut colors = PhpArray::new();
    for (key, label, hex) in ACCENT_COLORS {
        let mut c = PhpArray::new();
        c.insert("label", markup_value(label));
        c.insert("hex", Value::str(hex));
        colors.insert(key, Value::Array(c));
    }
    let mut s = PhpArray::new();
    s.insert("dark_mode", admin_setting(ctx, "enable_dark_mode"));
    s.insert("dark_mode_class", Value::str("dark-mode"));
    s.insert("accent_colors", Value::Array(colors));
    s.insert(
        "preset_accent_color",
        admin_setting(ctx, "preset_accent_color"),
    );
    s.insert("accent_color", admin_setting(ctx, "accent_color"));
    s.insert(
        "preset_focus_color",
        admin_setting(ctx, "preset_focus_color"),
    );
    s.insert("focus_color", admin_setting(ctx, "focus_color"));
    s.insert(
        "high_contrast_mode",
        admin_setting(ctx, "high_contrast_mode"),
    );
    s.insert("high_contrast_mode_class", Value::str("high-contrast-mode"));
    s.insert(
        "show_user_theme_settings",
        admin_setting(ctx, "show_user_theme_settings"),
    );
    let mut settings = match args.attached.get("drupalSettings") {
        Some(Value::Array(a)) => a.clone(),
        _ => PhpArray::new(),
    };
    settings.insert("defaultAdmin", Value::Array(s.clone()));
    settings.insert("gin", Value::Array(s));
    args.attached
        .insert("drupalSettings", Value::Array(settings));
    let dark = str_value(Some(&admin_setting(ctx, "enable_dark_mode")))
        .unwrap_or_else(|| "unknown".into());
    // FormattableMarkup('{ "defaultAdminDarkMode": "@value" }'): @ escapes.
    let value = format!(
        "{{ \"defaultAdminDarkMode\": \"{}\" }}",
        rupal_component::html::escape(&dark)
    );
    args.push(
        "html_head",
        head_item(
            "script",
            false,
            &[
                ("type", "application/json"),
                ("id", "default-admin-setting-dark_mode"),
            ],
            Some(markup_value(&value)),
            "default_admin_dark_mode",
        ),
    );
}

pub(crate) fn attrs_of(v: &PhpArray, key: &str) -> PhpArray {
    v.get(key).and_then(attribute_array).unwrap_or_default()
}

pub(crate) fn element_of(v: &PhpArray, key: &str) -> PhpArray {
    match v.get(key) {
        Some(Value::Array(a)) => a.clone(),
        _ => PhpArray::new(),
    }
}

pub(crate) fn push_class(attrs: &mut PhpArray, class: &str) {
    match attrs.get_mut("class") {
        Some(Value::Array(a)) => {
            a.push(Value::str(class));
        }
        _ => {
            let mut a = PhpArray::new();
            a.push(Value::str(class));
            attrs.insert("class", Value::Array(a));
        }
    }
}

/// `FieldPreprocess::preprocessFieldMultipleValueForm()`: the children of a
/// single-value widget, or the table of a multiple-value widget (a
/// draggable row for each delta with its `_weight` in an "Order" column and
/// its `_actions` in their own column, the "Add another item" button, the
/// description). `default_admin`'s preprocess changes the header label
/// classes (`default_admin` is the active admin theme of the forms that
/// use it; `default_admin` is `true` for it).
fn preprocess_field_multiple_value_form(
    v: &mut PhpArray,
    pctx: &rupal_theme::preprocess::PreprocessContext<'_>,
    default_admin: bool,
) {
    let element = element_of(v, "element");
    let multiple = element
        .get("#cardinality_multiple")
        .is_some_and(|m| !php_empty(m));
    v.insert("multiple", Value::Bool(multiple));
    let attributes = element_of(&element, "#attributes");
    v.insert("attributes", Value::Array(attributes.clone()));
    if !multiple {
        let mut elements = PhpArray::new();
        for key in rupal_form::php::children(&element, true) {
            if let Some(child) = element.get(key) {
                elements.push(child.clone());
            }
        }
        v.insert("elements", Value::Array(elements));
        return;
    }
    let field_name = element
        .get("#field_name")
        .map(crate::context::php_text)
        .unwrap_or_default();
    let table_id = pctx.unique_id(&format!("{field_name}_values"));
    // Using the table ID allows nested content with the same field names.
    let order_class = format!("{table_id}-delta-order");
    let mut header_classes = vec!["label"];
    if element.get("#required").is_some_and(|r| !php_empty(r)) {
        header_classes.extend(["js-form-required", "form-required"]);
    }
    if default_admin {
        // default_admin: removeClass('label'), addClass(...).
        header_classes.retain(|c| *c != "label");
        header_classes.extend(["form-item__label", "form-item__label--multiple-value-form"]);
    }
    let mut header_attributes = PhpArray::new();
    let mut classes = PhpArray::new();
    for c in header_classes {
        classes.push(Value::str(c));
    }
    header_attributes.insert("class", Value::Array(classes));
    let mut h4 = PhpArray::new();
    h4.insert("#type", Value::str("html_tag"));
    h4.insert("#tag", Value::str("h4"));
    h4.insert(
        "#value",
        element.get("#title").cloned().unwrap_or(Value::Null),
    );
    // PHP passes an `Attribute` object; html_tag renders the array alike.
    h4.insert("#attributes", Value::Array(header_attributes));
    let mut label_cell = PhpArray::new();
    label_cell.insert("data", Value::Array(h4));
    label_cell.insert("colspan", Value::Int(2));
    label_cell.insert("class", string_list(&["field-label"]));
    let mut header = PhpArray::new();
    header.push(Value::Array(label_cell));
    header.push(Value::Array(PhpArray::new()));
    header.push(markup_value(&rupal_string_translation::translate(
        "Order",
        "Sort order",
    )));
    // Sort the items by `['_weight']['#value']` (after a preview or a
    // failed validation).
    let mut items: Vec<PhpArray> = Vec::new();
    let mut button = Value::Array(PhpArray::new());
    for key in rupal_form::php::children(&element, false) {
        let Some(child) = element.get(key.clone()) else {
            continue;
        };
        if rupal_form::php::key_str(&key) == "add_more" {
            button = child.clone();
        } else if let Value::Array(item) = child {
            items.push(item.clone());
        }
    }
    let weight = |item: &PhpArray| -> i64 {
        match item.get("_weight") {
            Some(Value::Array(w)) => w.get("#value").map_or(0, |v| {
                crate::context::php_text(v).trim().parse().unwrap_or(0)
            }),
            _ => 0,
        }
    };
    items.sort_by_key(|item| weight(item));
    let mut rows = PhpArray::new();
    for mut item in items {
        let mut delta_element = match item.remove("_weight") {
            Some(Value::Array(w)) => w,
            _ => PhpArray::new(),
        };
        let mut wattrs = element_of(&delta_element, "#attributes");
        wattrs.insert("class", string_list(&[&order_class]));
        delta_element.insert("#attributes", Value::Array(wattrs));
        // Actions in a column of their own.
        let actions = item
            .remove("_actions")
            .unwrap_or(Value::Array(PhpArray::new()));
        let cell = |data: Value, class: Option<&str>| {
            let mut c = PhpArray::new();
            c.insert("data", data);
            if let Some(class) = class {
                c.insert("class", string_list(&[class]));
            }
            Value::Array(c)
        };
        let mut cells = PhpArray::new();
        cells.push(cell(Value::str(""), Some("field-multiple-drag")));
        cells.push(cell(Value::Array(item), None));
        cells.push(cell(actions, None));
        cells.push(cell(Value::Array(delta_element), Some("delta-order")));
        let mut row = PhpArray::new();
        row.insert("data", Value::Array(cells));
        row.insert("class", string_list(&["draggable"]));
        rows.push(Value::Array(row));
    }
    let mut table_attrs = PhpArray::new();
    table_attrs.insert("id", Value::str(&table_id));
    table_attrs.insert("class", string_list(&["field-multiple-table"]));
    let mut drag = PhpArray::new();
    drag.insert("action", Value::str("order"));
    drag.insert("relationship", Value::str("sibling"));
    drag.insert("group", Value::str(&order_class));
    let mut tabledrag = PhpArray::new();
    tabledrag.push(Value::Array(drag));
    let description = element
        .get("#description")
        .filter(|d| !php_empty(d))
        .cloned();
    if description.is_some()
        && let Some(described_by) = attributes.get("aria-describedby")
    {
        table_attrs.insert("aria-describedby", described_by.clone());
    }
    // A template variable gets no element defaults: Table::preRenderTable()
    // here.
    let mut table = PhpArray::new();
    table.insert("#type", Value::str("table"));
    table.insert("#header", Value::Array(header));
    table.insert("#rows", Value::Array(rows));
    table.insert("#attributes", Value::Array(table_attrs));
    table.insert("#tabledrag", Value::Array(tabledrag));
    table.insert("#theme", Value::str("table"));
    table.insert("#responsive", Value::Bool(true));
    table.insert("#sticky", Value::Bool(false));
    table.insert("#pre_render", Value::Array(PhpArray::new()));
    table.insert("#defaults_loaded", Value::Bool(true));
    let table = rupal_form::admin_elements::pre_render_table(table);
    v.insert("table", Value::Array(table));
    v.insert("button", button);
    if let Some(content) = description {
        let mut d = PhpArray::new();
        let mut da = PhpArray::new();
        if let Some(id) = attributes.get("aria-describedby") {
            da.insert("id", id.clone());
        }
        d.insert("attributes", attribute_value(da));
        d.insert("content", content);
        v.insert("description", Value::Array(d));
    }
    if default_admin {
        v.insert(
            "disabled",
            Value::Bool(element.get("#disabled").is_some_and(|d| !php_empty(d))),
        );
    }
}

/// A PHP list of strings.
fn string_list(items: &[&str]) -> Value {
    let mut a = PhpArray::new();
    for i in items {
        a.push(Value::str(i));
    }
    Value::Array(a)
}

/// `Element::setAttributes($element, $map)` on a PHP element array.
fn element_set_attributes(element: &mut PhpArray, names: &[&str]) {
    let mut attrs = element_of(element, "#attributes");
    for name in names {
        if let Some(v) = element.get(format!("#{name}").as_str())
            && !matches!(v, Value::Null)
            && !attrs.contains_key(*name)
        {
            attrs.insert(*name, v.clone());
        }
    }
    element.insert("#attributes", Value::Array(attrs));
}

/// `RenderElementBase::setAttributes($element, $class)`.
fn base_set_attributes(element: &mut PhpArray, classes: &[&str]) {
    let mut attrs = element_of(element, "#attributes");
    for c in classes {
        push_class(&mut attrs, c);
    }
    if element.get("#required").is_some_and(|r| !php_empty(r)) {
        push_class(&mut attrs, "required");
        attrs.insert("required", Value::str("required"));
    }
    if element.get("#errors").is_some_and(|e| !php_empty(e)) {
        push_class(&mut attrs, "error");
        attrs.insert("aria-invalid", Value::str("true"));
    }
    element.insert("#attributes", Value::Array(attrs));
}

/// `form_select_options()`.
fn form_select_options(element: &PhpArray, choices: &PhpArray) -> Value {
    let value = element.get("#value");
    let mut out = PhpArray::new();
    for (k, choice) in choices.iter() {
        let key = String::from_utf8_lossy(&k.to_php_string()).into_owned();
        if key.starts_with('#') {
            continue;
        }
        let mut option = PhpArray::new();
        match choice {
            Value::Array(group) => {
                option.insert("type", Value::str("optgroup"));
                option.insert("label", Value::str(&key));
                option.insert("options", form_select_options(element, group));
            }
            _ => {
                let selected = match value {
                    Some(Value::Array(vs)) => {
                        vs.iter().any(|(_, v)| crate::context::php_text(v) == key)
                    }
                    Some(v) => crate::context::php_text(v) == key,
                    None => false,
                };
                option.insert("selected", Value::Bool(selected));
                option.insert("type", Value::str("option"));
                option.insert("value", Value::str(&key));
                option.insert("label", choice.clone());
            }
        }
        out.push(Value::Array(option));
    }
    Value::Array(out)
}

/// Registers the form element preprocess callbacks of entity forms
/// (`FormPreprocess::preprocessTextarea()`, `::preprocessSelect()`,
/// `DatePreprocess::preprocessDatetimeForm()`, `::preprocessDatetimeWrapper()`
/// and default_admin's `preprocessSelect()`).
fn register_form_element_preprocess(registry: &mut PreprocessRegistry) {
    registry.register(
        "Drupal\\Core\\Form\\FormPreprocess:preprocessTextArea",
        |v, _| {
            let mut element = element_of(v, "element");
            element_set_attributes(
                &mut element,
                &["id", "name", "rows", "cols", "maxlength", "placeholder"],
            );
            base_set_attributes(&mut element, &["form-textarea"]);
            let mut attrs = element_of(&element, "#attributes");
            let resizable = element
                .get("#resizable")
                .filter(|r| !php_empty(r))
                .map(crate::context::php_text);
            if let Some(r) = &resizable {
                push_class(&mut attrs, &format!("resize-{r}"));
            }
            v.insert("wrapper_attributes", attribute_value(PhpArray::new()));
            v.insert("attributes", attribute_value(attrs));
            v.insert(
                "value",
                element.get("#value").cloned().unwrap_or(Value::Null),
            );
            v.insert(
                "resizable",
                resizable.map_or(Value::Null, |r| Value::str(&r)),
            );
            v.insert(
                "required",
                element
                    .get("#required")
                    .filter(|r| !php_empty(r))
                    .cloned()
                    .unwrap_or(Value::Null),
            );
        },
    );
    registry.register(
        "Drupal\\Core\\Form\\FormPreprocess:preprocessSelect",
        |v, _| {
            let mut element = element_of(v, "element");
            element_set_attributes(&mut element, &["id", "name", "size"]);
            base_set_attributes(&mut element, &["form-select"]);
            v.insert(
                "attributes",
                Value::Array(element_of(&element, "#attributes")),
            );
            let choices = element_of(&element, "#options");
            v.insert("options", form_select_options(&element, &choices));
        },
    );
    // default_admin PreprocessHooks::preprocessFormElementPassword() and
    // ::preprocessFormElementPasswordConfirm() (the user edit form).
    registry.register(
        "default_admin_preprocess_form_element__password",
        rupal_form::theme::default_admin_preprocess_form_element_password,
    );
    registry.register(
        "default_admin_preprocess_form_element__password_confirm",
        |v, _| {
            let attrs = match v.get("attributes") {
                Some(Value::Array(a)) => a.clone(),
                Some(other) => attribute_array(other).unwrap_or_default(),
                None => PhpArray::new(),
            };
            let mut attrs = attrs;
            for class in [
                "password-confirm",
                "is-initial",
                "is-password-empty",
                "is-confirm-empty",
            ] {
                push_class(&mut attrs, class);
            }
            v.insert("attributes", Value::Array(attrs));
        },
    );
    // default_admin PreprocessHooks::preprocessTextFormatWrapper(): the
    // wrapper's ID becomes the description's ID and the wrapper's
    // `aria-describedby` (the description toggle setting is not ported:
    // `show_description_toggle` is off by default).
    registry.register("default_admin_preprocess_text_format_wrapper", |v, _| {
        let mut attrs = match v.get("attributes") {
            Some(Value::Array(a)) => a.clone(),
            Some(other) => attribute_array(other).unwrap_or_default(),
            None => PhpArray::new(),
        };
        let mut description = PhpArray::new();
        if let Some(id) = attrs.remove("id").filter(|id| !php_empty(id)) {
            description.insert("id", id.clone());
            attrs.insert("aria-describedby", id);
        }
        v.insert("attributes", attribute_value(attrs));
        v.insert("description_attributes", attribute_value(description));
    });
    registry.register("default_admin_preprocess_select", |v, _| {
        let element = element_of(v, "element");
        let mut attrs = match v.get("attributes") {
            Some(Value::Array(a)) => a.clone(),
            Some(other) => attribute_array(other).unwrap_or_default(),
            None => PhpArray::new(),
        };
        push_class(&mut attrs, "form-element");
        let multiple = element.get("#multiple").is_some_and(|m| !php_empty(m));
        push_class(
            &mut attrs,
            if multiple {
                "form-element--type-select-multiple"
            } else {
                "form-element--type-select"
            },
        );
        let classes = match attrs.get("class") {
            Some(Value::Array(c)) => c.iter().map(|(_, x)| rupal_form::php::to_str(x)).collect(),
            _ => Vec::new(),
        };
        if classes.iter().any(|c| c == "block-region-select") {
            push_class(&mut attrs, "form-element--extrasmall");
        }
        if classes.iter().any(|c| c == "block-weight") {
            push_class(&mut attrs, "form-element--extrasmall");
        }
        v.insert("attributes", attribute_value(attrs));
    });
    registry.register(
        "Drupal\\Core\\Datetime\\DatePreprocess:preprocessDatetimeForm",
        |v, _| {
            let element = element_of(v, "element");
            let mut attrs = PhpArray::new();
            if let Some(id) = element.get("#id") {
                attrs.insert("id", id.clone());
            }
            if let Some(Value::Array(class)) = element_of(&element, "#attributes").get("class")
                && !class.is_empty()
            {
                attrs.insert("class", Value::Array(class.clone()));
            }
            v.insert("attributes", attribute_value(attrs));
            v.insert("content", Value::Array(element));
        },
    );
    registry.register(
        "Drupal\\Core\\Datetime\\DatePreprocess:preprocessDatetimeWrapper",
        |v, _| {
            let element = element_of(v, "element");
            if let Some(title) = element.get("#title").filter(|t| !php_empty(t)) {
                let title = match title {
                    Value::String(_) => {
                        let mut m = PhpArray::new();
                        m.insert("#markup", title.clone());
                        Value::Array(m)
                    }
                    other => other.clone(),
                };
                v.insert("title", title);
            }
            v.insert("errors", Value::Null);
            v.insert("description", Value::Null);
            if let Some(d) = element.get("#description").filter(|d| !php_empty(d)) {
                let mut attrs = PhpArray::new();
                if let Some(id) = element.get("#id").filter(|i| !php_empty(i)) {
                    attrs.insert(
                        "id",
                        Value::str(&format!("{}--description", crate::context::php_text(id))),
                    );
                }
                attrs.insert("data-drupal-field-elements", Value::str("description"));
                v.insert("description", d.clone());
                v.insert("description_attributes", attribute_value(attrs));
            }
            v.insert(
                "required",
                Value::Bool(element.get("#required").is_some_and(|r| !php_empty(r))),
            );
            v.insert(
                "content",
                element.get("#children").cloned().unwrap_or(Value::str("")),
            );
        },
    );
}

/// Registers the request-dependent preprocess callbacks on `registry`.
pub fn register_preprocess(registry: &mut PreprocessRegistry, ctx: Arc<PageContext>) {
    register_form_element_preprocess(registry);
    registry.register(
        "Drupal\\Core\\Form\\FormPreprocess:preprocessVerticalTabs",
        rupal_form::theme::preprocess_vertical_tabs,
    );
    let admin = ctx.theme == "default_admin";
    registry.register(
        "Drupal\\Core\\Field\\FieldPreprocess:preprocessFieldMultipleValueForm",
        move |v, pctx| preprocess_field_multiple_value_form(v, pctx, admin),
    );
    let c = Arc::clone(&ctx);
    registry.register(
        "Drupal\\Core\\Theme\\ThemePreprocess:preprocessHtml",
        move |v, _| preprocess_html(v, &c),
    );
    crate::umami::register_preprocess(registry, &ctx);
    // ThemePreprocess::preprocessPage() with the request: `is_front` and
    // the route's `node` parameter (umami's page template hides the page
    // title region on node pages).
    let c = Arc::clone(&ctx);
    registry.register(
        "Drupal\\Core\\Theme\\ThemePreprocess:preprocessPage",
        move |v, pctx| {
            rupal_theme::preprocess::preprocess_page(v, pctx);
            v.insert("is_front", Value::Bool(c.request.is_front));
            if let Some((_, node)) = c.request.parameters.iter().find(|(k, _)| k == "node") {
                v.insert("node", node.clone());
            }
            // Rupal themes: whether the page shows the Navigation sidebar
            // (`NavigationHooks::pageTop()`'s condition; rupal_front prints
            // it with it).
            if rupal_template::is_rupal_theme(&c.theme) {
                v.insert(
                    "navigation_sidebar",
                    Value::Bool(
                        c.module_exists("navigation")
                            && c.account.has_permission("access navigation"),
                    ),
                );
            }
        },
    );
    let c = Arc::clone(&ctx);
    registry.register("default_admin_preprocess_html", move |v, _| {
        default_admin_preprocess_html(v, &c);
    });
    registry.register(
        "Drupal\\Core\\Theme\\ThemePreprocess:preprocessTablesortIndicator",
        |v, _| {
            let mut attached = match v.get("#attached") {
                Some(Value::Array(a)) => a.clone(),
                _ => PhpArray::new(),
            };
            let mut libraries = match attached.get("library") {
                Some(Value::Array(l)) => l.clone(),
                _ => PhpArray::new(),
            };
            libraries.push(Value::str(
                rupal_template::library_map::core::DRUPAL_TABLESORT,
            ));
            attached.insert("library", Value::Array(libraries));
            v.insert("#attached", Value::Array(attached));
        },
    );
    let c = Arc::clone(&ctx);
    registry.register("default_admin_preprocess_page_title", move |v, _| {
        // The node title on node routes (default translations; not on the
        // delete form).
        let route = c.request.route.as_str();
        if !route.starts_with("entity.node.")
            || matches!(
                route,
                "entity.node.content_translation_add" | "entity.node.delete_form"
            )
        {
            return;
        }
        if let Some((_, Value::Object(node))) =
            c.request.parameters.iter().find(|(k, _)| k == "node")
            && let Some(Value::Array(methods)) = node.prop(rupal_theme::values::TWIG_METHODS)
            && let Some(title) = methods.get("getTitle")
        {
            let default_translation = !matches!(
                methods.get("isDefaultTranslation"),
                Some(Value::Bool(false))
            );
            if default_translation {
                v.insert("title", title.clone());
            } else if route == "entity.node.canonical" {
                // A translation keeps the rendered title field
                // (`EntityViewController::buildTitle()`): the node
                // controller gives its items, default_admin's
                // field--node--title.html.twig (`is_inline`) wraps them.
                let items = v.get("title").map(rupal_form::php::to_str).unwrap_or_default();
                v.insert(
                    "title",
                    markup_value(&format!(
                        "<span class=\"field field--name-title field--type-string field--label-hidden\">{items}</span>"
                    )),
                );
            } else if route == "entity.node.edit_form" {
                // A translation's edit form (content_translation).
                crate::umami::add_attribute_class(
                    v,
                    "title_attributes",
                    "page-title--is-translation",
                );
                let langcode = methods
                    // `rupal_module_node::view::LANGCODE_METHOD`.
                    .get("rupal:langcode")
                    .map(rupal_form::php::to_str)
                    .unwrap_or_default();
                let language = c
                    .config
                    .string(&format!("language.entity.{langcode}"), &["label"])
                    .unwrap_or(langcode);
                v.insert(
                    "title",
                    rupal_form::php::t(
                        "@title <span class=\"page-title__language\">(@language translation)</span>",
                        &[("@title", title.clone()), ("@language", Value::str(&language))],
                    ),
                );
            }
        }
    });
    let c = Arc::clone(&ctx);
    registry.register("default_admin_preprocess_page", move |v, pctx| {
        // No entity edit link (entities).
        v.insert("active_admin_theme", Value::str(pctx.theme));
        let navigation = pctx.modules.iter().any(|m| m == "navigation");
        v.insert("active_navigation", Value::Bool(navigation));
        v.insert(
            "route_name",
            pctx.route_name.map_or(Value::Null, Value::str),
        );
        // Helper::formActions(): a content form stored its sticky actions
        // container (formAfterBuild()); with navigation the top bar prints it.
        if is_content_form(&c) {
            if navigation {
                v.insert("default_admin_form_actions", Value::str(""));
            }
            v.insert(
                "default_admin_form_actions_class",
                Value::str("sticky-form-actions--preprocessed"),
            );
        }
    });
    registry.register(
        "Drupal\\Core\\Form\\FormPreprocess:preprocessForm",
        |v, _| {
            let mut element = element_of(v, "element");
            let mut attrs = element
                .get("#attributes")
                .and_then(attribute_array)
                .unwrap_or_default();
            if let Some(action) = element.get("#action") {
                let a = crate::context::php_text(action);
                attrs.insert(
                    "action",
                    Value::str(&rupal_component::url_helper::strip_dangerous_protocols(
                        &a,
                        &rupal_routing::default_filter_protocols(),
                    )),
                );
            }
            for name in ["method", "id"] {
                if let Some(val) = element.get(format!("#{name}").as_str())
                    && !attrs.contains_key(name)
                    && !matches!(val, Value::Null)
                {
                    attrs.insert(name, val.clone());
                }
            }
            if attrs.get("accept-charset").is_none_or(php_empty) {
                attrs.insert("accept-charset", Value::str("UTF-8"));
            }
            attrs.insert("novalidate", Value::Bool(true));
            element.insert("#attributes", Value::Array(attrs.clone()));
            v.insert("attributes", attribute_value(attrs));
            v.insert(
                "children",
                element.get("#children").cloned().unwrap_or(Value::Null),
            );
        },
    );
    registry.register(
        "Drupal\\Core\\Form\\FormPreprocess:preprocessInput",
        |v, _| {
            let element = element_of(v, "element");
            let mut attrs = attrs_of(v, "attributes");
            if attrs
                .get("name")
                .is_some_and(|n| crate::context::php_text(n).is_empty())
            {
                attrs.remove("name");
            }
            v.insert("attributes", attribute_value(attrs));
            v.insert(
                "children",
                element.get("#children").cloned().unwrap_or(Value::Null),
            );
        },
    );
    registry.register("default_admin_preprocess_input", |v, _| {
        let element = element_of(v, "element");
        let mut attrs = attrs_of(v, "attributes");
        if element
            .get("#title_display")
            .is_some_and(|t| crate::context::php_text(t) == "attribute")
            && let Some(title) = element.get("#title")
            && !crate::context::php_text(title).is_empty()
        {
            attrs.insert("title", Value::str(&crate::context::php_text(title)));
        }
        let type_api = element
            .get("#type")
            .map(crate::context::php_text)
            .unwrap_or_default();
        let type_html = attrs
            .get("type")
            .map(crate::context::php_text)
            .unwrap_or_default();
        const TEXT: [&str; 14] = [
            "text",
            "email",
            "tel",
            "number",
            "search",
            "password",
            "date",
            "time",
            "file",
            "color",
            "datetime-local",
            "url",
            "month",
            "week",
        ];
        if TEXT.contains(&type_html.as_str()) {
            push_class(&mut attrs, "form-element");
            push_class(
                &mut attrs,
                &get_class(&format!("form-element--type-{type_html}")),
            );
            push_class(
                &mut attrs,
                &get_class(&format!("form-element--api-{type_api}")),
            );
            if element
                .get("#autocomplete_route_name")
                .is_some_and(|r| !php_empty(r))
            {
                v.insert("autocomplete_message", markup_value("Loading…"));
            }
        }
        if ["checkbox", "radio"].contains(&type_html.as_str()) {
            push_class(&mut attrs, "form-boolean");
            push_class(
                &mut attrs,
                &get_class(&format!("form-boolean--type-{type_html}")),
            );
        }
        v.insert("attributes", attribute_value(attrs));
    });
    register_menu_preprocess(registry);
    let c = Arc::clone(&ctx);
    registry.register(
        "Drupal\\Core\\Pager\\PagerPreprocess:preprocessPager",
        move |v, pctx| preprocess_pager(v, &c, pctx),
    );
}

/// `PagerPreprocess::preprocessPager()`.
fn preprocess_pager(
    v: &mut PhpArray,
    ctx: &PageContext,
    pctx: &rupal_theme::PreprocessContext<'_>,
) {
    let pager = element_of(v, "pager");
    let int = |k: &str| {
        pager
            .get(k)
            .and_then(Value::as_int)
            .and_then(|i| u64::try_from(i).ok())
            .unwrap_or(0)
    };
    let element = usize::try_from(int("#element")).unwrap_or(0);
    let parameters = element_of(&pager, "#parameters");
    let Some(items) = crate::pager::pager_items(&ctx.pager, element, &parameters, int("#quantity"))
    else {
        return;
    };
    let route = pager
        .get("#route_name")
        .map(crate::context::php_text)
        .unwrap_or_else(|| "<none>".into());
    let route_parameters = element_of(&pager, "#route_parameters");
    let tags = element_of(&pager, "#tags");
    let href = |query: &PhpArray| {
        let mut options = PhpArray::new();
        options.insert("query", Value::Array(query.clone()));
        let url = rupal_routing::Url::from_route(&route, route_parameters.clone(), options);
        Value::str(&(pctx.url)(&url).unwrap_or_default())
    };
    let link = |query: &PhpArray, tag: Option<i64>| {
        let mut l = PhpArray::new();
        l.insert("attributes", attribute_value(PhpArray::new()));
        l.insert("href", href(query));
        if let Some(t) = tag.and_then(|t| tags.get(t)) {
            l.insert("text", t.clone());
        }
        Value::Array(l)
    };
    let mut out = PhpArray::new();
    if let Some((first, previous)) = &items.first_previous {
        out.insert("first", link(first, Some(0)));
        out.insert("previous", link(previous, Some(1)));
    }
    let mut pages = PhpArray::new();
    for (n, p) in &items.pages {
        let mut attrs = PhpArray::new();
        if p.current {
            attrs.insert("aria-current", Value::str("page"));
        }
        let mut l = PhpArray::new();
        l.insert("href", href(&p.query));
        l.insert("attributes", attribute_value(attrs));
        pages.insert(i64::try_from(*n).unwrap_or(0), Value::Array(l));
    }
    out.insert("pages", Value::Array(pages));
    if let Some((next, last)) = &items.next_last {
        out.insert("next", link(next, Some(3)));
        out.insert("last", link(last, Some(4)));
    }
    let mut ellipses = PhpArray::new();
    if items.ellipsis_previous {
        ellipses.insert("previous", Value::Bool(true));
    }
    if items.ellipsis_next {
        ellipses.insert("next", Value::Bool(true));
    }
    if !ellipses.is_empty() {
        v.insert("ellipses", Value::Array(ellipses));
    }
    if let Some(c) = items.current {
        v.insert("current", Value::Int(i64::try_from(c).unwrap_or(0)));
    }
    v.insert("items", Value::Array(out));
    v.insert(
        "heading_id",
        Value::str(&pctx.unique_id("pagination-heading")),
    );
    let level = pager
        .get("#pagination_heading_level")
        .map(crate::context::php_text)
        .filter(|l| {
            l.len() == 2
                && l.starts_with('h')
                && ('1'..='6').contains(&l.chars().nth(1).unwrap_or('0'))
        })
        .unwrap_or_else(|| "h4".into());
    v.insert("pagination_heading_level", Value::str(&level));
}

/// The `#link` of a local task or action element: `[title, url, options]`.
fn element_link(v: &PhpArray) -> (Value, Value, PhpArray) {
    let element = element_of(v, "element");
    let link = element_of(&element, "#link");
    (
        link.get("title").cloned().unwrap_or(Value::Null),
        link.get("url").cloned().unwrap_or(Value::Null),
        element_of(&link, "localized_options"),
    )
}

fn link_element(title: Value, url: Value, options: PhpArray) -> Value {
    let mut l = PhpArray::new();
    l.insert("#type", Value::str("link"));
    l.insert("#title", title);
    l.insert("#url", url);
    l.insert("#options", Value::Array(options));
    Value::Array(l)
}

/// `$variables['link']['#options']['attributes']['class'][] = $class`.
pub(crate) fn push_link_class(v: &mut PhpArray, class: &str) {
    if let Some(Value::Array(link)) = v.get_mut("link") {
        let options = link.entry("#options");
        if !matches!(options, Value::Array(_)) {
            *options = Value::Array(PhpArray::new());
        }
        if let Value::Array(o) = options {
            crate::context::add_class(o, class);
        }
    }
}

/// `MenuPreprocess` (`menu_local_task`, `menu_local_action`) and the
/// default_admin preprocess functions of the tabs and actions.
fn register_menu_preprocess(registry: &mut PreprocessRegistry) {
    registry.register(
        "Drupal\\Core\\Menu\\MenuPreprocess:preprocessMenuLocalTask",
        |v, _| {
            let (title, url, mut options) = element_link(v);
            let element = element_of(v, "element");
            if element.get("#active").is_some_and(|a| !php_empty(a)) {
                v.insert("is_active", Value::Bool(true));
            }
            options.insert("set_active_class", Value::Bool(true));
            v.insert("link", link_element(title, url, options));
        },
    );
    registry.register(
        "Drupal\\Core\\Menu\\MenuPreprocess:preprocessMenuLocalAction",
        |v, _| {
            let (title, url, mut options) = element_link(v);
            crate::context::add_class(&mut options, "button");
            crate::context::add_class(&mut options, "button-action");
            options.insert("set_active_class", Value::Bool(true));
            v.insert("link", link_element(title, url, options));
        },
    );
    registry.register("default_admin_preprocess_menu_local_task", |v, _| {
        push_link_class(v, "tabs__link");
        push_link_class(v, "js-tabs-link");
        if matches!(v.get("is_active"), Some(Value::Bool(true))) {
            push_link_class(v, "is-active");
        }
        let element = element_of(v, "element");
        if let Some(level) = element.get("#level") {
            v.insert("level", level.clone());
        }
    });
    registry.register("default_admin_preprocess_menu_local_tasks", |v, _| {
        let mut library = PhpArray::new();
        library.push(Value::str("default_admin/drupal.nav-tabs"));
        let mut attached = PhpArray::new();
        attached.insert("library", Value::Array(library));
        let primary_set = v.get("primary").is_some_and(|p| !php_empty(p));
        let secondary_set = v.get("secondary").is_some_and(|p| !php_empty(p));
        let target = if primary_set {
            Some("primary")
        } else if secondary_set {
            Some("secondary")
        } else {
            None
        };
        if let Some(t) = target
            && let Some(Value::Array(a)) = v.get_mut(t)
        {
            a.insert("#attached", Value::Array(attached));
        }
        for level in ["primary", "secondary"] {
            if let Some(Value::Array(a)) = v.get_mut(level) {
                for (k, child) in a.iter_mut() {
                    if matches!(k, rupal_php_compat::ArrayKey::Str(s) if s.starts_with(b"#")) {
                        continue;
                    }
                    if let Value::Array(c) = child {
                        c.insert("#level", Value::str(level));
                    }
                }
            }
        }
    });
    registry.register("default_admin_preprocess_menu_local_action", |v, _| {
        push_link_class(v, "button--primary");
        let mut attrs = attrs_of(v, "attributes");
        push_class(&mut attrs, "local-actions__item");
        v.insert("attributes", attribute_value(attrs));
        if let Some(Value::Array(link)) = v.get_mut("link")
            && let Some(Value::Array(o)) = link.get_mut("#options")
            && let Some(Value::Array(a)) = o.get_mut("attributes")
            && let Some(Value::Array(c)) = a.get_mut("class")
        {
            for (_, class) in c.iter_mut() {
                if class.as_str() == Some("button-action") {
                    *class = Value::str("button--action");
                }
            }
        }
    });
}

/// `ThemePreprocess::preprocessHtml()`.
fn preprocess_html(v: &mut PhpArray, ctx: &PageContext) {
    // user_template_preprocess_default_variables_alter() for the html hook
    // (rupal-theme's default variables are fixed: `logged_in` FALSE).
    if ctx.module_exists("user") {
        v.insert("logged_in", Value::Bool(ctx.account.is_authenticated()));
        v.insert(
            "is_admin",
            Value::Bool(ctx.account.has_permission("access administration pages")),
        );
    }
    let mut html = element_of(v, "html");
    let page = html.remove("page").unwrap_or(Value::Null);
    v.insert("page", page.clone());
    let top = html.remove("page_top").unwrap_or(Value::Null);
    v.insert("page_top", top);
    let bottom = html.remove("page_bottom").unwrap_or(Value::Null);
    v.insert("page_bottom", bottom);
    v.insert("html", Value::Array(html));
    let mut html_attributes = PhpArray::new();
    // template_preprocess_html(): the interface language.
    html_attributes.insert("lang", Value::str(&ctx.request.language.interface));
    html_attributes.insert("dir", Value::str(&ctx.request.language.direction));
    v.insert("html_attributes", attribute_value(html_attributes));
    if ctx.request.is_front {
        v.insert("root_path", Value::Bool(false));
    } else {
        // `path.current`: the processed path of the main request; an
        // exception sub-request has none and reads its path info.
        let path = if ctx.request.status == 200 || ctx.request.path_info.is_empty() {
            &ctx.request.path
        } else {
            &ctx.request.path_info
        };
        let root = path.split('/').nth(1).unwrap_or_default();
        v.insert("root_path", Value::str(root));
    }
    let site_name = ctx
        .config
        .value("system.site", &["name"])
        .cloned()
        .unwrap_or(Value::Null);
    let title = match &page {
        Value::Array(p) => p.get("#title").cloned(),
        _ => None,
    };
    // ThemePreprocess::preprocessHtml(): a render array title is rendered
    // first (a views page title `['#markup' => ...]`, already filtered).
    let title = match title {
        Some(Value::Array(a)) => a
            .get("#markup")
            .and_then(|m| {
                value_as_markup(m)
                    .map(str::to_owned)
                    .or_else(|| m.as_str().map(str::to_owned))
            })
            .filter(|m| !m.is_empty())
            .map(|m| markup_value(&m)),
        t => t,
    };
    let mut head_title = PhpArray::new();
    match title.filter(|t| !php_empty(t)) {
        Some(t) => {
            let text = value_as_markup(&t)
                .map(str::to_owned)
                .unwrap_or_else(|| crate::context::php_text(&t));
            let stripped = strip_tags(&text);
            head_title.insert("title", markup_value(stripped.trim()));
            head_title.insert("name", site_name);
        }
        None if ctx.request.is_front => {
            head_title.insert("title", markup_value("Home"));
            head_title.insert("name", site_name);
        }
        None => {
            head_title.insert("name", site_name);
            if let Some(slogan) = ctx.config.string("system.site", &["slogan"])
                && !slogan.is_empty()
            {
                head_title.insert("slogan", Value::str(&strip_tags(&slogan)));
            }
        }
    }
    v.insert("head_title", Value::Array(head_title));
    let token = rupal_component::crypt::random_bytes_base64(55);
    v.insert("placeholder_token", Value::str(&token));
    let mut placeholders = PhpArray::new();
    for (t, name) in [
        ("styles", "css"),
        ("scripts", "js"),
        ("scripts_bottom", "js-bottom"),
        ("head", "head"),
    ] {
        placeholders.insert(
            t,
            Value::str(&format!("<{name}-placeholder token=\"{token}\">")),
        );
    }
    let mut attached = match v.get("#attached") {
        Some(Value::Array(a)) => a.clone(),
        _ => PhpArray::new(),
    };
    attached.insert(
        "html_response_attachment_placeholders",
        Value::Array(placeholders),
    );
    v.insert("#attached", Value::Array(attached));
}

/// `default_admin` `PreprocessHooks::preprocessHtml()` (anonymous users:
/// no toolbar or navigation class; no content forms).
fn default_admin_preprocess_html(v: &mut PhpArray, ctx: &PageContext) {
    let mut attrs = attrs_of(v, "html_attributes");
    let preset_value = admin_setting(ctx, "preset_accent_color");
    attrs.insert("data-accent", preset_value.clone());
    let preset = str_value(Some(&preset_value)).unwrap_or_default();
    let mut accent = String::new();
    let custom = str_value(Some(&admin_setting(ctx, "accent_color"))).unwrap_or_default();
    if preset == "custom" && !custom.is_empty() {
        accent = custom;
    } else if let Some((_, _, hex)) = ACCENT_COLORS.iter().find(|(k, _, _)| *k == preset) {
        accent = (*hex).to_owned();
    }
    if !accent.is_empty() {
        attrs.insert("style", Value::str(&format!("--accent-base: {accent};")));
    }
    attrs.insert("data-admin-focus", admin_setting(ctx, "preset_focus_color"));
    if !php_empty(&admin_setting(ctx, "high_contrast_mode")) {
        push_class(&mut attrs, "high-contrast-mode");
    }
    attrs.insert("data-layout-density", admin_setting(ctx, "layout_density"));
    v.insert("html_attributes", attribute_value(attrs));
    // Edit form? Use the new admin Edit form layout.
    if is_content_form(ctx) {
        let mut body = attrs_of(v, "attributes");
        push_class(&mut body, "edit-form");
        v.insert("attributes", attribute_value(body));
    }
    if ctx.account.has_permission("access toolbar")
        || ctx.account.has_permission("access navigation")
    {
        let mut body = attrs_of(v, "attributes");
        push_class(
            &mut body,
            if ctx.module_exists("navigation") {
                "admin--navigation"
            } else {
                "admin--toolbar"
            },
        );
        v.insert("attributes", attribute_value(body));
    }
}

/// The content entity types of core (`ContentEntityFormInterface` forms;
/// rupal-page does not depend on rupal-entity).
const CONTENT_ENTITY_TYPES: &[&str] = &[
    "block_content",
    "comment",
    "contact_message",
    "file",
    "media",
    "menu_link_content",
    "node",
    "path_alias",
    "shortcut",
    "taxonomy_term",
    "user",
    "workspace",
];

/// default_admin `Helper::isContentForm()` for the page: the main content
/// is a content entity form (`_entity_form` of a content entity type: the
/// form passed `FormHooks::formAlter()`), or the route is one of the
/// content form routes.
pub fn is_content_form(ctx: &PageContext) -> bool {
    if ctx.theme != "default_admin" {
        return false;
    }
    if let Some(form) = ctx.request.route_default("_entity_form")
        && let Some((entity_type, _)) = form.split_once('.')
        && CONTENT_ENTITY_TYPES.contains(&entity_type)
        // WorkspaceActivateForm is an EntityConfirmFormBase.
        && form != "workspace.activate"
    {
        return true;
    }
    // Controllers that return a content entity form (the form object is a
    // ContentEntityFormInterface, the first check of isContentForm()).
    if ctx.request.route_default("_controller").is_some_and(|c| {
        matches!(
            c.trim_start_matches('\\'),
            "Drupal\\taxonomy\\Controller\\TaxonomyController::addForm"
                // The reply page builds the comment form.
                | "Drupal\\comment\\Controller\\CommentController::getReplyForm"
        )
    }) {
        return true;
    }
    [
        "node.add",
        "block_content.add_page",
        "block_content.add_form",
        "entity.block_content.canonical",
        "entity.media.add_form",
        "entity.media.canonical",
        "entity.media.edit_form",
        "entity.node.content_translation_add",
        "entity.node.content_translation_edit",
        "entity.node.edit_form",
        "entity.menu.add_link_form",
        "menu_ui.link_edit",
    ]
    .contains(&ctx.request.route.as_str())
}

/// PHP `strip_tags()` for text without `<` inside attribute values.
fn strip_tags(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut in_tag = false;
    for c in text.chars() {
        match c {
            '<' => in_tag = true,
            '>' if in_tag => in_tag = false,
            _ if !in_tag => out.push(c),
            _ => {}
        }
    }
    out
}

/// `theme_get_suggestions($args, $base)` (`core/includes/theme.inc`).
pub fn theme_get_suggestions(args: &[&str], base: &str, is_front: bool) -> Vec<String> {
    let mut suggestions = Vec::new();
    let mut prefix = base.to_owned();
    for arg in args {
        let arg: String = arg
            .chars()
            .filter(|c| !matches!(c, '/' | '\\' | '\0'))
            .map(|c| if c == '-' { '_' } else { c })
            .collect();
        let numeric = is_numeric(&arg);
        if numeric {
            suggestions.push(format!("{prefix}__%"));
        }
        suggestions.push(format!("{prefix}__{arg}"));
        if !numeric {
            prefix = format!("{prefix}__{arg}");
        }
    }
    if is_front {
        suggestions.push(format!("{base}__front"));
    }
    suggestions
}

/// The core suggestion hooks plus the request-dependent ones of system:
/// `theme_suggestions_html` and `theme_suggestions_page` (current path, 4xx).
pub fn suggestions(ctx: &Arc<PageContext>) -> rupal_theme::SuggestionsRegistry {
    let mut r = rupal_theme::SuggestionsRegistry::with_core();
    let c = Arc::clone(ctx);
    r.hook("html", "system", move |_| {
        let args: Vec<&str> = c.request.path.trim_matches('/').split('/').collect();
        theme_get_suggestions(&args, "html", c.request.is_front)
    });
    let c = Arc::clone(ctx);
    r.hook("page", "system", move |_| {
        let args: Vec<&str> = c.request.path.trim_matches('/').split('/').collect();
        let mut s = theme_get_suggestions(&args, "page", c.request.is_front);
        if matches!(c.request.status, 401 | 403 | 404) {
            s.push("page__4xx".into());
            s.push(format!("page__{}", c.request.status));
        }
        s
    });
    // default_admin ThemeSuggestionHooks::themeSuggestionsPageAlter(): the
    // whole path as one suggestion, and `page__node` for content forms.
    let c = Arc::clone(ctx);
    r.theme_alter("theme_suggestions_page", "default_admin", move |s, _, _| {
        if c.request.path != "/" {
            let arg = c.request.path.trim_matches('/').replace(['/', '-'], "_");
            s.push(format!("page__{arg}"));
        }
        if !s.iter().any(|x| x == "page__node") && is_content_form(&c) {
            s.push("page__node".into());
        }
    });
    crate::umami::suggestions(&mut r);
    r
}

/// PHP `is_numeric()` for a string (decimal numbers with optional sign,
/// fraction and exponent; leading and trailing whitespace allowed).
pub(crate) fn is_numeric(s: &str) -> bool {
    let t = s.trim_matches([' ', '\t', '\n', '\r', '\u{b}', '\u{c}']);
    let t = t.strip_prefix(['+', '-']).unwrap_or(t);
    let (mantissa, exponent) = match t.find(['e', 'E']) {
        Some(i) => (&t[..i], Some(&t[i + 1..])),
        None => (t, None),
    };
    let (int, frac) = mantissa.split_once('.').unwrap_or((mantissa, ""));
    let digits = |x: &str| x.bytes().all(|b| b.is_ascii_digit());
    let mantissa_ok = (!int.is_empty() || !frac.is_empty()) && digits(int) && digits(frac);
    let exponent_ok = exponent.is_none_or(|e| {
        let e = e.strip_prefix(['+', '-']).unwrap_or(e);
        !e.is_empty() && digits(e)
    });
    mantissa_ok && exponent_ok
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn suggestions_of_paths() {
        assert_eq!(
            theme_get_suggestions(&["node", "1", "edit"], "page", false),
            [
                "page__node",
                "page__node__%",
                "page__node__1",
                "page__node__edit"
            ]
        );
        assert_eq!(
            theme_get_suggestions(&["does-not-exist"], "html", false),
            ["html__does_not_exist"]
        );
        assert!(is_numeric("12") && is_numeric(" 1.5e3") && !is_numeric("1a") && !is_numeric(""));
    }
}
