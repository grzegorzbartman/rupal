//! Preprocess callbacks by name.
//!
//! The registry stores preprocess callbacks as names: `initial preprocess`
//! (`Drupal\Core\Theme\ThemePreprocess:preprocessContainer`) and the
//! `preprocess functions` list (`help_preprocess_block`,
//! `default_admin_preprocess_links`). [`PreprocessRegistry`] maps the names
//! to Rust functions. A name without a function is skipped and recorded
//! ([`PreprocessRegistry::is_stub`]), like a PHP callback that does nothing.

use std::collections::{BTreeSet, HashMap};
use std::sync::{Arc, Mutex};

use rupal_component::html::{HtmlIds, get_class};
use rupal_component::nested_array::merge_deep;
use rupal_php_compat::{ArrayKey, PhpArray, Value};

use crate::php::{arr, empty, isset, to_string};
use crate::values::{attribute_array, attribute_value, is_attribute};

/// What a preprocess callback can read besides the variables.
pub struct PreprocessContext<'a> {
    /// The theme hook (`$hook`).
    pub hook: &'a str,
    /// The active theme name.
    pub theme: &'a str,
    /// The active theme path.
    pub theme_path: &'a str,
    /// The regions of the active theme (`ActiveTheme::getRegions()`).
    pub regions: &'a [String],
    /// `Url::toString()` for `Url` objects.
    pub url: &'a (dyn Fn(&rupal_routing::Url) -> Option<String> + Send + Sync),
    /// `Url::getInternalPath()` for `Url` objects.
    pub internal_path: &'a (dyn Fn(&rupal_routing::Url) -> Option<String> + Send + Sync),
    /// The enabled modules (`ModuleHandler::moduleExists()`).
    pub modules: &'a [String],
    /// The current route name (`CurrentRouteMatch::getRouteName()`).
    pub route_name: Option<&'a str>,
    /// `Html::getUniqueId()` state of the request.
    pub ids: &'a Mutex<HtmlIds>,
    /// The error of a preprocess callback ([`PreprocessContext::fail`]).
    pub error: &'a Mutex<Option<String>>,
}

impl std::fmt::Debug for PreprocessContext<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PreprocessContext")
            .field("hook", &self.hook)
            .field("theme", &self.theme)
            .finish_non_exhaustive()
    }
}

impl PreprocessContext<'_> {
    /// A PHP error in the callback (`TypeError`, ...): the render fails with
    /// this message, like the PHP exception (the first error is kept).
    pub fn fail(&self, message: impl Into<String>) {
        let mut e = self.error.lock().unwrap_or_else(|e| e.into_inner());
        if e.is_none() {
            *e = Some(message.into());
        }
    }

    /// `Html::getUniqueId()`.
    pub fn unique_id(&self, id: &str) -> String {
        let mut ids = self.ids.lock().unwrap_or_else(|e| e.into_inner());
        ids.get_unique_id(id)
    }
}

/// A preprocess callback: `function (array &$variables, $hook, $info)`.
pub type PreprocessFn = Arc<dyn Fn(&mut PhpArray, &PreprocessContext<'_>) + Send + Sync>;

/// Preprocess callbacks by name.
#[derive(Clone, Default)]
pub struct PreprocessRegistry {
    map: HashMap<String, PreprocessFn>,
    stubs: BTreeSet<String>,
}

impl std::fmt::Debug for PreprocessRegistry {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mut names: Vec<&String> = self.map.keys().collect();
        names.sort();
        f.debug_struct("PreprocessRegistry")
            .field("names", &names)
            .field("stubs", &self.stubs)
            .finish()
    }
}

/// `ThemePreprocess:` callback name prefix.
const TP: &str = "Drupal\\Core\\Theme\\ThemePreprocess:";
/// `FormPreprocess:` callback name prefix.
const FP: &str = "Drupal\\Core\\Form\\FormPreprocess:";

impl PreprocessRegistry {
    /// An empty registry.
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers a callback under a name.
    pub fn register(
        &mut self,
        name: impl Into<String>,
        f: impl Fn(&mut PhpArray, &PreprocessContext<'_>) + Send + Sync + 'static,
    ) -> &mut Self {
        let name = name.into();
        self.stubs.remove(&name);
        self.map.insert(name, Arc::new(f));
        self
    }

    /// Registers a name that is known but not ported: it does nothing.
    pub fn stub(&mut self, name: impl Into<String>) -> &mut Self {
        let name = name.into();
        if !self.map.contains_key(&name) {
            self.stubs.insert(name);
        }
        self
    }

    /// The callback of a name.
    pub fn get(&self, name: &str) -> Option<&PreprocessFn> {
        self.map.get(name)
    }

    /// Whether the name is a registered stub.
    pub fn is_stub(&self, name: &str) -> bool {
        self.stubs.contains(name)
    }

    /// The stub names.
    pub fn stubs(&self) -> impl Iterator<Item = &String> {
        self.stubs.iter()
    }

    /// The ported core callbacks (see `docs/guides/theme.md`).
    pub fn with_core() -> Self {
        let mut r = Self::new();
        r.register(format!("{TP}preprocessContainer"), preprocess_container);
        r.register(format!("{TP}preprocessItemList"), preprocess_item_list);
        r.register(format!("{TP}preprocessLinks"), preprocess_links);
        r.register(format!("{TP}preprocessTable"), preprocess_table);
        r.register(format!("{TP}preprocessRegion"), preprocess_region);
        r.register(format!("{TP}preprocessPage"), preprocess_page);
        r.register(
            "Drupal\\Core\\Field\\FieldPreprocess:preprocessField",
            preprocess_field,
        );
        r.register(
            "Drupal\\Core\\Breadcrumb\\BreadcrumbPreprocess:preprocessBreadcrumb",
            preprocess_breadcrumb,
        );
        r.register(format!("{FP}preprocessDetails"), preprocess_details);
        r.register(format!("{FP}preprocessFieldset"), preprocess_fieldset);
        r.register(format!("{FP}preprocessRadios"), preprocess_options_group);
        r.register(
            format!("{FP}preprocessCheckboxes"),
            preprocess_options_group,
        );
        r.register(
            format!("{FP}preprocessFormElement"),
            preprocess_form_element,
        );
        r.register(
            format!("{FP}preprocessFormElementLabel"),
            preprocess_form_element_label,
        );
        r.register(
            "Drupal\\block\\Hook\\BlockHooks:preprocessBlock",
            preprocess_block,
        );
        r.register(
            "Drupal\\user\\Hook\\UserThemeHooks:preprocessUsername",
            preprocess_username_anonymous,
        );
        r.register("contextual_preprocess", contextual_preprocess);
        r.register("help_preprocess_block", |v, _| {
            if str_of(v, "plugin_id") == "help_block" {
                set_path(v, &["attributes", "role"], Value::str("complementary"));
            }
        });
        r.register("menu_ui_preprocess_block", |v, _| {
            if str_at(v, &["configuration", "provider"]) == "menu_ui" {
                set_path(v, &["attributes", "role"], Value::str("navigation"));
            }
        });
        r.register("system_preprocess_block", system_preprocess_block);
        r.register("user_preprocess_block", |v, _| {
            if str_at(v, &["configuration", "provider"]) == "user"
                && str_at(v, &["elements", "#plugin_id"]) == "user_login_block"
            {
                set_path(v, &["attributes", "role"], Value::str("form"));
            }
        });
        r.register(
            "default_admin_preprocess_block",
            default_admin_preprocess_block,
        );
        r.register(
            "default_admin_preprocess_links",
            default_admin_preprocess_links,
        );
        r.register("default_admin_preprocess_links__dropbutton", |v, _| {
            let n = arr(v, "links").map_or(0, PhpArray::len);
            if n > 0 {
                let class = if n > 1 {
                    "dropbutton--multiple"
                } else {
                    "dropbutton--single"
                };
                push_path(v, &["attributes", "class"], Value::str(class));
            }
            if let Some(Value::Array(links)) = v.get_mut("links") {
                for (_, item) in links.iter_mut() {
                    if let Value::Array(item) = item {
                        let mut a = item
                            .get("attributes")
                            .and_then(attribute_array)
                            .unwrap_or_default();
                        add_class(&mut a, "dropbutton__item");
                        item.insert("attributes", attribute_value(a));
                    }
                }
            }
        });
        // PreprocessHooks::preprocessLinksMediaLibraryMenu(): the type tabs
        // of the media library.
        r.register(
            "default_admin_preprocess_links__media_library_menu",
            |v, _| {
                push_path(
                    v,
                    &["attributes", "class"],
                    Value::str("media-library-menu"),
                );
                if let Some(Value::Array(links)) = v.get_mut("links") {
                    for (_, item) in links.iter_mut() {
                        if let Value::Array(item) = item {
                            let mut a = item
                                .get("attributes")
                                .and_then(attribute_array)
                                .unwrap_or_default();
                            add_class(&mut a, "media-library-menu__item");
                            item.insert("attributes", attribute_value(a));
                            if let Some(Value::Array(link)) = item.get_mut("link") {
                                push_path(
                                    link,
                                    &["#options", "attributes", "class"],
                                    Value::str("media-library-menu__link"),
                                );
                            }
                        }
                    }
                }
            },
        );
        r.register("default_admin_preprocess_page", |v, ctx| {
            // No entity edit link (entities) and no form actions (Form API).
            v.insert("active_admin_theme", Value::str(ctx.theme));
            let navigation = ctx.modules.iter().any(|m| m == "navigation");
            v.insert("active_navigation", Value::Bool(navigation));
            v.insert("route_name", ctx.route_name.map_or(Value::Null, Value::str));
        });
        r.register(
            "default_admin_preprocess_table",
            default_admin_preprocess_table,
        );
        // `#[Hook('preprocess_field_ui_table')]` on the same method.
        r.register(
            "default_admin_preprocess_field_ui_table",
            default_admin_preprocess_table,
        );
        r.register(
            "default_admin_preprocess_details",
            default_admin_preprocess_details,
        );
        r.register(
            "default_admin_preprocess_fieldset",
            default_admin_preprocess_fieldset,
        );
        r.register(
            "default_admin_preprocess_form_element",
            default_admin_preprocess_form_element,
        );
        r.register(
            "default_admin_preprocess_item_list__media_library_add_form_media_list",
            default_admin_preprocess_item_list_media_library_add_form_media_list,
        );
        r.register("default_admin_preprocess_status_messages", |v, ctx| {
            let mut ids = PhpArray::new();
            if let Some(list) = arr(v, "message_list") {
                for (k, _) in list.iter() {
                    let t = String::from_utf8_lossy(&k.to_php_string()).into_owned();
                    ids.insert(
                        k.clone(),
                        Value::str(&ctx.unique_id(&format!("message-{t}-title"))),
                    );
                }
            }
            v.insert("title_ids", Value::Array(ids));
        });
        for name in [
            "node_preprocess_html",
            "node_preprocess_field__node",
            "default_admin_preprocess_html",
            "Drupal\\Core\\Theme\\ThemePreprocess:preprocessHtml",
        ] {
            r.stub(name);
        }
        r
    }
}

// ---------------------------------------------------------------------------
// PHP array helpers
// ---------------------------------------------------------------------------

fn str_of(v: &PhpArray, key: &str) -> String {
    v.get(key).map(to_string).unwrap_or_default()
}

fn get_path<'a>(v: &'a PhpArray, path: &[&str]) -> Option<&'a Value> {
    let (first, rest) = path.split_first()?;
    let mut cur = v.get(*first)?;
    for k in rest {
        cur = match cur {
            Value::Array(a) => a.get(ArrayKey::php(k.as_bytes()))?,
            _ => return None,
        };
    }
    Some(cur)
}

fn str_at(v: &PhpArray, path: &[&str]) -> String {
    get_path(v, path).map(to_string).unwrap_or_default()
}

/// `$v[a][b]... = $value`, making arrays on the way (an `Attribute` object
/// on the way is changed in place).
pub(crate) fn set_path(v: &mut PhpArray, path: &[&str], value: Value) {
    let Some((first, rest)) = path.split_first() else {
        return;
    };
    let key = ArrayKey::php(first.as_bytes());
    if rest.is_empty() {
        v.insert(key, value);
        return;
    }
    let slot = v.entry(key);
    if is_attribute(slot) {
        let mut a = attribute_array(slot).unwrap_or_default();
        set_path(&mut a, rest, value);
        *slot = attribute_value(a);
        return;
    }
    if !matches!(slot, Value::Array(_)) {
        *slot = Value::Array(PhpArray::new());
    }
    if let Value::Array(a) = slot {
        set_path(a, rest, value);
    }
}

/// `$v[a][b][] = $value`.
fn push_path(v: &mut PhpArray, path: &[&str], value: Value) {
    let mut list = match get_path(v, path) {
        Some(Value::Array(a)) => a.clone(),
        _ => PhpArray::new(),
    };
    list.push(value);
    set_path(v, path, Value::Array(list));
}

fn element(v: &PhpArray, name: &str) -> PhpArray {
    arr(v, name).cloned().unwrap_or_default()
}

fn get_or_null(a: &PhpArray, key: &str) -> Value {
    a.get(key).cloned().unwrap_or(Value::Null)
}

/// `Element::children($element)` keys (no `#`), in order.
fn children_keys(a: &PhpArray) -> Vec<ArrayKey> {
    a.iter()
        .filter(|(k, _)| !matches!(k, ArrayKey::Str(s) if s.first() == Some(&b'#')))
        .map(|(k, _)| k.clone())
        .collect()
}

// ---------------------------------------------------------------------------
// Ported callbacks
// ---------------------------------------------------------------------------

/// `ThemePreprocess::preprocessContainer()`.
pub fn preprocess_container(v: &mut PhpArray, _ctx: &PreprocessContext<'_>) {
    v.insert("has_parent", Value::Bool(false));
    let mut el = element(v, "element");
    if !el.contains_key("#attributes") {
        el.insert("#attributes", Value::Array(PhpArray::new()));
    }
    if isset(&el, "#array_parents") {
        let has_id = arr(&el, "#attributes").is_some_and(|a| isset(a, "id"));
        if !has_id {
            let id = get_or_null(&el, "#id");
            set_path(&mut el, &["#attributes", "id"], id);
        }
        v.insert("has_parent", Value::Bool(true));
    }
    v.insert("children", get_or_null(&el, "#children"));
    v.insert("attributes", get_or_null(&el, "#attributes"));
}

/// `ThemePreprocess::preprocessItemList()`.
pub fn preprocess_item_list(v: &mut PhpArray, _ctx: &PreprocessContext<'_>) {
    let wrapper = v
        .get("wrapper_attributes")
        .and_then(attribute_array)
        .unwrap_or_default();
    v.insert("wrapper_attributes", attribute_value(wrapper));
    push_path(
        v,
        &["#attached", "library"],
        Value::str(rupal_template::library_map::core::DRUPAL_ITEM_LIST),
    );
    let original = get_or_null(v, "theme_hook_original");
    let list_type = get_or_null(v, "list_type");
    let mut items = element(v, "items");
    for (_, item) in items.iter_mut() {
        let mut attributes = PhpArray::new();
        if let Value::Array(a) = item {
            if let Some(w) = a.get("#wrapper_attributes").and_then(attribute_array) {
                attributes = w;
            }
            for key in children_keys(a) {
                let Some(Value::Array(child)) = a.get_mut(key.clone()) else {
                    continue;
                };
                if isset(child, "#type") || isset(child, "#theme") || isset(child, "#markup") {
                    continue;
                }
                if !isset(child, "#items") {
                    let keys = children_keys(child);
                    let mut nested = PhpArray::new();
                    for k in keys {
                        if let Some(x) = child.remove(k.clone()) {
                            nested.insert(k, x);
                        }
                    }
                    child.insert("#items", Value::Array(nested));
                }
                child.insert("#theme", original.clone());
                child.insert("#list_type", list_type.clone());
            }
        }
        let mut wrapped = PhpArray::new();
        wrapped.insert("value", item.clone());
        wrapped.insert("attributes", attribute_value(attributes));
        *item = Value::Array(wrapped);
    }
    v.insert("items", Value::Array(items));
}

/// `ThemePreprocess::preprocessLinks()`.
pub fn preprocess_links(v: &mut PhpArray, ctx: &PreprocessContext<'_>) {
    let links = element(v, "links");
    if links.is_empty() {
        return;
    }
    if !empty(v.get("heading")) {
        let mut heading = match v.get("heading") {
            Some(Value::Array(h)) => h.clone(),
            Some(other) => {
                let mut h = PhpArray::new();
                h.insert("text", other.clone());
                h
            }
            None => PhpArray::new(),
        };
        if !heading.contains_key("level") {
            heading.insert("level", Value::str("h2"));
        }
        if !heading.contains_key("attributes") {
            heading.insert("attributes", Value::Array(PhpArray::new()));
        }
        let attrs = heading
            .get("attributes")
            .and_then(attribute_array)
            .unwrap_or_default();
        heading.insert("attributes", attribute_value(attrs));
        v.insert("heading", Value::Array(heading));
    }
    let mut out = PhpArray::new();
    for (key, link) in links.iter() {
        let mut link = match link {
            Value::Array(a) => a.clone(),
            _ => PhpArray::new(),
        };
        if !link.contains_key("ajax") {
            link.insert("ajax", Value::Null);
        }
        if !link.contains_key("url") {
            link.insert("url", Value::Null);
        }
        let mut item = PhpArray::new();
        let mut li_attributes = PhpArray::new();
        let mut options = link.clone();
        options.remove("title");
        options.remove("url");
        let mut link_element = PhpArray::new();
        link_element.insert("#type", Value::str("link"));
        link_element.insert("#title", get_or_null(&link, "title"));
        link_element.insert("#options", Value::Array(options));
        link_element.insert("#url", get_or_null(&link, "url"));
        link_element.insert("#ajax", get_or_null(&link, "ajax"));
        if isset(&link, "url") {
            if !empty(v.get("set_active_class")) {
                set_path(
                    &mut link_element,
                    &["#options", "set_active_class"],
                    Value::Bool(true),
                );
                // The link's language (a langcode in Rupal, a Language
                // object in PHP).
                if !empty(link.get("language")) {
                    let lang = match link.get("language") {
                        Some(Value::Array(l)) => l.get("id").cloned().unwrap_or(Value::Null),
                        Some(v) => v.clone(),
                        None => Value::Null,
                    };
                    li_attributes.insert("data-drupal-language", lang);
                }
                if let Some(Value::Array(q)) = link.get("query")
                    && !q.is_empty()
                {
                    li_attributes
                        .insert("data-drupal-link-query", Value::str(&json_encode_sorted(q)));
                }
                if let Some(url) = link.get("url").and_then(crate::values::url_from_value)
                    && matches!(url.target, rupal_routing::UrlTarget::Route { .. })
                {
                    let path = (ctx.internal_path)(&url).unwrap_or_default();
                    let path = if path.is_empty() {
                        "<front>".to_owned()
                    } else {
                        path
                    };
                    li_attributes.insert("data-drupal-link-system-path", Value::str(&path));
                }
            }
            item.insert("link", Value::Array(link_element));
        }
        item.insert("text", get_or_null(&link, "title"));
        if isset(&link, "attributes") {
            let a = link
                .get("attributes")
                .and_then(attribute_array)
                .unwrap_or_default();
            item.insert("text_attributes", attribute_value(a));
        }
        item.insert("attributes", attribute_value(li_attributes));
        out.insert(key.clone(), Value::Array(item));
    }
    v.insert("links", Value::Array(out));
}

/// default_admin's `PreprocessHooks::preprocessTable()`: tables with
/// draggable rows get `draggable-table`, their first cells `tabledrag-cell`
/// (`tabledrag-cell--only-drag` when empty). Sortable headers: not ported.
fn default_admin_preprocess_table(v: &mut PhpArray, _ctx: &PreprocessContext<'_>) {
    let Some(Value::Array(mut rows)) = v.get("rows").cloned() else {
        return;
    };
    let mut found = false;
    for (_, row) in rows.iter_mut() {
        let Value::Array(row) = row else { continue };
        let mut row_attrs = row
            .get("attributes")
            .and_then(attribute_array)
            .unwrap_or_default();
        let draggable = match row_attrs.get("class") {
            Some(Value::Array(c)) => c.iter().any(|(_, x)| to_string(x) == "draggable"),
            Some(other) => to_string(other).split(' ').any(|x| x == "draggable"),
            None => false,
        };
        if !draggable {
            continue;
        }
        if !found {
            found = true;
            let mut a = v
                .get("attributes")
                .and_then(attribute_array)
                .unwrap_or_default();
            add_class(&mut a, "draggable-table");
            v.insert("attributes", attribute_value(a));
        }
        row_attrs = row_attrs.clone();
        row.insert("attributes", attribute_value(row_attrs));
        let Some(Value::Array(cells)) = row.get_mut("cells") else {
            continue;
        };
        let Some(first) = cells.iter().next().map(|(k, _)| k.clone()) else {
            continue;
        };
        if let Some(Value::Array(cell)) = cells.get_mut(first) {
            let mut a = cell
                .get("attributes")
                .and_then(attribute_array)
                .unwrap_or_default();
            add_class(&mut a, "tabledrag-cell");
            if empty(cell.get("content")) {
                add_class(&mut a, "tabledrag-cell--only-drag");
            }
            cell.insert("attributes", attribute_value(a));
        }
    }
    v.insert("rows", Value::Array(rows));
}

/// `ThemePreprocess::preprocessTable()` (no colgroups, no table sort).
pub fn preprocess_table(v: &mut PhpArray, _ctx: &PreprocessContext<'_>) {
    let mut header_columns: i64 = 0;
    let mut responsive: HashMap<usize, &'static str> = HashMap::new();
    if !empty(v.get("header")) {
        let header = element(v, "header");
        let mut out = PhpArray::new();
        for (index, (col_key, cell)) in header.iter().enumerate() {
            if let Value::Array(c) = cell
                && let Some(Value::Array(classes)) = c.get("class")
            {
                let has = |n: &str| classes.iter().any(|(_, x)| to_string(x) == n);
                if has("priority-medium") {
                    responsive.insert(index, "priority-medium");
                } else if has("priority-low") {
                    responsive.insert(index, "priority-low");
                }
            }
            let (content, attributes, is_header) = match cell {
                Value::Array(c) => {
                    let mut c = c.clone();
                    header_columns += c.get("colspan").and_then(Value::as_int).unwrap_or(1);
                    let content = c.remove("data").unwrap_or(Value::str(""));
                    let is_header = c.remove("header").is_none_or(|h| !empty(Some(&h)));
                    (content, c, is_header)
                }
                other => {
                    header_columns += 1;
                    (other.clone(), PhpArray::new(), true)
                }
            };
            let mut e = PhpArray::new();
            e.insert("tag", Value::str(if is_header { "th" } else { "td" }));
            e.insert("attributes", attribute_value(attributes));
            e.insert("content", content);
            out.insert(col_key.clone(), Value::Array(e));
        }
        v.insert("header", Value::Array(out));
    }
    v.insert("header_columns", Value::Int(header_columns));
    for section in ["rows", "footer"] {
        if empty(v.get(section)) {
            continue;
        }
        let rows = element(v, section);
        let mut out = PhpArray::new();
        for (row_key, row) in rows.iter() {
            let mut cells = row.clone();
            let mut row_attributes = PhpArray::new();
            if let Value::Array(r) = row
                && isset(r, "data")
            {
                cells = get_or_null(r, "data");
                let no_striping = r.get("no_striping").cloned().unwrap_or(Value::Bool(false));
                v.insert("no_striping", no_striping);
                row_attributes = r.clone();
                row_attributes.remove("data");
                row_attributes.remove("no_striping");
            }
            let mut r = PhpArray::new();
            r.insert("attributes", attribute_value(row_attributes));
            let mut out_cells = PhpArray::new();
            if let Value::Array(cells) = &cells {
                for (index, (col_key, cell)) in cells.iter().enumerate() {
                    let (content, mut attributes, is_header) = match cell {
                        Value::Array(c) => {
                            let mut c = c.clone();
                            let content = c.remove("data").unwrap_or(Value::str(""));
                            let is_header = c.remove("header").is_some_and(|h| !empty(Some(&h)));
                            (content, c, is_header)
                        }
                        other => (other.clone(), PhpArray::new(), false),
                    };
                    if let Some(class) = responsive.get(&index) {
                        let mut classes = match attributes.get("class") {
                            Some(Value::Array(c)) => c.clone(),
                            _ => PhpArray::new(),
                        };
                        classes.push(Value::str(class));
                        attributes.insert("class", Value::Array(classes));
                    }
                    let mut e = PhpArray::new();
                    e.insert("tag", Value::str(if is_header { "th" } else { "td" }));
                    e.insert("attributes", attribute_value(attributes));
                    e.insert("content", content);
                    out_cells.insert(col_key.clone(), Value::Array(e));
                }
            }
            r.insert("cells", Value::Array(out_cells));
            out.insert(row_key.clone(), Value::Array(r));
        }
        v.insert(section, Value::Array(out));
    }
    if empty(v.get("no_striping")) {
        set_path(v, &["attributes", "data-striping"], Value::Int(1));
    }
}

/// `ThemePreprocess::preprocessRegion()`.
pub fn preprocess_region(v: &mut PhpArray, _ctx: &PreprocessContext<'_>) {
    let el = element(v, "elements");
    v.insert("content", get_or_null(&el, "#children"));
    v.insert("region", get_or_null(&el, "#region"));
}

/// `ThemePreprocess::preprocessPage()` (no language object, `is_front`
/// FALSE, no route `node` parameter).
pub fn preprocess_page(v: &mut PhpArray, ctx: &PreprocessContext<'_>) {
    let mut page = element(v, "page");
    for region in ctx.regions {
        if !isset(&page, region) {
            page.insert(region.as_str(), Value::Array(PhpArray::new()));
        }
    }
    v.insert("page", Value::Array(page));
    v.insert("base_path", Value::str("/"));
    let front = rupal_routing::Url::from_route("<front>", PhpArray::new(), PhpArray::new());
    v.insert(
        "front_page",
        Value::str(&(ctx.url)(&front).unwrap_or_else(|| "/".into())),
    );
    v.insert("language", Value::str("en"));
    v.insert("is_front", Value::Bool(false));
}

/// The key of rupal-field's formatter item elements with the item's
/// `_attributes` (`rupal_field::formatter::ITEM_ATTRIBUTES`; rupal-theme
/// does not depend on rupal-field).
const ITEM_ATTRIBUTES: &str = "#rupal_item_attributes";

/// `FieldPreprocess::preprocessField()` (item `_attributes` from the
/// [`ITEM_ATTRIBUTES`] key of the item element).
pub fn preprocess_field(v: &mut PhpArray, _ctx: &PreprocessContext<'_>) {
    let el = element(v, "element");
    v.insert("entity_type", get_or_null(&el, "#entity_type"));
    v.insert("field_name", get_or_null(&el, "#field_name"));
    v.insert("field_type", get_or_null(&el, "#field_type"));
    let label_display = get_or_null(&el, "#label_display");
    v.insert(
        "label_hidden",
        Value::Bool(to_string(&label_display) == "hidden"),
    );
    v.insert("label_display", label_display);
    v.insert("label", get_or_null(&el, "#title"));
    v.insert("multiple", get_or_null(&el, "#is_multiple"));
    let mut items = PhpArray::new();
    let mut delta = 0i64;
    while let Some(child) = el.get(ArrayKey::Int(delta)).filter(|c| !empty(Some(c))) {
        let mut item = PhpArray::new();
        // `$item->_attributes` (rupal-field's `ITEM_ATTRIBUTES` key).
        let mut content = child.clone();
        let mut attributes = PhpArray::new();
        if let Value::Array(c) = &mut content
            && let Some(Value::Array(a)) = c.remove(ITEM_ATTRIBUTES)
        {
            attributes = a;
        }
        item.insert("content", content);
        item.insert("attributes", attribute_value(attributes));
        items.insert(ArrayKey::Int(delta), Value::Array(item));
        delta += 1;
    }
    v.insert("items", Value::Array(items));
}

/// `SystemThemeHooks::preprocessBlock()`: the `site_logo`, `site_name` and
/// `site_slogan` variables of `system_branding_block` from its content
/// (each empty unless its `#access` is TRUE and its value is not empty).
pub fn system_preprocess_block(v: &mut PhpArray, _ctx: &PreprocessContext<'_>) {
    let base = match str_of(v, "base_plugin_id") {
        b if !b.is_empty() => b,
        _ => str_of(v, "plugin_id")
            .split(':')
            .next()
            .unwrap_or_default()
            .to_owned(),
    };
    if base != "system_branding_block" {
        return;
    }
    let content = arr(v, "content").cloned().unwrap_or_default();
    let part = |key: &str, prop: &str| -> Option<Value> {
        let item = content.get(key)?.as_array()?;
        let allowed = !empty(item.get("#access"));
        let value = item.get(prop)?;
        (allowed && !empty(Some(value))).then(|| value.clone())
    };
    let logo = part("site_logo", "#uri").unwrap_or_else(|| Value::str(""));
    let name = part("site_name", "#markup").unwrap_or_else(|| Value::str(""));
    let slogan = part("site_slogan", "#markup").map_or_else(
        || Value::str(""),
        |s| {
            let mut m = PhpArray::new();
            m.insert("#markup", s);
            Value::Array(m)
        },
    );
    v.insert("site_logo", logo);
    v.insert("site_name", name);
    v.insert("site_slogan", slogan);
}

/// `BreadcrumbPreprocess::preprocessBreadcrumb()`: `breadcrumb` items with
/// the `text` and `url` of each link (`Link::getText()`,
/// `getUrl()->toString()`; Rupal's breadcrumb links carry both as strings).
pub fn preprocess_breadcrumb(v: &mut PhpArray, _ctx: &PreprocessContext<'_>) {
    let mut items = PhpArray::new();
    if let Some(Value::Array(links)) = v.get("links") {
        for (key, link) in links.iter() {
            let mut item = PhpArray::new();
            for field in ["text", "url"] {
                let value = link
                    .as_array()
                    .and_then(|l| l.get(field))
                    .cloned()
                    .unwrap_or_else(|| Value::str(""));
                item.insert(field, value);
            }
            items.insert(key.clone(), Value::Array(item));
        }
    }
    v.insert("breadcrumb", Value::Array(items));
}

/// `FormPreprocess::preprocessDetails()`.
pub fn preprocess_details(v: &mut PhpArray, _ctx: &PreprocessContext<'_>) {
    let el = element(v, "element");
    let attributes = get_or_null(&el, "#attributes");
    v.insert("attributes", attributes.clone());
    let mut summary = el
        .get("#summary_attributes")
        .and_then(attribute_array)
        .unwrap_or_default();
    if !empty(el.get("#title")) {
        summary.insert("role", Value::str("button"));
        let attrs = attribute_array(&attributes).unwrap_or_default();
        if !empty(attrs.get("id")) {
            summary.insert("aria-controls", get_or_null(&attrs, "id"));
        }
        let open = !empty(attrs.get("open"));
        summary.insert(
            "aria-expanded",
            Value::str(if open { "true" } else { "false" }),
        );
    }
    v.insert("summary_attributes", attribute_value(summary));
    let title = if empty(el.get("#title")) {
        Value::str("")
    } else {
        get_or_null(&el, "#title")
    };
    let title = match title {
        Value::String(s) if !s.is_empty() => {
            let mut m = PhpArray::new();
            m.insert("#markup", Value::String(s));
            Value::Array(m)
        }
        other => other,
    };
    v.insert("title", title);
    let description = if empty(el.get("#description")) {
        Value::str("")
    } else {
        get_or_null(&el, "#description")
    };
    v.insert("description", description);
    v.insert(
        "children",
        el.get("#children").cloned().unwrap_or(Value::str("")),
    );
    v.insert("value", el.get("#value").cloned().unwrap_or(Value::str("")));
    let required = if empty(el.get("#required")) {
        Value::Null
    } else {
        get_or_null(&el, "#required")
    };
    v.insert("required", required);
    v.insert("errors", Value::Null);
}

/// `FormPreprocess::preprocessRadios()` and `::preprocessCheckboxes()`:
/// only the element's ID and title attribute.
pub fn preprocess_options_group(v: &mut PhpArray, _ctx: &PreprocessContext<'_>) {
    let el = element(v, "element");
    let mut attrs = PhpArray::new();
    if isset(&el, "#id") {
        attrs.insert("id", get_or_null(&el, "#id"));
    }
    if let Some(t) = get_path(&el, &["#attributes", "title"]).filter(|t| !matches!(t, Value::Null))
    {
        attrs.insert("title", t.clone());
    }
    v.insert("attributes", Value::Array(attrs));
    v.insert("children", get_or_null(&el, "#children"));
}

/// `FormPreprocess::preprocessFieldset()`.
pub fn preprocess_fieldset(v: &mut PhpArray, _ctx: &PreprocessContext<'_>) {
    let el = element(v, "element");
    let mut attrs = el
        .get("#attributes")
        .and_then(attribute_array)
        .unwrap_or_default();
    // Element::setAttributes($element, ['id']): no overwrite.
    if !isset(&attrs, "id") && !empty(el.get("#id")) {
        attrs.insert("id", get_or_null(&el, "#id"));
    }
    // RenderElementBase::setAttributes($element).
    let push = |attrs: &mut PhpArray, class: &str| {
        let mut l = match attrs.get("class") {
            Some(Value::Array(a)) => a.clone(),
            _ => PhpArray::new(),
        };
        l.push(Value::str(class));
        attrs.insert("class", Value::Array(l));
    };
    if !empty(el.get("#required")) {
        push(&mut attrs, "required");
        attrs.insert("required", Value::str("required"));
    }
    if isset(&el, "#parents") && isset(&el, "#errors") && !empty(el.get("#validated")) {
        push(&mut attrs, "error");
        attrs.insert("aria-invalid", Value::str("true"));
    }
    v.insert("prefix", get_or_null(&el, "#field_prefix"));
    v.insert("suffix", get_or_null(&el, "#field_suffix"));
    let title_display = get_or_null(&el, "#title_display");
    v.insert("title_display", title_display.clone());
    v.insert("children", get_or_null(&el, "#children"));
    v.insert(
        "required",
        if empty(el.get("#required")) {
            Value::Null
        } else {
            get_or_null(&el, "#required")
        },
    );
    let mut legend = PhpArray::new();
    if let Some(t) = el.get("#title")
        && !matches!(t, Value::Null)
        && !matches!(t, Value::String(s) if s.is_empty())
    {
        let mut m = PhpArray::new();
        m.insert("#markup", t.clone());
        legend.insert("title", Value::Array(m));
    }
    legend.insert("attributes", attribute_value(PhpArray::new()));
    v.insert("legend", Value::Array(legend));
    let mut span = PhpArray::new();
    if to_string(&title_display) == "invisible" {
        let mut a = PhpArray::new();
        let mut c = PhpArray::new();
        c.push(Value::str("visually-hidden"));
        a.insert("class", Value::Array(c));
        span.insert("attributes", attribute_value(a));
    } else {
        span.insert("attributes", attribute_value(PhpArray::new()));
    }
    v.insert("legend_span", Value::Array(span));
    if !empty(el.get("#description")) {
        let description_id = format!("{}--description", str_of(&attrs, "id"));
        let mut da = PhpArray::new();
        da.insert("id", Value::str(&description_id));
        let display = get_or_null(&el, "#description_display");
        if to_string(&display) == "invisible" {
            let mut c = PhpArray::new();
            c.push(Value::str("visually-hidden"));
            da.insert("class", Value::Array(c));
        }
        da.insert("data-drupal-field-elements", Value::str("description"));
        v.insert("description_display", display);
        let mut d = PhpArray::new();
        d.insert("attributes", attribute_value(da));
        d.insert("content", get_or_null(&el, "#description"));
        v.insert("description", Value::Array(d));
        attrs.insert("aria-describedby", Value::str(&description_id));
    }
    v.insert("attributes", Value::Array(attrs));
    v.insert("errors", Value::Null);
}

/// default_admin `PreprocessHooks::preprocessFieldset()` (no description
/// toggle setting: `#description_toggle` only).
pub fn default_admin_preprocess_fieldset(v: &mut PhpArray, _ctx: &PreprocessContext<'_>) {
    let el = element(v, "element");
    let composite = matches!(str_of(&el, "#type").as_str(), "checkboxes" | "radios");
    if composite && !empty(el.get("#children_errors")) {
        push_path(
            v,
            &["legend_span", "attributes", "class"],
            Value::str("has-error"),
        );
    }
    if !empty(el.get("#disabled")) {
        push_path(
            v,
            &["legend_span", "attributes", "class"],
            Value::str("is-disabled"),
        );
        if get_path(v, &["description", "attributes"]).is_some() {
            push_path(
                v,
                &["description", "attributes", "class"],
                Value::str("is-disabled"),
            );
        }
    }
    let attributes = v.get("attributes").cloned().unwrap_or(Value::Null);
    if let Some(mut attrs) = attribute_array(&attributes)
        && let Some(Value::Array(classes)) = attrs.get("class").cloned()
        && classes
            .iter()
            .any(|(_, c)| to_string(c) == "container-inline")
    {
        let mut kept = PhpArray::new();
        // PHP keeps the keys (`unset()`); the rendered class list is the same.
        for (_, c) in classes.iter() {
            if to_string(c) != "container-inline" {
                kept.push(c.clone());
            }
        }
        attrs.insert("class", Value::Array(kept));
        let attrs = if is_attribute(&attributes) {
            attribute_value(attrs)
        } else {
            Value::Array(attrs)
        };
        v.insert("attributes", attrs);
        v.insert("inline_items", Value::Bool(true));
    }
    if !empty(el.get("#description_toggle")) {
        if !empty(v.get("description")) {
            let d = v
                .get("description_display")
                .cloned()
                .unwrap_or(Value::str("after"));
            v.insert("description_display_toggle", d);
            v.insert("description_display", Value::str("invisible"));
        }
        v.insert("description_toggle", Value::Bool(true));
    }
}

/// `FormPreprocess::preprocessFormElement()`.
pub fn preprocess_form_element(v: &mut PhpArray, _ctx: &PreprocessContext<'_>) {
    let mut el = element(v, "element");
    for (k, d) in [
        ("#title_display", Value::str("before")),
        ("#wrapper_attributes", Value::Array(PhpArray::new())),
        ("#label_attributes", Value::Array(PhpArray::new())),
        ("#label_for", Value::Null),
    ] {
        if !el.contains_key(k) {
            el.insert(k, d);
        }
    }
    let mut attributes = el
        .get("#wrapper_attributes")
        .and_then(attribute_array)
        .unwrap_or_default();
    if isset(&el, "#markup") && !empty(el.get("#id")) {
        attributes.insert("id", get_or_null(&el, "#id"));
    }
    v.insert("attributes", Value::Array(attributes));
    if !empty(el.get("#type")) {
        v.insert("type", get_or_null(&el, "#type"));
    }
    if !empty(el.get("#name")) {
        v.insert("name", get_or_null(&el, "#name"));
    }
    let disabled = get_path(&el, &["#attributes", "disabled"]).cloned();
    v.insert(
        "disabled",
        if empty(disabled.as_ref()) {
            Value::Null
        } else {
            disabled.unwrap_or(Value::Null)
        },
    );
    v.insert("errors", Value::Null);
    if !isset(&el, "#title") {
        el.insert("#title_display", Value::str("none"));
    }
    v.insert("title_display", get_or_null(&el, "#title_display"));
    v.insert("prefix", get_or_null(&el, "#field_prefix"));
    v.insert("suffix", get_or_null(&el, "#field_suffix"));
    v.insert("description", Value::Null);
    if !empty(el.get("#description")) {
        v.insert(
            "description_display",
            get_or_null(&el, "#description_display"),
        );
        let mut da = PhpArray::new();
        if !empty(el.get("#id")) {
            da.insert(
                "id",
                Value::str(&format!("{}--description", str_of(&el, "#id"))),
            );
        }
        let mut d = PhpArray::new();
        d.insert("attributes", attribute_value(da));
        d.insert("content", get_or_null(&el, "#description"));
        v.insert("description", Value::Array(d));
    }
    v.insert("label_display", get_or_null(&el, "#title_display"));
    let mut label = PhpArray::new();
    label.insert("#theme", Value::str("form_element_label"));
    for (k, x) in el.iter() {
        if matches!(k, ArrayKey::Str(s) if [&b"#id"[..], b"#required", b"#title", b"#title_display"].contains(&s.as_slice()))
            && !label.contains_key(k.clone())
        {
            label.insert(k.clone(), x.clone());
        }
    }
    label.insert("#attributes", get_or_null(&el, "#label_attributes"));
    if !empty(el.get("#label_for")) {
        label.insert("#for", get_or_null(&el, "#label_for"));
        if !empty(el.get("#id")) {
            label.insert("#id", Value::str(&format!("{}--label", str_of(&el, "#id"))));
        }
    }
    v.insert("label", Value::Array(label));
    v.insert("children", get_or_null(&el, "#children"));
    v.insert("element", Value::Array(el));
}

/// `FormPreprocess::preprocessFormElementLabel()`.
pub fn preprocess_form_element_label(v: &mut PhpArray, _ctx: &PreprocessContext<'_>) {
    let el = element(v, "element");
    if let Some(t) = el.get("#title").filter(|t| !matches!(t, Value::Null))
        && !matches!(t, Value::String(s) if s.is_empty())
    {
        let mut m = PhpArray::new();
        m.insert("#markup", t.clone());
        v.insert("title", Value::Array(m));
    }
    v.insert("title_display", get_or_null(&el, "#title_display"));
    if !empty(el.get("#for")) {
        set_path(v, &["attributes", "for"], get_or_null(&el, "#for"));
        if !empty(el.get("#id")) {
            set_path(v, &["attributes", "id"], get_or_null(&el, "#id"));
        }
    } else if !empty(el.get("#id")) {
        set_path(v, &["attributes", "for"], get_or_null(&el, "#id"));
    }
    let required = if empty(el.get("#required")) {
        Value::Null
    } else {
        get_or_null(&el, "#required")
    };
    v.insert("required", required);
}

/// `BlockHooks::preprocessBlock()`.
pub fn preprocess_block(v: &mut PhpArray, ctx: &PreprocessContext<'_>) {
    let el = element(v, "elements");
    let configuration = get_or_null(&el, "#configuration");
    v.insert("configuration", configuration.clone());
    v.insert("plugin_id", get_or_null(&el, "#plugin_id"));
    v.insert("base_plugin_id", get_or_null(&el, "#base_plugin_id"));
    v.insert(
        "derivative_plugin_id",
        get_or_null(&el, "#derivative_plugin_id"),
    );
    v.insert(
        "in_preview",
        el.get("#in_preview").cloned().unwrap_or(Value::Bool(false)),
    );
    let config = match &configuration {
        Value::Array(a) => a.clone(),
        _ => PhpArray::new(),
    };
    let mut label = if empty(config.get("label_display")) {
        Value::str("")
    } else {
        get_or_null(&config, "label")
    };
    let content = get_or_null(&el, "content");
    v.insert("content", content.clone());
    if let Value::Array(c) = &content
        && isset(c, "#title")
        && !empty(config.get("label_display"))
    {
        label = get_or_null(c, "#title");
    }
    v.insert("label", label.clone());
    if !empty(el.get("#id")) {
        let id = ctx.unique_id(&format!("block-{}", str_of(&el, "#id")));
        set_path(v, &["attributes", "id"], Value::str(&id));
    }
    let has_role = get_path(v, &["attributes", "role"]).is_some_and(|r| !matches!(r, Value::Null));
    if !empty(Some(&label)) && has_role {
        let id = ctx.unique_id(&to_string(&label));
        set_path(v, &["title_attributes", "id"], Value::str(&id));
        set_path(v, &["attributes", "aria-describedby"], Value::str(&id));
    }
}

/// `UserThemeHooks::preprocessUsername()` for an anonymous account (the only
/// account a fixture can pass without entities).
pub fn preprocess_username_anonymous(v: &mut PhpArray, _ctx: &PreprocessContext<'_>) {
    // Theme setting `features.comment_user_verification` (TRUE in core
    // themes): anonymous names get " (not verified)".
    v.insert("extra", Value::str(" (not verified)"));
    v.insert("uid", Value::Int(0));
    v.insert("name_raw", Value::str(""));
    v.insert("truncated", Value::Bool(false));
    v.insert("name", Value::str("Anonymous"));
    v.insert("profile_access", Value::Bool(false));
    v.insert("link_path", Value::Null);
    v.remove("link_path");
}

/// `contextual_preprocess()`: only elements with `#contextual_links` change.
pub fn contextual_preprocess(v: &mut PhpArray, ctx: &PreprocessContext<'_>) {
    let _ = ctx;
    let _ = v;
}

/// default_admin `PreprocessHooks::preprocessBlock()`.
pub fn default_admin_preprocess_block(v: &mut PhpArray, _ctx: &PreprocessContext<'_>) {
    // The links of Layout Builder's blocks stay (`layout_builder_block`).
    let has_links = get_path(v, &["title_suffix", "contextual_links"]).is_some()
        && get_path(
            v,
            &["elements", "#contextual_links", "layout_builder_block"],
        )
        .is_none();
    if has_links && let Some(Value::Array(ts)) = v.get_mut("title_suffix") {
        ts.remove("contextual_links");
        // array_diff($variables['attributes']['class'], ['contextual-region']).
        if let Some(mut attrs) = v.get("attributes").and_then(attribute_array)
            && let Some(Value::Array(classes)) = attrs.get("class").cloned()
        {
            let mut kept = PhpArray::new();
            for (k, c) in classes.iter() {
                if c.as_str() != Some("contextual-region") {
                    kept.insert(k.clone(), c.clone());
                }
            }
            attrs.insert("class", Value::Array(kept));
            v.insert("attributes", attribute_value(attrs));
        }
    }
}

/// default_admin `PreprocessHooks::preprocessLinks()` (the class per key).
pub fn default_admin_preprocess_links(v: &mut PhpArray, _ctx: &PreprocessContext<'_>) {
    let Some(Value::Array(links)) = v.get_mut("links") else {
        return;
    };
    for (key, item) in links.iter_mut() {
        let ArrayKey::Str(k) = key else {
            continue;
        };
        let k = String::from_utf8_lossy(k).into_owned();
        if k.parse::<f64>().is_ok() {
            continue;
        }
        if let Value::Array(item) = item {
            let mut a = item
                .get("attributes")
                .and_then(attribute_array)
                .unwrap_or_default();
            add_class(&mut a, &get_class(&k));
            item.insert("attributes", attribute_value(a));
        }
    }
}

/// `Json::encode()` (`JSON_HEX_TAG | JSON_HEX_APOS | JSON_HEX_AMP |
/// JSON_HEX_QUOT`, escaped slashes and unicode) of `ksort()`ed data.
pub(crate) fn json_encode_sorted(a: &PhpArray) -> String {
    let mut sorted: Vec<(&ArrayKey, &Value)> = a.iter().map(|(k, v)| (k, v)).collect();
    sorted.sort_by(|x, y| x.0.cmp(y.0));
    let mut copy = PhpArray::new();
    for (k, v) in sorted {
        copy.insert(k.clone(), v.clone());
    }
    json_value(&Value::Array(copy))
}

fn json_string(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\u0022"),
            '\\' => out.push_str("\\\\"),
            '/' => out.push_str("\\/"),
            '<' => out.push_str("\\u003C"),
            '>' => out.push_str("\\u003E"),
            '&' => out.push_str("\\u0026"),
            '\'' => out.push_str("\\u0027"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 || (c as u32) > 0x7e => {
                let mut buf = [0u16; 2];
                for u in c.encode_utf16(&mut buf) {
                    out.push_str(&format!("\\u{u:04x}"));
                }
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn json_value(v: &Value) -> String {
    match v {
        Value::Null => "null".to_owned(),
        Value::Bool(b) => b.to_string(),
        Value::Int(i) => i.to_string(),
        Value::Float(f) => f.to_string(),
        Value::String(s) => json_string(&String::from_utf8_lossy(s)),
        Value::Array(a) => {
            let list = a
                .iter()
                .enumerate()
                .all(|(i, (k, _))| *k == ArrayKey::Int(i as i64));
            if list {
                let items: Vec<String> = a.iter().map(|(_, x)| json_value(x)).collect();
                format!("[{}]", items.join(","))
            } else {
                let items: Vec<String> = a
                    .iter()
                    .map(|(k, x)| {
                        let key = String::from_utf8_lossy(&k.to_php_string()).into_owned();
                        format!("{}:{}", json_string(&key), json_value(x))
                    })
                    .collect();
                format!("{{{}}}", items.join(","))
            }
        }
        _ => "null".to_owned(),
    }
}

/// default_admin `PreprocessHooks::preprocessItemListMediaLibraryAddFormMediaList()`:
/// classes on the parts of each new media item. An item value that is a
/// string is PHP's `TypeError` (writing an offset of a string).
pub fn default_admin_preprocess_item_list_media_library_add_form_media_list(
    v: &mut PhpArray,
    ctx: &PreprocessContext<'_>,
) {
    let Some(Value::Array(items)) = v.get_mut("items") else {
        return;
    };
    for (_, item) in items.iter_mut() {
        if !matches!(item, Value::Array(_) | Value::Null) {
            ctx.fail("TypeError: Cannot access offset of type string on string");
            return;
        }
        let item = match item {
            Value::Array(a) => a,
            other => {
                *other = Value::Array(PhpArray::new());
                let Value::Array(a) = other else { return };
                a
            }
        };
        let value = item.entry(ArrayKey::php(b"value"));
        match value {
            Value::Array(_) => {}
            Value::Null => *value = Value::Array(PhpArray::new()),
            Value::String(s) if s.is_empty() => *value = Value::Array(PhpArray::new()),
            _ => {
                ctx.fail("TypeError: Cannot access offset of type string on string");
                return;
            }
        }
        let Value::Array(value) = value else { return };
        for (part, class) in [
            ("preview", "media-library-add-form__preview"),
            ("fields", "media-library-add-form__fields"),
            ("remove_button", "media-library-add-form__remove-button"),
            ("remove_button", "button--extrasmall"),
        ] {
            let mut classes = match arr(value, part)
                .and_then(|p| arr(p, "#attributes"))
                .and_then(|a| a.get("class"))
            {
                Some(Value::Array(c)) => c.clone(),
                _ => PhpArray::new(),
            };
            classes.push(Value::str(class));
            set_path(
                value,
                &[part, "#attributes", "class"],
                Value::Array(classes),
            );
        }
        let source = arr(value, "fields")
            .and_then(|f| f.get("#source_field_name"))
            .map(to_string)
            .unwrap_or_default();
        set_path(
            value,
            &["fields", &source, "widget", "0", "#do_not_wrap_in_details"],
            Value::Bool(true),
        );
        let mut classes = match arr(value, "fields")
            .and_then(|f| arr(f, &source))
            .and_then(|f| arr(f, "#attributes"))
            .and_then(|a| a.get("class"))
        {
            Some(Value::Array(c)) => c.clone(),
            _ => PhpArray::new(),
        };
        classes.push(Value::str("media-library-add-form__source-field"));
        set_path(
            value,
            &["fields", &source, "#attributes", "class"],
            Value::Array(classes),
        );
    }
}

/// `Attribute::addClass()` on an attribute array.
pub(crate) fn add_class(a: &mut PhpArray, class: &str) {
    let mut classes = match a.get("class") {
        Some(Value::Array(c)) => c.clone(),
        Some(Value::String(s)) => {
            let mut c = PhpArray::new();
            c.push(Value::String(s.clone()));
            c
        }
        _ => PhpArray::new(),
    };
    if !classes.iter().any(|(_, x)| to_string(x) == class) {
        classes.push(Value::str(class));
    }
    a.insert("class", Value::Array(classes));
}

/// default_admin `PreprocessHooks::preprocessDetails()` (with
/// `preprocessDescriptionToggle()` for elements without the toggle).
pub fn default_admin_preprocess_details(v: &mut PhpArray, _ctx: &PreprocessContext<'_>) {
    let el = element(v, "element");
    if !empty(el.get("#accordion_item")) {
        v.insert("accordion_item", Value::Bool(true));
    }
    if !empty(el.get("#accordion")) {
        v.insert("accordion", Value::Bool(true));
    }
    v.insert("disabled", Value::Bool(!empty(el.get("#disabled"))));
}

/// default_admin `PreprocessHooks::preprocessFormElement()`.
pub fn default_admin_preprocess_form_element(v: &mut PhpArray, _ctx: &PreprocessContext<'_>) {
    if !empty(get_path(v, &["element", "#errors"])) {
        push_path(
            v,
            &["label", "#attributes", "class"],
            Value::str("has-error"),
        );
    }
    if !empty(v.get("disabled")) {
        push_path(
            v,
            &["label", "#attributes", "class"],
            Value::str("is-disabled"),
        );
        if let Some(Value::Array(d)) = v.get_mut("description")
            && let Some(a) = d.get("attributes").cloned()
            && !empty(Some(&a))
        {
            let mut attrs = attribute_array(&a).unwrap_or_default();
            add_class(&mut attrs, "is-disabled");
            d.insert("attributes", attribute_value(attrs));
        }
    }
}

/// `AttributeHelper::mergeCollections()` for two attribute arrays.
pub(crate) fn merge_attributes(a: &Value, b: &Value) -> Value {
    let a_arr = attribute_array(a).unwrap_or_default();
    let b_arr = attribute_array(b).unwrap_or_default();
    let merged = merge_deep(&[a_arr, b_arr]);
    if is_attribute(a) {
        attribute_value(merged)
    } else {
        Value::Array(merged)
    }
}
