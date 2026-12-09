//! The forms of a static menu link:
//!
//! - `MenuLinkEditForm` (`menu_ui.link_edit`,
//!   `/admin/structure/menu/link/{menu_link_plugin}/edit`) with
//!   `MenuLinkDefaultForm`: enabled, expanded, parent and weight of a link
//!   that a module declares. The submit is `MenuLinkManager::
//!   updateDefinition()`: `StaticMenuLinkOverrides::saveOverride()` into
//!   `core.menu.static_menu_link_overrides` and `MenuTreeStorage::save()` of
//!   the link's row.
//! - `MenuLinkResetForm` (`menu_ui.link_reset`), allowed when the link has
//!   an override (`linkIsResettable()`): `resetLink()` deletes the override
//!   and saves the discovered definition.
//!
//! - The link of a page display of a view (`views_view:views.<view>.<display>`)
//!   has `ViewsMenuLinkForm`: the same form with its title and description;
//!   the submit (`ViewsMenuLink::updateLink()`) writes the changed menu
//!   options into the view's display and saves the view, then the tree row.
//!
//! A link that moves takes its children with it (`moveChildren()` in
//! `rupal_menu::links::save_link()`). The link of a `menu_link_content`
//! entity has its own form (menu_link_content's routes); another form
//! class answers 501.

use std::sync::Arc;

use async_trait::async_trait;
use rupal_form::php::{self, list, set, t};
use rupal_form::{FormContext, FormInterface, FormState};
use rupal_menu::links::MenuLinkDefinition;
use rupal_page::controller::{ControllerRequest, ControllerResponse};
use rupal_page::custom_access::{AccessFuture, CustomAccess, CustomAccessArgs, CustomAccessCheck};
use rupal_page::{PageContext, PageError, RequestServices};
use rupal_php_compat::{ArrayKey, PhpArray, Value};
use rupal_routing::Url;

/// The class of the links a module declares.
const DEFAULT_CLASS: &str = "Drupal\\Core\\Menu\\MenuLinkDefault";
/// Their form class.
const DEFAULT_FORM: &str = "Drupal\\Core\\Menu\\Form\\MenuLinkDefaultForm";
/// The form class of the links of views (`ViewsMenuLink`).
const VIEWS_FORM: &str = "Drupal\\views\\Plugin\\Menu\\Form\\ViewsMenuLinkForm";
/// The overrides config.
const OVERRIDES: &str = "core.menu.static_menu_link_overrides";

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

/// `StaticMenuLinkOverrides::encodeId()`.
#[must_use]
pub fn encode_id(id: &str) -> String {
    id.replace('.', "__")
}

/// `core.menu.static_menu_link_overrides:definitions`.
async fn overrides(conn: &rupal_database::Connection) -> Result<PhpArray, String> {
    let storage = rupal_config::DatabaseStorage::cached(conn);
    Ok(
        match storage
            .read("", OVERRIDES)
            .await
            .map_err(|e| e.to_string())?
        {
            Some(v) => v
                .get("definitions")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default(),
            None => PhpArray::new(),
        },
    )
}

/// Writes `definitions` (`->save(TRUE)`: trusted data, no schema cast).
async fn save_overrides(
    conn: &rupal_database::Connection,
    definitions: PhpArray,
) -> Result<(), String> {
    let storage = rupal_config::DatabaseStorage::cached(conn);
    let factory = rupal_config::ConfigFactory::new(&storage);
    let mut config = factory
        .get_editable(OVERRIDES)
        .await
        .map_err(|e| e.to_string())?;
    let mut data = config.data().clone();
    data.insert("definitions", Value::Array(definitions));
    config.set_data(data);
    config.save().await.map_err(|e| e.to_string())
}

/// `StaticMenuLinkOverrides::saveOverride($id, $definition)`: the five
/// keys in PHP's order, cast, merged over an existing override.
#[must_use]
pub fn override_entry(link: &MenuLinkDefinition, existing: Option<&PhpArray>) -> PhpArray {
    let mut entry = arr(&[
        ("menu_name", Value::str(&link.menu_name)),
        ("parent", Value::str(&link.parent)),
        ("weight", Value::Int(link.weight)),
        ("expanded", Value::Bool(link.expanded)),
        ("enabled", Value::Bool(link.enabled)),
    ]);
    if let Some(e) = existing {
        for (k, v) in e.iter() {
            if !entry.contains_key(k.clone()) {
                entry.insert(k.clone(), v.clone());
            }
        }
    }
    entry
}

/// A link of a module (`MenuLinkDefault`, overridable in
/// `core.menu.static_menu_link_overrides`).
pub(crate) fn is_static_default(link: &MenuLinkDefinition) -> bool {
    link.class == DEFAULT_CLASS
}

/// `MenuLinkManager::updateDefinition($id, $values)` of a static link:
/// `MenuLinkDefault::updateLink($values, TRUE)` (the new definition's five
/// override keys merged into `core.menu.static_menu_link_overrides`), then
/// `MenuTreeStorage::save()` (the subtree moves with the link).
pub(crate) async fn update_static_link(
    conn: &rupal_database::Connection,
    link: MenuLinkDefinition,
) -> Result<(), String> {
    let mut all = overrides(conn).await?;
    let key = encode_id(&link.id);
    let existing = all.get(key.as_str()).and_then(Value::as_array).cloned();
    all.insert(
        key.as_str(),
        Value::Array(override_entry(&link, existing.as_ref())),
    );
    save_overrides(conn, all).await?;
    rupal_menu::links::save_link(conn, link)
        .await
        .map_err(|e| e.to_string())?;
    Ok(())
}

/// `linkIsResettable()`: a link of a module with an override.
fn resettable(link: &MenuLinkDefinition, overrides: &PhpArray) -> bool {
    link.class == DEFAULT_CLASS && overrides.contains_key(encode_id(&link.id).as_str())
}

fn reset_access<'a>(args: &'a CustomAccessArgs<'a>) -> AccessFuture<'a> {
    Box::pin(async move {
        let id = args
            .raw_parameters
            .get("menu_link_plugin")
            .map(php::to_str)
            .unwrap_or_default();
        let rows = rupal_menu::links::load_rows(args.conn)
            .await
            .map_err(|e| e.to_string())?;
        let Some(row) = rows.into_iter().find(|r| r.link.id == id) else {
            return Ok(CustomAccess::Neutral);
        };
        let overrides = overrides(args.conn).await?;
        Ok(CustomAccess::allowed_if(resettable(&row.link, &overrides)))
    })
}

inventory::submit! {
    CustomAccessCheck {
        callable: "\\Drupal\\menu_ui\\Form\\MenuLinkResetForm::linkIsResettable",
        module: "menu_ui",
        check: reset_access,
    }
}

/// The link of the route parameter (`MenuLinkPluginConverter`).
fn route_link(ctx: &PageContext) -> Result<MenuLinkDefinition, PageError> {
    let id = ctx
        .request
        .raw_parameter("menu_link_plugin")
        .ok_or(PageError::NotFound)?;
    let menu = ctx
        .menu
        .as_ref()
        .ok_or_else(|| PageError::NotImplemented("menu tree".into()))?;
    menu.storage
        .load(id)
        .map(|r| r.link.clone())
        .ok_or(PageError::NotFound)
}

/// The view of a `ViewsMenuLink` (`loadView()`).
#[derive(Clone, Debug)]
struct ViewsLink {
    view_id: String,
    display_id: String,
    /// The view's label.
    label: String,
    /// The view's edit page (`entity.view.edit_form`) when views_ui is
    /// enabled.
    edit_url: Option<String>,
    /// The display's `menu` option: `title`, `description`.
    title: String,
    description: String,
}

/// `MenuLinkEditForm` with `MenuLinkDefaultForm` (or `ViewsMenuLinkForm`).
#[derive(Clone)]
pub struct MenuLinkEditForm {
    link: MenuLinkDefinition,
    /// The link's title, its URL and the provider's name.
    title: String,
    url: Url,
    provider: String,
    parents: Vec<(String, String)>,
    views: Option<ViewsLink>,
    services: RequestServices,
}

impl std::fmt::Debug for MenuLinkEditForm {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("MenuLinkEditForm")
    }
}

#[async_trait]
impl FormInterface for MenuLinkEditForm {
    fn form_id(&self) -> String {
        "menu_link_edit".into()
    }

    async fn build_form(
        &self,
        mut form: PhpArray,
        _state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<PhpArray> {
        let value = |v: Value| Value::Array(arr(&[("#type", Value::str("value")), ("#value", v)]));
        set(&mut form, "menu_link_id", value(Value::str(&self.link.id)));
        // ViewsMenuLinkForm::buildConfigurationForm(): the title field first.
        if let Some(v) = &self.views {
            set(
                &mut form,
                "title",
                Value::Array(arr(&[
                    ("#type", Value::str("textfield")),
                    ("#title", t("Title", &[])),
                    ("#default_value", Value::str(&v.title)),
                    ("#weight", Value::Int(-10)),
                ])),
            );
            set(
                &mut form,
                "description",
                Value::Array(arr(&[
                    ("#type", Value::str("textfield")),
                    ("#title", t("Description", &[])),
                    (
                        "#description",
                        t("Shown when hovering over the menu link.", &[]),
                    ),
                    ("#default_value", Value::str(&v.description)),
                    ("#weight", Value::Int(-5)),
                ])),
            );
        }
        set(
            &mut form,
            "#title",
            t(
                "Edit menu link %title",
                &[("%title", Value::str(&self.title))],
            ),
        );
        set(
            &mut form,
            "info",
            Value::Array(arr(&[
                ("#type", Value::str("item")),
                (
                    "#title",
                    t(
                        "This link is provided by the @name module. The title and path cannot be edited.",
                        &[("@name", Value::str(&self.provider))],
                    ),
                ),
            ])),
        );
        if let Some(v) = &self.views
            && let Some(Value::Array(mut info)) = form.get("info").cloned()
        {
            let message = match &v.edit_url {
                Some(url) => t(
                    "This link is provided by the Views module. The path can be changed by editing the view <a href=\":url\">@label</a>",
                    &[(":url", Value::str(url)), ("@label", Value::str(&v.label))],
                ),
                None => t(
                    "This link is provided by the Views module from view %label.",
                    &[("%label", Value::str(&v.label))],
                ),
            };
            info.insert("#title", message);
            info.insert("#weight", Value::Int(-8));
            set(&mut form, "info", Value::Array(info));
        }
        set(&mut form, "id", value(Value::str(&self.link.id)));
        set(
            &mut form,
            "path",
            Value::Array(arr(&[
                (
                    "link",
                    Value::Array(arr(&[
                        ("#type", Value::str("link")),
                        ("#title", Value::str(&self.title)),
                        ("#url", rupal_theme::values::url_value(&self.url)),
                    ])),
                ),
                ("#type", Value::str("item")),
                ("#title", t("Link", &[])),
            ])),
        );
        if self.views.is_some()
            && let Some(Value::Array(mut path)) = form.get("path").cloned()
        {
            path.insert("#weight", Value::Int(-7));
            set(&mut form, "path", Value::Array(path));
        }
        set(
            &mut form,
            "enabled",
            Value::Array(arr(&[
                ("#type", Value::str("checkbox")),
                ("#title", t("Enable menu link", &[])),
                (
                    "#description",
                    t(
                        "Menu links that are not enabled will not be listed in any menu.",
                        &[],
                    ),
                ),
                ("#default_value", Value::Bool(self.link.enabled)),
            ])),
        );
        set(
            &mut form,
            "expanded",
            Value::Array(arr(&[
                ("#type", Value::str("checkbox")),
                ("#title", t("Show as expanded", &[])),
                (
                    "#description",
                    t(
                        "If selected and this menu link has children, the menu will always appear expanded. This option may be overridden for the entire menu tree when placing a menu block.",
                        &[],
                    ),
                ),
                ("#default_value", Value::Bool(self.link.expanded)),
            ])),
        );
        // MenuParentFormSelector::parentSelectElement().
        if !self.parents.is_empty() {
            let mut options = PhpArray::new();
            for (k, v) in &self.parents {
                options.insert(ArrayKey::php(k.as_bytes()), Value::str(v));
            }
            let mut parent = format!("{}:{}", self.link.menu_name, self.link.parent);
            if !options.contains_key(ArrayKey::php(parent.as_bytes())) {
                parent = format!("{}:", self.link.menu_name);
            }
            let mut element = arr(&[
                ("#type", Value::str("select")),
                ("#options", Value::Array(options.clone())),
            ]);
            if options.contains_key(ArrayKey::php(parent.as_bytes())) {
                element.insert("#default_value", Value::str(&parent));
            }
            element.insert("#title", t("Parent link", &[]));
            element.insert(
                "#description",
                t(
                    "The maximum depth for a link and all its children is fixed. Some menu links may not be available as parents if selecting them would exceed this limit.",
                    &[],
                ),
            );
            element.insert(
                "#attributes",
                Value::Array(arr(&[("class", list(&["menu-title-select"]))])),
            );
            set(&mut form, "menu_parent", Value::Array(element));
        }
        let delta = self.link.weight.abs().max(50);
        set(
            &mut form,
            "weight",
            Value::Array(arr(&[
                ("#type", Value::str("number")),
                ("#min", Value::Int(-delta)),
                ("#max", Value::Int(delta)),
                ("#default_value", Value::Int(self.link.weight)),
                ("#title", t("Weight", &[])),
                (
                    "#description",
                    t(
                        "Link weight among links in the same menu at the same depth. In the menu, the links with high weight will sink and links with a low weight will be positioned nearer the top.",
                        &[],
                    ),
                ),
            ])),
        );
        let mut actions = arr(&[("#type", Value::str("actions"))]);
        actions.insert(
            "submit",
            Value::Array(arr(&[
                ("#type", Value::str("submit")),
                ("#value", t("Save", &[])),
                ("#button_type", Value::str("primary")),
            ])),
        );
        set(&mut form, "actions", Value::Array(actions));
        Ok(form)
    }

    async fn submit_form(
        &self,
        _form: &mut PhpArray,
        state: &mut FormState,
        ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        // MenuLinkDefaultForm::extractFormValues().
        let flag = |k: &str| {
            state
                .get_value(k)
                .is_some_and(|v| !rupal_render::markup::php_empty(v))
        };
        let mut link = self.link.clone();
        link.enabled = flag("enabled");
        link.expanded = flag("expanded");
        link.weight =
            rupal_typed_data::php::to_int(state.get_value("weight").unwrap_or(&Value::Int(0)));
        let parent = state
            .get_value("menu_parent")
            .map(php::to_str)
            .unwrap_or_default();
        let (menu_name, parent) = match parent.split_once(':') {
            Some((m, p)) => (m.to_owned(), Some(p.to_owned())),
            None => (parent.clone(), None),
        };
        if !menu_name.is_empty() {
            link.menu_name = menu_name;
        }
        if let Some(p) = parent {
            link.parent = p;
        }
        let conn = &self.services.conn;
        if let Some(v) = &self.views {
            // ViewsMenuLinkForm::extractFormValues() and
            // ViewsMenuLink::updateLink($values, TRUE).
            let text = |k: &str| state.get_value(k).map(php::to_str).unwrap_or_default();
            let (title, description) = (text("title"), text("description"));
            update_view_menu(conn, v, &link, &title, &description)
                .await
                .map_err(form_err)?;
            link.title = rupal_menu::Title::Plain(title);
            link.description = rupal_menu::Title::Plain(description);
        } else {
            // StaticMenuLinkOverrides::saveOverride().
            let mut all = overrides(conn).await.map_err(form_err)?;
            let key = encode_id(&link.id);
            let existing = all.get(key.as_str()).and_then(Value::as_array).cloned();
            all.insert(
                key.as_str(),
                Value::Array(override_entry(&link, existing.as_ref())),
            );
            save_overrides(conn, all).await.map_err(form_err)?;
        }
        // MenuTreeStorage::save() (the subtree moves with the link).
        let menu_name = link.menu_name.clone();
        rupal_menu::links::save_link(conn, link)
            .await
            .map_err(form_err)?;
        ctx.messenger
            .add_message(t("The menu link has been saved.", &[]), "status");
        state.set_redirect(
            "entity.menu.edit_form",
            arr(&[("menu", Value::str(&menu_name))]),
        );
        Ok(())
    }
}

/// `ViewsMenuLink::updateLink($new_definition_values, TRUE)`: the menu
/// options that are empty or differ (`!=`) are set on the view's display
/// (in the schema order of the mapping, cast like the `views.display.page`
/// schema: `weight` integer, `enabled`/`expanded` boolean), and the view
/// is saved when one changed (`View::postSave()`: `config:view_list`,
/// `views_data`; the menu options do not affect the route).
async fn update_view_menu(
    conn: &rupal_database::Connection,
    view: &ViewsLink,
    link: &MenuLinkDefinition,
    title: &str,
    description: &str,
) -> Result<(), String> {
    let values = vec![
        ("menu_name", Value::str(&link.menu_name)),
        ("parent", Value::str(&link.parent)),
        ("weight", Value::Int(link.weight)),
        ("expanded", Value::Bool(link.expanded)),
        ("enabled", Value::Bool(link.enabled)),
        ("title", Value::str(title)),
        ("description", Value::str(description)),
    ];
    update_view_menu_values(conn, &view.view_id, &view.display_id, values).await
}

/// `MenuLinkManager::updateDefinition()` of a views link from the menu
/// form's reorder: `ViewsMenuLink::updateLink($values, TRUE)` with the
/// changed keys only, then `MenuTreeStorage::save()`.
pub(crate) async fn update_views_link_values(
    conn: &rupal_database::Connection,
    link: MenuLinkDefinition,
    values: Vec<(&str, Value)>,
) -> Result<(), String> {
    let meta = |k: &str| link.metadata.get(k).map(php::to_str).unwrap_or_default();
    update_view_menu_values(conn, &meta("view_id"), &meta("display_id"), values).await?;
    rupal_menu::links::save_link(conn, link)
        .await
        .map_err(|e| e.to_string())?;
    Ok(())
}

/// A views link (`ViewsMenuLink`, its form `ViewsMenuLinkForm`).
pub(crate) fn is_views_link(link: &MenuLinkDefinition) -> bool {
    link.form_class.trim_start_matches('\\') == VIEWS_FORM
}

/// The `$overrides` loop of `ViewsMenuLink::updateLink()` and the view save.
async fn update_view_menu_values(
    conn: &rupal_database::Connection,
    view_id: &str,
    display_id: &str,
    values: Vec<(&str, Value)>,
) -> Result<(), String> {
    let storage = rupal_config::DatabaseStorage::cached(conn);
    let factory = rupal_config::ConfigFactory::new(&storage);
    let name = format!("views.view.{view_id}");
    let mut config = factory
        .get_editable(&name)
        .await
        .map_err(|e| e.to_string())?;
    let mut data = config.data().clone();
    let Some(Value::Array(mut displays)) = data.get("display").cloned() else {
        return Err(format!("{name} has no displays"));
    };
    let Some(Value::Array(mut display)) = displays.get(display_id).cloned() else {
        return Err(format!("{name} has no display {display_id}"));
    };
    let mut options = match display.get("display_options") {
        Some(Value::Array(o)) => o.clone(),
        _ => PhpArray::new(),
    };
    let mut menu = match options.get("menu") {
        Some(Value::Array(m)) => m.clone(),
        _ => PhpArray::new(),
    };
    let mut changed = false;
    for (key, new) in values {
        let differs = match menu.get(key) {
            None => true,
            Some(old) => {
                rupal_render::markup::php_empty(old) || php::to_str(old) != php::to_str(&new)
            }
        };
        if differs {
            menu.insert(key, new);
            changed = true;
        }
    }
    if !changed {
        return Ok(());
    }
    // The config save orders a mapping like its schema (the `menu` mapping
    // of `views.display.page`), unknown keys after them.
    const SCHEMA_ORDER: [&str; 9] = [
        "type",
        "title",
        "description",
        "weight",
        "enabled",
        "expanded",
        "menu_name",
        "parent",
        "context",
    ];
    let mut sorted = PhpArray::new();
    for key in SCHEMA_ORDER {
        if let Some(v) = menu.get(key) {
            sorted.insert(key, v.clone());
        }
    }
    for (k, v) in menu.iter() {
        if !sorted.contains_key(k.clone()) {
            sorted.insert(k.clone(), v.clone());
        }
    }
    let menu = sorted;
    options.insert("menu", Value::Array(menu));
    display.insert("display_options", Value::Array(options));
    displays.insert(display_id, Value::Array(display));
    data.insert("display", Value::Array(displays));
    config.set_data(data);
    config.save().await.map_err(|e| e.to_string())?;
    rupal_cache::invalidate_tags_now(
        conn,
        &["config:view_list".to_owned(), "views_data".to_owned()],
    )
    .await
    .map_err(|e| e.to_string())
}

/// `loadView()` of a views link: the view's label and the display's menu
/// title and description.
async fn views_link(
    ctx: &PageContext,
    conn: &rupal_database::Connection,
    link: &MenuLinkDefinition,
) -> Result<ViewsLink, PageError> {
    let meta = |k: &str| link.metadata.get(k).map(php::to_str).unwrap_or_default();
    let (view_id, display_id) = (meta("view_id"), meta("display_id"));
    let storage = rupal_config::DatabaseStorage::cached(conn);
    let Some(Value::Array(view)) = storage
        .read("", &format!("views.view.{view_id}"))
        .await
        .map_err(setup)?
    else {
        return Err(PageError::NotFound);
    };
    let menu = view
        .get("display")
        .and_then(Value::as_array)
        .and_then(|d| d.get(display_id.as_str()))
        .and_then(Value::as_array)
        .and_then(|d| d.get("display_options"))
        .and_then(Value::as_array)
        .and_then(|o| o.get("menu"))
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let text = |a: &PhpArray, k: &str| a.get(k).map(php::to_str).unwrap_or_default();
    let edit_url = ctx.modules.iter().any(|m| m == "views_ui").then(|| {
        format!(
            "/{}admin/structure/views/view/{view_id}",
            ctx.request.language.path_prefix
        )
    });
    Ok(ViewsLink {
        label: text(&view, "label"),
        title: text(&menu, "title"),
        description: text(&menu, "description"),
        view_id,
        display_id,
        edit_url,
    })
}

async fn edit_page(
    ctx: &PageContext,
    request: &Arc<ControllerRequest>,
) -> Result<ControllerResponse, PageError> {
    let link = route_link(ctx)?;
    let form_class = link.form_class.trim_start_matches('\\');
    let views = if form_class == VIEWS_FORM {
        Some(views_link(ctx, &request.services.conn, &link).await?)
    } else if form_class == DEFAULT_FORM {
        None
    } else {
        return Err(PageError::NotImplemented(format!(
            "the menu link form {} of {}",
            link.form_class, link.id
        )));
    };
    let menu = ctx
        .menu
        .as_ref()
        .ok_or_else(|| PageError::NotImplemented("menu tree".into()))?;
    let title = rupal_menu::tree::link_title(&link, &menu.link);
    let url = rupal_menu::tree::link_url(&link, &menu.link, false);
    let provider = rupal_extension::find(&link.provider)
        .map_or_else(|| link.provider.clone(), |e| e.label().to_owned());
    let menus = rupal_module_menu_link_content::all_menus(&request.services.conn).await;
    let parents = rupal_module_menu_link_content::parent_options(ctx, &menus, &link.id)?;
    let form = MenuLinkEditForm {
        link,
        title,
        url,
        provider,
        parents,
        views,
        services: request.services.clone(),
    };
    rupal_page::form::run_form(&form, rupal_page::form::form_context(ctx, request)).await
}

rupal_page::request_controller!(
    /// `menu_ui.link_edit`.
    MenuLinkEditController,
    "Drupal\\menu_ui\\Form\\MenuLinkEditForm",
    |ctx, request| { edit_page(ctx, request).await }
);

/// `MenuLinkResetForm`.
#[derive(Clone)]
pub struct MenuLinkResetForm {
    link: MenuLinkDefinition,
    title: String,
    /// The discovered definition (no override).
    discovered: MenuLinkDefinition,
    /// Its menu once saved (`MenuTreeStorage::preSave()`: the parent's).
    saved_menu: String,
    services: RequestServices,
}

impl std::fmt::Debug for MenuLinkResetForm {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("MenuLinkResetForm")
    }
}

#[async_trait]
impl FormInterface for MenuLinkResetForm {
    fn form_id(&self) -> String {
        "menu_link_reset_confirm".into()
    }

    async fn build_form(
        &self,
        form: PhpArray,
        _state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<PhpArray> {
        let cancel = Url::from_route(
            "entity.menu.edit_form",
            arr(&[("menu", Value::str(&self.link.menu_name))]),
            PhpArray::new(),
        );
        let mut form = rupal_page::config_entity::confirm_form(
            form,
            t(
                "Are you sure you want to reset the link %item to its default values?",
                &[("%item", Value::str(&self.title))],
            ),
            t("Reset", &[]),
            &cancel,
        );
        form.insert(
            "description",
            Value::Array(arr(&[(
                "#markup",
                t(
                    "Any customizations will be lost. This action cannot be undone.",
                    &[],
                ),
            )])),
        );
        Ok(form)
    }

    async fn submit_form(
        &self,
        _form: &mut PhpArray,
        state: &mut FormState,
        ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        let conn = &self.services.conn;
        let menu_name = self.saved_menu.clone();
        reset_link(conn, &self.link.id, self.discovered.clone())
            .await
            .map_err(form_err)?;
        ctx.messenger.add_message(
            t("The menu link was reset to its default settings.", &[]),
            "status",
        );
        state.set_redirect(
            "entity.menu.edit_form",
            arr(&[("menu", Value::str(&menu_name))]),
        );
        Ok(())
    }
}

/// `MenuLinkManager::resetInstance()`: `StaticMenuLinkOverrides::
/// deleteOverride()`, then the discovered definition saved into the tree.
pub(crate) async fn reset_link(
    conn: &rupal_database::Connection,
    id: &str,
    discovered: MenuLinkDefinition,
) -> Result<(), String> {
    let mut all = overrides(conn).await?;
    let key = encode_id(id);
    if all.contains_key(key.as_str()) {
        all.remove(key.as_str());
        save_overrides(conn, all).await?;
    }
    rupal_menu::links::save_link(conn, discovered)
        .await
        .map(|_| ())
        .map_err(|e| e.to_string())
}

/// The static links of `menu` that `deleteLinksInMenu()` resets
/// (`isResettable()`: an override), with their discovered definitions.
pub(crate) async fn resettable_in_menu(
    ctx: &PageContext,
    request: &ControllerRequest,
    menu: &str,
) -> Result<Vec<MenuLinkDefinition>, PageError> {
    let conn = &request.services.conn;
    let all = overrides(conn).await.map_err(setup)?;
    let rows = rupal_menu::links::load_rows(conn).await.map_err(setup)?;
    let mut out = Vec::new();
    for row in rows
        .iter()
        .filter(|r| r.link.menu_name == menu && resettable(&r.link, &all))
    {
        out.push(discovered_definition(ctx, request, &row.link.id).await?);
    }
    Ok(out)
}

/// The definition of `id` as discovery makes it, without overrides
/// (`MenuLinkManager::getDefinitions()`).
async fn discovered_definition(
    ctx: &PageContext,
    request: &ControllerRequest,
    id: &str,
) -> Result<MenuLinkDefinition, PageError> {
    let extensions: Vec<rupal_menu::links::Extension> = ctx
        .modules
        .iter()
        .map(|m| rupal_menu::links::Extension::declared(m))
        .collect();
    let mut node_types = Vec::new();
    for (name, data) in ctx.config.with_prefix("node.type.") {
        let _ = name;
        node_types.push((
            data.get("type").map(php::to_str).unwrap_or_default(),
            data.get("name").map(php::to_str).unwrap_or_default(),
            0,
        ));
    }
    let routes = &request.services.routes;
    let exists = |r: &str| routes.route_by_name(r).is_some();
    let definitions = rupal_menu::links::discover(&rupal_menu::links::DiscoveryInput {
        extensions: &extensions,
        node_types: &node_types,
        route_exists: &exists,
        static_overrides: &PhpArray::new(),
        menu_link_content: Vec::new(),
        views: Vec::new(),
        create_links_weight: 0,
    })
    .map_err(setup)?;
    definitions
        .into_iter()
        .find(|d| d.id == id)
        .ok_or_else(|| PageError::NotImplemented(format!("the discovered definition of {id}")))
}

async fn reset_page(
    ctx: &PageContext,
    request: &Arc<ControllerRequest>,
) -> Result<ControllerResponse, PageError> {
    let link = route_link(ctx)?;
    let menu = ctx
        .menu
        .as_ref()
        .ok_or_else(|| PageError::NotImplemented("menu tree".into()))?;
    let title = rupal_menu::tree::link_title(&link, &menu.link);
    let discovered = discovered_definition(ctx, request, &link.id).await?;
    let saved_menu = menu.storage.load(&discovered.parent).map_or_else(
        || discovered.menu_name.clone(),
        |p| p.link.menu_name.clone(),
    );
    let form = MenuLinkResetForm {
        link,
        title,
        saved_menu,
        discovered,
        services: request.services.clone(),
    };
    rupal_page::form::run_form(&form, rupal_page::form::form_context(ctx, request)).await
}

rupal_page::request_controller!(
    /// `menu_ui.link_reset`.
    MenuLinkResetController,
    "Drupal\\menu_ui\\Form\\MenuLinkResetForm",
    |ctx, request| { reset_page(ctx, request).await }
);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn override_entries_follow_php() {
        let mut link = MenuLinkDefinition::new("system.admin_content");
        link.menu_name = "admin".into();
        link.parent = "system.admin".into();
        link.weight = -10;
        link.enabled = false;
        assert_eq!(encode_id(&link.id), "system__admin_content");
        let entry = override_entry(&link, None);
        let keys: Vec<String> = entry.iter().map(|(k, _)| php::key_str(k)).collect();
        assert_eq!(
            keys,
            ["menu_name", "parent", "weight", "expanded", "enabled"]
        );
        assert_eq!(
            String::from_utf8(rupal_php_compat::serialize(&Value::Array(entry))).expect("utf8"),
            "a:5:{s:9:\"menu_name\";s:5:\"admin\";s:6:\"parent\";s:12:\"system.admin\";s:6:\"weight\";i:-10;s:8:\"expanded\";b:0;s:7:\"enabled\";b:0;}"
        );
    }
}
