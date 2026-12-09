//! Menu link plugins (`plugin.manager.menu.link`) and the `menu_tree` table
//! (`MenuTreeStorage`): discovery from `*.links.menu.yml`, the discovered
//! alters of core modules, `processDefinition()` defaults, static overrides,
//! `rebuild()` (rows computed in memory), and the rows read back.

use std::collections::{BTreeMap, HashMap};

use rupal_php_compat::{PhpArray, Value};

use crate::MenuError;
use crate::title::{Title, php_string};

/// `MenuLinkDefault`.
pub const MENU_LINK_DEFAULT: &str = "Drupal\\Core\\Menu\\MenuLinkDefault";
/// `MenuLinkDefaultForm`.
pub const MENU_LINK_DEFAULT_FORM: &str = "Drupal\\Core\\Menu\\Form\\MenuLinkDefaultForm";
/// `MenuTreeStorage::MAX_DEPTH`.
pub const MAX_DEPTH: usize = 9;

/// A menu link plugin definition after `processDefinition()` (the
/// `MenuLinkFieldDefinitions` defaults filled in).
#[derive(Debug, Clone, PartialEq)]
pub struct MenuLinkDefinition {
    /// Plugin ID.
    pub id: String,
    /// `menu_name` (default `tools`).
    pub menu_name: String,
    /// `route_name` (`''` for external links).
    pub route_name: String,
    /// `route_parameters`.
    pub route_parameters: PhpArray,
    /// `url` (external or unrouted links).
    pub url: String,
    /// `title`.
    pub title: Title,
    /// `description`.
    pub description: Title,
    /// `parent` plugin ID (`''`: top level).
    pub parent: String,
    /// `weight`.
    pub weight: i64,
    /// `options`.
    pub options: PhpArray,
    /// `expanded`.
    pub expanded: bool,
    /// `enabled`.
    pub enabled: bool,
    /// `provider`.
    pub provider: String,
    /// `metadata`.
    pub metadata: PhpArray,
    /// `class`.
    pub class: String,
    /// `form_class`.
    pub form_class: String,
}

impl MenuLinkDefinition {
    /// A definition with the defaults (`MenuLinkFieldDefinitions`).
    pub fn new(id: &str) -> Self {
        Self {
            id: id.to_owned(),
            menu_name: "tools".into(),
            route_name: String::new(),
            route_parameters: PhpArray::new(),
            url: String::new(),
            title: Title::default(),
            description: Title::default(),
            parent: String::new(),
            weight: 0,
            options: PhpArray::new(),
            expanded: false,
            enabled: true,
            provider: String::new(),
            metadata: PhpArray::new(),
            class: MENU_LINK_DEFAULT.into(),
            form_class: MENU_LINK_DEFAULT_FORM.into(),
        }
    }

    /// Applies a PHP definition array over this one (YAML values, alters,
    /// static overrides).
    pub fn apply(&mut self, a: &PhpArray) {
        for (k, v) in a.iter() {
            let key = String::from_utf8_lossy(&k.to_php_string()).into_owned();
            match key.as_str() {
                "menu_name" => self.menu_name = php_string(v),
                "route_name" => self.route_name = php_string(v),
                "route_parameters" => self.route_parameters = array_of(v),
                "url" => self.url = php_string(v),
                "parent" => self.parent = php_string(v),
                "weight" => self.weight = int_of(v),
                "options" => self.options = array_of(v),
                "expanded" => self.expanded = truthy(v),
                "enabled" => self.enabled = truthy(v),
                "provider" => self.provider = php_string(v),
                "metadata" => self.metadata = array_of(v),
                "class" => self.class = php_string(v).trim_start_matches('\\').to_owned(),
                "form_class" => {
                    self.form_class = php_string(v).trim_start_matches('\\').to_owned();
                }
                _ => {}
            }
        }
    }
}

fn array_of(v: &Value) -> PhpArray {
    v.as_array().cloned().unwrap_or_default()
}

fn int_of(v: &Value) -> i64 {
    match v {
        Value::Int(i) => *i,
        Value::Bool(b) => i64::from(*b),
        Value::String(s) => String::from_utf8_lossy(s).trim().parse().unwrap_or(0),
        #[allow(clippy::cast_possible_truncation)]
        Value::Float(f) => *f as i64,
        _ => 0,
    }
}

fn truthy(v: &Value) -> bool {
    !rupal_render::markup::php_empty(v)
}

/// One enabled extension for the link discoveries (module order; the
/// install profile is a module). Its menu links, local tasks and actions are
/// Rust declarations.
#[derive(Debug, Clone)]
pub struct Extension {
    /// Machine name.
    pub name: String,
    /// The declarations (`None`: an extension without declarations).
    pub definitions: Option<&'static rupal_extension::Extension>,
}

impl Extension {
    /// The enabled extension `name` with its declarations.
    #[must_use]
    pub fn declared(name: &str) -> Self {
        Self {
            name: name.to_owned(),
            definitions: rupal_extension::find(name),
        }
    }
}

/// Which link discovery (`YamlDiscovery` of `*.links.<kind>.yml`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinkKind {
    /// Menu links.
    Menu,
    /// Local tasks.
    Task,
    /// Local actions.
    Action,
    /// Contextual links.
    Contextual,
}

/// The declared links of each extension: `(provider, id, definition)` in
/// extension order, then declaration order (`YamlDiscovery`).
#[must_use]
pub fn declared_definitions(
    extensions: &[Extension],
    kind: LinkKind,
) -> Vec<(String, String, PhpArray)> {
    let mut out = Vec::new();
    for ext in extensions {
        let Some(defs) = ext.definitions else {
            continue;
        };
        let list = match kind {
            LinkKind::Menu => defs.menu_links,
            LinkKind::Task => defs.local_tasks,
            LinkKind::Action => defs.local_actions,
            LinkKind::Contextual => defs.contextual_links,
        };
        for d in list {
            out.push((ext.name.clone(), d.id.to_owned(), d.to_array()));
        }
    }
    out
}

/// `YamlDiscovery` with translatable properties: `title`/`title_context`
/// and `description`/`description_context` become [`Title::Translatable`].
pub fn translatable(def: &mut PhpArray, property: &str, context_key: &str) -> Option<Title> {
    let v = def.get(property)?.clone();
    let context = def.remove(context_key).map(|c| php_string(&c));
    def.remove(property);
    Some(Title::Translatable {
        string: php_string(&v),
        context,
    })
}

/// What the menu link discovery needs from the site.
pub struct DiscoveryInput<'a> {
    /// Enabled extensions in module order.
    pub extensions: &'a [Extension],
    /// Node types `(id, label, weight)` (navigation's create links).
    pub node_types: &'a [(String, String, i64)],
    /// `RouteProvider::getRouteByName()` succeeds.
    pub route_exists: &'a dyn Fn(&str) -> bool,
    /// `core.menu.static_menu_link_overrides:definitions` (keys use `__`
    /// for `.`).
    pub static_overrides: &'a PhpArray,
    /// The derivatives of `menu_link_content` (`MenuLinkContentDeriver`).
    pub menu_link_content: Vec<MenuLinkDefinition>,
    /// The derivatives of `views_view` (`ViewsMenuLink`, see
    /// [`views_menu_links`]).
    pub views: Vec<MenuLinkDefinition>,
    /// The `static $weight` of `NavigationContentLinks::addCreateEntityLinks()`
    /// for this discovery (see [`next_create_links_weight`]).
    pub create_links_weight: i64,
}

/// PHP's `static $weight` in `NavigationContentLinks::addCreateEntityLinks()`:
/// it starts at 0 in each PHP process (a request, a drush command) and goes
/// up by one each time the navigation links are discovered with the node
/// module installed. A recipe that rebuilds the router twice in one drush
/// process stores weight 1 for the "Create" links. Rupal keeps it per process; `rupal serve` resets it for each request
/// that rebuilds ([`reset_create_links_weight`]).
static CREATE_LINKS_WEIGHT: std::sync::atomic::AtomicI64 = std::sync::atomic::AtomicI64::new(0);

/// The weight of the next discovery and the step to the one after it
/// (`$weight++`), when the navigation and node modules are installed; 0
/// (and no step) otherwise.
#[must_use]
pub fn next_create_links_weight(navigation_and_node: bool) -> i64 {
    if navigation_and_node {
        CREATE_LINKS_WEIGHT.fetch_add(1, std::sync::atomic::Ordering::SeqCst)
    } else {
        CREATE_LINKS_WEIGHT.load(std::sync::atomic::Ordering::SeqCst)
    }
}

/// A new PHP process for [`next_create_links_weight`].
pub fn reset_create_links_weight() {
    CREATE_LINKS_WEIGHT.store(0, std::sync::atomic::Ordering::SeqCst);
}

impl std::fmt::Debug for DiscoveryInput<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DiscoveryInput")
            .field("extensions", &self.extensions)
            .finish_non_exhaustive()
    }
}

/// `MenuLinkManager::getDefinitions()` and the overrides of `rebuild()`.
///
/// # Errors
///
/// [`MenuError`] for invalid YAML or an unported deriver.
pub fn discover(input: &DiscoveryInput<'_>) -> Result<Vec<MenuLinkDefinition>, MenuError> {
    let module_exists = |m: &str| input.extensions.iter().any(|e| e.name == m);
    // Raw definitions: (id, provider, array, title, description).
    let mut raw: indexmap_lite::Map<RawLink> = indexmap_lite::Map::default();
    for (provider, id, mut def) in declared_definitions(input.extensions, LinkKind::Menu) {
        let title = translatable(&mut def, "title", "title_context");
        let description = translatable(&mut def, "description", "description_context");
        if let Some(deriver) = def.get("deriver").map(php_string) {
            match deriver.trim_start_matches('\\') {
                "Drupal\\menu_link_content\\Plugin\\Deriver\\MenuLinkContentDeriver" => {
                    for d in &input.menu_link_content {
                        let id = format!("{id}:{}", d.id);
                        let mut d = d.clone();
                        d.id.clone_from(&id);
                        raw.insert(id, RawLink::from_definition(d));
                    }
                }
                // `$link + $base_plugin_definition`: the base definition
                // gives the class, form class and provider.
                "Drupal\\views\\Plugin\\Derivative\\ViewsMenuLink" => {
                    for d in &input.views {
                        let mut base = MenuLinkDefinition::new(&format!("{id}:{}", d.id));
                        base.provider.clone_from(&provider);
                        base.apply(&def);
                        let mut d = d.clone();
                        d.id.clone_from(&base.id);
                        d.class = base.class;
                        d.form_class = base.form_class;
                        d.provider = base.provider;
                        raw.insert(base.id, RawLink::from_definition(d));
                    }
                }
                other => {
                    return Err(MenuError::NotImplemented(format!(
                        "menu link deriver {other}"
                    )));
                }
            }
            continue;
        }
        raw.insert(
            id.clone(),
            RawLink {
                provider,
                def,
                title,
                description,
                def_override: None,
            },
        );
    }
    // hook_menu_links_discovered_alter() of the core modules (module order).
    for module in input.extensions.iter().map(|e| e.name.as_str()) {
        match module {
            "editor" => {
                if let Some(l) = raw.get_mut("filter.admin_overview") {
                    l.title = Some(Title::t("Text formats and editors"));
                    l.description = Some(Title::t(
                        "Select and configure text editors, and how content is filtered when displayed.",
                    ));
                }
            }
            "navigation" => navigation_links(&mut raw, input),
            "dblog" if module_exists("search") => {
                let mut def = PhpArray::new();
                def.insert("route_name", Value::str("dblog.search"));
                def.insert("parent", Value::str("system.admin_reports"));
                raw.insert(
                    "dblog.search".into(),
                    RawLink {
                        provider: String::new(),
                        def,
                        title: Some(Title::t("Top search phrases")),
                        description: Some(Title::t("View most popular search phrases.")),
                        def_override: None,
                    },
                );
            }
            // ContentTranslationHooks::menuLinksDiscoveredAlter().
            "content_translation" => {
                if let Some(link) = raw.get_mut("language.content_settings_page") {
                    link.title = Some(Title::t("Content language and translation"));
                    link.description = Some(Title::t(
                        "Configure language and translation support for content.",
                    ));
                }
            }
            _ => {}
        }
    }
    let mut out = Vec::new();
    for (id, link) in raw.into_iter() {
        let mut d = match link.def_override {
            Some(d) => d,
            None => {
                let mut d = MenuLinkDefinition::new(&id);
                d.provider = link.provider.clone();
                d.apply(&link.def);
                if let Some(t) = link.title {
                    d.title = t;
                }
                if let Some(t) = link.description {
                    d.description = t;
                }
                d
            }
        };
        d.id = id;
        if !d.provider.is_empty() && !module_exists(&d.provider) {
            continue;
        }
        // Static overrides (StaticMenuLinkOverrides: `.` stored as `__`).
        let key = d.id.replace('.', "__");
        if let Some(Value::Array(o)) = input.static_overrides.get(key.as_str()) {
            d.apply(o);
        }
        out.push(d);
    }
    Ok(out)
}

/// `ViewsMenuLink::getDerivativeDefinitions()`: the menu links of the page
/// displays (`Views::getApplicableViews('uses_menu_links')`: enabled views,
/// enabled `page` displays) whose `menu` option has type `normal`
/// (`PathPluginBase::getMenuLinks()`). `views` are the `views.view.*`
/// config objects in config name order; `route_names` is the `state` value
/// `views.view_route_names` (route names of views that took over a path).
/// The derivative IDs are `views.<view>.<display>`; the base definition
/// (class, provider) is added by [`discover`].
#[must_use]
pub fn views_menu_links(views: &[PhpArray], route_names: &PhpArray) -> Vec<MenuLinkDefinition> {
    let mut out = Vec::new();
    for view in views {
        if !view.get("status").is_some_and(truthy) {
            continue;
        }
        let view_id = view.get("id").map(php_string).unwrap_or_default();
        let Some(Value::Array(displays)) = view.get("display") else {
            continue;
        };
        for (key, display) in displays.iter() {
            let Value::Array(display) = display else {
                continue;
            };
            let options = display
                .get("display_options")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            // "If the key doesn't exist, enabled is assumed."
            let enabled = options.get("enabled").is_none_or(truthy);
            if !enabled || display.get("display_plugin").map(php_string).as_deref() != Some("page")
            {
                continue;
            }
            let display_id = display
                .get("id")
                .map(php_string)
                .unwrap_or_else(|| String::from_utf8_lossy(&key.to_php_string()).into_owned());
            let path = options.get("path").map(php_string).unwrap_or_default();
            // A view that requires arguments cannot have a static link.
            if path.is_empty() || path.split('/').any(|b| b == "%") {
                continue;
            }
            // Page::defineOptions() defaults of `menu`.
            let menu = options.get("menu").and_then(Value::as_array);
            let opt = |k: &str| menu.and_then(|m| m.get(k)).cloned();
            if opt("type").map(|t| php_string(&t)).as_deref() != Some("normal") {
                continue;
            }
            let route_key = format!("{view_id}.{display_id}");
            let mut d = MenuLinkDefinition::new(&format!("views.{route_key}"));
            d.route_name = route_names
                .get(route_key.as_str())
                .map_or_else(|| format!("view.{route_key}"), php_string);
            d.title = Title::Plain(opt("title").map(|t| php_string(&t)).unwrap_or_default());
            d.description = Title::Plain(
                opt("description")
                    .map(|t| php_string(&t))
                    .unwrap_or_default(),
            );
            d.parent = opt("parent").map(|t| php_string(&t)).unwrap_or_default();
            d.enabled = opt("enabled").is_none_or(|v| truthy(&v));
            d.expanded = opt("expanded").is_some_and(|v| truthy(&v));
            if let Some(w) = opt("weight").filter(|w| !matches!(w, Value::Null)) {
                d.weight = int_of(&w);
            }
            d.menu_name = opt("menu_name").map_or_else(|| "main".to_owned(), |m| php_string(&m));
            let mut metadata = PhpArray::new();
            metadata.insert("view_id", Value::str(&view_id));
            metadata.insert("display_id", Value::str(&display_id));
            d.metadata = metadata;
            out.push(d);
        }
    }
    out
}

/// A discovered link before `processDefinition()`.
#[derive(Debug, Clone)]
struct RawLink {
    provider: String,
    def: PhpArray,
    title: Option<Title>,
    description: Option<Title>,
    def_override: Option<MenuLinkDefinition>,
}

impl RawLink {
    fn from_definition(d: MenuLinkDefinition) -> Self {
        Self {
            provider: d.provider.clone(),
            def: PhpArray::new(),
            title: None,
            description: None,
            def_override: Some(d),
        }
    }
}

/// `NavigationContentLinks::addMenuLinks()`.
fn navigation_links(raw: &mut indexmap_lite::Map<RawLink>, input: &DiscoveryInput<'_>) {
    let mut add = |id: &str, route: &str, title: Title, extra: &[(&str, Value)]| {
        if !(input.route_exists)(route) {
            return;
        }
        let mut def = PhpArray::new();
        def.insert("route_name", Value::str(route));
        for (k, v) in extra {
            def.insert(*k, v.clone());
        }
        // `$link + ['menu_name' => 'content', 'provider' => 'navigation']`.
        if !def.contains_key("menu_name") {
            def.insert("menu_name", Value::str("content"));
        }
        raw.insert(
            id.to_owned(),
            RawLink {
                provider: "navigation".into(),
                def,
                title: Some(title),
                description: None,
                def_override: None,
            },
        );
    };
    add(
        "navigation.create",
        "entity.node.add_page",
        Title::t("Create"),
        &[("weight", Value::Int(-10))],
    );
    add(
        "navigation.content",
        "system.admin_content",
        Title::t("Content"),
        &[],
    );
    add(
        "navigation.files",
        "view.files.page_1",
        Title::t("Files"),
        &[],
    );
    add(
        "navigation.media",
        "entity.media.collection",
        Title::t("Media"),
        &[],
    );
    add(
        "navigation.blocks",
        "entity.block_content.collection",
        Title::t("Blocks"),
        &[],
    );
    // Node types: ConfigEntityBase::sort() (weight, then label).
    let mut types = input.node_types.to_vec();
    types.sort_by(|a, b| {
        a.2.cmp(&b.2)
            .then_with(|| a.1.to_lowercase().cmp(&b.1.to_lowercase()))
    });
    for (id, label, _) in types {
        let mut params = PhpArray::new();
        params.insert("node_type", Value::str(&id));
        add(
            &format!("navigation.content.node_type.{id}"),
            "entity.node.add_form",
            Title::Plain(label),
            &[
                ("route_parameters", Value::Array(params)),
                ("parent", Value::str("navigation.create")),
                ("weight", Value::Int(input.create_links_weight)),
            ],
        );
    }
}

/// A small insertion-ordered map (PHP array semantics: replacing a key keeps
/// its position).
mod indexmap_lite {
    #[derive(Debug, Clone)]
    pub(super) struct Map<V> {
        keys: Vec<String>,
        values: std::collections::HashMap<String, V>,
    }

    impl<V> Default for Map<V> {
        fn default() -> Self {
            Self {
                keys: Vec::new(),
                values: std::collections::HashMap::new(),
            }
        }
    }

    impl<V> Map<V> {
        pub(super) fn insert(&mut self, k: String, v: V) {
            if self.values.insert(k.clone(), v).is_none() {
                self.keys.push(k);
            }
        }

        pub(super) fn get_mut(&mut self, k: &str) -> Option<&mut V> {
            self.values.get_mut(k)
        }

        pub(super) fn into_iter(mut self) -> impl Iterator<Item = (String, V)> {
            self.keys.into_iter().filter_map(move |k| {
                let v = self.values.remove(&k)?;
                Some((k, v))
            })
        }
    }
}

/// One `menu_tree` row.
#[derive(Debug, Clone, PartialEq)]
pub struct MenuTreeRow {
    /// `mlid`.
    pub mlid: i64,
    /// The link definition stored in the row.
    pub link: MenuLinkDefinition,
    /// `discovered`.
    pub discovered: bool,
    /// `has_children`.
    pub has_children: bool,
    /// `depth`.
    pub depth: usize,
    /// `p1`..`p9`.
    pub p: [i64; MAX_DEPTH],
    /// `route_param_key`.
    pub route_param_key: String,
}

impl MenuTreeRow {
    /// The serialized columns as PHP writes them: `route_parameters`,
    /// `title`, `description`, `options`, `metadata`.
    pub fn serialized(&self) -> [(&'static str, Vec<u8>); 5] {
        let mut params = self.link.route_parameters.clone();
        sort_values(&mut params);
        [
            (
                "route_parameters",
                rupal_php_compat::serialize(&Value::Array(params)),
            ),
            (
                "title",
                rupal_php_compat::serialize(&self.link.title.to_php()),
            ),
            (
                "description",
                rupal_php_compat::serialize(&self.link.description.to_php()),
            ),
            (
                "options",
                rupal_php_compat::serialize(&Value::Array(self.link.options.clone())),
            ),
            (
                "metadata",
                rupal_php_compat::serialize(&Value::Array(self.link.metadata.clone())),
            ),
        ]
    }

    /// The plugin IDs of the materialized path (`p1`..`p<depth>`).
    pub fn path_ids(&self, by_mlid: &HashMap<i64, String>) -> Vec<String> {
        self.p
            .iter()
            .take_while(|m| **m != 0)
            .map(|m| by_mlid.get(m).cloned().unwrap_or_else(|| format!("?{m}")))
            .collect()
    }
}

/// PHP `asort()` of route parameters (by string value; stable).
fn sort_values(a: &mut PhpArray) {
    let mut items: Vec<_> = a.iter().cloned().collect();
    items.sort_by_key(|x| php_string(&x.1));
    let mut out = PhpArray::new();
    for (k, v) in items {
        out.insert(k, v);
    }
    *a = out;
}

/// `route_param_key`: `UrlHelper::buildQuery()` of the sorted parameters.
pub fn route_param_key(params: &PhpArray) -> String {
    if params.is_empty() {
        return String::new();
    }
    let mut p = params.clone();
    sort_values(&mut p);
    rupal_component::url_helper::build_query(&p)
}

/// `MenuTreeStorage::rebuild()` on an empty table: the rows PHP writes, with
/// `mlid` in save order from 1.
pub fn rebuild_rows(definitions: &[MenuLinkDefinition]) -> Vec<MenuTreeRow> {
    let mut links: BTreeMap<String, MenuLinkDefinition> = BTreeMap::new();
    let mut children: Vec<(String, Vec<String>)> = Vec::new();
    let mut top = Vec::new();
    for d in definitions {
        if d.parent.is_empty() {
            top.push(d.id.clone());
        } else {
            match children.iter_mut().find(|(p, _)| *p == d.parent) {
                Some((_, list)) => {
                    if !list.contains(&d.id) {
                        list.push(d.id.clone());
                    }
                }
                None => children.push((d.parent.clone(), vec![d.id.clone()])),
            }
        }
        links.insert(d.id.clone(), d.clone());
    }
    let mut table = Table::default();
    for id in &top {
        save_recursive(id, &mut children, &mut links, &mut table);
    }
    // Orphans: their parent is not a discovered link.
    while let Some((parent, ids)) = children.first().cloned() {
        for id in ids {
            if table.by_id(&parent).is_none()
                && let Some(l) = links.get_mut(&id)
            {
                l.parent = String::new();
            }
            save_recursive(&id, &mut children, &mut links, &mut table);
        }
        children.retain(|(p, _)| *p != parent);
    }
    table.rows
}

#[derive(Default)]
struct Table {
    rows: Vec<MenuTreeRow>,
}

impl Table {
    fn by_id(&self, id: &str) -> Option<&MenuTreeRow> {
        self.rows.iter().find(|r| r.link.id == id)
    }
}

fn save_recursive(
    id: &str,
    children: &mut Vec<(String, Vec<String>)>,
    links: &mut BTreeMap<String, MenuLinkDefinition>,
    table: &mut Table,
) {
    let Some(mut link) = links.get(id).cloned() else {
        return;
    };
    if !link.parent.is_empty() && !links.contains_key(&link.parent) {
        link.parent = String::new();
        if let Some(l) = links.get_mut(id) {
            l.parent = String::new();
        }
    }
    if table.by_id(id).is_none() {
        do_save(link, table);
    }
    let next: Vec<String> = children
        .iter()
        .find(|(p, _)| p == id)
        .map(|(_, l)| l.clone())
        .unwrap_or_default();
    for n in next {
        save_recursive(&n, children, links, table);
    }
    children.retain(|(p, _)| p != id);
}

fn do_save(mut link: MenuLinkDefinition, table: &mut Table) {
    let mlid = i64::try_from(table.rows.len()).unwrap_or(i64::MAX - 1) + 1;
    // findParent(): an explicit parent that exists in the table.
    let parent = if link.parent.is_empty() {
        None
    } else {
        table.by_id(&link.parent).cloned()
    };
    let mut p = [0i64; MAX_DEPTH];
    let depth = match &parent {
        Some(parent) => {
            link.parent = parent.link.id.clone();
            link.menu_name = parent.link.menu_name.clone();
            let depth = (parent.depth + 1).min(MAX_DEPTH);
            p[..depth - 1].copy_from_slice(&parent.p[..depth - 1]);
            p[depth - 1] = mlid;
            depth
        }
        None => {
            link.parent = String::new();
            p[0] = mlid;
            1
        }
    };
    let row = MenuTreeRow {
        mlid,
        route_param_key: route_param_key(&link.route_parameters),
        link,
        discovered: true,
        has_children: false,
        depth,
        p,
    };
    let (menu, parent_id) = (row.link.menu_name.clone(), row.link.parent.clone());
    table.rows.push(row);
    // updateParentalStatus().
    if !parent_id.is_empty() {
        let has = table
            .rows
            .iter()
            .any(|r| r.link.menu_name == menu && r.link.parent == parent_id && r.link.enabled);
        if let Some(pr) = table.rows.iter_mut().find(|r| r.link.id == parent_id) {
            pr.has_children = has;
        }
    }
}

/// Reads every `menu_tree` row (`ORDER BY mlid`).
///
/// # Errors
///
/// [`MenuError::Database`] for a query error; [`MenuError::Data`] for a
/// serialized column that does not unserialize.
pub async fn load_rows(conn: &rupal_database::Connection) -> Result<Vec<MenuTreeRow>, MenuError> {
    let rows = conn
        .fetch_all(
            "SELECT * FROM {menu_tree} ORDER BY mlid",
            &rupal_database::Args::default(),
        )
        .await
        .map_err(|e| MenuError::Database(e.to_string()))?;
    let mut out = Vec::with_capacity(rows.len());
    for r in rows {
        out.push(row_from_db(&r)?);
    }
    Ok(out)
}

fn unserialize_column(r: &rupal_database::Row, column: &str) -> Result<Value, MenuError> {
    let bytes = match r.get(column) {
        Some(rupal_database::Value::Bytes(b)) => b.clone(),
        Some(rupal_database::Value::Str(s)) => s.as_bytes().to_vec(),
        _ => return Ok(Value::Null),
    };
    let opts = rupal_php_compat::UnserializeOptions {
        allowlist: rupal_php_compat::ClassAllowlist::new([crate::title::TRANSLATABLE_MARKUP]),
        ..Default::default()
    };
    rupal_php_compat::unserialize_with(&bytes, &opts)
        .map_err(|e| MenuError::Data(format!("menu_tree.{column}: {e}")))
}

fn row_from_db(r: &rupal_database::Row) -> Result<MenuTreeRow, MenuError> {
    let s = |c: &str| {
        r.get(c)
            .and_then(rupal_database::Value::to_php_string)
            .unwrap_or_default()
    };
    let i = |c: &str| r.get_i64(c).unwrap_or(0);
    let id = s("id");
    let mut link = MenuLinkDefinition::new(&id);
    link.menu_name = s("menu_name");
    link.parent = s("parent");
    link.route_name = s("route_name");
    link.route_parameters = array_of(&unserialize_column(r, "route_parameters")?);
    link.url = s("url");
    link.title = Title::from_php(&unserialize_column(r, "title")?);
    link.description = Title::from_php(&unserialize_column(r, "description")?);
    link.class = s("class");
    link.form_class = s("form_class");
    link.options = array_of(&unserialize_column(r, "options")?);
    link.provider = s("provider");
    link.enabled = i("enabled") != 0;
    link.expanded = i("expanded") != 0;
    link.weight = i("weight");
    link.metadata = array_of(&unserialize_column(r, "metadata")?);
    let mut p = [0i64; MAX_DEPTH];
    for (n, slot) in p.iter_mut().enumerate() {
        *slot = i(&format!("p{}", n + 1));
    }
    Ok(MenuTreeRow {
        mlid: i("mlid"),
        route_param_key: s("route_param_key"),
        link,
        discovered: i("discovered") != 0,
        has_children: i("has_children") != 0,
        depth: usize::try_from(i("depth")).unwrap_or(0),
        p,
    })
}

/// The `menu_tree` columns of a row (without `mlid`), as PHP writes them
/// (`MenuTreeStorage::preSave()`).
///
/// A `menu_link_content` link (`MenuLinkContent::getPluginDefinition()`)
/// leaves `route_name` NULL when its URL is not routed and `description`
/// NULL when the field is empty; PHP stores both as NULL.
pub(crate) fn row_fields(row: &MenuTreeRow) -> Vec<(String, rupal_database::Value)> {
    use rupal_database::Value as V;
    let l = &row.link;
    let content = l.provider == crate::content::PROVIDER;
    let mut f: Vec<(String, V)> = vec![
        ("menu_name".into(), V::from(l.menu_name.as_str())),
        ("id".into(), V::from(l.id.as_str())),
        ("parent".into(), V::from(l.parent.as_str())),
        (
            "route_name".into(),
            if content && l.route_name.is_empty() {
                V::Null
            } else {
                V::from(l.route_name.as_str())
            },
        ),
        (
            "route_param_key".into(),
            V::from(row.route_param_key.as_str()),
        ),
        ("url".into(), V::from(l.url.as_str())),
        ("class".into(), V::from(l.class.as_str())),
        ("provider".into(), V::from(l.provider.as_str())),
        ("enabled".into(), V::Int(i64::from(l.enabled))),
        ("discovered".into(), V::Int(i64::from(row.discovered))),
        ("expanded".into(), V::Int(i64::from(l.expanded))),
        ("weight".into(), V::Int(l.weight)),
        ("has_children".into(), V::Int(i64::from(row.has_children))),
        (
            "depth".into(),
            V::Int(i64::try_from(row.depth).unwrap_or(1)),
        ),
        ("form_class".into(), V::from(l.form_class.as_str())),
    ];
    for (name, bytes) in row.serialized() {
        if content && name == "description" && l.description == Title::Plain(String::new()) {
            f.push((name.to_owned(), V::Null));
        } else {
            f.push((name.to_owned(), V::Bytes(bytes)));
        }
    }
    for (n, p) in row.p.iter().enumerate() {
        f.push((format!("p{}", n + 1), V::Int(*p)));
    }
    f
}

/// Writes the rows of [`rebuild_rows`] into an empty `menu_tree` table
/// (`MenuTreeStorage::rebuild()` after `drupal_flush_all_caches()` at the
/// end of an install). Returns the number of rows.
///
/// # Errors
///
/// [`MenuError::Database`] for a query error; the table is not empty.
pub async fn write_rebuild_rows(
    conn: &rupal_database::Connection,
    rows: &[MenuTreeRow],
) -> Result<usize, MenuError> {
    if !load_rows(conn).await?.is_empty() {
        return Err(MenuError::Database(
            "menu_tree is not empty: only the first rebuild is ported".into(),
        ));
    }
    let tx = conn.start_transaction(None).await.map_err(db_err)?;
    for row in rows {
        let mut fields = vec![("mlid".to_owned(), rupal_database::Value::Int(row.mlid))];
        fields.extend(row_fields(row));
        let mut q = conn.insert("menu_tree");
        let names: Vec<&str> = fields.iter().map(|(n, _)| n.as_str()).collect();
        q.fields(&names);
        q.values(fields.iter().map(|(_, v)| v.clone()).collect());
        if let Err(e) = conn.execute_insert(&q).await {
            let _ = tx.rollback(conn).await;
            return Err(db_err(e));
        }
    }
    tx.commit(conn).await.map_err(db_err)?;
    Ok(rows.len())
}

/// What [`write_rebuild_in_place`] changed.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RebuildCounts {
    /// New rows.
    pub added: usize,
    /// Rows whose columns changed.
    pub updated: usize,
    /// Discovered rows whose link is gone (`purgeMultiple()`).
    pub removed: usize,
    /// The link IDs of the removed rows (the PHP site importer names them).
    pub removed_ids: Vec<String>,
}

/// `MenuLinkManager::rebuild()` with the discovered `definitions`
/// (`MenuTreeStorage::rebuild()`): an empty
/// table gets [`rebuild_rows`] (`mlid` in save order from 1); a table with
/// rows gets PHP's algorithm on its rows (`crate::rebuild`): a link that
/// exists keeps its `mlid`, a new link gets the next `mlid` of the table in
/// insert order (the database sequence, like PHP's insert), parents are
/// looked up in the table (rows that are not discovered included), moved
/// subtrees follow, discovered rows whose link is no longer defined are
/// purged and their children re-attached; rows that were not discovered
/// and are not defined (`menu_link_content` links that are not
/// rediscovered) stay. The cache tags `config:system.menu.<menu>` of the
/// menus before and after are invalidated.
///
/// # Errors
///
/// [`MenuError::Database`] for a query error.
pub async fn write_rebuild_in_place(
    conn: &rupal_database::Connection,
    definitions: &[MenuLinkDefinition],
) -> Result<RebuildCounts, MenuError> {
    write_rebuild(conn, definitions, MenuTagInvalidation::WhenChanged).await
}

/// When a rebuild invalidates `config:system.menu.<menu>`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuTagInvalidation {
    /// Only when a row changed ([`write_rebuild_in_place`]).
    WhenChanged,
    /// Always, like `MenuTreeStorage::rebuild()` (the menu rebuild of a
    /// router rebuild).
    Always,
}

/// [`write_rebuild_in_place`] with the choice of `invalidation`.
///
/// # Errors
///
/// [`MenuError::Database`] for a query error.
pub async fn write_rebuild(
    conn: &rupal_database::Connection,
    definitions: &[MenuLinkDefinition],
    invalidation: MenuTagInvalidation,
) -> Result<RebuildCounts, MenuError> {
    let existing = load_rows(conn).await?;
    let mut menus: Vec<String> = Vec::new();
    let mut add_menus = |rows: &[MenuTreeRow]| {
        for r in rows {
            if !menus.contains(&r.link.menu_name) {
                menus.push(r.link.menu_name.clone());
            }
        }
    };
    add_menus(&existing);
    let counts = if existing.is_empty() {
        let rows = rebuild_rows(definitions);
        add_menus(&rows);
        let added = write_rebuild_rows(conn, &rows).await?;
        RebuildCounts {
            added,
            ..RebuildCounts::default()
        }
    } else {
        let plan = crate::rebuild::plan(&existing, definitions);
        add_menus(&plan.rows);
        let mut counts = RebuildCounts::default();
        let tx = conn.start_transaction(None).await.map_err(db_err)?;
        match write_plan(conn, plan, &existing, &mut counts).await {
            Ok(()) => tx.commit(conn).await.map_err(db_err)?,
            Err(e) => {
                let _ = tx.rollback(conn).await;
                return Err(e);
            }
        }
        counts
    };
    if invalidation == MenuTagInvalidation::Always || counts != RebuildCounts::default() {
        let tags: Vec<String> = menus
            .iter()
            .map(|m| format!("config:system.menu.{m}"))
            .collect();
        rupal_cache::invalidate_tags_now(conn, &tags)
            .await
            .map_err(|e| MenuError::Database(e.to_string()))?;
    }
    Ok(counts)
}

/// Writes the rows of a [`crate::rebuild::Plan`]: the new rows are inserted
/// in insert order (`id`, `menu_name`; the database gives the `mlid`), then
/// every changed row is updated and the purged rows are deleted.
async fn write_plan(
    conn: &rupal_database::Connection,
    plan: crate::rebuild::Plan,
    existing: &[MenuTreeRow],
    counts: &mut RebuildCounts,
) -> Result<(), MenuError> {
    let mut rows = plan.rows;
    let mut new: Vec<usize> = (0..rows.len()).filter(|i| rows[*i].mlid < 0).collect();
    new.sort_by_key(|i| std::cmp::Reverse(rows[*i].mlid));
    let mut real: HashMap<i64, i64> = HashMap::new();
    for i in &new {
        let row = &rows[*i];
        let mut q = conn.insert("menu_tree");
        q.fields(&["id", "menu_name"]);
        q.values(vec![
            rupal_database::Value::from(row.link.id.as_str()),
            rupal_database::Value::from(row.link.menu_name.as_str()),
        ]);
        let mlid = conn.execute_insert(&q).await.map_err(db_err)?.unwrap_or(0);
        real.insert(row.mlid, mlid);
        counts.added += 1;
    }
    for r in &mut rows {
        if let Some(m) = real.get(&r.mlid) {
            r.mlid = *m;
        }
        for p in &mut r.p {
            if let Some(m) = real.get(p) {
                *p = *m;
            }
        }
    }
    for r in &rows {
        let before = existing.iter().find(|e| e.mlid == r.mlid);
        if before.is_some_and(|b| row_fields(b) == row_fields(r)) {
            continue;
        }
        let mut q = conn.update("menu_tree");
        q.fields(row_fields(r));
        q.condition("mlid", r.mlid, "=");
        conn.execute_update(&q).await.map_err(db_err)?;
        if before.is_some() {
            counts.updated += 1;
        }
    }
    for id in &plan.purged {
        let mut q = conn.delete("menu_tree");
        q.condition("id", id.as_str(), "=");
        conn.execute_delete(&q).await.map_err(db_err)?;
        counts.removed += 1;
        counts.removed_ids.push(id.clone());
    }
    Ok(())
}

/// `MenuTreeStorage::save()` for one link definition (`addDefinition()` /
/// `updateDefinition()` of a `menu_link_content` link): the
/// row is inserted or updated in place (the mlid is kept), the materialized
/// path comes from the parent row, the parent's `has_children` is updated
/// (`updateParentalStatus()`), and `config:system.menu.<menu>` is
/// invalidated. The subtree of a link whose parent or menu changes moves
/// with it (`moveChildren()`). Returns the
/// mlid.
///
/// # Errors
///
/// [`MenuError::Database`] for a query error.
pub async fn save_link(
    conn: &rupal_database::Connection,
    mut link: MenuLinkDefinition,
) -> Result<i64, MenuError> {
    let rows = load_rows(conn).await?;
    let original = rows.iter().find(|r| r.link.id == link.id).cloned();
    let parent = if link.parent.is_empty() {
        None
    } else {
        rows.iter().find(|r| r.link.id == link.parent).cloned()
    };
    match &parent {
        Some(p) => link.menu_name = p.link.menu_name.clone(),
        None => link.parent = String::new(),
    }
    let mut row = MenuTreeRow {
        mlid: original.as_ref().map_or(0, |r| r.mlid),
        route_param_key: route_param_key(&link.route_parameters),
        discovered: false,
        has_children: original.as_ref().is_some_and(|r| r.has_children),
        depth: 1,
        p: [0; MAX_DEPTH],
        link,
    };
    let tx = conn.start_transaction(None).await.map_err(db_err)?;
    let result = write_row(conn, &mut row, parent.as_ref(), original.as_ref(), &rows).await;
    match result {
        Ok(()) => {
            tx.commit(conn).await.map_err(db_err)?;
            let mut tags = vec![format!("config:system.menu.{}", row.link.menu_name)];
            if let Some(o) = &original
                && o.link.menu_name != row.link.menu_name
            {
                tags.push(format!("config:system.menu.{}", o.link.menu_name));
            }
            rupal_cache::invalidate_tags_now(conn, &tags)
                .await
                .map_err(|e| MenuError::Database(e.to_string()))?;
            Ok(row.mlid)
        }
        Err(e) => {
            let _ = tx.rollback(conn).await;
            Err(e)
        }
    }
}

fn db_err(e: rupal_database::Error) -> MenuError {
    MenuError::Database(e.to_string())
}

async fn write_row(
    conn: &rupal_database::Connection,
    row: &mut MenuTreeRow,
    parent: Option<&MenuTreeRow>,
    original: Option<&MenuTreeRow>,
    rows: &[MenuTreeRow],
) -> Result<(), MenuError> {
    if row.mlid == 0 {
        let fields = row_fields(row);
        let mut q = conn.insert("menu_tree");
        let names: Vec<&str> = fields.iter().map(|(n, _)| n.as_str()).collect();
        q.fields(&names);
        q.values(fields.iter().map(|(_, v)| v.clone()).collect());
        row.mlid = conn.execute_insert(&q).await.map_err(db_err)?.unwrap_or(0);
    }
    match parent {
        Some(p) => {
            row.depth = (p.depth + 1).min(MAX_DEPTH);
            row.p = [0; MAX_DEPTH];
            row.p[..row.depth - 1].copy_from_slice(&p.p[..row.depth - 1]);
            row.p[row.depth - 1] = row.mlid;
        }
        None => {
            row.depth = 1;
            row.p = [0; MAX_DEPTH];
            row.p[0] = row.mlid;
        }
    }
    if let Some(o) = original
        && (row.link.parent != o.link.parent || row.link.menu_name != o.link.menu_name)
    {
        move_children(conn, row, o, rows).await?;
    }
    let mut q = conn.update("menu_tree");
    q.fields(row_fields(row));
    q.condition("mlid", row.mlid, "=");
    conn.execute_update(&q).await.map_err(db_err)?;
    // updateParentalStatus() of the new and the old parent.
    let mut parents = vec![row.link.parent.clone()];
    if let Some(o) = original {
        parents.push(o.link.parent.clone());
    }
    for p in parents.into_iter().filter(|p| !p.is_empty()) {
        update_parental_status(conn, &p).await?;
    }
    Ok(())
}

/// The materialized path and depth of a row of a moved subtree
/// (`moveChildren()`): the moved link's new path, then the row's path below
/// the link's original depth; the depth shifts by the link's.
#[must_use]
pub fn moved_path(
    p: &[i64; MAX_DEPTH],
    depth: usize,
    fields: &MenuTreeRow,
    original: &MenuTreeRow,
) -> ([i64; MAX_DEPTH], usize) {
    let mut out = [0i64; MAX_DEPTH];
    let new_depth = fields.depth.min(MAX_DEPTH);
    out[..new_depth].copy_from_slice(&fields.p[..new_depth]);
    let (mut i, mut j) = (new_depth, original.depth);
    while i < MAX_DEPTH && j < MAX_DEPTH {
        out[i] = p[j];
        i += 1;
        j += 1;
    }
    let shifted = i64::try_from(depth).unwrap_or(0) + i64::try_from(fields.depth).unwrap_or(0)
        - i64::try_from(original.depth).unwrap_or(0);
    (out, usize::try_from(shifted).unwrap_or(0))
}

/// `MenuTreeStorage::moveChildren($fields, $original)`: the rows of the
/// original menu whose path starts with the link's original path (the
/// subtree) get the new menu, path and depth. The link's own row is written
/// by the caller.
async fn move_children(
    conn: &rupal_database::Connection,
    fields: &MenuTreeRow,
    original: &MenuTreeRow,
    rows: &[MenuTreeRow],
) -> Result<(), MenuError> {
    let prefix: Vec<i64> = original.p.iter().copied().take_while(|p| *p != 0).collect();
    for r in rows {
        if r.mlid == original.mlid
            || r.link.menu_name != original.link.menu_name
            || !r.p.starts_with(&prefix)
        {
            continue;
        }
        let (p, depth) = moved_path(&r.p, r.depth, fields, original);
        let mut values: Vec<(String, rupal_database::Value)> = vec![(
            "menu_name".into(),
            rupal_database::Value::from(fields.link.menu_name.as_str()),
        )];
        for (i, v) in p.iter().enumerate() {
            values.push((format!("p{}", i + 1), rupal_database::Value::Int(*v)));
        }
        values.push((
            "depth".into(),
            rupal_database::Value::Int(i64::try_from(depth).unwrap_or(0)),
        ));
        let mut q = conn.update("menu_tree");
        q.fields(values);
        q.condition("mlid", r.mlid, "=");
        conn.execute_update(&q).await.map_err(db_err)?;
    }
    Ok(())
}

/// `MenuTreeStorage::updateParentalStatus()`: `has_children` of a link is
/// whether an enabled link has it as parent.
async fn update_parental_status(
    conn: &rupal_database::Connection,
    parent: &str,
) -> Result<(), MenuError> {
    let count = conn
        .fetch_field(
            "SELECT COUNT(*) FROM {menu_tree} WHERE [parent] = :p AND [enabled] = 1",
            &rupal_database::args![":p" => parent],
        )
        .await
        .map_err(db_err)?
        .and_then(|v| v.as_i64())
        .unwrap_or(0);
    let mut q = conn.update("menu_tree");
    q.fields([(
        "has_children",
        rupal_database::Value::Int(i64::from(count > 0)),
    )]);
    q.condition("id", parent, "=");
    conn.execute_update(&q).await.map_err(db_err)?;
    Ok(())
}

/// `MenuTreeStorage::delete($id)` (`removeDefinition()`): the children
/// are re-attached to the link's parent (each saved, its subtree moved
/// with it), then the row is deleted, the parent's `has_children` updated
/// and `config:system.menu.<menu>` invalidated.
///
/// # Errors
///
/// [`MenuError::Database`] for a query error.
pub async fn delete_link(conn: &rupal_database::Connection, id: &str) -> Result<(), MenuError> {
    let rows = load_rows(conn).await?;
    let Some(row) = rows.iter().find(|r| r.link.id == id).cloned() else {
        return Ok(());
    };
    // loadByProperties(['parent' => $id]): by mlid.
    let mut children: Vec<&MenuTreeRow> = rows.iter().filter(|r| r.link.parent == id).collect();
    children.sort_by_key(|r| r.mlid);
    for child in children {
        let mut link = child.link.clone();
        link.parent.clone_from(&row.link.parent);
        save_link(conn, link).await?;
    }
    let mut q = conn.delete("menu_tree");
    q.condition("mlid", row.mlid, "=");
    conn.execute_delete(&q).await.map_err(db_err)?;
    if !row.link.parent.is_empty() {
        update_parental_status(conn, &row.link.parent).await?;
    }
    rupal_cache::invalidate_tags_now(
        conn,
        &[format!("config:system.menu.{}", row.link.menu_name)],
    )
    .await
    .map_err(|e| MenuError::Database(e.to_string()))?;
    Ok(())
}

#[cfg(test)]
mod move_children_tests {
    use super::*;

    fn row(mlid: i64, depth: usize, p: &[i64]) -> MenuTreeRow {
        let mut path = [0i64; MAX_DEPTH];
        path[..p.len()].copy_from_slice(p);
        MenuTreeRow {
            mlid,
            link: MenuLinkDefinition::new(&format!("l{mlid}")),
            discovered: false,
            has_children: false,
            depth,
            p: path,
            route_param_key: String::new(),
        }
    }

    /// `moveChildren()`: link 2 (path 1/2) moves under 7 (path 5/7): its
    /// grandchild 4 (1/2/3/4) becomes 5/7/2/3/4, one level deeper; moved to
    /// the top (path 2) it becomes 2/3/4.
    #[test]
    fn subtree_paths_follow_the_moved_link() {
        let original = row(2, 2, &[1, 2]);
        let deeper = row(2, 3, &[5, 7, 2]);
        let grandchild = row(4, 4, &[1, 2, 3, 4]);
        let (p, depth) = moved_path(&grandchild.p, grandchild.depth, &deeper, &original);
        assert_eq!(&p[..6], &[5, 7, 2, 3, 4, 0]);
        assert_eq!(depth, 5);
        let top = row(2, 1, &[2]);
        let (p, depth) = moved_path(&grandchild.p, grandchild.depth, &top, &original);
        assert_eq!(&p[..4], &[2, 3, 4, 0]);
        assert_eq!(depth, 3);
    }
}
