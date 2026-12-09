//! The form alters of menu_ui (`MenuUiHooks`) as typed hooks. The menu data comes from the node forms, which load it
//! before the build (form alters are synchronous). The node form's "Menu
//! settings" are saved by `formNodeFormSubmit()`.

use rupal_database::Value as DbValue;
use rupal_entity::save::{ContentEntity, SaveContext};
use rupal_entity::sql::SqlContentEntityStorage;
use rupal_form::php::{self, set, t};
use rupal_form::{FormAlterArgs, FormContext, FormState};
use rupal_module_node::form::NodeForm;
use rupal_module_node::node_type::NodeTypeForm;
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

/// The name of `MenuUiHooks::formNodeFormSubmit()` in `#submit`.
pub const NODE_FORM_SUBMIT: &str = "Drupal\\menu_ui\\Hook\\MenuUiHooks:formNodeFormSubmit";

/// `MenuUiHooks::formNodeFormAlter()`: the "Menu settings" details with the
/// node's link (`getMenuLinkDefaults()`, loaded by the node form) and the
/// submit handler on every submit button but Preview. Not ported:
/// `#entity_builders` `nodeBuilder()` (`$node->menu` for the `MenuSettings`
/// constraint of pending revisions).
#[rupal_hook::hook(rupal_module_node::FormNodeFormAlter)]
pub fn form_node_form_alter(args: &mut FormAlterArgs<'_>) {
    let Some(node_form) = args.form_object::<NodeForm>() else {
        return;
    };
    // `if (empty($type_menus_ids)) return;` and an empty parent element.
    if node_form.menu_parents.is_empty() {
        return;
    }
    let link = node_form.menu_link.clone().unwrap_or_default();
    // getMenuLinkContentAccess(): update and delete of the link, or create
    // access (`administer menu` for both).
    let access = node_form.account.has_permission("administer menu");
    let mut menu = arr(&[
        ("#type", Value::str("details")),
        ("#title", t("Menu settings", &[])),
        ("#access", Value::Bool(access)),
        ("#group", Value::str("advanced")),
        (
            "#attached",
            Value::Array(arr(&[("library", list(&["menu_ui/drupal.menu_ui"]))])),
        ),
        ("#tree", Value::Bool(true)),
        ("#weight", Value::Int(-2)),
        (
            "#attributes",
            Value::Array(arr(&[("class", list(&["menu-link-form"]))])),
        ),
    ]);
    menu.insert(
        "enabled",
        Value::Array(arr(&[
            ("#type", Value::str("checkbox")),
            ("#title", t("Provide a menu link", &[])),
            ("#default_value", Value::Int(i64::from(!link.id.is_empty()))),
        ])),
    );
    let mut unchecked = PhpArray::new();
    unchecked.insert("checked", Value::Bool(false));
    let mut sel = PhpArray::new();
    sel.insert("input[name=\"menu[enabled]\"]", Value::Array(unchecked));
    let mut states = PhpArray::new();
    states.insert("invisible", Value::Array(sel));
    let mut container = arr(&[
        ("#type", Value::str("container")),
        ("#parents", list(&["menu"])),
        ("#states", Value::Array(states)),
    ]);
    for (key, value) in [
        ("id", Value::str(&link.id)),
        ("entity_id", Value::Int(link.entity_id)),
    ] {
        container.insert(
            key,
            Value::Array(arr(&[("#type", Value::str("value")), ("#value", value)])),
        );
    }
    container.insert(
        "title",
        Value::Array(arr(&[
            ("#type", Value::str("textfield")),
            ("#title", t("Menu link title", &[])),
            ("#default_value", Value::str(&link.title)),
            ("#maxlength", Value::Int(255)),
        ])),
    );
    container.insert(
        "description",
        Value::Array(arr(&[
            ("#type", Value::str("textfield")),
            ("#title", t("Description", &[])),
            ("#default_value", Value::str(&link.description)),
            (
                "#description",
                t("Shown when hovering over the menu link.", &[]),
            ),
            ("#maxlength", Value::Int(255)),
        ])),
    );
    let mut options = PhpArray::new();
    for (k, v) in &node_form.menu_parents {
        options.insert(k.as_str(), Value::str(v));
    }
    // parentSelectElement(): `#default_value` only when it is an option.
    let mut parent = arr(&[
        ("#type", Value::str("select")),
        ("#options", Value::Array(options)),
    ]);
    if let Some(default) = &node_form.menu_parent_default {
        parent.insert("#default_value", Value::str(default));
    }
    parent.insert("#title", t("Parent link", &[]));
    parent.insert(
        "#attributes",
        Value::Array(arr(&[("class", list(&["menu-parent-select"]))])),
    );
    container.insert("menu_parent", Value::Array(parent));
    container.insert(
        "weight",
        Value::Array(arr(&[
            ("#type", Value::str("number")),
            ("#title", t("Weight", &[])),
            ("#default_value", Value::Int(link.weight)),
            (
                "#description",
                t(
                    "Menu links with lower weights are displayed before links with higher weights.",
                    &[],
                ),
            ),
        ])),
    );
    menu.insert("link", Value::Array(container));
    set(args.form, "menu", Value::Array(menu));
    // The submit handler after each submit button's own (`::save`), but
    // not on Preview.
    if let Some(Value::Array(actions)) = args.form.get_mut("actions") {
        for key in php::children(actions, false) {
            if php::key_str(&key) == "preview" {
                continue;
            }
            if let Some(Value::Array(action)) = actions.get_mut(key)
                && action.get("#type").map(php::to_str).as_deref() == Some("submit")
            {
                php::push(action, "#submit", Value::str(NODE_FORM_SUBMIT));
            }
        }
    }
}

/// The values of `$form_state->getValue('menu')` that the submit reads.
struct MenuValues {
    enabled: bool,
    entity_id: i64,
    title: String,
    description: String,
    menu_parent: String,
    weight: i64,
}

impl MenuValues {
    fn from_state(state: &FormState) -> Option<Self> {
        let Some(Value::Array(menu)) = state.get_value("menu") else {
            return None;
        };
        let get = |k: &str| menu.get(k).map(php::to_str).unwrap_or_default();
        let enabled = get("enabled");
        Some(Self {
            enabled: !enabled.is_empty() && enabled != "0",
            entity_id: get("entity_id").trim().parse().unwrap_or(0),
            title: get("title"),
            description: get("description"),
            menu_parent: get("menu_parent"),
            // `$values['weight'] ?? 0` into an integer field.
            weight: get("weight").trim().parse().unwrap_or(0),
        })
    }
}

/// The node that `NodeForm::save()` saved (`getFormObject()->getEntity()`).
struct SavedNode {
    nid: i64,
    langcode: String,
    label: String,
    default_revision: bool,
}

impl SavedNode {
    fn from_state(state: &FormState) -> Option<Self> {
        let Some(Value::Array(n)) = state.temporary.get(rupal_module_node::form::SAVED_NODE) else {
            return None;
        };
        Some(Self {
            nid: n.get("nid").and_then(Value::as_int)?,
            langcode: n.get("langcode").map(php::to_str).unwrap_or_default(),
            label: n.get("label").map(php::to_str).unwrap_or_default(),
            default_revision: n
                .get("default_revision")
                .is_none_or(|v| matches!(v, Value::Bool(true))),
        })
    }
}

fn form_err(e: impl std::fmt::Display) -> rupal_form::FormError {
    rupal_form::FormError::Database(e.to_string())
}

/// `MenuUiHooks::formNodeFormSubmit()`: deletes the node's link when
/// "Provide a menu link" is unchecked, else creates or updates it
/// (`MenuUiUtility::menuUiNodeSave()`).
fn node_form_submit<'a>(
    _form: &'a mut PhpArray,
    state: &'a mut FormState,
    ctx: &'a FormContext,
) -> rupal_form::builder::HandlerFuture<'a> {
    Box::pin(async move {
        let node_form = ctx.services.downcast_ref::<NodeForm>().ok_or_else(|| {
            rupal_form::FormError::Logic("formNodeFormSubmit: no node form".into())
        })?;
        let Some(values) = MenuValues::from_state(state) else {
            return Ok(());
        };
        let Some(node) = SavedNode::from_state(state) else {
            return Err(rupal_form::FormError::Logic(
                "formNodeFormSubmit: the node was not saved".into(),
            ));
        };
        let services = &node_form.base.services;
        if !values.enabled {
            if values.entity_id != 0 {
                rupal_entity_form::menu_link::delete_menu_link_content(
                    &services.conn,
                    values.entity_id,
                )
                .await
                .map_err(form_err)?;
            }
            return Ok(());
        }
        menu_ui_node_save(node_form, &node, values)
            .await
            .map_err(form_err)
    })
}

/// One field of one item (`$entity->field->value = ...`); an empty string is
/// no item (NULL, `filterEmptyItems()`).
fn one(prop: &str, v: Value) -> Value {
    let mut l = PhpArray::new();
    if !matches!(&v, Value::String(s) if s.is_empty()) {
        l.push(Value::Array(arr(&[(prop, v)])));
    }
    Value::Array(l)
}

/// The compared values of `hasTranslationChanges()` (the fields the submit
/// sets).
fn link_fields(e: &ContentEntity) -> Vec<Option<String>> {
    [
        ("title", "value"),
        ("description", "value"),
        ("menu_name", "value"),
        ("parent", "value"),
        ("weight", "value"),
        ("link", "uri"),
        ("langcode", "value"),
    ]
    .iter()
    .map(|(f, p)| e.get_value(f, p).and_then(DbValue::to_php_string))
    .collect()
}

/// `MenuUiUtility::menuUiNodeSave()` (no translations: the link takes the
/// node's language).
async fn menu_ui_node_save(
    node_form: &NodeForm,
    node: &SavedNode,
    mut values: MenuValues,
) -> Result<(), String> {
    // In case the menu title was left empty, fall back to the node title.
    if values.title.trim().is_empty() {
        values.title.clone_from(&node.label);
    }
    // Decompose the selected menu parent option into 'menu_name' and 'parent'.
    let (menu_name, parent) = values
        .menu_parent
        .split_once(':')
        .map_or((values.menu_parent.clone(), String::new()), |(m, p)| {
            (m.to_owned(), p.to_owned())
        });
    let services = &node_form.base.services;
    let default_langcode = &node_form.base.default_langcode;
    let t = rupal_entity::entity_type::entity_type("menu_link_content")
        .ok_or("no menu_link_content entity type")?;
    let storage = SqlContentEntityStorage::new(&services.conn, t)
        .await
        .map_err(|e| e.to_string())?;
    let save_ctx = SaveContext {
        time: services.time.as_ref(),
        current_user: i64::try_from(services.session.uid()).unwrap_or(0),
        default_langcode,
    };
    let canonical = format!("entity:node/{}", node.nid);
    let existing = if values.entity_id != 0 {
        storage
            .load_entity(values.entity_id)
            .await
            .map_err(|e| e.to_string())?
    } else {
        None
    };
    let (mut entity, original) = match existing {
        Some(e) => {
            let original = link_fields(&e);
            (e, Some(original))
        }
        None => {
            let mut link = PhpArray::new();
            link.push(Value::Array(arr(&[
                ("uri", Value::str(&canonical)),
                // A `map` property: stored as PHP serialize() bytes.
                ("options", Value::str("a:0:{}")),
            ])));
            let e = storage
                .create(
                    &[
                        ("bundle".into(), Value::str("menu_link_content")),
                        ("link".into(), Value::Array(link)),
                        ("langcode".into(), Value::str(&node.langcode)),
                        // setPublished().
                        ("enabled".into(), Value::Int(1)),
                        // preSave(): not an `internal:` link.
                        ("rediscover".into(), Value::Int(0)),
                    ],
                    &save_ctx,
                )
                .await
                .map_err(|e| e.to_string())?;
            (e, None)
        }
    };
    if original.is_some() {
        // Ensure the entity matches the node language.
        storage.set_php(
            &mut entity,
            "langcode",
            &one("value", Value::str(&node.langcode)),
        );
    }
    storage.set_php(
        &mut entity,
        "title",
        &one("value", Value::str(values.title.trim())),
    );
    storage.set_php(
        &mut entity,
        "description",
        &one("value", Value::str(values.description.trim())),
    );
    storage.set_php(
        &mut entity,
        "menu_name",
        &one("value", Value::str(&menu_name)),
    );
    storage.set_php(&mut entity, "parent", &one("value", Value::str(&parent)));
    storage.set_php(
        &mut entity,
        "weight",
        &one("value", Value::Int(values.weight)),
    );
    match original {
        None => {
            // A new link while the node is saved as a pending draft points
            // to its latest version.
            if !node.default_revision {
                let mut link = PhpArray::new();
                link.push(Value::Array(arr(&[
                    (
                        "uri",
                        Value::str(&format!("internal:/node/{}/latest", node.nid)),
                    ),
                    ("options", Value::str("a:0:{}")),
                ])));
                storage.set_php(&mut entity, "link", &Value::Array(link));
                storage.set_php(&mut entity, "rediscover", &one("value", Value::Int(1)));
            }
            rupal_module_menu_link_content::save_entity(services, default_langcode, &mut entity)
                .await?;
        }
        Some(original) => {
            if entity
                .get_value("link", "uri")
                .and_then(DbValue::to_php_string)
                .as_deref()
                != Some(canonical.as_str())
                && node.default_revision
            {
                let mut link = PhpArray::new();
                link.push(Value::Array(arr(&[
                    ("uri", Value::str(&canonical)),
                    ("options", Value::str("a:0:{}")),
                ])));
                storage.set_php(&mut entity, "link", &Value::Array(link));
                storage.set_php(&mut entity, "rediscover", &one("value", Value::Int(0)));
            }
            // Saved only when a field changed (`hasTranslationChanges()`);
            // the default revision state of the link is not ported.
            if link_fields(&entity) != original {
                entity.set_new_revision(false);
                rupal_module_menu_link_content::save_entity(
                    services,
                    default_langcode,
                    &mut entity,
                )
                .await?;
            }
        }
    }
    Ok(())
}

fn register(callbacks: &mut rupal_form::FormCallbacks) {
    callbacks.async_handler(NODE_FORM_SUBMIT, node_form_submit);
}

inventory::submit! {
    rupal_page::form::FormCallbacksRegistration {
        module: "menu_ui",
        register,
    }
}

/// `MenuUiHooks::formNodeTypeFormAlter()`: the menu settings of a content type.
#[rupal_hook::hook(rupal_module_node::FormNodeTypeFormAlter)]
pub fn form_node_type_form_alter(args: &mut FormAlterArgs<'_>) {
    let Some(type_form) = args.form_object::<NodeTypeForm>() else {
        return;
    };
    let (available, parent) = type_form.menu_settings();
    let mut menu_options = PhpArray::new();
    for (id, label) in type_form.menus() {
        menu_options.insert(id.as_str(), Value::str(label));
    }
    let mut defaults = PhpArray::new();
    for m in &available {
        defaults.push(Value::str(m));
    }
    let mut parents = PhpArray::new();
    for (k, v) in type_form.menu_parents() {
        parents.insert(k.as_str(), Value::str(v));
    }
    set(
        args.form,
        "menu",
        Value::Array(arr(&[
            ("#type", Value::str("details")),
            ("#title", t("Menu settings", &[])),
            (
                "#attached",
                Value::Array(arr(&[("library", list(&["menu_ui/drupal.menu_ui.admin"]))])),
            ),
            ("#group", Value::str("additional_settings")),
            (
                "menu_options",
                Value::Array(arr(&[
                    ("#type", Value::str("checkboxes")),
                    ("#title", t("Available menus", &[])),
                    ("#default_value", Value::Array(defaults)),
                    ("#options", Value::Array(menu_options)),
                    (
                        "#description",
                        t(
                            "Content of this type can be placed in the selected menus.",
                            &[],
                        ),
                    ),
                ])),
            ),
            (
                "menu_parent",
                Value::Array(arr(&[
                    ("#type", Value::str("select")),
                    ("#title", t("Default parent link", &[])),
                    ("#default_value", Value::str(&parent)),
                    ("#options", Value::Array(parents)),
                    (
                        "#description",
                        t(
                            "Choose the menu link to be the default parent for a new link in the content authoring form.",
                            &[],
                        ),
                    ),
                    (
                        "#attributes",
                        Value::Array(arr(&[("class", list(&["menu-title-select"]))])),
                    ),
                ])),
            ),
        ])),
    );
}
