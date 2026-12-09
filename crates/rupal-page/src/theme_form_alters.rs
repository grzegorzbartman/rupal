//! The form alters of the default_admin theme (`FormHooks`), registered with
//! `rupal_form::theme_form_alter!`. Themes have no
//! crate: like the other theme code in [`crate::themes`], they live in
//! rupal-page and run only when default_admin is the active theme (one alter,
//! the node form's, also for Rupal's admin theme `rupal_admin`).
//!
//! Ported for the content forms that Rupal renders: the node form, the user
//! form and the node delete form. `stickyActionButtonsAndSidebar()` is one
//! function for all three (the user form had a copy of the node form's).

use rupal_form::alter::FormAlterArgs;
use rupal_form::php::{self, set, t};
use rupal_php_compat::{PhpArray, Value};

fn arr(pairs: &[(&str, Value)]) -> PhpArray {
    let mut a = PhpArray::new();
    for (k, v) in pairs {
        a.insert(*k, v.clone());
    }
    a
}

fn list(items: &[&str]) -> Value {
    php::list(items)
}

rupal_form::theme_form_alter!(
    "default_admin",
    "form_node_form_alter",
    form_node_form_alter
);
rupal_form::theme_form_alter!(
    "default_admin",
    "form_user_form_alter",
    form_user_form_alter
);
rupal_form::theme_form_alter!(
    "default_admin",
    "form_node_confirm_form_alter",
    form_node_confirm_form_alter
);
// The term form (modules/taxonomy): `FormHooks::formAlter()` for a
// content entity form, like the user form.
rupal_form::theme_form_alter!(
    "default_admin",
    "form_taxonomy_term_form_alter",
    form_user_form_alter
);
rupal_form::theme_form_alter!(
    "default_admin",
    "form_taxonomy_term_confirm_form_alter",
    form_node_confirm_form_alter
);
// The Layout Builder form of a node's layout (`OverridesEntityForm`,
// modules/layout_builder): a content entity form.
rupal_form::theme_form_alter!(
    "default_admin",
    "form_node_layout_builder_form_alter",
    form_user_form_alter
);
// The workspace form (modules/workspaces_ui): a content entity form.
rupal_form::theme_form_alter!(
    "default_admin",
    "form_workspace_form_alter",
    form_user_form_alter
);

// Rupal's admin theme: the node form in two columns
// like default_admin's. The same alter makes `advanced` a container (status,
// revision log, published toggle, then the menu, path, authoring and
// promotion details) that rupal_admin's `node-edit-form.html.jinja` prints as
// the side column. The libraries it attaches are not loaded by a Rupal theme.
rupal_form::theme_form_alter!(
    "rupal_admin",
    "form_node_form_alter",
    rupal_admin_node_form_alter
);

/// The node form alter of rupal_admin: default_admin's.
fn rupal_admin_node_form_alter(args: &mut FormAlterArgs<'_>) {
    form_node_form_alter(args);
}

/// `FormHooks::formAlter()`: the delete link of an entity form as an action
/// link (`Helper::convertLinkToActionLink($link, 'trash', 'default', 'danger')`).
fn delete_link_as_action_link(form: &mut PhpArray) {
    // `delete` and content_translation's `delete_translation` link.
    for key in ["delete", "delete_translation"] {
        delete_key_as_action_link(form, key);
    }
}

fn delete_key_as_action_link(form: &mut PhpArray, key: &str) {
    if let Some(Value::Array(actions)) = form.get_mut("actions")
        && let Some(Value::Array(delete)) = actions.get_mut(key)
    {
        let attrs = php::arr_mut(delete, "#attributes");
        let classes: Vec<Value> = match attrs.get("class") {
            Some(Value::Array(c)) => c
                .iter()
                .map(|(_, v)| v.clone())
                .filter(|v| !matches!(php::to_str(v).as_str(), "button" | "button--danger"))
                .collect(),
            _ => Vec::new(),
        };
        let mut c = PhpArray::new();
        for v in classes {
            c.push(v);
        }
        for extra in [
            "action-link",
            "action-link--danger",
            "action-link--icon-trash",
        ] {
            c.push(Value::str(extra));
        }
        attrs.insert("class", Value::Array(c));
    }
}

/// `ensureAdvancedSettings()`.
fn ensure_advanced_settings(form: &mut PhpArray) {
    let advanced = php::arr_mut(form, "advanced");
    advanced.insert("#type", Value::str("container"));
    advanced.insert("#accordion", Value::Bool(true));
    let meta = php::arr_mut(form, "meta");
    meta.insert("#type", Value::str("container"));
    meta.insert("#access", Value::Bool(true));
    let rev = php::arr_mut(form, "revision_information");
    rev.insert("#type", Value::str("container"));
    rev.insert("#group", Value::str("meta"));
    php::push(
        php::arr_mut(rev, "#attributes"),
        "class",
        Value::str("entity-meta__revision"),
    );
}

/// `stickyActionButtonsAndSidebar()` for a content form, without the sticky
/// actions container (`formAfterBuild()` removes it again). The node delete form
/// attaches the same libraries as the node form (`default_admin/sidebar`,
/// `edit_form`; `node-form` is not defined): PHP `Helper::isContentForm()` is
/// TRUE for every `ContentEntityFormInterface`.
fn sticky_action_buttons_and_sidebar(form: &mut PhpArray) {
    php::push(
        php::arr_mut(php::arr_mut(form, "advanced"), "#attributes"),
        "class",
        Value::str("entity-meta"),
    );
    if !form.contains_key("meta") {
        set(
            form,
            "meta",
            Value::Array(arr(&[
                ("#group", Value::str("advanced")),
                ("#weight", Value::Int(-10)),
                ("#title", t("Status", &[])),
                (
                    "#attributes",
                    Value::Array(arr(&[("class", list(&["entity-meta__header"]))])),
                ),
                ("#tree", Value::Bool(true)),
            ])),
        );
    }
    ensure_advanced_settings(form);
    php::push(
        php::arr_mut(form, "#attached"),
        "library",
        Value::str("default_admin/sidebar"),
    );
    let mut sidebar = arr(&[
        ("#group", Value::str("meta")),
        ("#type", Value::str("container")),
        ("#weight", Value::Int(99)),
        ("#multilingual", Value::Bool(true)),
        (
            "#attributes",
            Value::Array(arr(&[("class", list(&["admin-sidebar"]))])),
        ),
    ]);
    let mut footer = php::arr(form, "footer");
    footer.insert("#parents", list(&["footer"]));
    sidebar.insert("footer", Value::Array(footer));
    let close = "Close sidebar panel";
    sidebar.insert(
        "default_admin_sidebar_close",
        Value::Array(arr(&[(
            "#markup",
            Value::str(&format!(
                "<a href=\"#close-sidebar\" class=\"meta-sidebar__close trigger\" role=\"button\" title=\"{close}\"><span class=\"visually-hidden\">{close}</span></a>"
            )),
        )])),
    );
    set(form, "default_admin_sidebar", Value::Array(sidebar));
    set(
        form,
        "default_admin_sidebar_overlay",
        Value::Array(arr(&[(
            "#markup",
            Value::str("<div class=\"meta-sidebar__overlay trigger\"></div>"),
        )])),
    );
    set(form, "#theme", list(&["node_edit_form"]));
    let attached = php::arr_mut(form, "#attached");
    php::push(attached, "library", Value::str("default_admin/node-form"));
    php::push(attached, "library", Value::str("default_admin/edit_form"));
    php::push(
        php::arr_mut(form, "#attributes"),
        "class",
        Value::str("node-edit-form"),
    );
}

/// `FormHooks::formAlter()` (content form part) and
/// `FormHooks::formNodeFormAlter()` for `node_form`.
fn form_node_form_alter(args: &mut FormAlterArgs<'_>) {
    let form = &mut *args.form;
    delete_link_as_action_link(form);
    sticky_action_buttons_and_sidebar(form);
    // formNodeFormAlter().
    set(form, "#theme", list(&["node_edit_form"]));
    php::push(
        php::arr_mut(form, "#attached"),
        "library",
        Value::str("default_admin/form-two-columns"),
    );
    ensure_advanced_settings(form);
}

/// `FormHooks::formAlter()` (a content entity form, like the user form) and
/// `FormHooks::formMediaFormAlter()`: the `default_admin/media-form` library.
fn form_media_form_alter(args: &mut FormAlterArgs<'_>) {
    form_user_form_alter(args);
    let attached = php::arr_mut(args.form, "#attached");
    php::push(attached, "library", Value::str("default_admin/media-form"));
}

/// `FormHooks::formAlter()` for the user form (a content entity form).
fn form_user_form_alter(args: &mut FormAlterArgs<'_>) {
    let form = &mut *args.form;
    delete_link_as_action_link(form);
    sticky_action_buttons_and_sidebar(form);
}

/// `FormHooks::formAlter()` for a node confirm form: the content form layout
/// (`Helper::isContentForm()`), except in a dialog
/// (`stickyActionButtonsAndSidebar()` returns early for AJAX wrapper
/// formats), and the secondary cancel button of
/// delete forms.
fn form_node_confirm_form_alter(args: &mut FormAlterArgs<'_>) {
    let ajax = rupal_form::ajax::is_ajax_wrapper_format(&args.ctx.request.query);
    let form = &mut *args.form;
    if ajax {
        set(
            form,
            "is_ajax_request",
            Value::Array(arr(&[("#weight", Value::Int(-1))])),
        );
    } else {
        sticky_action_buttons_and_sidebar(form);
    }
    if let Some(Value::Array(actions)) = form.get_mut("actions")
        && let Some(Value::Array(cancel)) = actions.get_mut("cancel")
    {
        php::push(
            php::arr_mut(cancel, "#attributes"),
            "class",
            Value::str("button--secondary"),
        );
    }
}

rupal_form::theme_form_alter!(
    "default_admin",
    "form_block_content_form_alter",
    form_user_form_alter
);
rupal_form::theme_form_alter!(
    "default_admin",
    "form_block_content_confirm_form_alter",
    form_node_confirm_form_alter
);

// The comment form (modules/comment): a content entity form.
rupal_form::theme_form_alter!(
    "default_admin",
    "form_comment_form_alter",
    form_user_form_alter
);
rupal_form::theme_form_alter!(
    "default_admin",
    "form_comment_confirm_form_alter",
    form_node_confirm_form_alter
);

// The media forms (modules/media): `MediaForm` is a content entity
// form, like the user form.
rupal_form::theme_form_alter!(
    "default_admin",
    "form_media_form_alter",
    form_media_form_alter
);
// The media delete form (modules/media).
rupal_form::theme_form_alter!(
    "default_admin",
    "form_media_confirm_form_alter",
    form_node_confirm_form_alter
);

rupal_form::theme_form_alter!(
    "default_admin",
    "form_system_modules_alter",
    form_system_modules_alter
);

/// `FormHooks::formSystemModulesAlter()`: the filter's class and title, the
/// module links as small action links.
fn form_system_modules_alter(args: &mut FormAlterArgs<'_>) {
    let form = &mut *args.form;
    if let Some(Value::Array(filters)) = form.get_mut("filters") {
        php::push(
            php::arr_mut(filters, "#attributes"),
            "class",
            Value::str("modules-table-filter"),
        );
        if let Some(Value::Array(text)) = filters.get_mut("text") {
            php::unset(text, "#title_display");
            set(text, "#title", t("Filter", &[]));
        }
    }
    let Some(Value::Array(modules)) = form.get_mut("modules") else {
        return;
    };
    for key in php::children(modules, false) {
        let Some(Value::Array(package)) = modules.get_mut(key) else {
            continue;
        };
        if php::str_of(package, "#type") != "details" {
            continue;
        }
        set(package, "#module_package_listing", Value::Bool(true));
        for module_key in php::children(package, false) {
            let Some(Value::Array(row)) = package.get_mut(module_key) else {
                continue;
            };
            let Some(Value::Array(links)) = row.get_mut("links") else {
                continue;
            };
            for (link_key, icon) in [
                ("help", "questionmark"),
                ("permissions", "key"),
                ("configure", "cog"),
            ] {
                if let Some(Value::Array(link)) = links.get_mut(link_key) {
                    let attrs = php::arr_mut(php::arr_mut(link, "#options"), "attributes");
                    for c in [
                        "action-link".to_owned(),
                        "action-link--small".to_owned(),
                        format!("action-link--icon-{icon}"),
                    ] {
                        php::push(attrs, "class", Value::str(&c));
                    }
                }
            }
        }
    }
}
