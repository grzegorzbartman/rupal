//! The view edit page: `ViewsUIController::edit()` (`entity.view.edit_form`,
//! `entity.view.edit_display_form`) with `ViewEditForm` (display tabs, the
//! three columns of option buckets, Save/Cancel) with `ViewPreviewForm`
//! (`crate::preview`; the no-JS page shows no preview output, like PHP
//! on GET). default_admin's `views_ui_display_top_alter` and
//! `views_ui_display_tab_alter` are applied to the arrays when it is the
//! active theme.

use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use rupal_component::html::escape;
use rupal_form::php::{list, set, str_of, t};
use rupal_form::{BuildResult, FormBuilder, FormContext, FormInterface, FormState};
use rupal_page::controller::{Controller, ControllerDefinition, HtmlController};
use rupal_page::{
    ControllerFuture, ControllerRequest, ControllerResponse, MainContent, PageContext, PageError,
    RequestServices,
};
use rupal_php_compat::{PhpArray, Value};
use rupal_plugin::{CreateArgs, CreatePlugin, PluginError, plugin};
use rupal_render::Element;
use rupal_render::markup::markup_value;

use crate::summary::{self, Display, Labels, SummaryContext};
use crate::ui::{ViewUi, ViewsTempStore};
use crate::{arr, form_err, load_view, needs_request, route_url, setup, view_param};

/// The display plugins of `Views::fetchPluginNames('display')` sorted by
/// label: (id, label).
pub const DISPLAY_PLUGINS: &[(&str, &str)] = &[
    ("attachment", "Attachment"),
    ("block", "Block"),
    ("embed", "Embed"),
    ("entity_reference", "Entity Reference"),
    ("feed", "Feed"),
    ("page", "Page"),
];

/// Site facts the edit page reads, collected once per request.
#[derive(Debug, Clone, Default)]
pub struct EditSite {
    /// Permission machine name → title.
    pub permissions: HashMap<String, String>,
    /// `<entity type>.<view mode>` → label.
    pub view_modes: HashMap<String, String>,
    /// The active theme.
    pub theme: String,
    /// The user may use `block.category_autocomplete`.
    pub administer_blocks: bool,
    /// The parent options of the menu section (`load_menu_parents()`).
    pub menu_parents: Vec<(String, String)>,
    /// `views.settings:ui.show.default_display`.
    pub show_default_display: bool,
    /// `views.settings:ui.always_live_preview`.
    pub always_live_preview: bool,
    /// The current user.
    pub uid: u64,
    /// The base path (`/`).
    pub base_path: String,
    /// `(module name, permission, title)` in `getPermissions()` order.
    pub permission_list: Vec<(String, String, String)>,
    /// `(role ID, label)` in `loadMultiple()` order (weight, then ID).
    pub roles: Vec<(String, String)>,
    /// `languageManager()->isMultilingual()`.
    pub multilingual: bool,
    /// `views.settings:field_rewrite_elements` (tag → label).
    pub rewrite_elements: Vec<(String, String)>,
    /// `$base_url` (`http://` + the host, as rupal-http's).
    pub base_url: String,
    /// The date formats `(id, label, pattern)` in `loadMultiple()` order
    /// (the `date` field plugin's options).
    pub date_formats: Vec<(String, String, String)>,
    /// The request time.
    pub request_time: i64,
    /// The site's default time zone (`system.date:timezone.default`).
    pub timezone: String,
    /// The facts of the view analysis (`views_ui.form_analyze` only).
    pub analyze: crate::view_forms::AnalyzeFacts,
    /// The vocabularies `(vid, label)` (`Vocabulary::loadMultiple()`), for
    /// the extra options of the taxonomy filters.
    pub vocabularies: Vec<(String, String)>,
    /// The bundles `(entity type, bundle, label)` (`getBundleInfo()`), for
    /// the `bundle` filter.
    pub bundles: Vec<(String, String, String)>,
    /// The configurable languages `(langcode, name, weight)` from
    /// `language.entity.*`; empty without the language module (then
    /// `LanguageManager`'s English, "Not specified", "Not applicable").
    pub languages: Vec<(String, String, i64)>,
    /// `language.types:configurable` (`None` without the language module:
    /// `LanguageManager::getLanguageTypes()`).
    pub language_types: Option<Vec<String>>,
    /// `system.site:default_langcode`.
    pub default_langcode: String,
    /// The actions `(id, label, type)` in config name order
    /// (`loadMultiple()`), for the bulk form fields.
    pub actions: Vec<(String, String, String)>,
}

impl EditSite {
    /// The facts of a page request.
    #[must_use]
    pub fn from_page(ctx: &PageContext) -> Self {
        let all = rupal_module_views::permissions::permissions(ctx, &[]);
        let permission_list = all
            .iter()
            .map(|p| (p.module_name.clone(), p.name.clone(), p.title()))
            .collect();
        let permissions = all
            .into_iter()
            .map(|p| {
                let title = p.title();
                (p.name, title)
            })
            .collect();
        let multilingual = ctx
            .config
            .objects
            .keys()
            .filter(|k| {
                k.strip_prefix("language.entity.")
                    .is_some_and(|l| l != "und" && l != "zxx")
            })
            .count()
            > 1;
        let mut view_modes = HashMap::new();
        for (name, data) in &ctx.config.objects {
            if let Some(rest) = name.strip_prefix("core.entity_view_mode.") {
                view_modes.insert(rest.to_owned(), str_of(data, "label"));
            }
        }
        let settings = ctx.config.objects.get("views.settings");
        let ui_flag = |key: &str, default: bool| {
            settings
                .and_then(|s| s.get("ui"))
                .and_then(Value::as_array)
                .and_then(|u| u.get("show"))
                .and_then(Value::as_array)
                .and_then(|s| s.get(key))
                .map_or(default, rupal_typed_data::php::to_bool)
        };
        let always_live_preview = settings
            .and_then(|s| s.get("ui"))
            .and_then(Value::as_array)
            .and_then(|u| u.get("always_live_preview"))
            .is_none_or(rupal_typed_data::php::to_bool);
        let rewrite_elements = settings
            .and_then(|s| s.get("field_rewrite_elements"))
            .and_then(Value::as_array)
            .map(|e| {
                e.iter()
                    .map(|(k, v)| (rupal_form::php::key_str(k), rupal_form::php::to_str(v)))
                    .collect()
            })
            .unwrap_or_default();
        Self {
            rewrite_elements,
            permissions,
            view_modes,
            theme: ctx.theme.clone(),
            show_default_display: ui_flag("default_display", false),
            always_live_preview,
            uid: ctx.account.uid,
            base_path: "/".into(),
            base_url: format!(
                "http://{}",
                if ctx.request.http_host.is_empty() {
                    &ctx.request.host
                } else {
                    &ctx.request.http_host
                }
            ),
            permission_list,
            roles: Vec::new(),
            multilingual,
            menu_parents: Vec::new(),
            administer_blocks: ctx.account.has_permission("administer blocks"),
            date_formats: Vec::new(),
            request_time: 0,
            timezone: ctx
                .config
                .string("system.date", &["timezone", "default"])
                .filter(|t| !t.is_empty())
                .unwrap_or_else(|| "UTC".into()),
            analyze: crate::view_forms::AnalyzeFacts::default(),
            vocabularies: Vec::new(),
            bundles: Vec::new(),
            languages: Vec::new(),
            language_types: None,
            default_langcode: ctx
                .config
                .string("system.site", &["default_langcode"])
                .filter(|l| !l.is_empty())
                .unwrap_or_else(|| "en".into()),
            actions: Vec::new(),
        }
    }

    /// Loads what the options forms of the `bundle`, `language` filters
    /// and the bulk form fields read: bundles, languages, language types,
    /// actions.
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn load_handler_facts(
        &mut self,
        conn: &rupal_database::Connection,
    ) -> Result<(), PageError> {
        let storage = rupal_config::DatabaseStorage::cached(conn);
        let prefixes = [
            "block_content.type.",
            "comment.type.",
            "language.entity.",
            "media.type.",
            "node.type.",
            "system.action.",
            "taxonomy.vocabulary.",
        ];
        let mut names = storage
            .list_all_prefixes("", &prefixes)
            .await
            .map_err(setup)?;
        names.push("language.types".into());
        names.sort();
        let found = storage.read_multiple("", &names).await.map_err(setup)?;
        self.bundles.clear();
        self.languages.clear();
        self.actions.clear();
        for name in &names {
            let Some((_, Value::Array(data))) = found.iter().find(|(n, _)| n == name) else {
                continue;
            };
            let bundle = [
                ("node.type.", "node", "name"),
                ("media.type.", "media", "label"),
                ("block_content.type.", "block_content", "label"),
                ("taxonomy.vocabulary.", "taxonomy_term", "name"),
                ("comment.type.", "comment", "label"),
            ]
            .iter()
            .find_map(|(prefix, entity_type, key)| {
                name.strip_prefix(prefix)
                    .map(|id| (*entity_type, id.to_owned(), str_of(data, key)))
            });
            if let Some((entity_type, id, label)) = bundle {
                self.bundles.push((entity_type.to_owned(), id, label));
            } else if let Some(id) = name.strip_prefix("language.entity.") {
                let weight = data.get("weight").map_or(0, rupal_typed_data::php::to_int);
                self.languages
                    .push((id.to_owned(), str_of(data, "label"), weight));
            } else if let Some(id) = name.strip_prefix("system.action.") {
                self.actions
                    .push((id.to_owned(), str_of(data, "label"), str_of(data, "type")));
            } else if name == "language.types" {
                self.language_types = Some(match data.get("configurable") {
                    Some(Value::Array(list)) => list
                        .iter()
                        .map(|(_, v)| rupal_form::php::to_str(v))
                        .collect(),
                    _ => Vec::new(),
                });
            }
        }
        Ok(())
    }

    /// Loads the vocabularies (`Vocabulary::loadMultiple()`: weight, then
    /// label).
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn load_vocabularies(
        &mut self,
        conn: &rupal_database::Connection,
    ) -> Result<(), PageError> {
        let storage = rupal_config::DatabaseStorage::cached(conn);
        let names = storage
            .list_all("", "taxonomy.vocabulary.")
            .await
            .map_err(setup)?;
        let found = storage.read_multiple("", &names).await.map_err(setup)?;
        let mut vocabularies: Vec<(i64, String, String)> = found
            .iter()
            .filter_map(|(name, data)| {
                let Value::Array(data) = data else {
                    return None;
                };
                let id = name.strip_prefix("taxonomy.vocabulary.")?.to_owned();
                let weight = data.get("weight").map_or(0, rupal_typed_data::php::to_int);
                Some((weight, str_of(data, "name"), id))
            })
            .collect();
        vocabularies.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
        self.vocabularies = vocabularies
            .into_iter()
            .map(|(_, label, id)| (id, label))
            .collect();
        Ok(())
    }

    /// Loads the date formats (`DateFormat::loadMultiple()`: config name
    /// order) and sets the request time.
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn load_date_formats(
        &mut self,
        conn: &rupal_database::Connection,
        request_time: i64,
    ) -> Result<(), PageError> {
        let storage = rupal_config::DatabaseStorage::cached(conn);
        let names = storage
            .list_all("", "core.date_format.")
            .await
            .map_err(setup)?;
        let found = storage.read_multiple("", &names).await.map_err(setup)?;
        self.date_formats = names
            .iter()
            .filter_map(|name| {
                let (_, data) = found.iter().find(|(n, _)| n == name)?;
                let Value::Array(data) = data else {
                    return None;
                };
                let id = name.strip_prefix("core.date_format.")?.to_owned();
                Some((id, str_of(data, "label"), str_of(data, "pattern")))
            })
            .collect();
        self.request_time = request_time;
        Ok(())
    }

    /// Loads the options of `MenuParentFormSelector::parentSelectElement()`
    /// without the link `exclude` and its subtree (`Page`'s menu section).
    ///
    /// # Errors
    ///
    /// No menu tree, or an access check error.
    pub async fn load_menu_parents(
        &mut self,
        ctx: &PageContext,
        conn: &rupal_database::Connection,
        exclude: &str,
    ) -> Result<(), PageError> {
        let m = ctx
            .menu
            .as_ref()
            .ok_or_else(|| PageError::NotImplemented("menu tree".into()))?;
        // getMenuOptions(): Menu::loadMultiple() (config name order).
        let storage = rupal_config::DatabaseStorage::cached(conn);
        let names = storage.list_all("", "system.menu.").await.map_err(setup)?;
        let found = storage.read_multiple("", &names).await.map_err(setup)?;
        let menus: Vec<(String, String)> = names
            .iter()
            .filter_map(|name| {
                let (_, data) = found.iter().find(|(n, _)| n == name)?;
                let Value::Array(data) = data else {
                    return None;
                };
                let id = name.strip_prefix("system.menu.")?.to_owned();
                Some((id, str_of(data, "label")))
            })
            .collect();
        // getParentSelectOptions($id): maxDepth() - getChildDepth($id).
        let limit = rupal_menu::links::MAX_DEPTH.saturating_sub(m.storage.child_depth(exclude));
        self.menu_parents = rupal_menu::tree::parent_select_options(
            &m.storage,
            m.access.as_ref(),
            &m.link,
            &menus,
            exclude,
            limit,
        )
        .map_err(rupal_page::context::menu_error)?;
        Ok(())
    }

    /// Loads the roles (`Role::loadMultiple()`: weight, then label).
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn load_roles(&mut self, conn: &rupal_database::Connection) -> Result<(), PageError> {
        let storage = rupal_config::DatabaseStorage::cached(conn);
        let names = storage.list_all("", "user.role.").await.map_err(setup)?;
        let found = storage.read_multiple("", &names).await.map_err(setup)?;
        let mut roles: Vec<(i64, String, String)> = found
            .iter()
            .filter_map(|(name, data)| {
                let Value::Array(data) = data else {
                    return None;
                };
                let id = name.strip_prefix("user.role.")?.to_owned();
                let weight = data.get("weight").map_or(0, rupal_typed_data::php::to_int);
                Some((weight, str_of(data, "label"), id))
            })
            .collect();
        roles.sort_by(|a, b| {
            a.0.cmp(&b.0)
                .then_with(|| a.1.to_lowercase().cmp(&b.1.to_lowercase()))
        });
        self.roles = roles
            .into_iter()
            .map(|(_, label, id)| (id, label))
            .collect();
        // views.settings is not in the page's preloaded config.
        if let Some(Value::Array(settings)) =
            storage.read("", "views.settings").await.map_err(setup)?
            && let Some(Value::Array(e)) = settings.get("field_rewrite_elements")
        {
            self.rewrite_elements = e
                .iter()
                .map(|(k, v)| (rupal_form::php::key_str(k), rupal_form::php::to_str(v)))
                .collect();
        }
        Ok(())
    }

    fn summary_ctx(
        &self,
    ) -> (
        impl Fn(&str) -> Option<String> + '_,
        impl Fn(&str, &str) -> Option<String> + '_,
    ) {
        (
            move |p: &str| self.permissions.get(p).cloned(),
            move |e: &str, m: &str| self.view_modes.get(&format!("{e}.{m}")).cloned(),
        )
    }
}

/// `Html::getUniqueId()` for the option links of one request (in an AJAX
/// request every ID gets a random suffix, `Html::setIsAjax()`).
#[derive(Debug, Default)]
struct UniqueIds(Mutex<HashSet<String>>, bool);

impl UniqueIds {
    fn get(&self, id: &str) -> String {
        let id = rupal_component::html::get_id(id);
        if self.1 {
            return format!("{id}--{}", rupal_component::crypt::random_bytes_base64(8));
        }
        let Ok(mut seen) = self.0.lock() else {
            return id;
        };
        let mut out = id.clone();
        let mut n = 1;
        while seen.contains(&out) {
            n += 1;
            out = format!("{id}--{n}");
        }
        seen.insert(out.clone());
        out
    }
}

/// `<a href="...">text</a>` like `Link::toString()`: href first, then the
/// attributes in order. `text` is HTML.
fn link_html(href: &str, text_html: &str, attributes: &[(&str, String)]) -> String {
    let mut out = format!("<a href=\"{}\"", escape(href));
    for (k, v) in attributes {
        if v.is_empty() && *k == "class" {
            continue;
        }
        out.push_str(&format!(" {k}=\"{}\"", escape(v)));
    }
    out.push('>');
    out.push_str(text_html);
    out.push_str("</a>");
    out
}

fn markup(s: &str) -> Value {
    markup_value(s)
}

fn tr(s: &str) -> String {
    rupal_form::php::to_str(&t(s, &[]))
}

/// `getDisplayLabel()`.
fn display_label(view: &ViewUi, display_id: &str, check_changed: bool) -> String {
    let displays = view.displays();
    let title = if display_id == "default" {
        tr("Default")
    } else {
        displays
            .get(display_id)
            .and_then(Value::as_array)
            .map(|d| str_of(d, "display_title"))
            .unwrap_or_default()
    };
    let mut title = if title.chars().count() > 25 {
        let mut s: String = title.chars().take(24).collect();
        s = s.trim_end().to_owned();
        s.push('…');
        s
    } else {
        title
    };
    if check_changed
        && view
            .changed_display
            .get(display_id)
            .is_some_and(rupal_typed_data::php::to_bool)
    {
        title.push('*');
    }
    title
}

/// The display tabs of `getDisplayTabs()`: (id, position, accessible).
fn display_tabs(view: &ViewUi, show_default: bool) -> Vec<(String, i64, bool)> {
    let displays = view.displays();
    let mut tabs: Vec<(String, i64, bool)> = displays
        .iter()
        .filter_map(|(k, d)| {
            let d = d.as_array()?;
            let id = rupal_form::php::key_str(k);
            let pos = match d.get("position") {
                Some(Value::Int(n)) => *n,
                Some(v) => rupal_form::php::to_str(v).parse().unwrap_or(0),
                None => 0,
            };
            Some((id, pos, true))
        })
        .collect();
    if !show_default && tabs.len() > 1 {
        for t in &mut tabs {
            if t.0 == "default" {
                t.2 = false;
            }
        }
    }
    tabs
}

/// The display the page shows: the requested one, else the first
/// accessible tab by weight (`ViewFormBase::prepareEntity()`).
fn resolve_display(
    view: &ViewUi,
    requested: Option<&str>,
    show_default: bool,
) -> Result<String, PageError> {
    let tabs = display_tabs(view, show_default);
    match requested {
        Some(id) if !id.is_empty() => match tabs.iter().find(|t| t.0 == id) {
            None => Err(PageError::NotFound),
            Some(t) if !t.2 => Err(PageError::AccessDenied),
            Some(_) => Ok(id.to_owned()),
        },
        _ => {
            let mut sorted = tabs.clone();
            // uasort by #weight (stable).
            sorted.sort_by_key(|t| t.1);
            sorted
                .into_iter()
                .find(|t| t.2)
                .map(|t| t.0)
                .ok_or(PageError::NotFound)
        }
    }
}

/// `ViewEditForm` (`view_edit_form`).
pub struct ViewEditForm {
    view: Mutex<ViewUi>,
    display_id: String,
    site: EditSite,
    store: ViewsTempStore,
    services: RequestServices,
    schema: Option<Arc<rupal_config::schema::SchemaRegistry>>,
    ids: UniqueIds,
}

impl std::fmt::Debug for ViewEditForm {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ViewEditForm")
    }
}

impl ViewEditForm {
    fn view(&self) -> ViewUi {
        self.view
            .lock()
            .map(|v| v.clone())
            .unwrap_or_else(|e| e.into_inner().clone())
    }

    fn update<R>(&self, f: impl FnOnce(&mut ViewUi) -> R) -> R {
        match self.view.lock() {
            Ok(mut v) => f(&mut v),
            Err(e) => f(&mut e.into_inner()),
        }
    }

    /// The end of the display operations: `ViewUI::cacheSet()` (the
    /// executable's current display marked changed), then the redirect to
    /// the display's edit page (`to_display`) or the view's.
    async fn display_operation(
        &self,
        ctx: &FormContext,
        state: &mut FormState,
        display_id: &str,
        to_display: bool,
    ) -> rupal_form::Result<()> {
        if self.view().is_locked(self.site.uid) {
            ctx.messenger
                .add_message(t("Changes cannot be made to a locked view.", &[]), "error");
        } else {
            let current = self.display_id.clone();
            self.update(|v| {
                v.changed = true;
                if !display_id.is_empty() {
                    v.changed_display.insert(display_id, Value::Bool(true));
                }
                // The edit form's executable initialized `default` and its
                // display; `newDisplay()` the new one (a
                // wizard view's `default` had none yet).
                crate::save::init_display_extenders_of(
                    &mut v.storage,
                    Some(&["default", &current, display_id]),
                );
            });
            let view = self.view();
            self.store.set(&view.id(), &view).await.map_err(form_err)?;
        }
        let id = self.view().id();
        if to_display {
            state.set_redirect(
                "entity.view.edit_display_form",
                arr(&[
                    ("view", Value::str(&id)),
                    ("display_id", Value::str(display_id)),
                ]),
            );
        } else {
            state.set_redirect("entity.view.edit_form", arr(&[("view", Value::str(&id))]));
        }
        Ok(())
    }

    fn option_url(&self, view_id: &str, display_id: &str, section: &str) -> String {
        format!(
            "{}admin/structure/views/nojs/display/{view_id}/{display_id}/{section}",
            self.site.base_path
        )
    }

    /// `DisplayPluginBase::optionLink()`.
    fn option_link(
        &self,
        view_id: &str,
        display_id: &str,
        text: &str,
        section: &str,
        class: &str,
        title: &str,
    ) -> String {
        let text = if text.trim().is_empty() {
            tr("Broken field")
        } else {
            text.to_owned()
        };
        let text_html = if class.is_empty() {
            escape(&text)
        } else {
            format!("<span>{}</span>", escape(&text))
        };
        let title = if title.is_empty() {
            // `$title = $text` (the markup object's string).
            if class.is_empty() {
                text.clone()
            } else {
                format!("<span>{text}</span>")
            }
        } else {
            title.to_owned()
        };
        let id = self.ids.get(&format!("views-{display_id}-{section}"));
        let classes = if class.is_empty() {
            "views-ajax-link".to_owned()
        } else {
            format!("views-ajax-link {class}")
        };
        link_html(
            &self.option_url(view_id, display_id, section),
            &text_html,
            &[("class", classes), ("title", title), ("id", id)],
        )
    }

    /// The edit form of a view outside a page request: the display tab and
    /// the top of `ViewEditForm::rebuildCurrentTab()` (AJAX responses of the
    /// Views UI dialogs).
    pub(crate) fn for_tab(
        view: ViewUi,
        display_id: &str,
        site: EditSite,
        store: ViewsTempStore,
        services: RequestServices,
        ajax: bool,
    ) -> Self {
        Self {
            view: Mutex::new(view),
            display_id: display_id.to_owned(),
            site,
            store,
            services,
            schema: None,
            ids: UniqueIds(Mutex::default(), ajax),
        }
    }

    /// `getDisplayTab()`: `details` (default_admin's tab alter applied), or
    /// `None` when the display does not exist.
    pub(crate) fn display_tab(&self) -> Option<PhpArray> {
        let view = self.view();
        let d = Display::new(&view.storage, &self.display_id)?;
        let mut build = PhpArray::new();
        build.insert("details", Value::Array(self.display_details(&view, &d)));
        Some(build)
    }

    /// `renderDisplayTop()`.
    pub(crate) fn render_display_top(&self) -> PhpArray {
        self.display_top(&self.view())
    }

    /// `renderDisplayTop()` with default_admin's alter.
    fn display_top(&self, view: &ViewUi) -> PhpArray {
        let id = view.id();
        let d = &self.display_id;
        let default_admin = self.site.theme == "default_admin";
        let mut el = PhpArray::new();
        set(&mut el, "#theme_wrappers", list(&["views_ui_container"]));
        let mut classes = vec!["views-display-top"];
        if !default_admin {
            classes.push("clearfix");
        }
        el.insert(
            "#attributes",
            Value::Array(arr(&[
                ("class", list(&classes)),
                ("id", list(&["views-display-top"])),
            ])),
        );
        let link = |title: &str, url: rupal_routing::Url, ajax: bool| {
            let mut l = arr(&[
                ("title", t(title, &[])),
                ("url", rupal_theme::values::url_value(&url)),
            ]);
            if ajax {
                l.insert(
                    "attributes",
                    Value::Array(arr(&[("class", list(&["views-ajax-link"]))])),
                );
            }
            Value::Array(l)
        };
        let mut links = PhpArray::new();
        links.insert(
            "edit-details",
            link(
                "Edit view name/description",
                route_url(
                    "views_ui.form_edit_details",
                    &[("js", "nojs"), ("view", &id), ("display_id", d)],
                    &[],
                ),
                true,
            ),
        );
        links.insert(
            "analyze",
            link(
                "Analyze view",
                route_url(
                    "views_ui.form_analyze",
                    &[("js", "nojs"), ("view", &id), ("display_id", d)],
                    &[],
                ),
                true,
            ),
        );
        links.insert(
            "duplicate",
            link(
                "Duplicate view",
                route_url("entity.view.duplicate_form", &[("view", &id)], &[]),
                false,
            ),
        );
        links.insert(
            "reorder",
            link(
                "Reorder displays",
                route_url(
                    "views_ui.form_reorder_displays",
                    &[("js", "nojs"), ("view", &id), ("display_id", d)],
                    &[],
                ),
                true,
            ),
        );
        links.insert(
            "delete",
            link(
                "Delete view",
                route_url("entity.view.delete_form", &[("view", &id)], &[]),
                false,
            ),
        );
        let mut extra = arr(&[
            ("#type", Value::str("dropbutton")),
            (
                "#attributes",
                Value::Array(arr(&[("id", Value::str("views-display-extra-actions"))])),
            ),
            ("#links", Value::Array(links)),
        ]);
        if default_admin {
            extra.insert("#dropbutton_type", Value::str("small"));
            extra.insert("#weight", Value::Int(10));
            extra.insert(
                "#theme_wrappers",
                Value::Array(arr(&[(
                    "container",
                    Value::Array(arr(&[(
                        "#attributes",
                        Value::Array(arr(&[(
                            "class",
                            list(&["views-display-top__extra-actions-wrapper"]),
                        )])),
                    )])),
                )])),
            );
        }
        el.insert("extra_actions", Value::Array(extra));
        // The display tabs.
        let mut tabs = PhpArray::new();
        for (tab_id, pos, access) in display_tabs(view, self.site.show_default_display) {
            let mut localized = PhpArray::new();
            let mut invalid = false;
            let raw = view.displays();
            if let Some(dd) = raw.get(tab_id.as_str()).and_then(Value::as_array) {
                let mut cls = Vec::new();
                if rupal_form::php::truthy(dd, "deleted") {
                    cls.push("views-display-deleted-link");
                }
                if let Some(opts) = dd.get("display_options").and_then(Value::as_array)
                    && opts
                        .get("enabled")
                        .is_some_and(|v| !rupal_typed_data::php::to_bool(v))
                {
                    cls.push("views-display-disabled-link");
                }
                invalid = !validate_display(&view.storage, &tab_id).is_empty();
                if invalid {
                    cls.push("error");
                }
                if !cls.is_empty() {
                    localized.insert("attributes", Value::Array(arr(&[("class", list(&cls))])));
                }
                if invalid && let Some(Value::Array(attributes)) = localized.get_mut("attributes") {
                    attributes.insert(
                        "title",
                        t("This display has one or more validation errors.", &[]),
                    );
                }
            }
            let mut tab = arr(&[
                (
                    "#theme",
                    Value::str(if default_admin {
                        "menu_local_task__views_ui"
                    } else {
                        "menu_local_task"
                    }),
                ),
                ("#weight", Value::Int(pos)),
                (
                    "#link",
                    Value::Array(arr(&[
                        ("title", Value::str(&display_label(view, &tab_id, true))),
                        ("localized_options", Value::Array(localized)),
                        (
                            "url",
                            rupal_theme::values::url_value(&route_url(
                                "entity.view.edit_display_form",
                                &[("view", &id), ("display_id", &tab_id)],
                                &[],
                            )),
                        ),
                    ])),
                ),
            ]);
            // ViewFormBase::getDisplayTabs(): a display with errors always
            // shows its tab.
            if !access && !invalid {
                tab.insert("#access", Value::Bool(false));
            }
            if tab_id == *d {
                tab.insert("#active", Value::Bool(true));
            }
            tabs.insert(tab_id.as_str(), Value::Array(tab));
        }
        let class = if default_admin {
            "views-tabs views-tabs--secondary"
        } else {
            "tabs secondary"
        };
        tabs.insert(
            "#prefix",
            Value::str(&format!(
                "<h2 class=\"visually-hidden\">{}</h2><ul id=\"views-display-menu-tabs\" class=\"{class}\">",
                tr("Secondary tabs")
            )),
        );
        tabs.insert("#suffix", Value::str("</ul>"));
        el.insert("tabs", Value::Array(tabs));
        let mut add = PhpArray::new();
        for (plugin, label) in DISPLAY_PLUGINS {
            let mut classes = vec!["add-display"];
            if default_admin {
                classes.push("views-tabs__action-list-button");
            }
            let value = t("Add @display", &[("@display", Value::str(label))]);
            add.insert(
                *plugin,
                Value::Array(arr(&[
                    ("#type", Value::str("submit")),
                    ("#value", value.clone()),
                    ("#limit_validation_errors", Value::Array(PhpArray::new())),
                    (
                        "#submit",
                        list(&["::submitDisplayAdd", "::submitDelayDestination"]),
                    ),
                    (
                        "#attributes",
                        Value::Array(arr(&[
                            ("class", list(&classes)),
                            ("data-drupal-dropdown-label", Value::str(label)),
                        ])),
                    ),
                ])),
            );
        }
        el.insert("add_display", Value::Array(add));
        el
    }

    /// `getDisplayDetails()` with default_admin's tab alter.
    fn display_details(&self, view: &ViewUi, d: &Display<'_>) -> PhpArray {
        let id = view.id();
        let display = d.display();
        let default_admin = self.site.theme == "default_admin";
        let title = display_label(view, &d.id, false);
        let mut build = arr(&[
            ("#theme_wrappers", list(&["container"])),
            (
                "#attributes",
                Value::Array(arr(&[("id", Value::str("edit-display-settings-details"))])),
            ),
        ]);
        let is_deleted = rupal_form::php::truthy(&display, "deleted");
        let is_enabled = d.is_enabled();
        if d.id != "default" {
            let mut top_classes = vec![
                "views-ui-display-tab-actions",
                "edit-display-settings-top",
                "views-ui-display-tab-bucket",
            ];
            if !default_admin {
                top_classes.push("clearfix");
            }
            let mut top = arr(&[
                ("#theme_wrappers", list(&["container"])),
                (
                    "#attributes",
                    Value::Array(arr(&[
                        ("id", Value::str("edit-display-settings-top")),
                        ("class", list(&top_classes)),
                    ])),
                ),
            ]);
            let mut items: Vec<(String, PhpArray)> = Vec::new();
            let submit = |value: Value, submit: &str, li: &str| {
                arr(&[
                    ("#type", Value::str("submit")),
                    ("#value", value),
                    ("#limit_validation_errors", Value::Array(PhpArray::new())),
                    ("#submit", list(&[submit, "::submitDelayDestination"])),
                    ("#prefix", Value::str(&format!("<li class=\"{li}\">"))),
                    ("#suffix", Value::str("</li>")),
                ])
            };
            let dt = || Value::str(&title);
            let mut duplicate_as = PhpArray::new();
            if is_deleted {
                items.push((
                    "undo_delete".into(),
                    submit(
                        t("Undo delete of @display_title", &[("@display_title", dt())]),
                        "::submitDisplayUndoDelete",
                        "undo-delete",
                    ),
                ));
            } else {
                if !is_enabled {
                    items.push((
                        "enable".into(),
                        submit(
                            t("Enable @display_title", &[("@display_title", dt())]),
                            "::submitDisplayEnable",
                            "enable",
                        ),
                    ));
                } else if rupal_form::php::truthy(&view.storage, "status") && d.has_path() {
                    let path = d.path();
                    if !path.is_empty() && !path.contains('%') {
                        let mut route_path = format!("/{}", path.trim_start_matches('/'));
                        // A default tab's route is its parent path.
                        let menu = d
                            .option("menu")
                            .and_then(Value::as_array)
                            .cloned()
                            .unwrap_or_default();
                        let tab_options = d
                            .option("tab_options")
                            .and_then(Value::as_array)
                            .cloned()
                            .unwrap_or_default();
                        let tab_type = str_of(&tab_options, "type");
                        if str_of(&menu, "type") == "default tab"
                            && !tab_type.is_empty()
                            && tab_type != "none"
                            && let Some((parent, _)) = route_path.rsplit_once('/')
                            && !parent.is_empty()
                        {
                            route_path = parent.to_owned();
                        }
                        items.push((
                            "path".into(),
                            arr(&[
                                ("#type", Value::str("link")),
                                (
                                    "#title",
                                    t("View @display_title", &[("@display_title", dt())]),
                                ),
                                (
                                    "#url",
                                    rupal_theme::values::url_value(&rupal_routing::Url {
                                        target: rupal_routing::UrlTarget::Unrouted {
                                            uri: format!(
                                                "base:{}",
                                                route_path.trim_start_matches('/')
                                            ),
                                            external: false,
                                        },
                                        options: PhpArray::new(),
                                    }),
                                ),
                                ("#prefix", Value::str("<li class=\"view\">")),
                                ("#suffix", Value::str("</li>")),
                            ]),
                        ));
                    }
                }
                if d.id != "default" {
                    items.push((
                        "duplicate".into(),
                        submit(
                            t("Duplicate @display_title", &[("@display_title", dt())]),
                            "::submitDisplayDuplicate",
                            "duplicate",
                        ),
                    ));
                }
                items.push((
                    "delete".into(),
                    submit(
                        t("Delete @display_title", &[("@display_title", dt())]),
                        "::submitDisplayDelete",
                        "delete",
                    ),
                ));
                for (plugin, label) in DISPLAY_PLUGINS {
                    if *plugin == d.plugin {
                        continue;
                    }
                    duplicate_as.insert(
                        *plugin,
                        Value::Array(submit(
                            t("Duplicate as @type", &[("@type", Value::str(label))]),
                            "::submitDuplicateDisplayAsType",
                            "duplicate",
                        )),
                    );
                }
            }
            if is_enabled {
                items.push((
                    "disable".into(),
                    submit(
                        t("Disable @display_title", &[("@display_title", dt())]),
                        "::submitDisplayDisable",
                        "disable",
                    ),
                ));
            }
            // The order of the PHP array: prefix, the items in insertion
            // order with duplicate_as after delete, disable, suffix.
            let mut actions = arr(&[("#theme_wrappers", list(&["dropbutton_wrapper"]))]);
            let mut count = 0;
            for (k, mut v) in items.into_iter() {
                if k == "disable" && !duplicate_as.is_empty() {
                    count += duplicate_as.len();
                    if default_admin {
                        for (_, item) in duplicate_as.iter_mut() {
                            if let Value::Array(item) = item {
                                add_item_class(item);
                            }
                        }
                    }
                    actions.insert(
                        "duplicate_as",
                        Value::Array(std::mem::take(&mut duplicate_as)),
                    );
                }
                count += 1;
                if default_admin {
                    add_item_class(&mut v);
                }
                actions.insert(k.as_str(), Value::Array(v));
            }
            if !duplicate_as.is_empty() {
                count += duplicate_as.len();
                if default_admin {
                    for (_, item) in duplicate_as.iter_mut() {
                        if let Value::Array(item) = item {
                            add_item_class(item);
                        }
                    }
                }
                actions.insert("duplicate_as", Value::Array(duplicate_as));
            }
            let ul = if default_admin {
                format!(
                    "<ul class=\"dropbutton dropbutton--extrasmall {}\">",
                    if count > 1 {
                        "dropbutton--multiple"
                    } else {
                        "dropbutton--single"
                    }
                )
            } else {
                "<ul class=\"dropbutton\">".to_owned()
            };
            let mut ordered = arr(&[("#theme_wrappers", list(&["dropbutton_wrapper"]))]);
            ordered.insert("prefix", Value::Array(arr(&[("#markup", markup(&ul))])));
            for (k, v) in actions.iter() {
                if rupal_form::php::is_child_key(k) {
                    ordered.insert(k.clone(), v.clone());
                }
            }
            ordered.insert("suffix", Value::Array(arr(&[("#markup", markup("</ul>"))])));
            if default_admin {
                ordered.insert("#weight", Value::Int(10));
            }
            top.insert("actions", Value::Array(ordered));
            top.insert(
                "display_title",
                Value::Array(arr(&[
                    ("#theme", Value::str("views_ui_display_tab_setting")),
                    ("#description", t("Display name", &[])),
                    (
                        "#link",
                        markup(&self.option_link(&id, &d.id, &title, "display_title", "", "")),
                    ),
                ])),
            );
            build.insert("top", Value::Array(top));
        }
        // The three columns.
        let column = |name: &str| {
            arr(&[
                ("#theme_wrappers", list(&["container"])),
                (
                    "#attributes",
                    Value::Array(arr(&[("class", list(&["views-display-column", name]))])),
                ),
            ])
        };
        let mut first = column("first");
        let mut second = column("second");
        for k in ["settings", "header", "footer", "empty", "pager"] {
            second.insert(k, Value::Array(PhpArray::new()));
        }
        let mut third = column("third");
        let (perm, mode) = self.site.summary_ctx();
        let sctx = SummaryContext {
            permission_title: &perm,
            view_mode_label: &mode,
            multilingual: false,
            role_label: &|rid| {
                self.site
                    .roles
                    .iter()
                    .find(|(id, _)| id == rid)
                    .map(|(_, label)| label.clone())
            },
        };
        let (categories, options) = summary::options_summary(d, &sctx);
        for cat in &categories {
            let opts: Vec<&summary::OptionSummary> =
                options.iter().filter(|o| o.category == cat.key).collect();
            if opts.is_empty() {
                continue;
            }
            let mut bucket = PhpArray::new();
            if let Some(w) = cat.weight {
                bucket.insert("#weight", Value::Int(w));
            }
            for o in opts {
                bucket.insert(o.key.as_str(), Value::Array(self.option_build(&id, d, o)));
            }
            bucket.insert("#theme_wrappers", list(&["views_ui_display_tab_bucket"]));
            bucket.insert("#title", Value::str(&cat.title));
            bucket.insert("#name", Value::str(&cat.key));
            let target = match cat.column.as_str() {
                "first" => &mut first,
                "second" => &mut second,
                _ => &mut third,
            };
            target.insert(cat.key.as_str(), Value::Array(bucket));
        }
        first.insert("fields", Value::Array(self.form_bucket(&id, d, "field")));
        first.insert("filters", Value::Array(self.form_bucket(&id, d, "filter")));
        first.insert("sorts", Value::Array(self.form_bucket(&id, d, "sort")));
        second.insert("header", Value::Array(self.form_bucket(&id, d, "header")));
        second.insert("footer", Value::Array(self.form_bucket(&id, d, "footer")));
        second.insert("empty", Value::Array(self.form_bucket(&id, d, "empty")));
        third.insert(
            "relationships",
            Value::Array(self.form_bucket(&id, d, "relationship")),
        );
        third.insert(
            "arguments",
            Value::Array(self.form_bucket(&id, d, "argument")),
        );
        let mut columns = arr(&[
            ("#theme_wrappers", list(&["container"])),
            (
                "#attributes",
                Value::Array(arr(&[
                    ("id", Value::str("edit-display-settings-main")),
                    ("class", list(&["clearfix", "views-display-columns"])),
                ])),
            ),
        ]);
        columns.insert("first", Value::Array(first));
        columns.insert("second", Value::Array(second));
        columns.insert("third", Value::Array(third));
        build.insert("columns", Value::Array(columns));
        build
    }

    /// `buildOptionForm()`.
    fn option_build(&self, view_id: &str, d: &Display<'_>, o: &summary::OptionSummary) -> PhpArray {
        let mut b = arr(&[
            ("#theme", Value::str("views_ui_display_tab_setting")),
            ("#description", Value::str(&o.title)),
            (
                "#link",
                markup(&self.option_link(
                    view_id,
                    &d.id,
                    &o.value,
                    &o.key,
                    "",
                    o.desc.as_deref().unwrap_or(""),
                )),
            ),
            ("#links", Value::Array(PhpArray::new())),
        ]);
        if !o.links.is_empty() {
            let mut settings = PhpArray::new();
            for (section, title) in &o.links {
                settings.push(markup(&self.option_link(
                    view_id,
                    &d.id,
                    o.setting.as_deref().unwrap_or(""),
                    section,
                    "views-button-configure",
                    title,
                )));
            }
            b.insert("#settings_links", Value::Array(settings));
        }
        if d.is_defaulted(&o.key) {
            b.insert("#defaulted", Value::Bool(true));
        } else if !d.is_default_display() && d.defaultable_section(&o.key) {
            b.insert("#overridden", Value::Bool(true));
        }
        b
    }

    /// `getFormBucket()`.
    fn form_bucket(&self, view_id: &str, d: &Display<'_>, kind: &str) -> PhpArray {
        let Some((plural, title, ltitle)) = summary::handler_type(kind) else {
            return PhpArray::new();
        };
        let mut build = arr(&[
            ("#theme_wrappers", list(&["views_ui_display_tab_bucket"])),
            ("#overridden", Value::Bool(false)),
            ("#defaulted", Value::Bool(false)),
            ("#name", Value::str(kind)),
            ("#title", t(title, &[])),
        ]);
        let base = &self.site.base_path;
        let rearrange_url = if kind == "filter" {
            format!(
                "{base}admin/structure/views/nojs/rearrange-filter/{view_id}/{}",
                d.id
            )
        } else {
            format!(
                "{base}admin/structure/views/nojs/rearrange/{view_id}/{}/{kind}",
                d.id
            )
        };
        match kind {
            "field" if !d.uses_fields() => {
                let mut f = PhpArray::new();
                f.push(Value::Array(arr(&[
                    (
                        "#markup",
                        t("The selected style or row format does not use fields.", &[]),
                    ),
                    ("#theme_wrappers", list(&["views_ui_container"])),
                    (
                        "#attributes",
                        Value::Array(arr(&[("class", list(&["views-display-setting"]))])),
                    ),
                ])));
                build.insert("fields", Value::Array(f));
                return build;
            }
            "header" | "footer" | "empty" if !d.uses_areas() => {
                let mut f = PhpArray::new();
                f.push(Value::Array(arr(&[
                    (
                        "#markup",
                        t(
                            "The selected display type does not use @type plugins",
                            &[("@type", Value::str(kind))],
                        ),
                    ),
                    ("#theme_wrappers", list(&["views_ui_container"])),
                    (
                        "#attributes",
                        Value::Array(arr(&[("class", list(&["views-display-setting"]))])),
                    ),
                ])));
                build.insert(kind, Value::Array(f));
                return build;
            }
            _ => {}
        }
        let items = d.handlers(kind);
        let mut actions = PhpArray::new();
        actions.insert(
            "add",
            Value::Array(arr(&[
                (
                    "title",
                    t(
                        "Add <span class=\"visually-hidden\">@type</span>",
                        &[("@type", Value::str(ltitle))],
                    ),
                ),
                (
                    "url",
                    rupal_theme::values::url_value(&route_url(
                        "views_ui.form_add_handler",
                        &[
                            ("js", "nojs"),
                            ("view", view_id),
                            ("display_id", &d.id),
                            ("type", kind),
                        ],
                        &[],
                    )),
                ),
                (
                    "attributes",
                    Value::Array(arr(&[
                        ("class", list(&["icon compact add", "views-ajax-link"])),
                        ("id", Value::str(&format!("views-add-{kind}"))),
                    ])),
                ),
            ])),
        );
        if !items.is_empty() {
            let text = if kind == "filter" {
                t(
                    "And/Or Rearrange <span class=\"visually-hidden\">filter criteria</span>",
                    &[],
                )
            } else {
                t(
                    "Rearrange <span class=\"visually-hidden\">@type</span>",
                    &[("@type", Value::str(ltitle))],
                )
            };
            let url = if kind == "filter" {
                route_url(
                    "views_ui.form_rearrange_filter",
                    &[("js", "nojs"), ("view", view_id), ("display_id", &d.id)],
                    &[],
                )
            } else {
                route_url(
                    "views_ui.form_rearrange",
                    &[
                        ("js", "nojs"),
                        ("view", view_id),
                        ("display_id", &d.id),
                        ("type", kind),
                    ],
                    &[],
                )
            };
            let _ = rearrange_url;
            actions.insert(
                "rearrange",
                Value::Array(arr(&[
                    ("title", text),
                    ("url", rupal_theme::values::url_value(&url)),
                    (
                        "attributes",
                        Value::Array(arr(&[
                            (
                                "class",
                                list(&["icon compact rearrange", "views-ajax-link"]),
                            ),
                            ("id", Value::str(&format!("views-rearrange-{kind}"))),
                        ])),
                    ),
                ])),
            );
        }
        // The page renderer has no `dropbutton` element info (rupal-form
        // merges it into form children only), and `#actions` is printed by
        // the bucket template: the defaults of `Dropbutton::getInfo()`.
        let dropbutton = arr(&[
            ("#type", Value::str("dropbutton")),
            (
                "#pre_render",
                list(&[rupal_form::admin_elements::PRE_RENDER_DROPBUTTON]),
            ),
            ("#theme", Value::str("links__dropbutton")),
            ("#defaults_loaded", Value::Bool(true)),
            ("#links", Value::Array(actions)),
            (
                "#attributes",
                Value::Array(arr(&[(
                    "class",
                    list(&["views-ui-settings-bucket-operations"]),
                )])),
            ),
        ]);
        build.insert("#actions", Value::Array(dropbutton));
        if !d.is_default_display() {
            if d.is_defaulted(plural) {
                build.insert("#defaulted", Value::Bool(true));
            } else {
                build.insert("#overridden", Value::Bool(true));
            }
        }
        // Relationship labels for the "(relationship) label" prefix.
        let relationships: HashMap<String, String> = d
            .handlers("relationship")
            .iter()
            .filter_map(|(k, v)| {
                let item = v.as_array()?;
                Some((
                    rupal_form::php::key_str(k),
                    summary::handler_summary(d, "relationship", item).label,
                ))
            })
            .collect();
        let mut fields = PhpArray::new();
        let handler_url = |seg: &str, hid: &str| {
            format!(
                "{base}admin/structure/views/nojs/{seg}/{view_id}/{}/{kind}/{hid}",
                d.id
            )
        };
        // Filter groups (`filter_groups`).
        let group_info = d
            .option("filter_groups")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let groups = group_info
            .get("groups")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let grouping = kind == "filter"
            && !groups.is_empty()
            && (groups.len() > 1
                || groups
                    .iter()
                    .next()
                    .is_some_and(|(_, v)| rupal_form::php::to_str(v) == "OR"));
        let mut group_members: Vec<(String, Vec<String>)> = Vec::new();
        if grouping {
            group_members.push(("0".into(), Vec::new()));
        }
        for (k, v) in items.iter() {
            let hid = rupal_form::php::key_str(k);
            let Some(item) = v.as_array() else { continue };
            let s = summary::handler_summary(d, kind, item);
            let mut setting = arr(&[("#theme", Value::str("views_ui_display_tab_setting"))]);
            if s.broken {
                setting.insert(
                    "#link",
                    markup(&link_html(
                        &handler_url("handler", &hid),
                        &escape(&s.label),
                        &[("class", "views-ajax-link".into())],
                    )),
                );
                fields.insert(hid.as_str(), Value::Array(setting));
                continue;
            }
            let mut name = s.label.clone();
            let rel = str_of(item, "relationship");
            if let Some(r) = relationships.get(&rel).filter(|r| !r.is_empty()) {
                name = format!("({r}) {name}");
            }
            let mut text = if s.summary.is_empty() {
                name
            } else {
                format!("{name} ({})", s.summary)
            };
            let mut class = "views-ajax-link".to_owned();
            if rupal_form::php::truthy(item, "exclude") {
                class.push_str(" views-field-excluded");
                text.push_str(&format!(" [{}]", tr("hidden")));
            }
            setting.insert(
                "#link",
                markup(&link_html(
                    &handler_url("handler", &hid),
                    &escape(&text),
                    &[("class", class)],
                )),
            );
            let mut settings_links = PhpArray::new();
            if d.use_group_by() && uses_group_by(kind, &str_of(item, "plugin_id")) {
                let label = tr("Aggregation settings");
                settings_links.push(markup(&link_html(
                    &handler_url("handler-group", &hid),
                    &format!("<span class=\"label\">{}</span>", escape(&label)),
                    &[
                        ("class", "views-button-configure views-ajax-link".into()),
                        ("title", label.clone()),
                    ],
                )));
            }
            // hasExtraOptions(): the "Settings" link.
            if crate::handler_forms::has_extra_options(
                crate::handler_options::plugin_type(kind),
                &str_of(item, "plugin_id"),
            ) {
                let label = tr("Settings");
                settings_links.push(markup(&link_html(
                    &handler_url("handler-extra", &hid),
                    &format!("<span class=\"label\">{}</span>", escape(&label)),
                    &[
                        ("class", "views-button-configure views-ajax-link".into()),
                        ("title", label.clone()),
                    ],
                )));
            }
            if !settings_links.is_empty() {
                setting.insert("#settings_links", Value::Array(settings_links));
            }
            if grouping {
                let gid = str_of(item, "group");
                let gid = if groups
                    .get(gid.as_str())
                    .is_some_and(rupal_typed_data::php::to_bool)
                {
                    gid
                } else {
                    "0".into()
                };
                match group_members.iter_mut().find(|(g, _)| *g == gid) {
                    Some((_, m)) => m.push(hid.clone()),
                    None => group_members.push((gid, vec![hid.clone()])),
                }
            }
            fields.insert(hid.as_str(), Value::Array(setting));
        }
        if grouping {
            let store = fields;
            fields = PhpArray::new();
            let op_text = |op: &str| if op == "OR" { tr("OR") } else { tr("AND") };
            let operator = str_of(&group_info, "operator");
            for (gid, members) in group_members {
                if !fields.is_empty() {
                    fields.push(Value::Array(arr(&[
                        ("#theme", Value::str("views_ui_display_tab_setting")),
                        ("#class", list(&["views-group-text"])),
                        ("#link", Value::str(&op_text(&operator))),
                    ])));
                }
                let group_op = groups
                    .get(gid.as_str())
                    .map(rupal_form::php::to_str)
                    .unwrap_or_default();
                let last = members.len().saturating_sub(1);
                for (i, pid) in members.iter().enumerate() {
                    let Some(Value::Array(mut entry)) = store.get(pid.as_str()).cloned() else {
                        continue;
                    };
                    if i != last {
                        let link = entry
                            .get("#link")
                            .map(rupal_form::php::to_str)
                            .unwrap_or_default();
                        entry.insert(
                            "#link",
                            markup(&format!(
                                "{link} <span>{}</span>",
                                escape(&op_text(&group_op))
                            )),
                        );
                    }
                    fields.insert(pid.as_str(), Value::Array(entry));
                }
            }
        }
        build.insert("fields", Value::Array(fields));
        build
    }
}

/// default_admin's `views_ui_display_tab_alter`: ` dropbutton__item` in the
/// class of each item's `<li>` prefix.
fn add_item_class(item: &mut PhpArray) {
    let prefix = str_of(item, "#prefix");
    if let Some(pos) = prefix.find("class=\"") {
        let start = pos + 7;
        if let Some(end) = prefix[start..].find('"') {
            let new = format!(
                "{} dropbutton__item{}",
                &prefix[..start + end],
                &prefix[start + end..]
            );
            item.insert("#prefix", Value::str(&new));
        }
    }
}

fn title_overridden(v: &mut PhpArray) {
    let attrs = v.entry("attributes");
    if !matches!(attrs, Value::Array(_)) {
        *attrs = Value::Array(PhpArray::new());
    }
    if let Value::Array(a) = attrs {
        let title = a.entry("title");
        if !matches!(title, Value::Array(_)) {
            *title = Value::Array(PhpArray::new());
        }
        if let Value::Array(t) = title {
            t.push(Value::str(&tr("Overridden")));
        }
    }
}

/// The preprocess callbacks of the edit page: views_ui's
/// `preprocessDisplayTabSetting()` and `preprocessDisplayTabBucket()`,
/// default_admin's `preprocess_views_ui_display_tab_bucket` and
/// `preprocess_menu_local_task__views_ui`.
pub fn register_preprocess(registry: &mut rupal_theme::PreprocessRegistry) {
    registry.register(
        "Drupal\\views_ui\\Hook\\ViewsUiThemeHooks:preprocessRearrangeFilterForm",
        |v, _| crate::rearrange_filter::preprocess(v),
    );
    registry.register(
        "Drupal\\views_ui\\Hook\\ViewsUiThemeHooks:preprocessBuildGroupFilterForm",
        |v, _| crate::handler_options::group::preprocess(v),
    );
    registry.register(
        "Drupal\\views_ui\\Hook\\ViewsUiThemeHooks:preprocessDisplayTabSetting",
        |v, _| {
            let link = v.get("link").cloned().unwrap_or(Value::str(""));
            let mut links = PhpArray::new();
            links.push(link);
            if let Some(Value::Array(old)) = v.get("settings_links") {
                for (_, l) in old.iter() {
                    links.push(l.clone());
                }
            }
            v.insert("settings_links", Value::Array(links));
            if v.get("overridden")
                .is_some_and(rupal_typed_data::php::to_bool)
            {
                title_overridden(v);
            }
            let desc = v.get("description").cloned().unwrap_or(Value::Null);
            let sep = v
                .get("description_separator")
                .is_some_and(rupal_typed_data::php::to_bool);
            if rupal_typed_data::php::to_bool(&desc) && sep {
                let text = format!("{}{}", rupal_form::php::to_str(&desc), tr(":"));
                v.insert("description", Value::str(&text));
            }
        },
    );
    registry.register(
        "Drupal\\views_ui\\Hook\\ViewsUiThemeHooks:preprocessDisplayTabBucket",
        |v, _| {
            let element = match v.get("element") {
                Some(Value::Array(a)) => a.clone(),
                _ => PhpArray::new(),
            };
            let overridden = element.get("#overridden").cloned();
            if overridden
                .as_ref()
                .is_some_and(rupal_typed_data::php::to_bool)
            {
                title_overridden(v);
            }
            v.insert("name", element.get("#name").cloned().unwrap_or(Value::Null));
            v.insert("overridden", overridden.unwrap_or(Value::Null));
            v.insert(
                "content",
                element.get("#children").cloned().unwrap_or(Value::Null),
            );
            v.insert(
                "title",
                element.get("#title").cloned().unwrap_or(Value::Null),
            );
            let actions = element
                .get("#actions")
                .filter(|a| rupal_typed_data::php::to_bool(a))
                .cloned()
                .unwrap_or(Value::Array(PhpArray::new()));
            v.insert("actions", actions);
        },
    );
    registry.register(
        "default_admin_preprocess_views_ui_display_tab_bucket",
        |v, _| {
            if let Some(Value::Array(actions)) = v.get_mut("actions")
                && actions.get("#type").map(rupal_form::php::to_str).as_deref()
                    == Some("dropbutton")
            {
                actions.insert("#dropbutton_type", Value::str("extrasmall"));
            }
        },
    );
    registry.register(
        "default_admin_preprocess_menu_local_task__views_ui",
        |v, _| {
            if let Some(Value::Array(link)) = v.get_mut("link")
                && let Some(Value::Array(options)) = link.get_mut("#options")
                && let Some(Value::Array(attrs)) = options.get_mut("attributes")
                && let Some(Value::Array(classes)) = attrs.get_mut("class")
            {
                // `unset()` keeps the other keys; Rupal's attribute printing
                // wants a list, the output is the same.
                let mut kept = PhpArray::new();
                for (_, c) in classes.iter() {
                    if rupal_form::php::to_str(c) != "tabs__link" {
                        kept.push(c.clone());
                    }
                }
                *classes = kept;
            }
        },
    );
}

/// `EntityForm::buildForm()`: `addCacheableDependency($form, $entity)` of
/// the existing view (`ViewUI` proxies the cache tags and max-age of the
/// View): so `FormBuilder` keeps the form token cacheable.
fn add_view_cache_dependency(form: &mut PhpArray, view_id: &str) {
    let cache = rupal_form::php::arr_mut(form, "#cache");
    rupal_form::php::push(
        cache,
        "tags",
        Value::str(&format!("config:views.view.{view_id}")),
    );
    cache.insert("max-age", Value::Int(-1));
}

/// `usesGroupBy()` of a handler.
pub(crate) fn uses_group_by(kind: &str, plugin: &str) -> bool {
    match kind {
        // FALSE in LinkBase (and its subclasses), Links (dropbutton),
        // Counter, Custom, EntityOperations, RenderedEntity and
        // ContextualLinks; TRUE in HandlerBase (bulk forms included).
        "field" => !matches!(
            plugin,
            "entity_operations"
                | "custom"
                | "counter"
                | "dropbutton"
                | "entity_link"
                | "entity_link_edit"
                | "entity_link_delete"
                | "node_revision_link"
                | "node_revision_link_delete"
                | "node_revision_link_revert"
                | "comment_link_approve"
                | "comment_link_reply"
                | "content_translation_link"
                | "rendered_entity"
                | "contextual_links"
        ),
        "sort" => plugin != "random",
        "filter" | "argument" => true,
        _ => false,
    }
}

#[async_trait]
impl FormInterface for ViewEditForm {
    fn form_id(&self) -> String {
        "view_edit_form".into()
    }

    fn base_form_id(&self) -> Option<String> {
        Some("view_form".into())
    }

    async fn build_form(
        &self,
        mut form: PhpArray,
        _state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<PhpArray> {
        let view = self.view();
        form.insert("#tree", Value::Bool(true));
        let mut attached = PhpArray::new();
        attached.insert(
            "library",
            list(&[
                rupal_template::library_map::core::DRUPAL_DIALOG_AJAX,
                rupal_template::library_map::core::DRUPAL_STATES,
                rupal_template::library_map::core::DRUPAL_TABLEDRAG,
                "views_ui/views_ui.admin",
                "views_ui/admin.styling",
            ]),
        );
        form.insert("#attached", Value::Array(attached));
        let status = if rupal_form::php::truthy(&view.storage, "status") {
            "enabled"
        } else {
            "disabled"
        };
        form.insert(
            "#prefix",
            Value::str(&format!(
                "<div class=\"views-edit-view views-admin {status} clearfix\">"
            )),
        );
        form.insert("#suffix", Value::str("</div>"));
        form.insert(
            "#attributes",
            Value::Array(arr(&[("class", list(&["form-edit"]))])),
        );
        if view.is_locked(self.site.uid) {
            let lock = view.lock.clone().unwrap_or(crate::ui::UiLock {
                owner: Value::Null,
                updated: 0,
            });
            let age = rupal_token::date::format_diff_in(
                "UTC",
                lock.updated,
                self.services.time.request_time(),
                2,
            )
            .unwrap_or_else(|| tr("0 seconds"));
            let owner = lock.owner_uid();
            let name = user_name(&self.services.conn, owner)
                .await
                .unwrap_or_default();
            let user = format!(
                "<a title=\"{}\" href=\"/user/{owner}\" class=\"username\">{}</a>",
                escape(&tr("View user profile.")),
                escape(&name)
            );
            let message = t(
                "This @label is being edited by user @user, and is therefore locked from editing by others. This lock is @age old. Click here to <a href=\":url\">break this lock</a>.",
                &[
                    ("@label", Value::str("view")),
                    ("@user", markup(&user)),
                    ("@age", Value::str(&age)),
                    (
                        ":url",
                        Value::str(&format!(
                            "/admin/structure/views/view/{}/break-lock",
                            view.id()
                        )),
                    ),
                ],
            );
            form.insert(
                "locked",
                Value::Array(arr(&[
                    ("#type", Value::str("container")),
                    (
                        "#attributes",
                        Value::Array(arr(&[(
                            "class",
                            list(&["view-locked", "messages", "messages--warning"]),
                        )])),
                    ),
                    ("#weight", Value::Int(-10)),
                    ("message", Value::Array(arr(&[("#markup", message)]))),
                ])),
            );
        } else {
            let mut classes = vec!["view-changed", "messages", "messages--warning"];
            if !view.changed {
                classes.push("js-hide");
            }
            form.insert(
                "changed",
                Value::Array(arr(&[
                    ("#type", Value::str("container")),
                    (
                        "#attributes",
                        Value::Array(arr(&[("class", list(&classes))])),
                    ),
                    ("#children", t("You have unsaved changes.", &[])),
                    ("#weight", Value::Int(-10)),
                ])),
            );
        }
        let mut displays = arr(&[
            (
                "#prefix",
                Value::str(&format!(
                    "<h1 class=\"unit-title clearfix\">{}</h1>",
                    tr("Displays")
                )),
            ),
            ("#type", Value::str("container")),
            (
                "#attributes",
                Value::Array(arr(&[("class", list(&["views-displays"]))])),
            ),
        ]);
        displays.insert("top", Value::Array(self.display_top(&view)));
        let d = Display::new(&view.storage, &self.display_id)
            .ok_or_else(|| form_err(format!("no display {}", self.display_id)))?;
        let mut settings = arr(&[
            ("#type", Value::str("container")),
            ("#id", Value::str("edit-display-settings")),
            (
                "#attributes",
                Value::Array(arr(&[("class", list(&["edit-display-settings"]))])),
            ),
        ]);
        if !d.is_enabled() {
            settings.insert(
                "disabled",
                Value::Array(arr(&[("#markup", t("This display is disabled.", &[]))])),
            );
        }
        let mut tab = PhpArray::new();
        tab.insert("details", Value::Array(self.display_details(&view, &d)));
        if self.site.theme == "default_admin"
            && let Some(Value::Array(details)) = tab.get("details")
            && details.contains_key("top")
        {
            // Already adjusted in display_details().
        }
        tab.insert("#theme_wrappers", list(&["container"]));
        let mut classes = vec!["views-display-tab"];
        if rupal_form::php::truthy(&d.display(), "deleted") {
            classes.push("views-display-deleted");
        }
        if !d.is_enabled() {
            classes.push("views-display-disabled");
        }
        tab.insert(
            "#attributes",
            Value::Array(arr(&[("class", list(&classes))])),
        );
        tab.insert("#id", Value::str(&format!("views-tab-{}", self.display_id)));
        settings.insert(
            "settings_content",
            Value::Array(arr(&[
                ("#type", Value::str("container")),
                ("tab_content", Value::Array(tab)),
            ])),
        );
        displays.insert("settings", Value::Array(settings));
        form.insert("displays", Value::Array(displays));
        let locked = view.is_locked(self.site.uid);
        let mut actions = arr(&[("#type", Value::str("actions"))]);
        let mut submit = arr(&[
            ("#type", Value::str("submit")),
            ("#value", t("Save", &[])),
            ("#submit", list(&["::submitForm", "::save"])),
            ("#button_type", Value::str("primary")),
        ]);
        let mut cancel = arr(&[
            ("#type", Value::str("submit")),
            ("#value", t("Cancel", &[])),
            ("#submit", list(&["::cancel"])),
            ("#limit_validation_errors", Value::Array(PhpArray::new())),
        ]);
        if locked {
            submit.insert("#access", Value::Bool(false));
            cancel.insert("#access", Value::Bool(false));
        }
        actions.insert("submit", Value::Array(submit));
        actions.insert("cancel", Value::Array(cancel));
        actions.insert("#weight", Value::Int(100));
        form.insert("actions", Value::Array(actions));
        add_view_cache_dependency(&mut form, &view.id());
        Ok(form)
    }

    async fn validate_form(
        &self,
        _form: &mut PhpArray,
        state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        let view = self.view();
        if view.is_locked(self.site.uid) {
            state.set_error_by_name("", t("Changes cannot be made to a locked view.", &[]))?;
        }
        // ViewExecutable::validate(): the displays not marked for deletion.
        for (id, _) in view.displays().iter() {
            for error in validate_display(&view.storage, &rupal_form::php::key_str(id)) {
                state.set_error_by_name("", Value::str(&error))?;
            }
        }
        Ok(())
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
        method: &str,
        form: &mut PhpArray,
        state: &mut FormState,
        ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        match method {
            "validateForm" => self.validate_form(form, state, ctx).await,
            "submitForm" => self.submit_form(form, state, ctx).await,
            "save" => self.save(state, ctx).await,
            "cancel" => {
                // Remove this view from cache so edits will be lost.
                let id = self.view().id();
                self.store.delete(&id).await.map_err(form_err)?;
                state.set_redirect("entity.view.collection", PhpArray::new());
                Ok(())
            }
            "submitDelayDestination" => Ok(()),
            "submitDisplayAdd" => {
                // The display type is the last of the button's #parents.
                let plugin = state
                    .triggering_element
                    .as_ref()
                    .and_then(|b| b.get("#parents"))
                    .and_then(Value::as_array)
                    .and_then(|p| p.iter().last().map(|(_, v)| rupal_form::php::to_str(v)))
                    .unwrap_or_default();
                if !crate::display_ops::NEW_DISPLAY_PLUGINS.contains(&plugin.as_str()) {
                    return Err(rupal_form::FormError::NotImplemented(format!(
                        "views_ui: newDisplay() of the {plugin} display plugin"
                    )));
                }
                let new_id = self
                    .update(|v| crate::display_ops::new_display(&mut v.storage, &plugin))
                    .unwrap_or_default();
                self.display_operation(ctx, state, &new_id, true).await
            }
            "submitDuplicateDisplayAsType" => {
                // The display type is the last of the button's #parents.
                let plugin = state
                    .triggering_element
                    .as_ref()
                    .and_then(|b| b.get("#parents"))
                    .and_then(Value::as_array)
                    .and_then(|p| p.iter().last().map(|(_, v)| rupal_form::php::to_str(v)))
                    .unwrap_or_default();
                if !crate::display_ops::NEW_DISPLAY_PLUGINS.contains(&plugin.as_str()) {
                    return Err(rupal_form::FormError::NotImplemented(format!(
                        "views_ui: duplicateDisplayAsType() as the {plugin} display plugin"
                    )));
                }
                let source = self.display_id.clone();
                let new_id = self
                    .update(|v| {
                        crate::display_ops::duplicate_display_as(&mut v.storage, &source, &plugin)
                    })
                    .unwrap_or_default();
                self.display_operation(ctx, state, &new_id, true).await
            }
            "submitDisplayDuplicate" => {
                let source = self.display_id.clone();
                let new_id = self.update(|v| {
                    let displays = v.displays();
                    let Some(Value::Array(original)) = displays.get(source.as_str()).cloned()
                    else {
                        return String::new();
                    };
                    let new_id = add_display(&mut v.storage, &str_of(&original, "display_plugin"));
                    let mut copy = original;
                    copy.insert("id", Value::str(&new_id));
                    let mut displays = displays;
                    displays.insert(new_id.as_str(), Value::Array(copy));
                    v.storage.insert("display", Value::Array(displays));
                    new_id
                });
                self.display_operation(ctx, state, &new_id, true).await
            }
            "submitDisplayDelete" | "submitDisplayUndoDelete" => {
                let id = self.display_id.clone();
                let deleted = method == "submitDisplayDelete";
                self.update(|v| {
                    if let Some(Value::Array(displays)) = v.storage.get_mut("display")
                        && let Some(Value::Array(d)) = displays.get_mut(id.as_str())
                    {
                        d.insert("deleted", Value::Bool(deleted));
                    }
                });
                // Delete: back to the view's edit page (the first display).
                self.display_operation(ctx, state, &id, !deleted).await
            }
            "submitDisplayEnable" | "submitDisplayDisable" => {
                let id = self.display_id.clone();
                let enabled = method == "submitDisplayEnable";
                self.update(|v| {
                    crate::display_form::set_option(
                        &mut v.storage,
                        &id,
                        "enabled",
                        Value::Bool(enabled),
                    );
                });
                self.display_operation(ctx, state, &id, true).await
            }
            other => Err(rupal_form::FormError::NotImplemented(format!(
                "::{other} (views_ui display operation not ported)"
            ))),
        }
    }
}

/// `DisplayPluginBase::validate()` (+ `PathPluginBase::validate()`) of a
/// display, for the checks Rupal ports: the fields of a style that uses
/// fields and the path of a page or feed (`validatePath()`; PHP's `+=` keeps
/// only the path errors past the parent's count). Not ported: the "more"
/// link, style, query, relationship, handler and extender checks.
pub(crate) fn validate_display(storage: &PhpArray, display_id: &str) -> Vec<String> {
    let Some(d) = Display::new(storage, display_id) else {
        return Vec::new();
    };
    if rupal_form::php::truthy(&d.display(), "deleted") {
        return Vec::new();
    }
    let title = Value::str(&d.title());
    let mut errors = Vec::new();
    if d.uses_fields()
        && !d.handlers("field").iter().any(|(_, f)| {
            !f.as_array()
                .is_some_and(|f| rupal_form::php::truthy(f, "exclude"))
        })
    {
        errors.push(rupal_form::php::to_str(&t(
            "Display \"@display\" uses fields but there are none defined for it or all are excluded.",
            &[("@display", title.clone())],
        )));
    }
    if d.has_path() {
        let path = d.path();
        if path.is_empty() {
            errors.push(rupal_form::php::to_str(&t(
                "Display \"@display\" uses a path but the path is undefined.",
                &[("@display", title)],
            )));
        }
        let mut path_errors = Vec::new();
        if path.starts_with('%') {
            path_errors.push("\"%\" may not be used for the first segment of a path.");
        }
        let (path_part, query) = path.split_once('?').unwrap_or((path.as_str(), ""));
        let path_part = path_part.split('#').next().unwrap_or_default();
        if path_part.is_empty() {
            path_errors.push("Path is empty.");
        }
        if !query.is_empty() {
            path_errors.push("No query allowed.");
        }
        if path.split('/').any(|s| {
            s.strip_prefix('%')
                .is_some_and(|n| !n.is_empty() && n.trim().parse::<f64>().is_ok())
        }) {
            path_errors.push("Numeric placeholders may not be used. Use plain placeholders (%).");
        }
        for e in path_errors.into_iter().skip(errors.len()) {
            errors.push(rupal_form::php::to_str(&t(e, &[])));
        }
    }
    errors
}

/// `View::addDisplay($plugin_id)`: a new display with the next free ID
/// (`generateDisplayId()`), the plugin title (with the counter after the
/// first) and an empty `display_options`; returns its ID.
pub(crate) fn add_display(storage: &mut PhpArray, plugin: &str) -> String {
    let displays = match storage.get("display") {
        Some(Value::Array(d)) => d.clone(),
        _ => PhpArray::new(),
    };
    let mut count = 1;
    let mut id = format!("{plugin}_1");
    while displays
        .get(id.as_str())
        .is_some_and(rupal_typed_data::php::to_bool)
    {
        count += 1;
        id = format!("{plugin}_{count}");
    }
    let mut title = DISPLAY_PLUGINS
        .iter()
        .find(|(p, _)| *p == plugin)
        .map_or_else(
            || "Broken".to_owned(),
            |(_, l)| rupal_form::php::to_str(&t(l, &[])),
        );
    if count > 1 {
        title = format!("{title} {count}");
    }
    let position = i64::try_from(displays.len()).unwrap_or(0);
    let mut displays = displays;
    displays.insert(
        id.as_str(),
        Value::Array(arr(&[
            ("display_plugin", Value::str(plugin)),
            ("id", Value::str(&id)),
            ("display_title", Value::str(&title)),
            ("position", Value::Int(position)),
            // DisplayPluginBase::initDisplay() of the new display handler.
            (
                "display_options",
                Value::Array(arr(&[("display_extenders", Value::Array(PhpArray::new()))])),
            ),
        ])),
    );
    storage.insert("display", Value::Array(displays));
    id
}

impl ViewEditForm {
    /// `ViewEditForm::save()`.
    async fn save(&self, state: &mut FormState, ctx: &FormContext) -> rupal_form::Result<()> {
        let view = self.view();
        let mut values = view.config_values();
        // ViewEditForm::submitForm(): remove the displays scheduled for
        // removal, rename the displays with a `new_id` (and the displays
        // attached to them); a rename redirects to the renamed display.
        if let Some(new_id) = crate::display_ops::apply_display_changes(&mut values) {
            state.set_redirect(
                "entity.view.edit_display_form",
                arr(&[
                    ("view", Value::str(&view.id())),
                    ("display_id", Value::str(&new_id)),
                ]),
            );
        }
        crate::save::init_display_extenders(&mut values);
        // ConfigEntityBase::preSave(): calculateDependencies() (the
        // handlers' table providers only).
        crate::save::add_handler_dependencies(&mut values);
        // View::preSave(): addCacheMetadata().
        crate::cache_metadata::add_cache_metadata(&mut values, self.site.multilingual);
        let schema = self
            .schema
            .clone()
            .ok_or_else(|| form_err("no config schema"))?;
        let langcode = str_of(&values, "langcode");
        crate::save::save_view(&self.services.conn, &schema, values, &langcode, false)
            .await
            .map_err(form_err)?;
        ctx.messenger.add_message(
            t(
                "The view %name has been saved.",
                &[("%name", Value::str(&str_of(&view.storage, "label")))],
            ),
            "status",
        );
        self.store.delete(&view.id()).await.map_err(form_err)?;
        Ok(())
    }
}

/// `ViewsUIController::edit()` (`entity.view.edit_form`,
/// `entity.view.edit_display_form`).
#[plugin(Controller, id = "Drupal\\views_ui\\Controller\\ViewsUIController.edit", definition = ControllerDefinition {
    callable: Cow::Borrowed("Drupal\\views_ui\\Controller\\ViewsUIController::edit"),
})]
#[derive(Debug)]
pub struct ViewEditController;

impl CreatePlugin<Controller> for ViewEditController {
    fn create(_args: CreateArgs<'_, Controller>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

impl HtmlController for ViewEditController {
    fn main_content(&self, _ctx: &PageContext) -> Result<MainContent, PageError> {
        Err(needs_request())
    }

    fn handle<'a>(
        &'a self,
        ctx: &'a PageContext,
        request: &'a Arc<ControllerRequest>,
    ) -> ControllerFuture<'a> {
        Box::pin(async move {
            let id = view_param(ctx)?;
            let config = load_view(&request.services.conn, &id)
                .await?
                .ok_or(PageError::NotFound)?;
            let mut site = EditSite::from_page(ctx);
            site.load_roles(&request.services.conn).await?;
            let store = ViewsTempStore::for_request(&request.services, ctx.account.uid);
            let view = store.load(config).await.map_err(setup)?;
            let requested = ctx
                .request
                .raw_parameter("display_id")
                .filter(|s| !s.is_empty());
            let display_id = resolve_display(&view, requested, site.show_default_display)?;
            let base_table = str_of(&view.storage, "base_table");
            let mut title = str_of(&view.storage, "label");
            if let Some(base) = Labels::get().base_title(&base_table) {
                title = format!("{title} ({base})");
            }
            let live_preview = site.always_live_preview;
            let edit = ViewEditForm {
                view: Mutex::new(view.clone()),
                display_id: display_id.clone(),
                site,
                store,
                services: request.services.clone(),
                schema: crate::save::site_schema(ctx).ok(),
                ids: UniqueIds::default(),
            };
            let preview = crate::preview::ViewPreviewForm {
                view_id: id.clone(),
                display_id: display_id.clone(),
                live_preview,
            };
            let fctx = crate::form_context(ctx, request).await?;
            let messenger = Arc::clone(&fctx.messenger);
            let mut builder = FormBuilder::new(fctx);
            let edit_form = match builder
                .get_form(&edit, Vec::new())
                .await
                .map_err(|e| setup(format!("form: {e}")))?
            {
                BuildResult::Form(f) => f,
                BuildResult::Response(r) => return Ok(response(r)),
            };
            let mut preview_form = match builder
                .get_form(&preview, Vec::new())
                .await
                .map_err(|e| setup(format!("form: {e}")))?
            {
                BuildResult::Form(f) => f,
                BuildResult::Response(r) => return Ok(response(r)),
            };
            crate::preview::fill_preview(
                &mut preview_form,
                ctx,
                request,
                &messenger,
                &view,
                &display_id,
            )
            .await?;
            let mut build = PhpArray::new();
            build.insert("edit", Value::Array(edit_form));
            build.insert("preview", Value::Array(preview_form));
            Ok(ControllerResponse::Page(Box::new(MainContent {
                element: Element::from_php(&build)?,
                title: Some(Value::str(&title)),
                parameters: Vec::new(),
            })))
        })
    }
}

/// The `name` of a user (`users_field_data`, default translation).
async fn user_name(conn: &rupal_database::Connection, uid: u64) -> Option<String> {
    let value = conn
        .fetch_field(
            "SELECT [name] FROM {users_field_data} WHERE [uid] = :uid AND [default_langcode] = 1",
            &rupal_database::args![":uid" => i64::try_from(uid).ok()?],
        )
        .await
        .ok()??;
    match value {
        rupal_database::Value::Str(s) => Some(s),
        rupal_database::Value::Bytes(b) => String::from_utf8(b).ok(),
        _ => None,
    }
}

pub(crate) fn response(r: rupal_form::FormResponse) -> ControllerResponse {
    match r.location {
        Some(location) => ControllerResponse::Redirect {
            status: r.status,
            location,
        },
        None => ControllerResponse::Response {
            status: r.status,
            body: r.content,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn item_class_goes_into_the_li_prefix() {
        let mut item = arr(&[("#prefix", Value::str("<li class=\"view\">"))]);
        add_item_class(&mut item);
        assert_eq!(
            str_of(&item, "#prefix"),
            "<li class=\"view dropbutton__item\">"
        );
    }
}
