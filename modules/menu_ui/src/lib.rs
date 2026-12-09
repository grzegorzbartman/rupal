//! Rupal port of the Drupal core module `menu_ui` (`docs/guides/modules/menu_ui.md`): the menu list (`MenuListBuilder`,
//! `entity.menu.collection`) and the menu edit form (`MenuForm` with
//! `buildOverviewForm()`, `entity.menu.edit_form`) with its submit
//! (`submitOverviewForm()`: weight, parent and enabled of each link through
//! `updateDefinition()`).

rupal_hook::module!("menu_ui");

pub mod form_alters;
pub mod link_forms;
pub mod parent_options;

use std::borrow::Cow;
use std::sync::Arc;

use async_trait::async_trait;
use rupal_form::php::{self, list, set, t};
use rupal_form::{FormContext, FormInterface, FormState};
use rupal_menu::tree::{MenuTreeParameters, Tree, generate_index_and_sort, link_title, link_url};
use rupal_module_menu_link_content::run_form;
use rupal_page::controller::{Controller, ControllerDefinition, HtmlController};
use rupal_page::{
    ControllerFuture, ControllerRequest, ControllerResponse, MainContent, PageContext, PageError,
    RequestServices,
};
use rupal_php_compat::{PhpArray, Value};
use rupal_plugin::{CreateArgs, CreatePlugin, PluginError, plugin};
use rupal_routing::Url;

/// A public item that keeps this crate linked (`link_modules!`).
pub const MODULE: &str = "menu_ui";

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

fn url(route: &str, params: PhpArray, query: PhpArray) -> Value {
    let mut options = PhpArray::new();
    if !query.is_empty() {
        options.insert("query", Value::Array(query));
    }
    rupal_theme::values::url_value(&Url::from_route(route, params, options))
}

fn needs_request() -> PageError {
    PageError::NotImplemented("menu admin pages need the request".into())
}

/// `MenuListBuilder` (`entity_list.menu`).
#[plugin(Controller, id = "entity_list.menu", definition = ControllerDefinition {
    callable: Cow::Borrowed("entity_list.menu"),
})]
#[derive(Debug)]
pub struct MenuListController;

impl CreatePlugin<Controller> for MenuListController {
    fn create(_args: CreateArgs<'_, Controller>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

impl HtmlController for MenuListController {
    fn main_content(&self, _ctx: &PageContext) -> Result<MainContent, PageError> {
        Err(needs_request())
    }

    fn handle<'a>(
        &'a self,
        ctx: &'a PageContext,
        request: &'a Arc<ControllerRequest>,
    ) -> ControllerFuture<'a> {
        Box::pin(async move {
            let storage = rupal_config::DatabaseStorage::cached(&request.services.conn);
            let mut menus: Vec<PhpArray> = Vec::new();
            for name in storage.list_all("", "system.menu.").await.map_err(setup)? {
                if let Some(Value::Array(d)) = storage.read("", &name).await.map_err(setup)? {
                    menus.push(d);
                }
            }
            // ConfigEntityListBuilder::load() with SORT_KEY label.
            menus.sort_by(|a, b| {
                php::str_of(a, "label")
                    .to_lowercase()
                    .cmp(&php::str_of(b, "label").to_lowercase())
            });
            let mut header = PhpArray::new();
            header.insert("title", t("Title", &[]));
            header.insert(
                "description",
                Value::Array(arr(&[
                    ("data", t("Description", &[])),
                    ("class", list(&["priority-medium"])),
                ])),
            );
            header.insert("operations", t("Operations", &[]));
            let mut rows = PhpArray::new();
            for m in &menus {
                let id = php::str_of(m, "id");
                let label = php::str_of(m, "label");
                let mut ops = PhpArray::new();
                ops.insert(
                    "edit",
                    Value::Array(arr(&[
                        ("title", t("Edit menu", &[])),
                        ("weight", Value::Int(10)),
                        (
                            "attributes",
                            Value::Array(arr(&[(
                                "aria-label",
                                t("Edit @label", &[("@label", Value::str(&label))]),
                            )])),
                        ),
                        (
                            "url",
                            url(
                                "entity.menu.edit_form",
                                arr(&[("menu", Value::str(&id))]),
                                PhpArray::new(),
                            ),
                        ),
                    ])),
                );
                ops.insert(
                    "add",
                    Value::Array(arr(&[
                        ("title", t("Add link", &[])),
                        ("weight", Value::Int(20)),
                        (
                            "url",
                            url(
                                "entity.menu.add_link_form",
                                arr(&[("menu", Value::str(&id))]),
                                PhpArray::new(),
                            ),
                        ),
                        (
                            "query",
                            Value::Array(arr(&[(
                                "destination",
                                Value::str(
                                    &ctx.url_path(&format!("/admin/structure/menu/manage/{id}")),
                                ),
                            )])),
                        ),
                    ])),
                );
                // ConfigTranslationHooks::entityOperation() (weight 50).
                if let Some(u) = ctx
                    .config_translation_overview_url(&format!("/admin/structure/menu/manage/{id}"))
                {
                    ops.insert(
                        "translate",
                        Value::Array(arr(&[
                            ("title", t("Translate", &[])),
                            ("weight", Value::Int(50)),
                            ("url", rupal_theme::values::url_value(&u)),
                        ])),
                    );
                }
                if !php::truthy(m, "locked") {
                    ops.insert(
                        "delete",
                        Value::Array(arr(&[
                            ("title", t("Delete menu", &[])),
                            ("weight", Value::Int(100)),
                            (
                                "url",
                                url(
                                    "entity.menu.delete_form",
                                    arr(&[("menu", Value::str(&id))]),
                                    PhpArray::new(),
                                ),
                            ),
                        ])),
                    );
                }
                let mut row = PhpArray::new();
                row.insert(
                    "title",
                    Value::Array(arr(&[
                        ("data", Value::str(&label)),
                        ("class", list(&["menu-label"])),
                    ])),
                );
                row.insert(
                    "description",
                    Value::Array(arr(&[(
                        "data",
                        Value::Array(arr(&[(
                            "#markup",
                            Value::str(&php::str_of(m, "description")),
                        )])),
                    )])),
                );
                let operations = rupal_form::admin_elements::operations_element(ops, &ctx.theme);
                row.insert(
                    "operations",
                    Value::Array(arr(&[("data", Value::Array(operations))])),
                );
                rows.insert(id.as_str(), Value::Array(row));
            }
            let mut table = arr(&[
                ("#type", Value::str("table")),
                ("#header", Value::Array(header)),
                ("#title", Value::Null),
                ("#rows", Value::Array(rows)),
                (
                    "#empty",
                    t(
                        "There are no @label yet.",
                        &[("@label", Value::str("menus"))],
                    ),
                ),
                (
                    "#cache",
                    Value::Array(arr(&[
                        ("contexts", Value::Array(PhpArray::new())),
                        ("tags", list(&["config:menu_list"])),
                    ])),
                ),
            ]);
            rupal_form::admin_elements::with_element_info(&mut table, "table", &ctx.theme);
            let mut build = PhpArray::new();
            build.insert("table", Value::Array(table));
            php::push(
                php::arr_mut(&mut build, "#attached"),
                "library",
                Value::str("menu_ui/drupal.menu_ui.adminforms"),
            );
            Ok(ControllerResponse::Page(Box::new(MainContent {
                element: rupal_render::Element::from_php(&build)?,
                title: None,
                parameters: Vec::new(),
            })))
        })
    }
}

/// `MenuForm` (`menu_add_form`, `menu_edit_form`).
#[derive(Clone)]
pub struct MenuForm {
    menu: PhpArray,
    tree: Tree,
    link_ctx: rupal_menu::tree::LinkContext,
    is_new: bool,
    services: RequestServices,
    log: LogContext,
    /// `getDestinationArray()` of the page: the destination of the link
    /// operations (the current URL with its language prefix).
    destination: String,
}

/// The request facts of a `watchdog` row (`DbLog`).
#[derive(Debug, Clone)]
pub struct LogContext {
    langcode: String,
    uid: u64,
    request_uri: String,
    ip: String,
}

impl LogContext {
    fn new(ctx: &PageContext, req: &ControllerRequest) -> Self {
        Self {
            langcode: rupal_module_menu_link_content::langcode(ctx),
            uid: ctx.account.uid,
            request_uri: format!("{}{}", rupal_page::form::http_host(ctx), req.request_uri),
            ip: req.client_ip.clone(),
        }
    }

    /// A `menu` channel `notice` in `watchdog`.
    async fn notice(
        &self,
        services: &RequestServices,
        message: &str,
        placeholders: &[(&str, String)],
        link: &str,
    ) {
        let log = rupal_logger::DbLog::new(Arc::clone(&services.conn));
        let vars: Vec<(String, rupal_logger::LogValue)> = placeholders
            .iter()
            .map(|(k, v)| ((*k).to_owned(), rupal_logger::LogValue::Str(v.clone())))
            .collect();
        let meta = rupal_logger::LogMeta {
            channel: "menu".into(),
            link: link.into(),
            uid: i64::try_from(self.uid).unwrap_or(0),
            request_uri: format!("http://{}", self.request_uri),
            referer: String::new(),
            ip: self.ip.clone(),
            timestamp: services.time.request_time(),
        };
        let _ = log
            .log(rupal_logger::RfcLogLevel::Notice, message, &vars, &meta)
            .await;
    }
}

fn form_err(e: impl std::fmt::Display) -> rupal_form::FormError {
    rupal_form::FormError::Logic(e.to_string())
}

/// `Menu::save()`/`delete()` side effects: `config:menu_list` (the
/// entity's list tag) and `\Drupal::cache('menu')->deleteAll()`.
async fn after_menu_write(conn: &rupal_database::Connection) -> Result<(), String> {
    rupal_cache::invalidate_tags_now(conn, &["config:menu_list".to_owned()])
        .await
        .map_err(|e| e.to_string())?;
    let q = conn.delete("cache_menu");
    // The bin table exists only after the first menu cache write.
    let _ = conn.execute_delete(&q).await;
    Ok(())
}

impl std::fmt::Debug for MenuForm {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("MenuForm")
    }
}

impl MenuForm {
    fn id(&self) -> String {
        php::str_of(&self.menu, "id")
    }

    /// `buildOverviewTreeForm()`.
    fn overview_rows(&self, tree: &Tree, delta: i64, out: &mut PhpArray) {
        let destination = self.destination.clone();
        for (_, element) in tree {
            if element.access != Some(true) {
                continue;
            }
            let link = &element.link;
            let title = link_title(link, &self.link_ctx);
            let key = format!("menu_plugin_id:{}", link.id);
            let mut row = PhpArray::new();
            row.insert(
                "#attributes",
                Value::Array(arr(&[(
                    "class",
                    list(&[
                        if link.enabled {
                            "menu-enabled"
                        } else {
                            "menu-disabled"
                        },
                        "draggable",
                    ]),
                )])),
            );
            row.insert("#weight", Value::Int(link.weight));
            let mut title_link = arr(&[
                ("#type", Value::str("link")),
                ("#title", Value::str(&title)),
                (
                    "#url",
                    rupal_theme::values::url_value(&link_url(link, &self.link_ctx, false)),
                ),
            ]);
            if !link.enabled {
                title_link.insert("#suffix", Value::str(" (disabled)"));
            }
            let mut title_cell = PhpArray::new();
            title_cell.push(Value::Array(arr(&[
                ("#theme", Value::str("indentation")),
                (
                    "#size",
                    Value::Int(i64::try_from(element.depth).unwrap_or(1) - 1),
                ),
            ])));
            title_cell.push(Value::Array(title_link));
            row.insert("title", Value::Array(title_cell));
            row.insert(
                "enabled",
                Value::Array(arr(&[
                    ("#type", Value::str("checkbox")),
                    (
                        "#title",
                        t("Enable @title menu link", &[("@title", Value::str(&title))]),
                    ),
                    ("#title_display", Value::str("invisible")),
                    ("#default_value", Value::Bool(link.enabled)),
                    (
                        "#wrapper_attributes",
                        Value::Array(arr(&[("class", list(&["checkbox", "menu-enabled"]))])),
                    ),
                ])),
            );
            row.insert(
                "weight",
                Value::Array(arr(&[
                    ("#type", Value::str("weight")),
                    ("#delta", Value::Int(delta)),
                    ("#default_value", Value::Int(link.weight)),
                    (
                        "#title",
                        t("Weight for @title", &[("@title", Value::str(&title))]),
                    ),
                    ("#title_display", Value::str("invisible")),
                    (
                        "#attributes",
                        Value::Array(arr(&[("class", list(&["menu-weight"]))])),
                    ),
                ])),
            );
            // MenuLinkBase::getOperations() + "Add child".
            let dest = || arr(&[("destination", Value::str(&destination))]);
            let mut ops = PhpArray::new();
            let content_id = link
                .metadata
                .get("entity_id")
                .map(php::to_str)
                .filter(|_| link.provider == "menu_link_content");
            match &content_id {
                Some(id) => {
                    ops.insert(
                        "edit",
                        Value::Array(arr(&[
                            ("title", t("Edit", &[])),
                            (
                                "url",
                                url(
                                    "entity.menu_link_content.canonical",
                                    arr(&[("menu_link_content", Value::str(id))]),
                                    PhpArray::new(),
                                ),
                            ),
                            ("query", Value::Array(dest())),
                        ])),
                    );
                    ops.insert(
                        "delete",
                        Value::Array(arr(&[
                            ("title", t("Delete", &[])),
                            (
                                "url",
                                url(
                                    "entity.menu_link_content.delete_form",
                                    arr(&[("menu_link_content", Value::str(id))]),
                                    PhpArray::new(),
                                ),
                            ),
                            ("query", Value::Array(dest())),
                        ])),
                    );
                }
                None => {
                    ops.insert(
                        "edit",
                        Value::Array(arr(&[
                            ("title", t("Edit", &[])),
                            (
                                "url",
                                url(
                                    "menu_ui.link_edit",
                                    arr(&[("menu_link_plugin", Value::str(&link.id))]),
                                    PhpArray::new(),
                                ),
                            ),
                            ("query", Value::Array(dest())),
                        ])),
                    );
                }
            }
            if element.depth < rupal_menu::links::MAX_DEPTH {
                ops.insert(
                    "add-child",
                    Value::Array(arr(&[
                        ("title", t("Add child", &[])),
                        ("weight", Value::Int(20)),
                        (
                            "url",
                            url(
                                "entity.menu.add_link_form",
                                arr(&[("menu", Value::str(&self.id()))]),
                                arr(&[("parent", Value::str(&link.id))]),
                            ),
                        ),
                        ("query", Value::Array(dest())),
                    ])),
                );
            }
            row.insert(
                "operations",
                Value::Array(arr(&[
                    ("#type", Value::str("operations")),
                    ("#links", Value::Array(ops)),
                ])),
            );
            row.insert(
                "id",
                Value::Array(arr(&[
                    ("#type", Value::str("hidden")),
                    ("#value", Value::str(&link.id)),
                    (
                        "#attributes",
                        Value::Array(arr(&[("class", list(&["menu-id"]))])),
                    ),
                ])),
            );
            row.insert(
                "parent",
                Value::Array(arr(&[
                    ("#type", Value::str("hidden")),
                    ("#default_value", Value::str(&link.parent)),
                    (
                        "#attributes",
                        Value::Array(arr(&[("class", list(&["menu-parent"]))])),
                    ),
                ])),
            );
            out.insert(key.as_str(), Value::Array(row));
            self.overview_rows(&element.subtree, delta, out);
        }
    }
}

impl MenuForm {
    /// `MenuForm::save()`: the menu config entity (label, description and
    /// for a new menu its ID), the message, the `menu` log entry and the
    /// redirect to the edit form.
    async fn save(&self, state: &mut FormState, ctx: &FormContext) -> rupal_form::Result<()> {
        let value = |k: &str| state.get_value(k).map(php::to_str).unwrap_or_default();
        let id = if self.is_new { value("id") } else { self.id() };
        let label = value("label");
        let t_menu = rupal_config::entity::core_config_entity_type("menu")
            .ok_or_else(|| form_err("no menu entity type"))?;
        let storage = rupal_config::DatabaseStorage::cached(&self.services.conn);
        let factory = rupal_config::ConfigFactory::new(&storage);
        let entities = rupal_config::entity::ConfigEntityStorage::new(t_menu.clone(), &factory);
        let mut entity = if self.is_new {
            let mut values = PhpArray::new();
            values.insert("id", Value::str(&id));
            values.insert("label", Value::str(&label));
            values.insert("description", Value::str(&value("description")));
            values.insert("locked", Value::Bool(false));
            rupal_config::entity::ConfigEntity::create(&t_menu, values, &self.log.langcode)
        } else {
            let mut e = entities
                .load_override_free(&id)
                .await
                .map_err(form_err)?
                .ok_or_else(|| form_err(format!("menu {id} vanished")))?;
            e.set("label", Value::str(&label));
            e.set("description", Value::str(&value("description")));
            e
        };
        entities.save(&mut entity).await.map_err(form_err)?;
        after_menu_write(&self.services.conn)
            .await
            .map_err(form_err)?;
        let edit = format!("<a href=\"/admin/structure/menu/manage/{id}\">Edit</a>");
        let message = if self.is_new {
            "Menu %label has been added."
        } else {
            "Menu %label has been updated."
        };
        ctx.messenger
            .add_message(t(message, &[("%label", Value::str(&label))]), "status");
        self.log
            .notice(&self.services, message, &[("%label", label.clone())], &edit)
            .await;
        state.set_redirect("entity.menu.edit_form", arr(&[("menu", Value::str(&id))]));
        Ok(())
    }
}

/// The links of a tree in tree order (`Element::children()` of the table).
fn flatten<'a>(tree: &'a Tree, out: &mut Vec<&'a rupal_menu::MenuLinkDefinition>) {
    for (_, e) in tree {
        if e.access == Some(true) {
            out.push(&e.link);
        }
        flatten(&e.subtree, out);
    }
}

fn count(tree: &Tree) -> i64 {
    tree.iter().map(|(_, e)| 1 + count(&e.subtree)).sum()
}

#[async_trait]
impl FormInterface for MenuForm {
    fn form_id(&self) -> String {
        if self.is_new {
            "menu_add_form".into()
        } else {
            "menu_edit_form".into()
        }
    }

    fn base_form_id(&self) -> Option<String> {
        Some("menu_form".into())
    }

    async fn build_form(
        &self,
        mut form: PhpArray,
        _state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<PhpArray> {
        let id = self.id();
        if !self.is_new {
            // EntityForm::buildForm(): `addCacheableDependency($form,
            // $entity)` for an existing entity sets the form's max-age, so
            // FormBuilder does not make the form token uncacheable
            // (the dynamic page cache header).
            form.insert(
                "#cache",
                Value::Array(arr(&[
                    ("tags", list(&[&format!("config:system.menu.{id}")])),
                    ("max-age", Value::Int(-1)),
                ])),
            );
            // MenuForm::form(): the page title of the edit form.
            let label = self
                .menu
                .get("label")
                .map(rupal_form::php::to_str)
                .unwrap_or_default();
            form.insert(
                "#title",
                t("Edit menu %label", &[("%label", Value::str(&label))]),
            );
        }
        set(
            &mut form,
            "label",
            Value::Array(arr(&[
                ("#type", Value::str("textfield")),
                ("#title", t("Title", &[])),
                (
                    "#default_value",
                    Value::str(&php::str_of(&self.menu, "label")),
                ),
                ("#required", Value::Bool(true)),
            ])),
        );
        set(
            &mut form,
            "id",
            Value::Array(arr(&[
                ("#type", Value::str("machine_name")),
                ("#title", t("Menu name", &[])),
                ("#default_value", Value::str(&id)),
                ("#maxlength", Value::Int(32)),
                (
                    "#description",
                    t(
                        "A unique name to construct the URL for the menu. It must only contain lowercase letters, numbers and hyphens.",
                        &[],
                    ),
                ),
                (
                    "#machine_name",
                    Value::Array(arr(&[
                        ("exists", Value::str("::menuNameExists")),
                        ("source", list(&["label"])),
                        ("replace_pattern", Value::str("[^a-z0-9-]+")),
                        ("replace", Value::str("-")),
                    ])),
                ),
                (
                    "#disabled",
                    Value::Bool(!self.is_new || php::truthy(&self.menu, "locked")),
                ),
            ])),
        );
        set(
            &mut form,
            "description",
            Value::Array(arr(&[
                ("#type", Value::str("textfield")),
                ("#title", t("Administrative summary", &[])),
                ("#maxlength", Value::Int(512)),
                (
                    "#default_value",
                    Value::str(&php::str_of(&self.menu, "description")),
                ),
            ])),
        );
        if self.is_new {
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
            set(&mut form, "actions", Value::Array(actions));
            return Ok(form);
        }
        let delta = count(&self.tree).max(50);
        let mut header = PhpArray::new();
        header.push(t("Menu link", &[]));
        header.push(Value::Array(arr(&[
            ("data", t("Enabled", &[])),
            ("class", list(&["checkbox"])),
        ])));
        header.push(t("Weight", &[]));
        header.push(Value::Array(arr(&[
            ("data", t("Operations", &[])),
            ("colspan", Value::Int(3)),
        ])));
        let mut links = arr(&[
            ("#type", Value::str("table")),
            ("#theme", Value::str("table__menu_overview")),
            ("#header", Value::Array(header)),
            (
                "#attributes",
                Value::Array(arr(&[("id", Value::str("menu-overview"))])),
            ),
        ]);
        let mut drag = PhpArray::new();
        drag.push(Value::Array(arr(&[
            ("action", Value::str("match")),
            ("relationship", Value::str("parent")),
            ("group", Value::str("menu-parent")),
            ("subgroup", Value::str("menu-parent")),
            ("source", Value::str("menu-id")),
            ("hidden", Value::Bool(true)),
            (
                "limit",
                Value::Int(i64::try_from(rupal_menu::links::MAX_DEPTH).unwrap_or(9) - 1),
            ),
        ])));
        drag.push(Value::Array(arr(&[
            ("action", Value::str("order")),
            ("relationship", Value::str("sibling")),
            ("group", Value::str("menu-weight")),
        ])));
        links.insert("#tabledrag", Value::Array(drag));
        links.insert(
            "#empty",
            t(
                "There are no menu links yet. <a href=\":url\">Add link</a>.",
                &[(
                    ":url",
                    Value::str(&format!(
                        "/admin/structure/menu/manage/{id}/add?destination=/admin/structure/menu/manage/{id}"
                    )),
                )],
            ),
        );
        let mut rows = PhpArray::new();
        self.overview_rows(&self.tree, delta, &mut rows);
        for (k, v) in rows.iter() {
            links.insert(k.clone(), v.clone());
        }
        php::push(
            php::arr_mut(&mut links, "#attached"),
            "library",
            Value::str("menu_ui/drupal.menu_ui.adminforms"),
        );
        let mut wrapper = PhpArray::new();
        wrapper.insert("links", Value::Array(links));
        // $form['links'] = buildOverviewForm($form['links']): the table is
        // `links` inside `links` (parents `links`, the table's own `#tree`).
        set(&mut form, "links", Value::Array(wrapper));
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
        set(&mut form, "actions", Value::Array(actions));
        Ok(form)
    }

    /// `MenuForm::submitForm()`: `EntityForm::submitForm()` (the values are
    /// read in `save()`) and `submitOverviewForm()` for an existing menu.
    async fn submit_form(
        &self,
        _form: &mut PhpArray,
        state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        if self.is_new && !php::truthy(&self.menu, "locked") {
            return Ok(());
        }
        let rows = match state.get_value("links") {
            Some(Value::Array(a)) => a.clone(),
            _ => PhpArray::new(),
        };
        let mut links = Vec::new();
        flatten(&self.tree, &mut links);
        for link in links {
            let key = format!("menu_plugin_id:{}", link.id);
            let Some(Value::Array(row)) = rows.get(key.as_str()) else {
                continue;
            };
            let mut o = rupal_module_menu_link_content::LinkOverrides::default();
            if let Some(w) = row.get("weight")
                && php::to_str(w).trim().parse::<i64>().ok() != Some(link.weight)
            {
                o.weight = php::to_str(w).trim().parse::<i64>().ok();
            }
            if let Some(p) = row.get("parent")
                && php::to_str(p) != link.parent
            {
                o.parent = Some(php::to_str(p));
            }
            if let Some(e) = row.get("enabled") {
                let on = !matches!(php::to_str(e).as_str(), "" | "0");
                if on != link.enabled {
                    o.enabled = Some(on);
                }
            }
            if o == rupal_module_menu_link_content::LinkOverrides::default() {
                continue;
            }
            // MenuLinkManager::updateDefinition(): MenuLinkDefault::updateLink()
            // of a static link.
            if link.provider != "menu_link_content" && link_forms::is_static_default(link) {
                let mut def = link.clone();
                if let Some(w) = o.weight {
                    def.weight = w;
                }
                if let Some(p) = &o.parent {
                    def.parent.clone_from(p);
                }
                if let Some(e) = o.enabled {
                    def.enabled = e;
                }
                link_forms::update_static_link(&self.services.conn, def)
                    .await
                    .map_err(form_err)?;
                continue;
            }
            // ViewsMenuLink::updateLink() of a views link: the changed keys.
            if link_forms::is_views_link(link) {
                let mut def = link.clone();
                let mut values = Vec::new();
                if let Some(w) = o.weight {
                    def.weight = w;
                    values.push(("weight", Value::Int(w)));
                }
                if let Some(p) = &o.parent {
                    def.parent.clone_from(p);
                    values.push(("parent", Value::str(p)));
                }
                if let Some(e) = o.enabled {
                    def.enabled = e;
                    values.push(("enabled", Value::Bool(e)));
                }
                link_forms::update_views_link_values(&self.services.conn, def, values)
                    .await
                    .map_err(form_err)?;
                continue;
            }
            // MenuLinkContent::updateLink().
            let entity_id = link
                .metadata
                .get("entity_id")
                .map(php::to_str)
                .filter(|_| link.provider == "menu_link_content")
                .and_then(|id| id.parse::<i64>().ok())
                .ok_or_else(|| {
                    rupal_form::FormError::Logic(format!(
                        "updating the static menu link {} (static overrides) is not ported",
                        link.id
                    ))
                })?;
            rupal_module_menu_link_content::update_link(
                &self.services,
                &self.log.langcode,
                entity_id,
                &o,
            )
            .await
            .map_err(form_err)?;
        }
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

/// `entity_form.menu.edit` (`entity.menu.edit_form`).
#[plugin(Controller, id = "entity_form.menu.edit", definition = ControllerDefinition {
    callable: Cow::Borrowed("entity_form.menu.edit"),
})]
#[derive(Debug)]
pub struct MenuEditController;

impl CreatePlugin<Controller> for MenuEditController {
    fn create(_args: CreateArgs<'_, Controller>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

impl HtmlController for MenuEditController {
    fn main_content(&self, _ctx: &PageContext) -> Result<MainContent, PageError> {
        Err(needs_request())
    }

    fn handle<'a>(
        &'a self,
        ctx: &'a PageContext,
        request: &'a Arc<ControllerRequest>,
    ) -> ControllerFuture<'a> {
        Box::pin(async move {
            let id = ctx
                .request
                .raw_parameter("menu")
                .ok_or_else(|| setup("no menu parameter"))?;
            let storage = rupal_config::DatabaseStorage::cached(&request.services.conn);
            let Some(Value::Array(menu)) = storage
                .read("", &format!("system.menu.{id}"))
                .await
                .map_err(setup)?
            else {
                return Err(setup(format!("menu {id} vanished")));
            };
            let menu_ctx = ctx
                .menu
                .as_ref()
                .ok_or_else(|| PageError::NotImplemented("menu tree".into()))?;
            let mut tree = menu_ctx
                .storage
                .load_tree(id, &MenuTreeParameters::default());
            // menu_ui.menu_tree_manipulators:checkAccess (admin: link
            // access of the route).
            rupal_menu::tree::check_access(&mut tree, menu_ctx.access.as_ref(), &menu_ctx.link)
                .map_err(rupal_page::context::menu_error)?;
            let tree = generate_index_and_sort(tree, &menu_ctx.link);
            let label = php::str_of(&menu, "label");
            let form = MenuForm {
                menu,
                tree,
                link_ctx: menu_ctx.link,
                is_new: false,
                services: request.services.clone(),
                log: LogContext::new(ctx, request),
                destination: ctx.request.destination.clone(),
            };
            let mut response =
                run_form(&form, rupal_page::form::form_context(ctx, request)).await?;
            // MenuController::menuTitle(), unless the form has a `#title`
            // (HtmlRenderer: the main content's `#title` comes first).
            if let ControllerResponse::Page(c) = &mut response
                && c.title.as_ref().is_none_or(rupal_render::markup::php_empty)
            {
                c.title = Some(rupal_render::markup::markup_value(
                    &rupal_component::html::escape(&label),
                ));
            }
            Ok(response)
        })
    }
}

/// `entity_form.menu.add` (`entity.menu.add_form`).
#[plugin(Controller, id = "entity_form.menu.add", definition = ControllerDefinition {
    callable: Cow::Borrowed("entity_form.menu.add"),
})]
#[derive(Debug)]
pub struct MenuAddController;

impl CreatePlugin<Controller> for MenuAddController {
    fn create(_args: CreateArgs<'_, Controller>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

impl HtmlController for MenuAddController {
    fn main_content(&self, _ctx: &PageContext) -> Result<MainContent, PageError> {
        Err(needs_request())
    }

    fn handle<'a>(
        &'a self,
        ctx: &'a PageContext,
        request: &'a Arc<ControllerRequest>,
    ) -> ControllerFuture<'a> {
        Box::pin(async move {
            let menu_ctx = ctx
                .menu
                .as_ref()
                .ok_or_else(|| PageError::NotImplemented("menu tree".into()))?;
            let form = MenuForm {
                menu: PhpArray::new(),
                tree: Tree::default(),
                link_ctx: menu_ctx.link,
                is_new: true,
                services: request.services.clone(),
                log: LogContext::new(ctx, request),
                destination: ctx.request.destination.clone(),
            };
            // MenuForm::menuNameExists(): a menu config entity or a menu
            // name in use by links.
            let mut taken: Vec<String> =
                rupal_module_menu_link_content::all_menus(&request.services.conn)
                    .await
                    .into_iter()
                    .map(|(id, _)| id)
                    .collect();
            if let Ok(rows) = rupal_menu::links::load_rows(&request.services.conn).await {
                taken.extend(rows.into_iter().map(|r| r.link.menu_name));
            }
            let mut fctx = rupal_page::form::form_context(ctx, request);
            let mut callbacks = (*fctx.callbacks).clone();
            callbacks.exists("::menuNameExists", move |v| taken.iter().any(|e| e == v));
            fctx.callbacks = Arc::new(callbacks);
            run_form(&form, fctx).await
        })
    }
}

/// `MenuDeleteForm` (`menu_delete_form`).
#[derive(Clone)]
pub struct MenuDeleteForm {
    menu: PhpArray,
    links: i64,
    /// The static links of the menu with an override and their discovered
    /// definitions (`deleteLinksInMenu()` resets them).
    resets: Vec<rupal_menu::links::MenuLinkDefinition>,
    services: RequestServices,
    log: LogContext,
}

impl std::fmt::Debug for MenuDeleteForm {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("MenuDeleteForm")
    }
}

#[async_trait]
impl FormInterface for MenuDeleteForm {
    fn form_id(&self) -> String {
        "menu_delete_form".into()
    }

    fn base_form_id(&self) -> Option<String> {
        Some("menu_confirm_form".into())
    }

    async fn build_form(
        &self,
        mut form: PhpArray,
        _state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<PhpArray> {
        let label = php::str_of(&self.menu, "label");
        set(
            &mut form,
            "#title",
            t(
                "Are you sure you want to delete the @entity-type %label?",
                &[
                    ("@entity-type", Value::str("menu")),
                    ("%label", Value::str(&label)),
                ],
            ),
        );
        php::push(
            php::arr_mut(&mut form, "#attributes"),
            "class",
            Value::str("confirmation"),
        );
        // MenuDeleteForm::getDescription().
        let mut caption = String::new();
        if self.links > 0 {
            let args = [
                ("@count", Value::Int(self.links)),
                ("%title", Value::str(&label)),
            ];
            let text = if self.links == 1 {
                t(
                    "<strong>Warning:</strong> There is currently @count menu link in %title. It will be deleted (system-defined links will be reset).",
                    &args,
                )
            } else {
                t(
                    "<strong>Warning:</strong> There are currently @count menu links in %title. They will be deleted (system-defined links will be reset).",
                    &args,
                )
            };
            caption.push_str(&format!("<p>{}</p>", php::to_str(&text)));
        }
        caption.push_str(&format!(
            "<p>{}</p>",
            php::to_str(&t("This action cannot be undone.", &[]))
        ));
        set(
            &mut form,
            "description",
            Value::Array(arr(&[(
                "#markup",
                rupal_render::markup::markup_value(&caption),
            )])),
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
                    url("entity.menu.collection", PhpArray::new(), PhpArray::new()),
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

    /// `MenuDeleteForm::submitForm()` + `EntityDeleteForm::submitForm()`:
    /// the links of the menu (`Menu::preDelete()`: `deleteLinksInMenu()`),
    /// the config entity, the message, the redirect and the log entry.
    async fn submit_form(
        &self,
        _form: &mut PhpArray,
        state: &mut FormState,
        ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        if php::truthy(&self.menu, "locked") {
            return Ok(());
        }
        let id = php::str_of(&self.menu, "id");
        let label = php::str_of(&self.menu, "label");
        let conn = &self.services.conn;
        remove_edit_form_links(conn, &id).await.map_err(form_err)?;
        let name = format!("system.menu.{id}");
        // ConfigEntityBase::preDelete(): the dependent configuration that
        // cannot be fixed is deleted (the menu's `system_menu_block:<menu>`
        // blocks).
        delete_dependent_blocks(conn, &name)
            .await
            .map_err(form_err)?;
        if self.links > 0 {
            delete_links_in_menu(&self.services.conn, &id, &self.resets)
                .await
                .map_err(form_err)?;
        }
        rupal_config::DatabaseStorage::cached(&self.services.conn)
            .delete("", &name)
            .await
            .map_err(form_err)?;
        rupal_cache::invalidate_tags_now(&self.services.conn, &[format!("config:{name}")])
            .await
            .map_err(form_err)?;
        after_menu_write(&self.services.conn)
            .await
            .map_err(form_err)?;
        // hook_menu_delete(): block's (its blocks are gone already),
        // menu_link_content's (in delete_links_in_menu()), menu_ui's.
        remove_menu_from_node_types(conn, &id)
            .await
            .map_err(form_err)?;
        ctx.messenger.add_message(
            t(
                "The @entity-type %label has been deleted.",
                &[
                    ("@entity-type", Value::str("menu")),
                    ("%label", Value::str(&label)),
                ],
            ),
            "status",
        );
        state.set_redirect("entity.menu.collection", PhpArray::new());
        self.log
            .notice(
                &self.services,
                "Deleted custom menu %title and all its menu links.",
                &[("%title", label)],
                "",
            )
            .await;
        Ok(())
    }
}

/// `MenuDeleteForm::submitForm()`: `loadLinksByRoute('entity.menu.edit_form',
/// ['menu' => $id], TRUE)` and `removeDefinition()` of each. PHP passes
/// `TRUE` as the menu name, which the query binds as `'1'`: only links in
/// a menu named `1` match (kept as PHP does it). A `menu_link_content`
/// link is deleted with its entity (`deleteLink()`); a static link cannot
/// be deleted (PHP's `PluginException`).
async fn remove_edit_form_links(
    conn: &rupal_database::Connection,
    menu: &str,
) -> Result<(), String> {
    let key = format!(
        "menu={}",
        rupal_component::php::rawurlencode(menu.as_bytes())
    );
    let rows = conn
        .fetch_all(
            "SELECT [id] FROM {menu_tree} WHERE [route_name] = :r AND [route_param_key] = :k AND [menu_name] = :m ORDER BY [depth], [weight], [id]",
            &rupal_database::args![
                ":r" => "entity.menu.edit_form",
                ":k" => key,
                ":m" => "1"
            ],
        )
        .await
        .map_err(|e| e.to_string())?;
    for id in rows
        .iter()
        .filter_map(|r| r.get("id").and_then(rupal_database::Value::to_php_string))
    {
        let Some(uuid) = id.strip_prefix("menu_link_content:") else {
            return Err(format!(
                "Menu link plugin with ID '{id}' does not support deletion"
            ));
        };
        let entity = conn
            .fetch_field(
                "SELECT [id] FROM {menu_link_content} WHERE [uuid] = :u",
                &rupal_database::args![":u" => uuid],
            )
            .await
            .map_err(|e| e.to_string())?
            .and_then(|v| v.as_i64());
        if let Some(entity) = entity {
            rupal_entity_form::menu_link::delete_menu_link_content(conn, entity).await?;
        }
        rupal_menu::links::delete_link(conn, &id)
            .await
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// `ConfigEntityBase::preDelete()` of a menu: the config entities that
/// depend on it are fixed or deleted. Its blocks (`system_menu_block:<menu>`,
/// a plugin dependency that `Block::onDependencyRemoval()` cannot fix) are
/// deleted like `EntityStorageBase::delete()` of a block: the config and
/// the tags `config:block.block.<id>` and `config:block_list`. Other
/// dependents are left (not ported).
async fn delete_dependent_blocks(
    conn: &rupal_database::Connection,
    name: &str,
) -> Result<(), String> {
    let dependents = rupal_page::config_entity::dependents(conn, name).await?;
    for block in dependents.iter().filter(|d| d.starts_with("block.block.")) {
        rupal_config::DatabaseStorage::cached(conn)
            .delete("", block)
            .await
            .map_err(|e| e.to_string())?;
        rupal_cache::invalidate_tags_now(
            conn,
            &[format!("config:{block}"), "config:block_list".to_owned()],
        )
        .await
        .map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// `MenuUiHooks::menuDelete()`: the menu leaves the `available_menus` of
/// each content type (`unset()` keeps the other keys, as PHP stores them)
/// and a default parent in the menu becomes `''`; a changed content type
/// is saved.
async fn remove_menu_from_node_types(
    conn: &rupal_database::Connection,
    menu: &str,
) -> Result<(), String> {
    let storage = rupal_config::DatabaseStorage::cached(conn);
    let factory = rupal_config::ConfigFactory::new(&storage);
    let names = factory
        .list_all("node.type.")
        .await
        .map_err(|e| e.to_string())?;
    let prefix = format!("{menu}:");
    for name in names {
        let config = factory.get(&name).await.map_err(|e| e.to_string())?;
        if config.is_new() {
            continue;
        }
        let mut values = config.raw_data().clone();
        let original = php::arr(&php::arr(&values, "third_party_settings"), "menu_ui");
        let mut settings = original.clone();
        if let Some(Value::Array(menus)) = settings.get("available_menus").cloned() {
            let key = menus
                .iter()
                .find(|(_, v)| php::to_str(v) == menu)
                .map(|(k, _)| k.clone());
            if let Some(key) = key {
                let mut menus = menus;
                menus.remove(key);
                settings.insert("available_menus", Value::Array(menus));
            }
        }
        if settings
            .get("parent")
            .is_some_and(|p| php::to_str(p).starts_with(&prefix))
        {
            settings.insert("parent", Value::str(""));
        }
        if settings == original {
            continue;
        }
        let mut third = php::arr(&values, "third_party_settings");
        third.insert("menu_ui", Value::Array(settings));
        values.insert("third_party_settings", Value::Array(third));
        let langcode = php::str_of(&values, "langcode");
        rupal_page::config_entity::save(conn, "node_type", values, &langcode, false).await?;
        rupal_page::config_entity::invalidate(
            conn,
            &["entity_field_info".to_owned(), "views_data".to_owned()],
        )
        .await?;
    }
    Ok(())
}

/// `Menu::preDelete()`: `MenuLinkManager::deleteLinksInMenu()` (the tree
/// rows of the menu, in the order of the `menu_parents` index that PHP's
/// `loadByProperties()` query reads: a parent before its children): a
/// `menu_link_content` link is deleted with its entity
/// (`MenuLinkContent::deleteLink()`, whose `preDelete()` re-attaches the
/// children first), a static link with an override is reset; others (a
/// views link) stay. Then `MenuLinkContentHooks::menuDelete()`: the
/// `menu_link_content` entities of the menu that are left.
async fn delete_links_in_menu(
    conn: &rupal_database::Connection,
    menu: &str,
    resets: &[rupal_menu::links::MenuLinkDefinition],
) -> Result<(), String> {
    let rows = conn
        .fetch_all(
            "SELECT [id] FROM {menu_tree} WHERE [menu_name] = :m ORDER BY [p1], [p2], [p3], [p4], [p5], [p6], [p7], [p8], [p9]",
            &rupal_database::args![":m" => menu],
        )
        .await
        .map_err(|e| e.to_string())?;
    for id in rows
        .iter()
        .filter_map(|r| r.get("id").and_then(rupal_database::Value::to_php_string))
    {
        if let Some(uuid) = id.strip_prefix("menu_link_content:") {
            let entity = conn
                .fetch_field(
                    "SELECT [id] FROM {menu_link_content} WHERE [uuid] = :u",
                    &rupal_database::args![":u" => uuid],
                )
                .await
                .map_err(|e| e.to_string())?
                .and_then(|v| v.as_i64());
            if let Some(entity) = entity {
                rupal_entity_form::menu_link::delete_menu_link_content(conn, entity).await?;
            }
            // deleteInstance(): MenuTreeStorage::delete() (a no-op after
            // the entity's preDelete()).
            rupal_menu::links::delete_link(conn, &id)
                .await
                .map_err(|e| e.to_string())?;
        } else if let Some(def) = resets.iter().find(|d| d.id == id) {
            link_forms::reset_link(conn, &id, def.clone()).await?;
        }
    }
    let left = conn
        .fetch_all(
            "SELECT DISTINCT [id] FROM {menu_link_content_data} WHERE [menu_name] = :m ORDER BY [id]",
            &rupal_database::args![":m" => menu],
        )
        .await
        .map_err(|e| e.to_string())?;
    for entity in left
        .iter()
        .filter_map(|r| r.get("id").and_then(rupal_database::Value::as_i64))
    {
        rupal_entity_form::menu_link::delete_menu_link_content(conn, entity).await?;
    }
    Ok(())
}

/// `entity_form.menu.delete` (`entity.menu.delete_form`).
#[plugin(Controller, id = "entity_form.menu.delete", definition = ControllerDefinition {
    callable: Cow::Borrowed("entity_form.menu.delete"),
})]
#[derive(Debug)]
pub struct MenuDeleteController;

impl CreatePlugin<Controller> for MenuDeleteController {
    fn create(_args: CreateArgs<'_, Controller>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

impl HtmlController for MenuDeleteController {
    fn main_content(&self, _ctx: &PageContext) -> Result<MainContent, PageError> {
        Err(needs_request())
    }

    fn handle<'a>(
        &'a self,
        ctx: &'a PageContext,
        request: &'a Arc<ControllerRequest>,
    ) -> ControllerFuture<'a> {
        Box::pin(async move {
            let id = ctx
                .request
                .raw_parameter("menu")
                .ok_or_else(|| setup("no menu parameter"))?;
            let storage = rupal_config::DatabaseStorage::cached(&request.services.conn);
            let Some(Value::Array(menu)) = storage
                .read("", &format!("system.menu.{id}"))
                .await
                .map_err(setup)?
            else {
                return Err(setup(format!("menu {id} vanished")));
            };
            // MenuLinkManager::countMenuLinks().
            let links = request
                .services
                .conn
                .fetch_field(
                    "SELECT COUNT(*) FROM {menu_tree} WHERE [menu_name] = :m",
                    &rupal_database::args![":m" => id],
                )
                .await
                .map_err(setup)?
                .and_then(|v| v.as_i64())
                .unwrap_or(0);
            let resets = if links > 0 {
                link_forms::resettable_in_menu(ctx, request, id).await?
            } else {
                Vec::new()
            };
            let form = MenuDeleteForm {
                menu,
                links,
                resets,
                services: request.services.clone(),
                log: LogContext::new(ctx, request),
            };
            run_form(&form, rupal_page::form::form_context(ctx, request)).await
        })
    }
}

/// `MenuUiHooks::help()`: the module help page and the menu admin pages.
/// The texts go through `t()`
/// with PHP's source strings.
#[rupal_hook::hook(rupal_page::help::Help)]
pub fn help(args: &mut rupal_page::help::HelpArgs<'_>) -> rupal_page::help::HelpOutput {
    let blocks =
        args.ctx.account.has_permission("administer blocks") && args.module_exists("block");
    Ok(match args.route_name {
        "help.page.menu_ui" => Some(help_page(args)),
        "entity.menu.collection" if blocks => Some(format!(
            "<p>{}</p>",
            rupal_page::help::t(
                "Each menu has a corresponding block that is managed on the <a href=\":blocks\">Block layout page</a>.",
                &[(":blocks", Value::str(&args.url("/admin/structure/block")))],
            )
        )),
        "entity.menu.add_form" if blocks => Some(format!(
            "<p>{}</p>",
            rupal_page::help::t(
                "You can enable the newly-created block for this menu on the <a href=\":blocks\">Block layout page</a>.",
                &[(":blocks", Value::str(&args.url("/admin/structure/block")))],
            )
        )),
        _ => None,
    })
}

/// The `help.page.menu_ui` text.
fn help_page(args: &rupal_page::help::HelpArgs<'_>) -> String {
    use rupal_page::help::t;
    let block_help = if args.module_exists("block") {
        Value::str(&args.url("/admin/help/block"))
    } else {
        Value::str("#")
    };
    let blocks = if args.module_exists("block") {
        Value::str(&args.url("/admin/structure/block"))
    } else {
        Value::str("#")
    };
    let mut o = format!("<h2>{}</h2>", t("About", &[]));
    // On Rupal's themes the documentation sentence is left out (the
    // wording table).
    o.push_str(&format!("<p>{}</p>", t(
        "The Menu UI module provides an interface for managing menus. A menu is a hierarchical collection of links, which can be within or external to the site, generally used for navigation. For more information, see the <a href=\":menu\">online documentation for the Menu UI module</a>.",
        &[(":menu", Value::str("https://www.drupal.org/docs/core-modules-and-themes/core-modules/menu-ui-module"))],
    )));
    o.push_str(&format!("<h2>{}</h2>", t("Uses", &[])));
    o.push_str("<dl>");
    o.push_str(&format!("<dt>{}</dt>", t("Managing menus", &[])));
    o.push_str(&format!("<dd>{}</dd>", t(
        "Users with the <em>Administer menus and menu links</em> permission can add, edit, and delete custom menus on the <a href=\":menu\">Menus page</a>. Custom menus can be special site menus, menus of external links, or any combination of internal and external links. You may create an unlimited number of additional menus, each of which will automatically have an associated block (if you have the <a href=\":block_help\">Block module</a> installed). By selecting <em>Edit menu</em>, you can add, edit, or delete links for a given menu. The links listing page provides a drag-and-drop interface for controlling the order of links, and creating a hierarchy within the menu.",
        &[
            (":block_help", block_help),
            (":menu", Value::str(&args.url("/admin/structure/menu"))),
        ],
    )));
    o.push_str(&format!("<dt>{}</dt>", t("Displaying menus", &[])));
    o.push_str(&format!("<dd>{}</dd>", t(
        "If you have the Block module installed, then each menu that you create is rendered in a block that you enable and position on the <a href=\":blocks\">Block layout page</a>. In some <a href=\":themes\">themes</a>, the main menu and possibly the secondary menu will be output automatically; you may be able to disable this behavior on the <a href=\":themes\">theme's settings page</a>.",
        &[
            (":blocks", blocks),
            (":themes", Value::str(&args.url("/admin/appearance"))),
            (":theme_settings", Value::str(&args.url("/admin/appearance/settings"))),
        ],
    )));
    o.push_str("</dl>");
    o
}

// Config schema and default config of the module.
mod config_schema;
rupal_config::default_config!("menu_ui", include_str!("../default_config/menu_ui.yml"));
