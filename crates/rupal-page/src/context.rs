//! The facts of one HTML page request: the request, the account, the route
//! match, the active theme and the config objects the page needs.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use rupal_menu::tasks::{LocalActionDefinition, LocalTaskManager};
use rupal_menu::tree::LinkContext;
use rupal_menu::{MenuTreeStorage, RouteAccessChecker};
use rupal_php_compat::{PhpArray, Value};

use crate::error::PageError;

/// The current user (`AccountInterface`) as far as page assembly needs it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PageAccount {
    /// `id()`.
    pub uid: u64,
    /// `getRoles()` (with `anonymous`/`authenticated`).
    pub roles: Vec<String>,
    /// The permissions of the roles.
    pub permissions: BTreeSet<String>,
    /// An admin role or uid 1 (`hasPermission()` is always TRUE).
    pub is_admin: bool,
}

impl PageAccount {
    /// `isAuthenticated()`.
    pub fn is_authenticated(&self) -> bool {
        self.uid > 0
    }

    /// `hasPermission()`.
    pub fn has_permission(&self, permission: &str) -> bool {
        self.is_admin || self.permissions.contains(permission)
    }
}

/// The request facts of one page.
#[derive(Debug, Clone, Default)]
pub struct PageRequest {
    /// The path info of the main request (`/does-not-exist`): the current
    /// path (`path.current`) of the page, also for exception sub-requests.
    pub path: String,
    /// The query of the main request (`$request->query->all()`).
    pub query: Vec<(String, String)>,
    /// The route of the main request, if it matched (`system.admin`); `None`
    /// for a 404.
    pub main_route: Option<String>,
    /// `Url::fromRouteMatch($main_route_match)->getInternalPath()`.
    pub main_internal_path: String,
    /// `AdminContext::isAdminRoute()` of the main route.
    pub main_is_admin: bool,
    /// The route that renders the content (`system.404` in an exception
    /// sub-request; the main route otherwise).
    pub route: String,
    /// The path of `route` (`/system/404`): `<current>` in the sub-request.
    pub route_path: String,
    /// `AdminContext::isAdminRoute()` of `route`.
    pub route_is_admin: bool,
    /// `redirect.destination->get()` of the page (`/` for a 404 of an
    /// unrouted path, else the current path with its query).
    pub destination: String,
    /// The HTTP host (`rupal-ref.ddev.site`).
    pub host: String,
    /// `Request::getHttpHost()`: the host with a non-default port
    /// (`127.0.0.1:8088`); empty when unknown (then `host` is used).
    pub http_host: String,
    /// `path.matcher->isFrontPage()`.
    pub is_front: bool,
    /// The page title (`title_resolver->getTitle()` of the route, or the
    /// main content's `#title`; set by `prepare_page()`): umami's
    /// breadcrumb prints it.
    pub title: Option<Value>,
    /// The results of the [`crate::render::PagePreload`] steps of the page
    /// (name => value), run before the main content renders: what a
    /// synchronous preprocess callback needs from the database (umami's
    /// related recipes).
    pub preloaded: Vec<(String, Value)>,
    /// The response status (200, 403, 404).
    pub status: u16,
    /// The raw route parameters of the main route (`node` => `1`).
    pub raw_parameters: Vec<(String, String)>,
    /// The upcast route parameters (`RouteMatch::getParameter()`): the
    /// entity objects that the controller loaded (`node` => the node).
    pub parameters: Vec<(String, Value)>,
    /// The string defaults of the content route (`_entity_view` =>
    /// `node.full`, `_title_callback`, ...).
    pub route_defaults: Vec<(String, String)>,
    /// The request facts of the BigPipe placeholder strategy (session
    /// cookie, `big_pipe_nojs` cookie, method, `_no_big_pipe`); the default
    /// turns BigPipe off.
    pub big_pipe: rupal_render::placeholder::BigPipeRequest,
    /// The negotiated languages.
    pub language: crate::language::PageLanguage,
    /// Query values set on the main request with `$request->query->set()`
    /// (typed; they replace the parsed value in `currentQuery`).
    pub query_set: Vec<(String, Value)>,
    /// `Request::getPathInfo()` of the main request, before the inbound
    /// path processors (`/de/does-not-exist`): `path.current` of an
    /// exception sub-request.
    pub path_info: String,
    /// The published path aliases of the site (`path.alias_manager`;
    /// `None`: the `path_alias` module is off). The outbound processor is in
    /// `language.outbound` already.
    pub aliases: Option<std::sync::Arc<crate::path_alias::AliasMap>>,
}

impl PageRequest {
    /// `AliasManager::getAliasByPath($path)` in the URL language.
    pub fn alias_by_path<'a>(&'a self, path: &'a str) -> &'a str {
        match &self.aliases {
            Some(a) => a.alias_by_path(path, &self.language.url),
            None => path,
        }
    }
}

/// `$request->query->all()`: the query pairs parsed like PHP's
/// `parse_str()` (`a[]=1&a[]=2` is the list `a => [1, 2]`).
#[must_use]
pub fn query_array(pairs: &[(String, String)]) -> PhpArray {
    let raw: Vec<String> = pairs
        .iter()
        .map(|(k, v)| {
            format!(
                "{}={}",
                rupal_component::php::rawurlencode(k.as_bytes()),
                rupal_component::php::rawurlencode(v.as_bytes())
            )
        })
        .collect();
    rupal_component::php::parse_str(raw.join("&").as_bytes())
}

impl PageRequest {
    /// `$request->query->all()` ([`query_array`]).
    #[must_use]
    pub fn query_array(&self) -> PhpArray {
        query_array(&self.query)
    }

    /// `RouteMatch::getRawParameter()`.
    pub fn raw_parameter(&self, name: &str) -> Option<&str> {
        self.raw_parameters
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.as_str())
    }

    /// A string default of the content route.
    pub fn route_default(&self, name: &str) -> Option<&str> {
        self.route_defaults
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.as_str())
    }
}

/// Config objects (name => data) and state values the page reads, loaded
/// before page assembly so that block plugins, hooks and preprocess
/// callbacks stay synchronous.
#[derive(Debug, Clone, Default)]
pub struct PageConfig {
    /// Config objects by name.
    pub objects: BTreeMap<String, PhpArray>,
    /// `asset.query_string` (state `asset.css_js_query_string`).
    pub asset_query_string: String,
    /// `$settings['hash_salt']` (image style tokens, `Settings::getHashSalt()`).
    pub hash_salt: String,
    /// The private key (state `system.private_key`), empty when unknown.
    pub private_key: String,
    /// The URL of `assets://` without a trailing slash
    /// (`/sites/default/files`): aggregate URLs.
    pub assets_url: String,
}

impl PageConfig {
    /// A config object (empty when missing, like `ConfigFactory::get()`).
    pub fn get(&self, name: &str) -> Option<&PhpArray> {
        self.objects.get(name)
    }

    /// A value at a key path (`$config->get('a.b')`).
    pub fn value(&self, name: &str, path: &[&str]) -> Option<&Value> {
        let mut v = self.objects.get(name)?.get(*path.first()?)?;
        for k in &path[1..] {
            v = v.as_array()?.get(*k)?;
        }
        Some(v)
    }

    /// A string value at a key path.
    pub fn string(&self, name: &str, path: &[&str]) -> Option<String> {
        self.value(name, path).and_then(|v| match v {
            Value::String(s) => Some(String::from_utf8_lossy(s).into_owned()),
            Value::Int(i) => Some(i.to_string()),
            _ => None,
        })
    }

    /// The config objects whose names start with `prefix`.
    pub fn with_prefix<'a>(
        &'a self,
        prefix: &'a str,
    ) -> impl Iterator<Item = (&'a String, &'a PhpArray)> + 'a {
        self.objects
            .range(prefix.to_owned()..)
            .take_while(move |(k, _)| k.starts_with(prefix))
    }
}

/// The menu system of one request (rupal-menu): the `menu_tree` rows, the
/// route access of the current user, local task and action definitions.
#[derive(Clone)]
pub struct MenuContext {
    /// The `menu_tree` rows.
    pub storage: Arc<MenuTreeStorage>,
    /// `AccessManager::checkNamedRoute()` for the current user.
    pub access: Arc<dyn RouteAccessChecker>,
    /// `plugin.manager.menu.local_task`.
    pub tasks: Arc<LocalTaskManager>,
    /// `plugin.manager.menu.local_action` definitions.
    pub actions: Arc<Vec<LocalActionDefinition>>,
    /// The routes (path variables of task routes).
    pub routes: Arc<rupal_routing::RouteProvider>,
    /// The raw parameters of the current route match.
    pub raw_parameters: PhpArray,
    /// Facts for link plugin classes.
    pub link: LinkContext,
    /// `CommentStorage::getUnapprovedCount()` for the title of the
    /// `UnapprovedComments` local task class (`None`: not needed on this
    /// route or comment not enabled).
    pub unapproved_comments: Option<i64>,
}

/// The local task class of the comment module whose title has a count.
pub const UNAPPROVED_COMMENTS_TASK: &str =
    "Drupal\\comment\\Plugin\\Menu\\LocalTask\\UnapprovedComments";

impl std::fmt::Debug for MenuContext {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MenuContext")
            .field("rows", &self.storage.rows().len())
            .field("raw_parameters", &self.raw_parameters)
            .finish_non_exhaustive()
    }
}

/// A [`rupal_menu::MenuError`] as a page error.
pub fn menu_error(e: rupal_menu::MenuError) -> PageError {
    match e {
        rupal_menu::MenuError::NotImplemented(s) => PageError::NotImplemented(s),
        other => PageError::Setup(other.to_string()),
    }
}

impl MenuContext {
    /// `LocalTaskManager::getLocalTasks($route_name, $level)['tabs']` for
    /// each level: `menu_local_task` render arrays keyed by plugin ID.
    ///
    /// # Errors
    ///
    /// [`PageError::NotImplemented`] for route access checks Rupal does not
    /// have.
    pub fn local_task_tabs(&self, route_name: &str) -> Result<Vec<PhpArray>, PageError> {
        if let Some(deriver) = self.tasks.unported_for(route_name) {
            return Err(PageError::NotImplemented(format!(
                "local task deriver {deriver} (tabs of {route_name})"
            )));
        }
        let routes = Arc::clone(&self.routes);
        let variables = move |r: &str| -> Vec<String> {
            routes
                .route_by_name(r)
                .map(|e| e.compiled.variables.clone())
                .unwrap_or_default()
        };
        let mut out = Vec::new();
        for level in self
            .tasks
            .tasks(route_name, &self.raw_parameters, &variables)
        {
            let mut tabs = PhpArray::new();
            for task in level {
                let d = &task.definition;
                let mut options = d.options.clone();
                if task.set_active {
                    add_class(&mut options, "is-active");
                }
                let url = rupal_routing::Url::from_route(
                    &d.route_name,
                    task.route_parameters.clone(),
                    PhpArray::new(),
                );
                let mut link = PhpArray::new();
                // LocalTaskInterface::getTitle() of the task class.
                let title = match self.unapproved_comments {
                    Some(n) if d.class.trim_start_matches('\\') == UNAPPROVED_COMMENTS_TASK => {
                        format!("Unapproved comments ({n})")
                    }
                    _ => d.title.translated(),
                };
                link.insert("title", Value::str(&title));
                link.insert("url", rupal_theme::values::url_value(&url));
                link.insert("localized_options", Value::Array(options));
                let access = self
                    .access
                    .check_named_route(&d.route_name, &task.route_parameters)
                    .map_err(menu_error)?;
                let mut tab = PhpArray::new();
                tab.insert("#theme", Value::str("menu_local_task"));
                tab.insert("#link", Value::Array(link));
                tab.insert("#active", Value::Bool(task.active));
                tab.insert("#weight", Value::Int(d.weight()));
                tab.insert("#access", Value::Bool(access));
                tabs.insert(d.id.as_str(), Value::Array(tab));
            }
            out.push(tabs);
        }
        Ok(out)
    }

    /// `LocalActionManager::getActionsForRoute()`: `menu_local_action`
    /// render arrays keyed by plugin ID.
    ///
    /// # Errors
    ///
    /// As [`Self::local_task_tabs`].
    pub fn local_actions(&self, route_name: &str) -> Result<PhpArray, PageError> {
        self.local_actions_for(route_name, "", &[])
    }

    /// [`Self::local_actions`] with the redirect destination of the request
    /// (`LocalActionWithDestination::getOptions()` adds it as the
    /// `destination` query; empty: none) and the request query
    /// (`BlockContentAddLocalAction::getOptions()` adds the `theme` route
    /// parameter and the `region` of the request).
    ///
    /// # Errors
    ///
    /// As [`Self::local_task_tabs`].
    pub fn local_actions_for(
        &self,
        route_name: &str,
        destination: &str,
        request_query: &[(String, String)],
    ) -> Result<PhpArray, PageError> {
        let mut out = PhpArray::new();
        for d in rupal_menu::tasks::actions_for_route(&self.actions, route_name) {
            let mut params = d.route_parameters.clone();
            if let Some(e) = self.routes.route_by_name(&d.route_name) {
                for name in &e.compiled.variables {
                    if !params.contains_key(name.as_str())
                        && let Some(v) = self.raw_parameters.get(name.as_str())
                    {
                        params.insert(name.as_str(), v.clone());
                    }
                }
            }
            let url =
                rupal_routing::Url::from_route(&d.route_name, params.clone(), PhpArray::new());
            let mut link = PhpArray::new();
            link.insert("title", Value::str(&d.title.translated()));
            link.insert("url", rupal_theme::values::url_value(&url));
            let mut options = d.options.clone();
            if !destination.is_empty()
                && d.class.trim_start_matches('\\')
                    == "Drupal\\Core\\Menu\\LocalActionWithDestination"
            {
                let mut query = match options.get("query") {
                    Some(Value::Array(q)) => q.clone(),
                    _ => PhpArray::new(),
                };
                query.insert("destination", Value::str(destination));
                options.insert("query", Value::Array(query));
            }
            if d.class.trim_start_matches('\\')
                == "Drupal\\block_content\\Plugin\\Menu\\LocalAction\\BlockContentAddLocalAction"
            {
                let mut query = match options.get("query") {
                    Some(Value::Array(q)) => q.clone(),
                    _ => PhpArray::new(),
                };
                if let Some(theme) = self
                    .raw_parameters
                    .get("theme")
                    .and_then(Value::as_str)
                    .filter(|t| !t.is_empty())
                {
                    query.insert("theme", Value::str(theme));
                }
                // `$request->query->getString('region')`.
                if let Some((_, region)) = request_query
                    .iter()
                    .find(|(k, v)| k == "region" && !v.is_empty())
                {
                    query.insert("region", Value::str(region));
                }
                if !query.is_empty() {
                    options.insert("query", Value::Array(query));
                }
            }
            link.insert("localized_options", Value::Array(options));
            let access = self
                .access
                .check_named_route(&d.route_name, &params)
                .map_err(menu_error)?;
            let mut a = PhpArray::new();
            a.insert("#theme", Value::str("menu_local_action"));
            a.insert("#link", Value::Array(link));
            a.insert("#access", Value::Bool(access));
            #[allow(clippy::cast_possible_truncation)]
            a.insert("#weight", Value::Int(d.weight.map_or(0, |w| w as i64)));
            out.insert(d.id.as_str(), Value::Array(a));
        }
        Ok(out)
    }
}

/// `$options['attributes']['class'][] = $class`.
pub fn add_class(options: &mut PhpArray, class: &str) {
    let attrs = options.entry("attributes");
    if !matches!(attrs, Value::Array(_)) {
        *attrs = Value::Array(PhpArray::new());
    }
    if let Value::Array(a) = attrs {
        let classes = a.entry("class");
        if !matches!(classes, Value::Array(_)) {
            *classes = Value::Array(PhpArray::new());
        }
        if let Value::Array(c) = classes {
            c.push(Value::str(class));
        }
    }
}

/// Everything page assembly code may read.
#[derive(Debug, Clone, Default)]
pub struct PageContext {
    /// The request.
    pub request: PageRequest,
    /// The account.
    pub account: PageAccount,
    /// The config objects.
    pub config: PageConfig,
    /// The active theme name.
    pub theme: String,
    /// The active theme path.
    pub theme_path: String,
    /// The regions of the active theme, in `*.info.yml` order.
    pub regions: Vec<String>,
    /// The `libraries` of the active theme (base themes first).
    pub theme_libraries: Vec<String>,
    /// The enabled modules, in module order.
    pub modules: Vec<String>,
    /// The installed themes (`core.extension`; YAML discovery of
    /// `*.breakpoints.yml` reads modules, then these).
    pub installed_themes: Vec<String>,
    /// `\Drupal::VERSION`.
    pub drupal_version: String,
    /// The menu system (`None`: not loaded; menu blocks fail as not
    /// implemented).
    pub menu: Option<Arc<MenuContext>>,
    /// The messages of the messenger (`Messenger::deleteAll()` at render
    /// time), by type: `Markup` objects or strings.
    pub messages: Vec<(String, Vec<Value>)>,
    /// `pager.manager` of the request (controllers create pagers, the
    /// `pager` preprocess reads them).
    pub pager: Arc<crate::pager::PagerManager>,
    /// The site_root (extension info files of admin pages: theme regions).
    pub site_root: std::path::PathBuf,
    /// `breadcrumb` (`BreadcrumbManager::build()`) for the current route,
    /// when the page needs it (the navigation top bar;
    /// a placed `system_breadcrumb_block`); `None` when it was not built.
    pub breadcrumb: Option<rupal_menu::breadcrumb::Breadcrumb>,
    /// The render cache of the request (`render_cache` service; `None`:
    /// no render cache).
    pub render_cache: Option<Arc<rupal_render::RenderCache>>,
    /// The request's `tabledrag:instance_counter` (`drupal_static`): the
    /// clones of this context (prepare and finish of one page) share it.
    pub tabledrag: rupal_form::admin_elements::TabledragCounter,
}

impl PageContext {
    /// `ModuleHandler::moduleExists()`.
    pub fn module_exists(&self, name: &str) -> bool {
        self.modules.iter().any(|m| m == name)
    }

    /// An internal path (`/admin/structure/types`) as `Url::toString()`
    /// makes it for the page: with the outbound path processing of the URL
    /// language (the `/en` prefix of a site with language path prefixes).
    #[must_use]
    pub fn url_path(&self, path: &str) -> String {
        self.request
            .language
            .path_in_language(path, &self.request.language.url)
    }

    /// The URL of `ConfigTranslationHooks::entityOperation()`'s "Translate"
    /// operation of a config entity whose edit form is at `edit_path`
    /// (`config-translation-overview`: the edit form path with
    /// `/translate`), or `None` without the config_translation module or
    /// the `translate configuration` permission.
    #[must_use]
    pub fn config_translation_overview_url(&self, edit_path: &str) -> Option<rupal_routing::Url> {
        if !self.module_exists("config_translation")
            || !self.account.has_permission("translate configuration")
        {
            return None;
        }
        Some(rupal_routing::Url {
            target: rupal_routing::UrlTarget::Unrouted {
                uri: format!("base:{}", self.url_path(&format!("{edit_path}/translate"))),
                external: false,
            },
            options: PhpArray::new(),
        })
    }

    /// `theme_get_setting($key)` of the active theme: the theme's
    /// `<theme>.settings` config over `system.theme.global` (the
    /// `ThemeSettingsProvider` merge for the keys page assembly reads).
    pub fn theme_setting(&self, path: &[&str]) -> Option<&Value> {
        self.config
            .value(&format!("{}.settings", self.theme), path)
            .or_else(|| self.config.value("system.theme.global", path))
    }
}

/// PHP `(string) $value` (markup objects give their string).
pub fn php_text(v: &Value) -> String {
    if let Some(s) = rupal_render::markup::value_as_markup(v) {
        return s.to_owned();
    }
    match v {
        Value::String(s) => String::from_utf8_lossy(s).into_owned(),
        Value::Int(i) => i.to_string(),
        Value::Float(f) => rupal_render::markup::php_float_to_string(*f),
        Value::Bool(true) => "1".to_owned(),
        _ => String::new(),
    }
}

/// The language ID of a `language` URL option: a `LanguageInterface` object
/// (`EntityBase::toUrl()` sets the entity's language object; its protected
/// `id`), an array with `id`, or a langcode string. `None` for no option or
/// `NULL`.
#[must_use]
pub fn language_option_id(v: Option<&Value>) -> Option<String> {
    match v? {
        Value::Null => None,
        Value::Object(o) => o
            .props
            .get(rupal_php_compat::ArrayKey::Str(b"\0*\0id".to_vec()))
            .or_else(|| o.props.get("id"))
            .map(php_text),
        Value::Array(a) => a.get("id").map(php_text),
        other => Some(php_text(other)),
    }
}

/// `DateFormatter::format()` with the date format config of the page.
pub fn format_date(
    config: &PageConfig,
    timestamp: i64,
    kind: &str,
    format: &str,
    tz: &str,
) -> String {
    let pattern = if kind == "custom" {
        format.to_owned()
    } else {
        config
            .string(&format!("core.date_format.{kind}"), &["pattern"])
            .or_else(|| config.string("core.date_format.fallback", &["pattern"]))
            .unwrap_or_default()
    };
    let tz = if tz.is_empty() {
        config
            .string("system.date", &["timezone", "default"])
            .unwrap_or_else(|| "UTC".into())
    } else {
        tz.to_owned()
    };
    rupal_component::datetime::DateTimePlus::create_from_timestamp(
        timestamp,
        Some(&tz),
        &rupal_component::datetime::Settings::default(),
    )
    .ok()
    // DrupalDateTime::format(): day and month names translated.
    .and_then(|d| rupal_string_translation::format_date(&d, &pattern, None))
    .unwrap_or_default()
}
