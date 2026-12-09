//! Local tasks (`plugin.manager.menu.local_task`, `*.links.task.yml`) and
//! local actions (`plugin.manager.menu.local_action`, `*.links.action.yml`).
//!
//! Derivers: `system` and `block` `ThemeLocalTask` are ported. The
//! derivatives of modules that Rupal does not have yet (field_ui,
//! layout_builder, views, the entity version history and bundle permission
//! derivers) are declared in `derived_data.rs` (drafted from the reference
//! site) with the alters of those modules applied, and
//! replace their base definitions in place.

use rupal_php_compat::{PhpArray, Value};

use crate::MenuError;
use crate::derived_data::DERIVED;
use crate::links::{Extension, LinkKind, declared_definitions, translatable};
use crate::title::{Title, php_string};

/// A local task definition after `processDefinition()`.
#[derive(Debug, Clone, PartialEq)]
pub struct LocalTaskDefinition {
    /// Plugin ID.
    pub id: String,
    /// `route_name`.
    pub route_name: String,
    /// `route_parameters`.
    pub route_parameters: PhpArray,
    /// `title`.
    pub title: Title,
    /// `base_route`.
    pub base_route: String,
    /// `parent_id`.
    pub parent_id: Option<String>,
    /// `weight` (`NULL`: 0, or -10 for the tab of the base route).
    pub weight: Option<f64>,
    /// `options`.
    pub options: PhpArray,
    /// `class`.
    pub class: String,
    /// `provider`.
    pub provider: String,
}

impl LocalTaskDefinition {
    /// `LocalTaskDefault::getWeight()`.
    pub fn weight(&self) -> i64 {
        match self.weight {
            #[allow(clippy::cast_possible_truncation)]
            Some(w) => w as i64,
            None if self.base_route == self.route_name => -10,
            None => 0,
        }
    }

    /// The weight as `#weight` (PHP keeps a float weight).
    pub fn weight_value(&self) -> Value {
        match self.weight {
            #[allow(clippy::cast_possible_truncation)]
            Some(w) if w.fract() == 0.0 => Value::Int(w as i64),
            Some(w) => Value::Float(w),
            None => Value::Int(self.weight()),
        }
    }

    fn from_array(id: &str, provider: &str, a: &PhpArray, title: Option<Title>) -> Self {
        let s = |k: &str| a.get(k).map(php_string).unwrap_or_default();
        Self {
            id: id.to_owned(),
            route_name: s("route_name"),
            route_parameters: a
                .get("route_parameters")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default(),
            title: title.unwrap_or_else(|| Title::Plain(s("title"))),
            base_route: s("base_route"),
            parent_id: a
                .get("parent_id")
                .filter(|v| !matches!(v, Value::Null))
                .map(php_string),
            weight: a.get("weight").and_then(num),
            options: a
                .get("options")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default(),
            class: a
                .get("class")
                .map(|c| php_string(c).trim_start_matches('\\').to_owned())
                .unwrap_or_else(|| "Drupal\\Core\\Menu\\LocalTaskDefault".into()),
            provider: if a.contains_key("provider") {
                s("provider")
            } else {
                provider.to_owned()
            },
        }
    }
}

fn num(v: &Value) -> Option<f64> {
    match v {
        #[allow(clippy::cast_precision_loss)]
        Value::Int(i) => Some(*i as f64),
        Value::Float(f) => Some(*f),
        Value::String(s) => String::from_utf8_lossy(s).trim().parse().ok(),
        _ => None,
    }
}

/// A local action definition.
#[derive(Debug, Clone, PartialEq)]
pub struct LocalActionDefinition {
    /// Plugin ID.
    pub id: String,
    /// `route_name`.
    pub route_name: String,
    /// `route_parameters`.
    pub route_parameters: PhpArray,
    /// `title`.
    pub title: Title,
    /// `weight`.
    pub weight: Option<f64>,
    /// `options`.
    pub options: PhpArray,
    /// `appears_on`.
    pub appears_on: Vec<String>,
    /// `class`.
    pub class: String,
    /// `provider`.
    pub provider: String,
}

impl LocalActionDefinition {
    fn from_array(id: &str, provider: &str, a: &PhpArray, title: Option<Title>) -> Self {
        let s = |k: &str| a.get(k).map(php_string).unwrap_or_default();
        Self {
            id: id.to_owned(),
            route_name: s("route_name"),
            route_parameters: a
                .get("route_parameters")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default(),
            title: title.unwrap_or_else(|| Title::Plain(s("title"))),
            weight: a.get("weight").and_then(num),
            options: a
                .get("options")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default(),
            appears_on: a
                .get("appears_on")
                .and_then(Value::as_array)
                .map(|l| l.iter().map(|(_, v)| php_string(v)).collect())
                .unwrap_or_default(),
            class: a
                .get("class")
                .map(|c| php_string(c).trim_start_matches('\\').to_owned())
                .unwrap_or_else(|| "Drupal\\Core\\Menu\\LocalActionDefault".into()),
            provider: if a.contains_key("provider") {
                s("provider")
            } else {
                provider.to_owned()
            },
        }
    }
}

/// An installed theme (for the theme derivers).
#[derive(Debug, Clone)]
pub struct ThemeInfo {
    /// Machine name.
    pub name: String,
    /// `info['name']`.
    pub label: String,
    /// `ThemeHandler::hasUi()`.
    pub has_ui: bool,
}

/// Recorded derivative definitions of a base plugin ID: `(id, array)`.
fn recorded(kind: &str, base: &str) -> Result<Option<Vec<(String, PhpArray)>>, MenuError> {
    let Some(list) = DERIVED
        .get(kind)
        .and_then(|k| k.get(base))
        .filter(|l| l.is_array())
    else {
        return Ok(None);
    };
    Ok(Some(
        list.to_array()
            .iter()
            .filter_map(|(k, v)| {
                Some((
                    String::from_utf8_lossy(&k.to_php_string()).into_owned(),
                    v.as_array()?.clone(),
                ))
            })
            .collect(),
    ))
}

/// A recorded title: `{"__translatable": s, "context": c}` or a string.
fn recorded_title(a: &mut PhpArray) -> Option<Title> {
    match a.remove("title")? {
        Value::Array(t) => Some(Title::Translatable {
            string: t.get("__translatable").map(php_string).unwrap_or_default(),
            context: t.get("context").map(php_string).filter(|c| !c.is_empty()),
        }),
        other => Some(Title::Plain(php_string(&other))),
    }
}

/// The `class` prefix of the placeholder definitions of an unported deriver.
const UNPORTED_CLASS: &str = "rupal:unported:";

/// The base routes (`*` is any text) that the tasks of an unported deriver
/// can attach to: any route. (The content_translation, content_moderation
/// and config_translation derivers are ported.)
fn unported_base_routes(_deriver: &str) -> &'static [&'static str] {
    &["*"]
}

/// `LocalTaskManager::getDefinitions()`.
///
/// # Errors
///
/// [`MenuError`] for invalid YAML. A deriver that is neither ported nor
/// recorded gives placeholders ([`LocalTaskManager::unported_for`]).
pub fn local_task_definitions(
    extensions: &[Extension],
    themes: &[ThemeInfo],
    default_theme: &str,
) -> Result<Vec<LocalTaskDefinition>, MenuError> {
    let mut out: Vec<LocalTaskDefinition> = Vec::new();
    for (provider, id, mut a) in declared_definitions(extensions, LinkKind::Task) {
        let title = translatable(&mut a, "title", "title_context");
        let Some(deriver) = a.get("deriver").map(php_string) else {
            out.push(LocalTaskDefinition::from_array(&id, &provider, &a, title));
            continue;
        };
        let base = LocalTaskDefinition::from_array(&id, &provider, &a, title);
        match deriver.trim_start_matches('\\') {
            "Drupal\\system\\Plugin\\Derivative\\ThemeLocalTask" => {
                for t in themes.iter().filter(|t| t.has_ui) {
                    let mut d = base.clone();
                    d.id = format!("{id}:{}", t.name);
                    d.title = Title::Plain(t.label.clone());
                    let mut p = PhpArray::new();
                    p.insert("theme", Value::str(&t.name));
                    d.route_parameters = p;
                    out.push(d);
                }
            }
            "Drupal\\block\\Plugin\\Derivative\\ThemeLocalTask" => {
                for t in themes {
                    let mut d = base.clone();
                    d.id = format!("{id}:{}", t.name);
                    if t.has_ui {
                        d.title = Title::Plain(t.label.clone());
                        let mut p = PhpArray::new();
                        p.insert("theme", Value::str(&t.name));
                        d.route_parameters = p;
                    }
                    if t.name == default_theme {
                        d.route_name = base.parent_id.clone().unwrap_or_default();
                        d.weight = Some(-10.0);
                        d.route_parameters = PhpArray::new();
                    }
                    if t.has_ui || t.name == default_theme {
                        out.push(d);
                    }
                }
            }
            // media DynamicLocalTasks with
            // `media.settings:standalone_url` FALSE (the default; the
            // standalone `View` and `Edit` tabs are not derived).
            "Drupal\\media\\Plugin\\Derivative\\DynamicLocalTasks" => {
                for (route, label, weight) in [
                    ("entity.media.canonical", "Edit", 1.0),
                    ("entity.media.delete_form", "Delete", 10.0),
                ] {
                    let mut d = base.clone();
                    d.id = format!("{id}:{route}");
                    d.route_name = route.to_owned();
                    d.title = Title::t(label);
                    d.base_route = "entity.media.canonical".to_owned();
                    d.weight = Some(weight);
                    out.push(d);
                }
            }
            // content_translation ContentTranslationLocalTasks: a "Translate" tab on the canonical page of each
            // supported entity type (translatable, with a canonical link
            // template), in entity type ID order (recorded on umami:
            // block_content, media, menu_link_content, node, taxonomy_term,
            // user). The overview routes come from rupal-module-content-translation.
            "Drupal\\content_translation\\Plugin\\Derivative\\ContentTranslationLocalTasks" => {
                for (entity_type, module) in [
                    ("block_content", "block_content"),
                    ("comment", "comment"),
                    ("media", "media"),
                    ("menu_link_content", "menu_link_content"),
                    ("node", "node"),
                    ("taxonomy_term", "taxonomy"),
                    ("user", "user"),
                ] {
                    if !extensions.iter().any(|e| e.name == module) {
                        continue;
                    }
                    let route = format!("entity.{entity_type}.content_translation_overview");
                    let mut d = base.clone();
                    d.id = format!("{id}:{route}");
                    d.route_name = route;
                    d.base_route = format!("entity.{entity_type}.canonical");
                    d.title = Title::t("Translate");
                    out.push(d);
                }
            }
            // content_moderation DynamicLocalTasks:
            // the "Moderated content" tab under `system.admin_content` (its
            // route always exists while the module is enabled), then a
            // "Latest version" tab for each entity type that can be
            // moderated and has a `latest-version` link template (recorded
            // on a standard site: block_content, node, taxonomy_term).
            "Drupal\\content_moderation\\Plugin\\Derivative\\DynamicLocalTasks" => {
                let mut d = base.clone();
                d.id = format!("{id}:content_moderation.moderated_content");
                d.route_name = "content_moderation.admin_moderated_content".into();
                d.title = Title::t("Moderated content");
                d.parent_id = Some("system.admin_content".into());
                d.base_route = String::new();
                d.weight = Some(1.0);
                out.push(d);
                for (entity_type, module) in [
                    ("block_content", "block_content"),
                    ("node", "node"),
                    ("taxonomy_term", "taxonomy"),
                ] {
                    if !extensions.iter().any(|e| e.name == module) {
                        continue;
                    }
                    let mut d = base.clone();
                    d.id = format!("{id}:{entity_type}.latest_version_tab");
                    d.route_name = format!("entity.{entity_type}.latest_version");
                    d.title = Title::t("Latest version");
                    d.base_route = format!("entity.{entity_type}.canonical");
                    d.weight = Some(1.0);
                    out.push(d);
                }
            }
            // config_translation ConfigTranslationLocalTasks: the simple config mappers that Rupal ports, in
            // the mapper manager's order, then the field and config entity
            // mappers of `configTranslationInfo()`
            // ([`crate::config_translation::CONFIG_ENTITY_MAPPERS`]) of the
            // enabled modules. The title is
            // ConfigTranslationLocalTask::getTitle() ("Translate @type_name",
            // the lower-case type label; untranslated).
            "Drupal\\config_translation\\Plugin\\Derivative\\ConfigTranslationLocalTasks" => {
                let mut push = |route: String, base_route: String, title: String| {
                    let mut d = base.clone();
                    d.id = format!("{id}:{route}");
                    d.route_name = route;
                    d.base_route = base_route;
                    d.title = Title::Plain(title);
                    d.class = "\\Drupal\\config_translation\\Plugin\\Menu\\LocalTask\\ConfigTranslationLocalTask".to_owned();
                    out.push(d);
                };
                for (base_route, type_name) in [
                    ("system.site_maintenance_mode", "system maintenance"),
                    ("system.site_information_settings", "system information"),
                    ("entity.user.admin_form", "account settings"),
                ] {
                    push(
                        format!("config_translation.item.overview.{base_route}"),
                        base_route.to_owned(),
                        format!("Translate {type_name}"),
                    );
                }
                for m in crate::config_translation::CONFIG_ENTITY_MAPPERS {
                    if m.enabled(|module| extensions.iter().any(|e| e.name == module)) {
                        push(m.overview_route_name(), m.base_route_name(), m.tab_title());
                    }
                }
            }
            other => match recorded("local_tasks", &id)? {
                Some(list) => {
                    for (did, mut arr) in list {
                        let title = recorded_title(&mut arr);
                        out.push(LocalTaskDefinition::from_array(
                            &did, &provider, &arr, title,
                        ));
                    }
                    // The Field UI tabs of the workspace entity type
                    // (workspaces is not enabled on the recorded reference
                    // site; recorded on the workspaces scratch site).
                    if id == "field_ui.fields" && extensions.iter().any(|e| e.name == "workspaces")
                    {
                        let base_route = "entity.workspace.collection";
                        for (key, route, title, parent, weight) in [
                            (
                                "overview",
                                "entity.workspace.field_ui_fields",
                                Title::t("Manage fields"),
                                None,
                                Some(1.0),
                            ),
                            (
                                "form_display_overview",
                                "entity.entity_form_display.workspace.default",
                                Title::t("Manage form display"),
                                None,
                                Some(2.0),
                            ),
                            (
                                "display_overview",
                                "entity.entity_view_display_overview.workspace",
                                Title::t("Manage display"),
                                None,
                                Some(3.0),
                            ),
                            (
                                "field_edit",
                                "entity.field_config.workspace_field_edit_form",
                                Title::t("Edit"),
                                None,
                                None,
                            ),
                            (
                                "field_form_display_default",
                                "entity.entity_form_display.workspace.default",
                                Title::Plain("Default".into()),
                                Some("form_display_overview"),
                                Some(-1.0),
                            ),
                            (
                                "field_display_overview",
                                "entity.entity_view_display_overview.workspace",
                                Title::Plain("Overview".into()),
                                Some("display_overview"),
                                Some(-2.0),
                            ),
                            (
                                "field_display_default",
                                "entity.entity_view_display.workspace.default",
                                Title::Plain("Default".into()),
                                Some("display_overview"),
                                Some(-1.0),
                            ),
                        ] {
                            let mut d = base.clone();
                            d.id = format!("{id}:{key}_workspace");
                            d.route_name = route.into();
                            d.title = title;
                            d.base_route = if key == "field_edit" {
                                route.into()
                            } else {
                                base_route.into()
                            };
                            d.parent_id = parent.map(|p| format!("{id}:{p}_workspace"));
                            d.weight = weight;
                            out.push(d);
                        }
                    }
                    // The media version history tab (media is not enabled
                    // on the recorded reference site).
                    if id == "entity.version_history"
                        && extensions.iter().any(|e| e.name == "media")
                    {
                        let mut d = base.clone();
                        d.id = format!("{id}:media.version_history");
                        d.route_name = "entity.media.version_history".into();
                        d.title = Title::t("Revisions");
                        d.base_route = "entity.media.canonical".into();
                        d.weight = Some(20.0);
                        out.push(d);
                    }
                }
                // An unported deriver: placeholders for the base routes
                // its tasks can attach to; the pages of those routes answer
                // 501 (LocalTaskManager::unported_for()).
                None if extensions.iter().any(|e| e.name == provider) => {
                    for pattern in unported_base_routes(other) {
                        let mut d = base.clone();
                        d.id = format!("{id}:*");
                        d.class = format!("{UNPORTED_CLASS}{other}");
                        d.route_name = String::new();
                        d.parent_id = None;
                        d.base_route = (*pattern).to_owned();
                        out.push(d);
                    }
                }
                None => {}
            },
        }
    }
    // LocalTaskManager::getDefinitions(): micro weights.
    let mut count = 0.0_f64;
    for d in &mut out {
        if let Some(w) = d.weight.as_mut() {
            *w += count * 1e-6;
            count += 1.0;
        }
    }
    Ok(out)
}

/// `LocalActionManager::getDefinitions()`.
///
/// # Errors
///
/// As [`local_task_definitions`].
pub fn local_action_definitions(
    extensions: &[Extension],
) -> Result<Vec<LocalActionDefinition>, MenuError> {
    let mut out = Vec::new();
    for (provider, id, mut a) in declared_definitions(extensions, LinkKind::Action) {
        let title = translatable(&mut a, "title", "title_context");
        let Some(deriver) = a.get("deriver").map(php_string) else {
            out.push(LocalActionDefinition::from_array(&id, &provider, &a, title));
            continue;
        };
        match recorded("local_actions", &id)? {
            Some(list) => {
                for (did, mut arr) in list {
                    let title = recorded_title(&mut arr);
                    out.push(LocalActionDefinition::from_array(
                        &did, &provider, &arr, title,
                    ));
                }
            }
            None => {
                return Err(MenuError::NotImplemented(format!(
                    "local action deriver {deriver}"
                )));
            }
        }
    }
    Ok(out)
}

/// One local task of the current route (`getLocalTasksForRoute()` +
/// `getTasksBuild()`, without access and title rendering).
#[derive(Debug, Clone, PartialEq)]
pub struct LocalTask {
    /// The definition.
    pub definition: LocalTaskDefinition,
    /// `getRouteParameters()`.
    pub route_parameters: PhpArray,
    /// `#active`.
    pub active: bool,
    /// `setActive()` was called: a child of this tab is the current route
    /// (`getOptions()` then adds the class `is-active`).
    pub set_active: bool,
}

/// The local tasks by level for a route.
#[derive(Debug, Clone, Default)]
pub struct LocalTaskManager {
    definitions: Vec<LocalTaskDefinition>,
    /// The base route patterns of unported derivers: (pattern, deriver).
    unported: Vec<(String, String)>,
}

impl LocalTaskManager {
    /// The manager over the definitions (placeholders of unported derivers
    /// are kept apart).
    pub fn new(definitions: Vec<LocalTaskDefinition>) -> Self {
        let (placeholders, definitions): (Vec<_>, Vec<_>) = definitions
            .into_iter()
            .partition(|d| d.class.starts_with(UNPORTED_CLASS));
        Self {
            definitions,
            unported: placeholders
                .into_iter()
                .map(|d| {
                    let deriver = d.class.trim_start_matches(UNPORTED_CLASS).to_owned();
                    (d.base_route, deriver)
                })
                .collect(),
        }
    }

    /// The unported deriver whose tasks may belong to the tabs of
    /// `route_name` (a base route of the route's own tasks matches one of
    /// the deriver's patterns), if any: those tabs cannot be built.
    pub fn unported_for(&self, route_name: &str) -> Option<&str> {
        if self.unported.is_empty() {
            return None;
        }
        let mut base_routes: Vec<String> = Vec::new();
        for d in self
            .definitions
            .iter()
            .filter(|d| d.route_name == route_name)
        {
            let mut base = d.base_route.clone();
            if let Some(pid) = d.parent_id.as_deref().filter(|p| !p.is_empty())
                && let Some(parent) = self.definitions.iter().find(|p| p.id == pid)
            {
                base.clone_from(&parent.base_route);
            }
            base_routes.push(base);
        }
        self.unported.iter().find_map(|(pattern, deriver)| {
            base_routes
                .iter()
                .any(|b| wildcard(b.as_bytes(), pattern.as_bytes()))
                .then_some(deriver.as_str())
        })
    }

    /// The definitions.
    pub fn definitions(&self) -> &[LocalTaskDefinition] {
        &self.definitions
    }

    /// `getLocalTasksForRoute()` + the route parameters and the active flag
    /// of `getTasksBuild()`: tasks per level, in definition order.
    ///
    /// `route_variables` returns the path variables of a route (for
    /// `LocalTaskDefault::getRouteParameters()`); `raw` are the raw
    /// parameters of the current route match.
    pub fn tasks(
        &self,
        route_name: &str,
        raw: &PhpArray,
        route_variables: &dyn Fn(&str) -> Vec<String>,
    ) -> Vec<Vec<LocalTask>> {
        let mut defs = self.definitions.clone();
        // Fill in the base_route from the parent.
        let mut base_routes: Vec<String> = Vec::new();
        let mut parents: Vec<String> = Vec::new();
        for i in 0..defs.len() {
            if let Some(pid) = defs[i].parent_id.clone()
                && !pid.is_empty()
                && let Some(parent) = defs.iter().find(|d| d.id == pid)
            {
                defs[i].base_route = parent.base_route.clone();
            }
            let d = &defs[i];
            if d.route_name == route_name {
                if !d.base_route.is_empty() && !base_routes.contains(&d.base_route) {
                    base_routes.push(d.base_route.clone());
                }
                parents.push(d.id.clone());
                if let Some(p) = &d.parent_id
                    && !p.is_empty()
                {
                    parents.push(p.clone());
                }
            }
        }
        let mut children: Vec<(String, Vec<LocalTaskDefinition>)> = Vec::new();
        if !base_routes.is_empty() {
            for d in &defs {
                let top = d.parent_id.as_deref().is_none_or(str::is_empty);
                if base_routes.contains(&d.base_route)
                    && (top || parents.contains(d.parent_id.as_ref().unwrap_or(&String::new())))
                {
                    let key = if top {
                        format!("> {}", d.base_route)
                    } else {
                        d.parent_id.clone().unwrap_or_default()
                    };
                    match children.iter_mut().find(|(k, _)| *k == key) {
                        Some((_, l)) => l.push(d.clone()),
                        None => children.push((key, vec![d.clone()])),
                    }
                }
            }
        }
        let mut levels: Vec<Vec<LocalTask>> = Vec::new();
        for base in &base_routes {
            let mut level = 0;
            let mut next = Some(format!("> {base}"));
            while let Some(parent) = next.take() {
                let list = children
                    .iter()
                    .find(|(k, _)| *k == parent)
                    .map(|(_, l)| l.clone())
                    .unwrap_or_default();
                for d in list {
                    let set_active = parents.contains(&d.id) && route_name != d.route_name;
                    if children.iter().any(|(k, _)| *k == d.id) {
                        next = Some(d.id.clone());
                    }
                    let params = task_route_parameters(&d, raw, route_variables);
                    let active =
                        set_active || (route_name == d.route_name && params_match(&params, raw));
                    while levels.len() <= level {
                        levels.push(Vec::new());
                    }
                    // A plugin appears once per level (`$instances[$level][$plugin_id]`).
                    if let Some(slot) = levels[level].iter_mut().find(|t| t.definition.id == d.id) {
                        *slot = LocalTask {
                            definition: d,
                            route_parameters: params,
                            active,
                            set_active,
                        };
                    } else {
                        levels[level].push(LocalTask {
                            definition: d,
                            route_parameters: params,
                            active,
                            set_active,
                        });
                    }
                }
                level += 1;
            }
        }
        levels
    }
}

/// `LocalTaskDefault::getRouteParameters()`: the definition's parameters,
/// plus each path variable of the task route from the raw parameters.
fn task_route_parameters(
    d: &LocalTaskDefinition,
    raw: &PhpArray,
    route_variables: &dyn Fn(&str) -> Vec<String>,
) -> PhpArray {
    let mut out = d.route_parameters.clone();
    for name in route_variables(&d.route_name) {
        if out.contains_key(name.as_str()) {
            continue;
        }
        if let Some(v) = raw.get(name.as_str()) {
            out.insert(name.as_str(), v.clone());
        }
    }
    out
}

/// `LocalTaskManager::isRouteActive()` for the current route: every task
/// parameter equals the raw parameter of the same name.
fn params_match(params: &PhpArray, raw: &PhpArray) -> bool {
    params.iter().all(|(k, v)| {
        raw.get(k.clone())
            .is_some_and(|r| php_string(r) == php_string(v))
    })
}

/// `LocalActionManager::getActionsForRoute()` without access: the actions
/// that appear on the route.
pub fn actions_for_route<'a>(
    definitions: &'a [LocalActionDefinition],
    route_name: &str,
) -> Vec<&'a LocalActionDefinition> {
    definitions
        .iter()
        .filter(|d| d.appears_on.iter().any(|r| r == route_name))
        .collect()
}

/// `*` matches any text.
fn wildcard(text: &[u8], pattern: &[u8]) -> bool {
    match pattern.split_first() {
        None => text.is_empty(),
        Some((b'*', rest)) => (0..=text.len()).any(|i| wildcard(&text[i..], rest)),
        Some((c, rest)) => text.first() == Some(c) && wildcard(&text[1..], rest),
    }
}

#[cfg(test)]
mod unported_tests {
    use super::*;

    fn task(id: &str, route: &str, base: &str) -> LocalTaskDefinition {
        LocalTaskDefinition {
            id: id.into(),
            route_name: route.into(),
            route_parameters: PhpArray::new(),
            title: Title::Plain(id.into()),
            base_route: base.into(),
            parent_id: None,
            weight: None,
            options: PhpArray::new(),
            class: String::new(),
            provider: "x".into(),
        }
    }

    #[test]
    fn unported_derivers_fail_only_the_routes_they_can_reach() {
        let mut translate = task(
            "content_translation.local_tasks:*",
            "",
            "entity.*.canonical",
        );
        translate.class = format!(
            "{UNPORTED_CLASS}Drupal\\content_translation\\Plugin\\Derivative\\ContentTranslationLocalTasks"
        );
        let m = LocalTaskManager::new(vec![
            task(
                "entity.node.canonical",
                "entity.node.canonical",
                "entity.node.canonical",
            ),
            task(
                "entity.node.edit_form",
                "entity.node.edit_form",
                "entity.node.canonical",
            ),
            task("user.login", "user.login", "user.page"),
            translate,
        ]);
        assert_eq!(m.definitions().len(), 3);
        assert!(
            m.unported_for("entity.node.edit_form")
                .is_some_and(|d| d.ends_with("ContentTranslationLocalTasks"))
        );
        assert!(m.unported_for("entity.node.canonical").is_some());
        assert_eq!(m.unported_for("user.login"), None);
        assert_eq!(m.unported_for("view.frontpage.page_1"), None);
    }

    /// ConfigTranslationLocalTasks: the "Translate <type>" tab of each
    /// config entity and field mapper of the enabled modules, beside the
    /// type's own tabs; no placeholder left.
    #[test]
    fn config_translation_derives_the_config_entity_mapper_tabs() {
        let exts: Vec<crate::Extension> =
            ["system", "user", "node", "field_ui", "config_translation"]
                .iter()
                .map(|n| crate::Extension::declared(n))
                .collect();
        let defs = local_task_definitions(&exts, &[], "rupal_admin").unwrap();
        let find = |route: &str| defs.iter().find(|d| d.route_name == route);
        let node_type = find("entity.node_type.config_translation_overview").unwrap();
        assert_eq!(node_type.base_route, "entity.node_type.edit_form");
        assert_eq!(node_type.title.text(), "Translate content type");
        let fields = find("entity.field_config.config_translation_overview.node").unwrap();
        assert_eq!(
            fields.base_route,
            "entity.field_config.node_field_edit_form"
        );
        assert_eq!(fields.title.text(), "Translate content fields");
        assert!(find("entity.user_role.config_translation_overview").is_some());
        // Not enabled: no mapper.
        assert!(find("entity.media_type.config_translation_overview").is_none());
        assert!(find("entity.view.config_translation_overview").is_none());
        let m = LocalTaskManager::new(defs);
        assert_eq!(m.unported_for("entity.node_type.edit_form"), None);
        let variables = |r: &str| -> Vec<String> {
            if r.starts_with("entity.node_type.") {
                vec!["node_type".into()]
            } else {
                Vec::new()
            }
        };
        let mut raw = PhpArray::new();
        raw.insert("node_type", rupal_php_compat::Value::str("article"));
        let tabs = m.tasks("entity.node_type.edit_form", &raw, &variables);
        assert!(
            tabs[0]
                .iter()
                .any(|t| t.definition.route_name == "entity.node_type.config_translation_overview"),
            "{tabs:?}"
        );
    }
}
