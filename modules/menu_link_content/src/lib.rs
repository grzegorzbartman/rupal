//! Rupal port of the Drupal core module `menu_link_content` (`docs/guides/modules/menu_ui.md`): the content entity forms
//! (`MenuLinkContentForm`, `MenuLinkContentDeleteForm`), the add link
//! controller (`MenuController::addLink()`), and the menu link plugin
//! definition of an entity (`MenuLinkContent::getPluginDefinition()`) that
//! `postSave()` writes into `menu_tree` through rupal-menu.
//!
//! The entity rows are written by rupal-entity (`SqlContentEntityStorage`).
//! The form uses plain form elements with the widget names (`title[0][value]`,
//! `link[0][uri]`, ...); the widgets themselves (string, link, boolean,
//! number) and default_admin's entity form layout are not ported.

rupal_hook::module!("menu_link_content");

use std::borrow::Cow;
use std::sync::Arc;

use async_trait::async_trait;
use rupal_database::Value as DbValue;
use rupal_entity::save::{ContentEntity, SaveContext};
use rupal_entity::sql::SqlContentEntityStorage;
use rupal_form::php::{self, list, set, t};
use rupal_form::{FormContext, FormInterface, FormState};
use rupal_menu::MenuLinkDefinition;
use rupal_page::controller::{Controller, ControllerDefinition, HtmlController};
use rupal_page::{
    ControllerFuture, ControllerRequest, MainContent, PageContext, PageError, RequestServices,
};
use rupal_php_compat::{PhpArray, Value};
use rupal_plugin::{CreateArgs, CreatePlugin, PluginError, plugin};
use rupal_routing::Url;

/// A public item that keeps this crate linked (`link_modules!`).
pub const MODULE: &str = "menu_link_content";

/// `MenuLinkContent` plugin class (`menu_tree.class`).
pub use rupal_menu::content::{FORM_CLASS, PLUGIN_CLASS};

fn arr(pairs: &[(&str, Value)]) -> PhpArray {
    let mut a = PhpArray::new();
    for (k, v) in pairs {
        a.insert(*k, v.clone());
    }
    a
}

fn setup(e: impl std::fmt::Display) -> PageError {
    PageError::Setup(e.to_string())
}

fn form_err(e: impl std::fmt::Display) -> rupal_form::FormError {
    rupal_form::FormError::Database(e.to_string())
}

fn text(e: &ContentEntity, field: &str, prop: &str) -> String {
    e.get_value(field, prop)
        .and_then(DbValue::to_php_string)
        .unwrap_or_default()
}

/// `MenuLinkContent::getPluginId()`: `menu_link_content:<uuid>`.
pub fn plugin_id(e: &ContentEntity) -> String {
    format!("menu_link_content:{}", text(e, "uuid", "value"))
}

/// `LinkWidget::getUserEnteredStringAsUri()` (no entity autocomplete
/// labels: `label (id)` input is not ported).
pub fn user_entered_uri(input: &str) -> String {
    let s = input.trim();
    if s.is_empty() {
        return String::new();
    }
    if s == "<front>" {
        return "internal:/".into();
    }
    if s == "<nolink>" || s == "<none>" || s == "<button>" {
        return format!("route:{s}");
    }
    if s.starts_with('/') || s.starts_with('?') || s.starts_with('#') {
        return format!("internal:{s}");
    }
    s.to_owned()
}

/// `MenuLinkContent::getPluginDefinition()` (`rupal_menu::content`): the
/// URL object of the link (`Url::fromUri()`; `internal:` paths are matched
/// against the routes). An empty description is NULL.
pub fn plugin_definition(
    e: &ContentEntity,
    routes: &rupal_routing::RouteProvider,
) -> MenuLinkDefinition {
    let router = rupal_routing::Router::new(routes.clone());
    let match_path = |path: &str| {
        router
            .match_request(&rupal_routing::MatchRequest::get(path))
            .ok()
            .map(|m| (m.route_name.as_str().to_owned(), m.raw_variables()))
    };
    let link_options = match e.get_value("link", "options") {
        Some(DbValue::Bytes(b)) => match rupal_php_compat::unserialize(b) {
            Ok(Value::Array(a)) => a,
            _ => PhpArray::new(),
        },
        Some(DbValue::Str(t)) => match rupal_php_compat::unserialize(t.as_bytes()) {
            Ok(Value::Array(a)) => a,
            _ => PhpArray::new(),
        },
        _ => PhpArray::new(),
    };
    let description = text(e, "description", "value");
    let fields = rupal_menu::content::MenuLinkContentFields {
        id: e.id().unwrap_or(0),
        uuid: text(e, "uuid", "value"),
        menu_name: text(e, "menu_name", "value"),
        uri: text(e, "link", "uri"),
        link_options,
        title: text(e, "title", "value"),
        description: (!description.is_empty()).then_some(description),
        weight: e
            .get_value("weight", "value")
            .and_then(DbValue::as_i64)
            .unwrap_or(0),
        enabled: e.get_value("enabled", "value").and_then(DbValue::as_i64) == Some(1),
        expanded: e.get_value("expanded", "value").and_then(DbValue::as_i64) == Some(1),
        parent: text(e, "parent", "value"),
    };
    rupal_menu::content::plugin_definition(&fields, &match_path)
}

fn entity_type() -> Result<&'static rupal_entity::entity_type::EntityTypeDefinition, PageError> {
    rupal_entity::entity_type::entity_type("menu_link_content")
        .ok_or_else(|| setup("no menu_link_content entity type"))
}

/// The options of the parent select (`MenuParentFormSelector::getParentSelectOptions()`).
pub fn parent_options(
    ctx: &PageContext,
    menus: &[(String, String)],
    exclude: &str,
) -> Result<Vec<(String, String)>, PageError> {
    let m = ctx
        .menu
        .as_ref()
        .ok_or_else(|| PageError::NotImplemented("menu tree".into()))?;
    let limit = if exclude.is_empty() {
        rupal_menu::links::MAX_DEPTH - 1
    } else {
        // MAX_DEPTH - getChildDepth($id).
        let depth = m.storage.child_depth(exclude);
        rupal_menu::links::MAX_DEPTH.saturating_sub(depth)
    };
    rupal_menu::tree::parent_select_options(
        &m.storage,
        m.access.as_ref(),
        &m.link,
        menus,
        exclude,
        limit,
    )
    .map_err(rupal_page::context::menu_error)
}

/// `MenuLinkContentForm`.
#[derive(Clone)]
pub struct MenuLinkContentForm {
    entity: ContentEntity,
    parents: Vec<(String, String)>,
    services: RequestServices,
    default_langcode: String,
}

impl std::fmt::Debug for MenuLinkContentForm {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("MenuLinkContentForm")
    }
}

#[async_trait]
impl FormInterface for MenuLinkContentForm {
    fn form_id(&self) -> String {
        // ContentEntityForm: `<type>_<bundle>_form` for the `default`
        // operation (add and edit).
        "menu_link_content_menu_link_content_form".into()
    }

    fn base_form_id(&self) -> Option<String> {
        Some("menu_link_content_form".into())
    }

    async fn build_form(
        &self,
        mut form: PhpArray,
        _state: &mut FormState,
        ctx: &FormContext,
    ) -> rupal_form::Result<PhpArray> {
        let e = &self.entity;
        let field = |el: PhpArray, weight: i64| {
            let mut w = arr(&[
                ("#type", Value::str("container")),
                ("#weight", Value::Int(weight)),
                ("#tree", Value::Bool(true)),
            ]);
            w.insert("0", Value::Array(arr(&[("value", Value::Array(el))])));
            w
        };
        let title = arr(&[
            ("#type", Value::str("textfield")),
            ("#title", t("Menu link title", &[])),
            ("#default_value", Value::str(&text(e, "title", "value"))),
            ("#required", Value::Bool(true)),
            ("#maxlength", Value::Int(255)),
        ]);
        set(&mut form, "title", Value::Array(field(title, -5)));
        let mut link = arr(&[
            ("#type", Value::str("container")),
            ("#weight", Value::Int(-2)),
            ("#tree", Value::Bool(true)),
        ]);
        let uri = text(e, "link", "uri");
        let shown = uri
            .strip_prefix("internal:")
            .map(str::to_owned)
            .unwrap_or_else(|| uri.clone());
        link.insert(
            "0",
            Value::Array(arr(&[(
                "uri",
                Value::Array(arr(&[
                    ("#type", Value::str("textfield")),
                    ("#title", t("Link", &[])),
                    ("#default_value", Value::str(&shown)),
                    ("#required", Value::Bool(true)),
                    ("#maxlength", Value::Int(2048)),
                ])),
            )])),
        );
        set(&mut form, "link", Value::Array(link));
        // LinkWidget::formElement() makes `uri` an `entity_autocomplete`
        // element of nodes (the field allows internal links); its process
        // callback stores the (empty) selection settings.
        rupal_form::entity_elements::store_selection_settings(
            ctx,
            &Value::Array(PhpArray::new()),
            "node",
            "default",
            &self.services.settings.hash_salt,
        )
        .await?;
        let checkbox = |title: &str, value: bool, weight: i64| {
            let mut w = arr(&[
                ("#type", Value::str("container")),
                ("#weight", Value::Int(weight)),
                ("#tree", Value::Bool(true)),
            ]);
            w.insert(
                "value",
                Value::Array(arr(&[
                    ("#type", Value::str("checkbox")),
                    ("#title", t(title, &[])),
                    ("#default_value", Value::Bool(value)),
                ])),
            );
            w
        };
        let enabled = e.get_value("enabled", "value").and_then(DbValue::as_i64) != Some(0);
        set(
            &mut form,
            "enabled",
            Value::Array(checkbox("Enabled", enabled, -1)),
        );
        let mut options = PhpArray::new();
        for (k, v) in &self.parents {
            options.insert(k.as_str(), Value::str(v));
        }
        let parent = text(e, "parent", "value");
        let parent = if parent.is_empty() {
            ctx.request
                .query
                .get("parent")
                .map(php::to_str)
                .unwrap_or_default()
        } else {
            parent
        };
        set(
            &mut form,
            "menu_parent",
            Value::Array(arr(&[
                ("#type", Value::str("select")),
                ("#title", t("Parent link", &[])),
                (
                    "#default_value",
                    Value::str(&format!("{}:{parent}", text(e, "menu_name", "value"))),
                ),
                ("#options", Value::Array(options)),
                ("#weight", Value::Int(10)),
                (
                    "#attributes",
                    Value::Array(arr(&[("class", list(&["menu-title-select"]))])),
                ),
            ])),
        );
        let weight = e
            .get_value("weight", "value")
            .and_then(DbValue::as_i64)
            .unwrap_or(0);
        set(
            &mut form,
            "weight",
            Value::Array(field(
                arr(&[
                    ("#type", Value::str("number")),
                    ("#title", t("Weight", &[])),
                    ("#default_value", Value::Int(weight)),
                ]),
                7,
            )),
        );
        let expanded = e.get_value("expanded", "value").and_then(DbValue::as_i64) == Some(1);
        set(
            &mut form,
            "expanded",
            Value::Array(checkbox("Show as expanded", expanded, 0)),
        );
        set(
            &mut form,
            "description",
            Value::Array(field(
                arr(&[
                    ("#type", Value::str("textfield")),
                    ("#title", t("Description", &[])),
                    (
                        "#default_value",
                        Value::str(&text(e, "description", "value")),
                    ),
                    ("#maxlength", Value::Int(255)),
                ]),
                0,
            )),
        );
        let mut actions = arr(&[("#type", Value::str("actions"))]);
        actions.insert(
            "submit",
            Value::Array(arr(&[
                ("#type", Value::str("submit")),
                ("#value", t("Save", &[])),
                ("#submit", list(&["::submitForm", "::save"])),
                ("#button_type", Value::str("primary")),
            ])),
        );
        if let Some(id) = e.id() {
            actions.insert(
                "delete",
                Value::Array(arr(&[
                    ("#type", Value::str("link")),
                    ("#title", t("Delete", &[])),
                    (
                        "#attributes",
                        Value::Array(arr(&[("class", list(&["button", "button--danger"]))])),
                    ),
                    (
                        "#url",
                        rupal_theme::values::url_value(&Url::from_route(
                            "entity.menu_link_content.delete_form",
                            arr(&[("menu_link_content", Value::Int(id))]),
                            PhpArray::new(),
                        )),
                    ),
                ])),
            );
        }
        set(&mut form, "actions", Value::Array(actions));
        Ok(form)
    }

    async fn submit_form(
        &self,
        _form: &mut PhpArray,
        _state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        Ok(())
    }

    async fn call_method(
        &self,
        name: &str,
        form: &mut PhpArray,
        state: &mut FormState,
        ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        match name {
            "submitForm" => self.submit_form(form, state, ctx).await,
            "validateForm" => self.validate_form(form, state, ctx).await,
            "save" => self.save(state, ctx).await,
            other => Err(rupal_form::FormError::UnknownCallback(format!("::{other}"))),
        }
    }
}

fn value_at(state: &FormState, path: &[&str]) -> String {
    let keys: Vec<rupal_php_compat::ArrayKey> = path
        .iter()
        .map(|k| match k.parse::<i64>() {
            Ok(i) => rupal_php_compat::ArrayKey::Int(i),
            Err(_) => rupal_php_compat::ArrayKey::str(k),
        })
        .collect();
    state
        .get_value_at(&keys)
        .map(php::to_str)
        .unwrap_or_default()
}

impl MenuLinkContentForm {
    fn save_context(&self) -> SaveContext<'_> {
        SaveContext {
            time: self.services.time.as_ref(),
            current_user: i64::try_from(self.services.session.uid()).unwrap_or(0),
            default_langcode: &self.default_langcode,
        }
    }

    /// `ContentEntityForm::buildEntity()` + `MenuLinkContentForm::save()`.
    async fn save(&self, state: &mut FormState, ctx: &FormContext) -> rupal_form::Result<()> {
        let storage = SqlContentEntityStorage::new(&self.services.conn, self.entity.entity_type())
            .await
            .map_err(form_err)?;
        let mut e = self.entity.clone();
        // An empty string field is no item (the column stays NULL).
        let one = |k: &str, v: Value| {
            let mut l = PhpArray::new();
            if !matches!(&v, Value::String(s) if s.is_empty()) {
                l.push(Value::Array(arr(&[(k, v)])));
            }
            Value::Array(l)
        };
        storage.set_php(
            &mut e,
            "title",
            &one(
                "value",
                Value::str(&value_at(state, &["title", "0", "value"])),
            ),
        );
        let uri = user_entered_uri(&value_at(state, &["link", "0", "uri"]));
        let mut link = PhpArray::new();
        link.push(Value::Array(arr(&[
            ("uri", Value::str(&uri)),
            ("title", Value::str("")),
            // A `map` property: stored as PHP serialize() bytes.
            ("options", Value::str("a:0:{}")),
        ])));
        storage.set_php(&mut e, "link", &Value::Array(link));
        let description = value_at(state, &["description", "0", "value"]);
        storage.set_php(
            &mut e,
            "description",
            &one("value", Value::str(&description)),
        );
        let weight = value_at(state, &["weight", "0", "value"])
            .parse::<i64>()
            .unwrap_or(0);
        storage.set_php(&mut e, "weight", &one("value", Value::Int(weight)));
        let flag = |k: &str| {
            let v = value_at(state, &[k, "value"]);
            Value::Int(i64::from(!v.is_empty() && v != "0"))
        };
        storage.set_php(&mut e, "enabled", &one("value", flag("enabled")));
        storage.set_php(&mut e, "expanded", &one("value", flag("expanded")));
        let parent = state
            .get_value("menu_parent")
            .map(php::to_str)
            .unwrap_or_default();
        let (menu, parent) = parent.split_once(':').unwrap_or((parent.as_str(), ""));
        storage.set_php(&mut e, "menu_name", &one("value", Value::str(menu)));
        storage.set_php(&mut e, "parent", &one("value", Value::str(parent)));
        // MenuLinkContent::preSave(): internal: links need rediscovery.
        storage.set_php(
            &mut e,
            "rediscover",
            &one("value", Value::Int(i64::from(uri.starts_with("internal:")))),
        );
        let id = storage
            .save(&mut e, &self.save_context())
            .await
            .map_err(form_err)?;
        post_save(&self.services, &e, id).await.map_err(form_err)?;
        ctx.messenger
            .add_message(t("The menu link has been saved.", &[]), "status");
        state.redirect = Some(Url::from_route(
            "entity.menu_link_content.canonical",
            arr(&[("menu_link_content", Value::Int(id))]),
            PhpArray::new(),
        ));
        Ok(())
    }
}

/// `MenuLinkContentDeleteForm`.
#[derive(Clone)]
pub struct MenuLinkContentDeleteForm {
    entity: ContentEntity,
    services: RequestServices,
    log: rupal_page::config_entity::LogContext,
}

impl std::fmt::Debug for MenuLinkContentDeleteForm {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("MenuLinkContentDeleteForm")
    }
}

#[async_trait]
impl FormInterface for MenuLinkContentDeleteForm {
    fn form_id(&self) -> String {
        "menu_link_content_menu_link_content_delete_form".into()
    }

    fn base_form_id(&self) -> Option<String> {
        Some("menu_link_content_confirm_form".into())
    }

    async fn build_form(
        &self,
        mut form: PhpArray,
        _state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<PhpArray> {
        let label = text(&self.entity, "title", "value");
        set(
            &mut form,
            "#title",
            t(
                "Are you sure you want to delete the @entity-type %label?",
                &[
                    ("@entity-type", Value::str("custom menu link")),
                    ("%label", Value::str(&label)),
                ],
            ),
        );
        php::push(
            php::arr_mut(&mut form, "#attributes"),
            "class",
            Value::str("confirmation"),
        );
        set(
            &mut form,
            "description",
            Value::Array(arr(&[("#markup", t("This action cannot be undone.", &[]))])),
        );
        set(
            &mut form,
            "confirm",
            Value::Array(arr(&[
                ("#type", Value::str("hidden")),
                ("#value", Value::Int(1)),
            ])),
        );
        if !php::isset(&form, "#theme") {
            set(&mut form, "#theme", Value::str("confirm_form"));
        }
        let menu = text(&self.entity, "menu_name", "value");
        let mut actions = PhpArray::new();
        actions.insert(
            "submit",
            Value::Array(arr(&[
                ("#type", Value::str("submit")),
                ("#value", t("Delete", &[])),
                ("#submit", list(&["::submitForm"])),
                ("#button_type", Value::str("primary")),
                (
                    "#attributes",
                    Value::Array(arr(&[("class", list(&["button--danger"]))])),
                ),
            ])),
        );
        actions.insert(
            "cancel",
            Value::Array(arr(&[
                ("#type", Value::str("link")),
                ("#title", t("Cancel", &[])),
                (
                    "#attributes",
                    Value::Array(arr(&[(
                        "class",
                        list(&["button", "dialog-cancel", "button--secondary"]),
                    )])),
                ),
                (
                    "#url",
                    rupal_theme::values::url_value(&Url::from_route(
                        "entity.menu.edit_form",
                        arr(&[("menu", Value::str(&menu))]),
                        PhpArray::new(),
                    )),
                ),
                (
                    "#cache",
                    Value::Array(arr(&[("contexts", list(&["url.query_args:destination"]))])),
                ),
            ])),
        );
        actions.insert("#type", Value::str("actions"));
        set(&mut form, "actions", Value::Array(actions));
        Ok(form)
    }

    async fn submit_form(
        &self,
        _form: &mut PhpArray,
        state: &mut FormState,
        ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        let id = self.entity.id().unwrap_or(0);
        // MenuLinkContent::delete(): preDelete() removes the definition
        // and saves the children with the link's parent, then the rows and
        // the cache tags (rupal-entity-form, shared with the links that an
        // entity delete removes).
        rupal_entity_form::menu_link::delete_menu_link_content(&self.services.conn, id)
            .await
            .map_err(form_err)?;
        let label = text(&self.entity, "title", "value");
        ctx.messenger.add_message(
            t(
                "The menu link %title has been deleted.",
                &[("%title", Value::str(&label))],
            ),
            "status",
        );
        // EntityDeleteFormTrait::logDeletionMessage(): the provider's
        // channel, `info`, the singular label as a TranslatableMarkup.
        self.log
            .log_values(
                &self.services.conn,
                rupal_logger::RfcLogLevel::Info,
                "menu_link_content",
                "The @entity-type %label has been deleted.",
                &[
                    (
                        "@entity-type".to_owned(),
                        rupal_logger::LogValue::Translatable("custom menu link".into()),
                    ),
                    ("%label".to_owned(), rupal_logger::LogValue::Str(label)),
                ],
                "",
            )
            .await;
        state.set_redirect(
            "entity.menu.edit_form",
            arr(&[(
                "menu",
                Value::str(&text(&self.entity, "menu_name", "value")),
            )]),
        );
        Ok(())
    }
}

/// `MenuLinkContent::postSave()`: `addDefinition()` / `updateDefinition()`
/// of the plugin definition into `menu_tree`, then the revision cache tag
/// of `ContentEntityStorageBase::resetCache()`.
async fn post_save(services: &RequestServices, e: &ContentEntity, id: i64) -> Result<(), String> {
    // An empty description is NULL in `menu_tree` (rupal-menu writes it).
    let mut def = plugin_definition(e, &services.routes);
    // "Don't update the menu tree if a pending revision was saved." (a save
    // in a workspace). A link created in a
    // workspace was first saved as Live's default revision, unpublished
    // (workspaces' `entityPresave()`), and that save added its tree row;
    // Rupal calls this hook once, after the pending revision.
    let write = if e.is_default_revision() {
        true
    } else {
        def.enabled = false;
        rupal_menu::links::load_rows(&services.conn)
            .await
            .map_err(|e| e.to_string())?
            .iter()
            .all(|r| r.link.id != def.id)
    };
    if write {
        rupal_menu::links::save_link(&services.conn, def)
            .await
            .map_err(|e| e.to_string())?;
    }
    rupal_cache::invalidate_tags_now(
        &services.conn,
        &[format!("menu_link_content:{id}:revisions")],
    )
    .await
    .map_err(|e| e.to_string())?;
    Ok(())
}

/// `$menu_link_content->save()` outside the link forms (menu_ui's node
/// form submit): the entity rows through
/// rupal-entity, then `postSave()` (the `menu_tree` row). Returns the ID.
///
/// # Errors
///
/// A database error.
pub async fn save_entity(
    services: &RequestServices,
    default_langcode: &str,
    e: &mut ContentEntity,
) -> Result<i64, String> {
    let t = e.entity_type();
    let storage = SqlContentEntityStorage::new(&services.conn, t)
        .await
        .map_err(|e| e.to_string())?;
    let ctx = SaveContext {
        time: services.time.as_ref(),
        current_user: i64::try_from(services.session.uid()).unwrap_or(0),
        default_langcode,
    };
    let id = storage.save(e, &ctx).await.map_err(|e| e.to_string())?;
    post_save(services, e, id).await?;
    Ok(id)
}

/// The values of `MenuForm::submitOverviewForm()` for one link: only the
/// changed fields are set.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LinkOverrides {
    /// New weight.
    pub weight: Option<i64>,
    /// New parent plugin ID (`''` for the menu root).
    pub parent: Option<String>,
    /// New enabled flag.
    pub enabled: Option<bool>,
}

/// `MenuLinkManager::updateDefinition($id, $values)` for a
/// `menu_link_content` link (`MenuLinkContent::updateLink($values, TRUE)`):
/// the entity fields are set and the entity is saved (same revision), and
/// `postSave()` writes the `menu_tree` row.
///
/// # Errors
///
/// A database error, or an entity that does not exist.
pub async fn update_link(
    services: &RequestServices,
    default_langcode: &str,
    entity_id: i64,
    overrides: &LinkOverrides,
) -> Result<(), String> {
    let t = rupal_entity::entity_type::entity_type("menu_link_content")
        .ok_or("no menu_link_content entity type")?;
    let storage = SqlContentEntityStorage::new(&services.conn, t)
        .await
        .map_err(|e| e.to_string())?;
    let mut e = storage
        .load_entity(entity_id)
        .await
        .map_err(|e| e.to_string())?
        .ok_or_else(|| format!("menu link {entity_id} does not exist"))?;
    let one = |k: &str, v: Value| {
        let mut l = PhpArray::new();
        l.push(Value::Array(arr(&[(k, v)])));
        Value::Array(l)
    };
    if let Some(w) = overrides.weight {
        storage.set_php(&mut e, "weight", &one("value", Value::Int(w)));
    }
    if let Some(p) = &overrides.parent {
        storage.set_php(&mut e, "parent", &one("value", Value::str(p)));
    }
    if let Some(en) = overrides.enabled {
        storage.set_php(&mut e, "enabled", &one("value", Value::Int(i64::from(en))));
    }
    let ctx = SaveContext {
        time: services.time.as_ref(),
        current_user: i64::try_from(services.session.uid()).unwrap_or(0),
        default_langcode,
    };
    let id = storage
        .save(&mut e, &ctx)
        .await
        .map_err(|e| e.to_string())?;
    post_save(services, &e, id).await
}

/// The page of a form (`rupal_page::form::run_form()`).
pub use rupal_page::form::run_form;

fn menu_label(ctx: &PageContext, menu: &str) -> String {
    ctx.config
        .string(&format!("system.menu.{menu}"), &["label"])
        .unwrap_or_else(|| menu.to_owned())
}

async fn menu_label_db(conn: &rupal_database::Connection, menu: &str) -> String {
    rupal_config::DatabaseStorage::cached(conn)
        .read("", &format!("system.menu.{menu}"))
        .await
        .ok()
        .flatten()
        .and_then(|v| v.get("label").and_then(Value::as_str).map(str::to_owned))
        .unwrap_or_else(|| menu.to_owned())
}

pub async fn all_menus(conn: &rupal_database::Connection) -> Vec<(String, String)> {
    let storage = rupal_config::DatabaseStorage::cached(conn);
    let mut out = Vec::new();
    for name in storage
        .list_all("", "system.menu.")
        .await
        .unwrap_or_default()
    {
        let id = name.trim_start_matches("system.menu.").to_owned();
        out.push((id.clone(), menu_label_db(conn, &id).await));
    }
    out.sort_by(|a, b| a.1.cmp(&b.1));
    out
}

pub fn langcode(ctx: &PageContext) -> String {
    ctx.config
        .string("system.site", &["default_langcode"])
        .unwrap_or_else(|| "en".into())
}

async fn load_link(ctx: &PageContext, req: &ControllerRequest) -> Result<ContentEntity, PageError> {
    let id = ctx
        .request
        .raw_parameter("menu_link_content")
        .and_then(|n| n.parse::<i64>().ok())
        .ok_or_else(|| setup("no menu_link_content parameter"))?;
    let storage = SqlContentEntityStorage::new(&req.services.conn, entity_type()?)
        .await
        .map_err(setup)?;
    storage
        .load_entity(id)
        .await
        .map_err(setup)?
        .ok_or_else(|| setup(format!("menu link {id} vanished")))
}

fn needs_request() -> PageError {
    PageError::NotImplemented("menu link forms need the request".into())
}

/// `MenuController::addLink()` (`entity.menu.add_link_form`).
#[plugin(Controller, id = "Drupal\\menu_link_content\\Controller\\MenuController.addLink", definition = ControllerDefinition {
    callable: Cow::Borrowed("\\Drupal\\menu_link_content\\Controller\\MenuController::addLink"),
})]
#[derive(Debug)]
pub struct AddLinkController;

impl CreatePlugin<Controller> for AddLinkController {
    fn create(_args: CreateArgs<'_, Controller>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

impl HtmlController for AddLinkController {
    fn main_content(&self, _ctx: &PageContext) -> Result<MainContent, PageError> {
        Err(needs_request())
    }

    fn handle<'a>(
        &'a self,
        ctx: &'a PageContext,
        request: &'a Arc<ControllerRequest>,
    ) -> ControllerFuture<'a> {
        Box::pin(async move {
            let menu = ctx
                .request
                .raw_parameter("menu")
                .ok_or_else(|| setup("no menu parameter"))?
                .to_owned();
            let storage = SqlContentEntityStorage::new(&request.services.conn, entity_type()?)
                .await
                .map_err(setup)?;
            let lc = langcode(ctx);
            let save_ctx = SaveContext {
                time: request.services.time.as_ref(),
                current_user: i64::try_from(ctx.account.uid).unwrap_or(0),
                default_langcode: &lc,
            };
            let entity = storage
                .create(
                    &[
                        ("menu_name".into(), Value::str(&menu)),
                        ("bundle".into(), Value::str("menu_link_content")),
                    ],
                    &save_ctx,
                )
                .await
                .map_err(setup)?;
            let label = menu_label(ctx, &menu);
            let form = MenuLinkContentForm {
                parents: parent_options(ctx, &[(menu.clone(), label)], "")?,
                entity,
                services: request.services.clone(),
                default_langcode: lc.clone(),
            };
            run_form(&form, rupal_page::form::form_context(ctx, request)).await
        })
    }
}

/// `entity_form.menu_link_content.default` (edit).
#[plugin(Controller, id = "entity_form.menu_link_content.default", definition = ControllerDefinition {
    callable: Cow::Borrowed("entity_form.menu_link_content.default"),
})]
#[derive(Debug)]
pub struct EditLinkController;

impl CreatePlugin<Controller> for EditLinkController {
    fn create(_args: CreateArgs<'_, Controller>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

impl HtmlController for EditLinkController {
    fn main_content(&self, _ctx: &PageContext) -> Result<MainContent, PageError> {
        Err(needs_request())
    }

    fn handle<'a>(
        &'a self,
        ctx: &'a PageContext,
        request: &'a Arc<ControllerRequest>,
    ) -> ControllerFuture<'a> {
        Box::pin(async move {
            let entity = load_link(ctx, request).await?;
            let menus = all_menus(&request.services.conn).await;
            let form = MenuLinkContentForm {
                parents: parent_options(ctx, &menus, &plugin_id(&entity))?,
                entity,
                services: request.services.clone(),
                default_langcode: langcode(ctx),
            };
            run_form(&form, rupal_page::form::form_context(ctx, request)).await
        })
    }
}

/// `entity_form.menu_link_content.delete`.
#[plugin(Controller, id = "entity_form.menu_link_content.delete", definition = ControllerDefinition {
    callable: Cow::Borrowed("entity_form.menu_link_content.delete"),
})]
#[derive(Debug)]
pub struct DeleteLinkController;

impl CreatePlugin<Controller> for DeleteLinkController {
    fn create(_args: CreateArgs<'_, Controller>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

impl HtmlController for DeleteLinkController {
    fn main_content(&self, _ctx: &PageContext) -> Result<MainContent, PageError> {
        Err(needs_request())
    }

    fn handle<'a>(
        &'a self,
        ctx: &'a PageContext,
        request: &'a Arc<ControllerRequest>,
    ) -> ControllerFuture<'a> {
        Box::pin(async move {
            let form = MenuLinkContentDeleteForm {
                entity: load_link(ctx, request).await?,
                services: request.services.clone(),
                log: rupal_page::config_entity::LogContext::of(ctx, request),
            };
            run_form(&form, rupal_page::form::form_context(ctx, request)).await
        })
    }
}

// Update registrations of the module.
pub mod help;
mod updates;

/// `$menu_link_content->delete()` by ID for the "Delete all custom menu
/// links" batch of the uninstall page.
fn delete_registered<'a>(
    _ctx: &'a PageContext,
    request: &'a ControllerRequest,
    id: i64,
) -> rupal_page::entity_delete::DeleteFuture<'a> {
    Box::pin(rupal_entity_form::menu_link::delete_menu_link_content(
        &request.services.conn,
        id,
    ))
}

inventory::submit! {
    rupal_page::entity_delete::EntityDelete {
        entity_type: "menu_link_content",
        delete: delete_registered,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn user_entered_uri_like_link_widget() {
        assert_eq!(user_entered_uri("/node/1"), "internal:/node/1");
        assert_eq!(user_entered_uri("<front>"), "internal:/");
        assert_eq!(
            user_entered_uri("https://example.com"),
            "https://example.com"
        );
        assert_eq!(user_entered_uri(" "), "");
    }
}
