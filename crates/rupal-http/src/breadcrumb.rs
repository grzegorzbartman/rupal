//! `breadcrumb` (`BreadcrumbManager`, rupal-menu) for a page with the
//! site's router, the menu access checker, the route titles and the facts of
//! the term, help, layout_builder and menu_ui builders and alters (the `system_breadcrumb_block` and the navigation top
//! bar print it).

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};

use rupal_menu::MenuError;
use rupal_menu::breadcrumb::{Breadcrumb, BreadcrumbEnv, BuilderFacts, MatchedPath};
use rupal_php_compat::{PhpArray, Value};
use rupal_routing::{MatchRequest, Router, UrlGenerator};

/// Config prefixes of the config entity types whose label is the title of
/// `EntityController::title()` routes on admin paths.
const CONFIG_ENTITY_PREFIXES: &[(&str, &str, &str)] = &[
    ("node_type", "node.type.", "name"),
    ("block_content_type", "block_content.type.", "label"),
    ("menu", "system.menu.", "label"),
    ("block", "block.block.", "label"),
    ("view", "views.view.", "label"),
    ("taxonomy_vocabulary", "taxonomy.vocabulary.", "name"),
    ("media_type", "media.type.", "label"),
    ("workflow", "workflows.workflow.", "label"),
    ("field_config", "field.field.", "label"),
    // The admin pages (`FilterController::getLabel()`
    // and `EntityController::title()` of their config entities).
    ("filter_format", "filter.format.", "name"),
    ("comment_type", "comment.type.", "label"),
    (
        "responsive_image_style",
        "responsive_image.styles.",
        "label",
    ),
    ("image_style", "image.style.", "label"),
    ("date_format", "core.date_format.", "label"),
    ("user_role", "user.role.", "label"),
    ("entity_view_mode", "core.entity_view_mode.", "label"),
    ("entity_form_mode", "core.entity_form_mode.", "label"),
];

/// `EntityTypeInterface::getSingularLabel()` of core content entity types.
const SINGULAR_LABELS: &[(&str, &str)] = &[
    ("node", "content item"),
    ("user", "user"),
    ("taxonomy_term", "taxonomy term"),
    ("block_content", "content block"),
    ("media", "media item"),
    ("comment", "comment"),
    ("media", "media item"),
];

/// The route parameters whose content entity label [`build`] reads
/// (`<key>:<id>` in `Env::labels`).
const CONTENT_LABEL_KEYS: &[&str] = &[
    "node",
    "user",
    "taxonomy_term",
    "workspace",
    "block_content",
    "media",
    "comment",
];

struct Env<'a> {
    router: &'a Router,
    /// Parent paths whose route parameters do not convert (a missing
    /// entity: `ParamNotConvertedException`, `getRequestForPath()` returns
    /// NULL and the path gets no link).
    unconverted: HashSet<String>,
    generator: UrlGenerator<'a>,
    ctx: &'a rupal_page::PageContext,
    raw: RefCell<HashMap<String, PhpArray>>,
    /// Labels of the route's content entities (`node:1`, `user:1`).
    labels: HashMap<String, String>,
}

impl Env<'_> {
    fn raw_parameters(&self, matched: &MatchedPath) -> PhpArray {
        self.raw
            .borrow()
            .get(&matched.url)
            .cloned()
            .unwrap_or_default()
    }

    /// The label of a config entity: from the page's config, or read by
    /// [`build`] for the parent paths (`config:<name>` in `labels`).
    fn config_label(&self, prefix: &str, id: &str, key: &str) -> Option<String> {
        let name = format!("{prefix}{id}");
        self.ctx
            .config
            .string(&name, &[key])
            .or_else(|| self.labels.get(&format!("config:{name}")).cloned())
    }
}

impl BreadcrumbEnv for Env<'_> {
    fn match_path(&self, path: &str) -> Option<MatchedPath> {
        if self.unconverted.contains(path) {
            return None;
        }
        let processed = self.router.process_path(path.as_bytes());
        // getRequestForPath(): the processed path is checked against the
        // excluded paths too (`/en/node` on a `/node` front page).
        let front = self
            .ctx
            .config
            .string("system.site", &["page", "front"])
            .unwrap_or_else(|| "/node".into());
        if processed.is_empty() || processed == front.as_bytes() || processed == b"/user" {
            return None;
        }
        let m = self
            .router
            .match_processed(&processed, &MatchRequest::get(path))
            .ok()?;
        let url = self
            .generator
            .to_string(&rupal_routing::Url::from_route(
                m.route_name.as_str(),
                m.raw_parameters.clone(),
                PhpArray::new(),
            ))
            .ok()?
            .url;
        self.raw
            .borrow_mut()
            .insert(url.clone(), m.raw_parameters.clone());
        Some(MatchedPath {
            route_name: m.route_name.as_str().to_owned(),
            url,
        })
    }

    fn access(&self, matched: &MatchedPath) -> Result<bool, MenuError> {
        let Some(menu) = self.ctx.menu.as_ref() else {
            return Err(MenuError::NotImplemented(
                "breadcrumb access: no menu".into(),
            ));
        };
        menu.access
            .check_named_route(&matched.route_name, &self.raw_parameters(matched))
    }

    fn access_contexts(&self, matched: &MatchedPath) -> Vec<String> {
        // The cacheability of the route's access result: `_permission` and
        // the entity/custom checks vary by permissions, the login check by
        // the authenticated role, `_access: 'TRUE'` by nothing.
        let Some(entry) = self.router.provider().route_by_name(&matched.route_name) else {
            return Vec::new();
        };
        let mut contexts: Vec<String> = Vec::new();
        for (key, _) in entry.route.requirements() {
            let context = match key.as_str() {
                "_access" | "_method" | "_format" | "_content_type_format" | "_csrf_token" => {
                    continue;
                }
                "_user_is_logged_in" => "user.roles:authenticated",
                k if !k.starts_with('_') => continue,
                _ => "user.permissions",
            };
            if !contexts.iter().any(|c| c == context) {
                contexts.push(context.to_owned());
            }
        }
        contexts
    }

    fn route_url(&self, route: &str, parameters: &[(&str, &str)]) -> String {
        let mut params = PhpArray::new();
        for (k, v) in parameters {
            params.insert(*k, Value::str(v));
        }
        self.generator
            .to_string(&rupal_routing::Url::from_route(
                route,
                params,
                PhpArray::new(),
            ))
            .map(|g| g.url)
            .unwrap_or_default()
    }

    fn title_markup(&self, matched: &MatchedPath) -> Option<String> {
        // EntityController::editTitle()/deleteTitle(): `Edit %label`,
        // `Delete %label` of a config entity (the vocabulary edit page,
        // modules/taxonomy).
        let entry = self.router.provider().route_by_name(&matched.route_name)?;
        let callback = entry
            .route
            .default("_title_callback")
            .and_then(Value::as_str)?;
        // LayoutBuilderController::title() of the defaults layout page:
        // `Edit layout for %label`, the label of the display
        // (`@bundle @label`: the bundle and the plural label of node).
        if callback.ends_with("LayoutBuilderController::title") {
            let raw = self.raw_parameters(matched);
            let bundle = raw.get("node_type").map(crate::access::php_text)?;
            let bundle_label = self
                .ctx
                .config
                .string(&format!("node.type.{bundle}"), &["name"])
                .unwrap_or(bundle);
            let label = format!("{bundle_label} content items");
            return Some(format!(
                "Edit layout for <em class=\"placeholder\">{}</em>",
                rupal_component::html::escape(&label)
            ));
        }
        let verb = if callback.ends_with("EntityController::editTitle") {
            "Edit"
        } else if callback.ends_with("EntityController::deleteTitle") {
            "Delete"
        } else {
            return None;
        };
        let raw = self.raw_parameters(matched);
        let label = CONFIG_ENTITY_PREFIXES
            .iter()
            .find_map(|(t, prefix, key)| {
                let id = raw.get(*t).map(crate::access::php_text)?;
                self.config_label(prefix, &id, key)
            })
            .or_else(|| {
                // A content entity's edit or delete page as a parent path
                // (the block content edit page above its delete form).
                CONTENT_LABEL_KEYS.iter().find_map(|key| {
                    let id = raw.get(*key).map(crate::access::php_text)?;
                    self.labels.get(&format!("{key}:{id}")).cloned()
                })
            })?;
        Some(format!(
            "{verb} <em class=\"placeholder\">{}</em>",
            rupal_component::html::escape(&label)
        ))
    }

    fn title(&self, matched: &MatchedPath) -> Result<Option<String>, MenuError> {
        let Some(entry) = self.router.provider().route_by_name(&matched.route_name) else {
            return Ok(None);
        };
        // TitleResolver::getTitle(): the callback first, then `_title`.
        let title_context = entry
            .route
            .default("_title_context")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let static_title = entry
            .route
            .default("_title")
            .and_then(Value::as_str)
            .map(|t| rupal_string_translation::translate(t, title_context).into_owned());
        let Some(callback) = entry
            .route
            .default("_title_callback")
            .and_then(Value::as_str)
        else {
            return Ok(static_title);
        };
        // EntityController::addTitle(): "Add @entity-type" (singular label).
        if callback.ends_with("EntityController::addTitle") {
            let entity_type = entry
                .route
                .default("entity_type_id")
                .and_then(Value::as_str)
                .unwrap_or_default();
            if let Some((_, label)) = SINGULAR_LABELS.iter().find(|(t, _)| *t == entity_type) {
                return Ok(Some(format!("Add {label}")));
            }
        }
        // ViewPageController::getTitle(): the title of the view display
        // (loaded by build()).
        if callback.ends_with("ViewPageController::getTitle") {
            let id = |k: &str| entry.route.default(k).and_then(Value::as_str);
            if let (Some(view), Some(display)) = (id("view_id"), id("display_id"))
                && let Some(title) = self.labels.get(&format!("view:{view}:{display}"))
            {
                return Ok(Some(title.clone()));
            }
        }
        // EntityController::title() and the node title callback: the label
        // of the route's entity.
        let raw = self.raw_parameters(matched);
        for (t, prefix, key) in CONFIG_ENTITY_PREFIXES {
            if let Some(id) = raw.get(*t).map(crate::access::php_text)
                && let Some(label) = self.config_label(prefix, &id, key)
            {
                return Ok(Some(label));
            }
        }
        for key in CONTENT_LABEL_KEYS.iter().copied() {
            if let Some(id) = raw.get(key).map(crate::access::php_text)
                && let Some(label) = self.labels.get(&format!("{key}:{id}"))
            {
                return Ok(Some(label.clone()));
            }
        }
        match static_title {
            Some(t) => Ok(Some(t)),
            None => Err(MenuError::NotImplemented(format!(
                "breadcrumb title callback {callback}"
            ))),
        }
    }
}

/// `BreadcrumbManager::build()` for the page's route; `None` when a part
/// is not implemented.
pub(crate) async fn build(
    router: &Router,
    host: &str,
    ctx: &rupal_page::PageContext,
    conn: &rupal_database::Connection,
) -> Option<Breadcrumb> {
    // PathBasedBreadcrumbBuilder reads the request's path info (the alias
    // with its language prefix, `/en/recipes/x`) and processes each parent
    // path inbound (`getRequestForPath()`): a router with the page's
    // inbound processors. Without prefixes and aliases both are the
    // processed path.
    let inbound = rupal_page::path_validator::page_router(ctx, &router.shared_provider());
    let router = &inbound;
    let path_info = if ctx.request.path_info.is_empty() || ctx.request.status != 200 {
        ctx.request.path.clone()
    } else {
        ctx.request.path_info.clone()
    };
    // The title of a node or user parent path (`NodeViewController::title()`,
    // `UserController::userTitle()`).
    let parent_parameters: Vec<PhpArray> = parent_paths(&path_info)
        .into_iter()
        .filter_map(|parent| {
            let processed = router.process_path(parent.as_bytes());
            router
                .match_processed(&processed, &MatchRequest::get(parent))
                .ok()
                .map(|m| m.raw_parameters)
        })
        .collect();
    let mut labels = HashMap::new();
    for (key, label_field, sql) in [
        (
            "node",
            "title",
            "SELECT [title] FROM {node_field_data} WHERE [nid] = :id AND [default_langcode] = 1",
        ),
        (
            "user",
            "name",
            "SELECT [name] FROM {users_field_data} WHERE [uid] = :id AND [default_langcode] = 1",
        ),
        // TaxonomyController::termTitle() (modules/taxonomy).
        (
            "taxonomy_term",
            "name",
            "SELECT [name] FROM {taxonomy_term_field_data} WHERE [tid] = :id AND [default_langcode] = 1",
        ),
        // EntityController::title()/editTitle()/deleteTitle() of the other
        // content entity types with admin pages under a parent path
        // (`/admin/content/block/1/delete`: the parent's "Edit %label").
        (
            "block_content",
            "info",
            "SELECT [info] FROM {block_content_field_data} WHERE [id] = :id AND [default_langcode] = 1",
        ),
        (
            "media",
            "name",
            "SELECT [name] FROM {media_field_data} WHERE [mid] = :id AND [default_langcode] = 1",
        ),
        (
            "comment",
            "subject",
            "SELECT [subject] FROM {comment_field_data} WHERE [cid] = :id AND [default_langcode] = 1",
        ),
    ] {
        // The route's entity and the entities of the parent routes (a
        // 404 page under `/user/2/edit`: `system.404` has no parameters).
        let mut ids: Vec<String> = ctx
            .request
            .raw_parameter(key)
            .map(str::to_owned)
            .into_iter()
            .collect();
        for raw in &parent_parameters {
            if let Some(id) = raw.get(key).map(crate::access::php_text)
                && !ids.contains(&id)
            {
                ids.push(id);
            }
        }
        // The label field of the entity: the default translation, or on a
        // multilingual site the translation of the content language when
        // it has one (the parameter converter's
        // `EntityRepository::getTranslationFromContext()`: `Sin alcohol`
        // for the parent `/es/taxonomy/term/1` of a Spanish 404 page).
        let content_langcode = ctx.request.language.content.as_str();
        for raw_id in ids {
            let Ok(id) = raw_id.parse::<i64>() else {
                continue;
            };
            let in_context = ctx.request.language.multilingual
                && rupal_entity::memory_cache::translation_langcodes(key, id)
                    .is_none_or(|l| l.iter().any(|c| c == content_langcode));
            // An entity that the request loaded (the route's entity) is in
            // the memory cache (its default translation): no statement.
            let cached = if in_context {
                None
            } else {
                rupal_entity::memory_cache::field_value(key, id, label_field, "value")
            };
            let label = match cached {
                Some(v) => Some(v),
                None if in_context => {
                    let translated = sql.replace(
                        "AND [default_langcode] = 1",
                        "AND ([langcode] = :langcode OR [default_langcode] = 1) \
                         ORDER BY [default_langcode] ASC",
                    );
                    conn.fetch_field(
                        &translated,
                        &rupal_database::args![
                            ":id" => id,
                            ":langcode" => content_langcode.to_owned(),
                        ],
                    )
                    .await
                    .ok()
                    .flatten()
                }
                None => conn
                    .fetch_field(sql, &rupal_database::args![":id" => id])
                    .await
                    .ok()
                    .flatten(),
            };
            if let Some(label) = label.and_then(|l| l.to_php_string()) {
                labels.insert(format!("{key}:{raw_id}"), label);
            }
        }
    }
    // The workspace pages: a string ID, from the
    // route or (a 403 page: the `system.403` route) from the path.
    let workspace_id = ctx
        .request
        .raw_parameter("workspace")
        .map(str::to_owned)
        .or_else(|| {
            ctx.request
                .path
                .strip_prefix("/admin/config/workflow/workspaces/manage/")
                .and_then(|rest| rest.split('/').next())
                .filter(|id| !id.is_empty())
                .map(str::to_owned)
        });
    if let Some(id) = workspace_id.as_deref()
        && ctx.module_exists("workspaces")
        && let Ok(Some(label)) = conn
            .fetch_field(
                "SELECT [label] FROM {workspace} WHERE [id] = :id",
                &rupal_database::args![":id" => id.to_owned()],
            )
            .await
        && let Some(label) = label.to_php_string()
    {
        labels.insert(format!("workspace:{id}"), label);
    }
    // The labels of the config entities of the route and the parent routes
    // that the page's config does not hold (comment types, roles, form
    // modes: their admin pages).
    let mut config_names: Vec<(String, &str)> = Vec::new();
    let mut own = PhpArray::new();
    for (k, v) in &ctx.request.raw_parameters {
        own.insert(k.as_str(), Value::str(v));
    }
    for raw in std::iter::once(&own).chain(parent_parameters.iter()) {
        for (t, prefix, key) in CONFIG_ENTITY_PREFIXES {
            if let Some(id) = raw.get(*t).map(crate::access::php_text) {
                let name = format!("{prefix}{id}");
                if ctx.config.string(&name, &[key]).is_none()
                    && !config_names.iter().any(|(n, _)| *n == name)
                {
                    config_names.push((name, key));
                }
            }
        }
    }
    if !config_names.is_empty() {
        let storage = rupal_config::DatabaseStorage::cached(conn);
        let names: Vec<String> = config_names.iter().map(|(n, _)| n.clone()).collect();
        if let Ok(rows) = storage.read_multiple("", &names).await {
            for (name, data) in rows {
                let key = config_names
                    .iter()
                    .find(|(n, _)| *n == name)
                    .map_or("label", |(_, k)| k);
                if let Some(label) = data
                    .as_array()
                    .and_then(|d| d.get(key))
                    .map(crate::access::php_text)
                {
                    labels.insert(format!("config:{name}"), label);
                }
            }
        }
    }
    view_titles(router, &path_info, conn, &mut labels).await;
    let unconverted = unconverted_parents(router, &path_info, conn).await;
    let facts = builder_facts(router, ctx, conn).await;
    let env = Env {
        unconverted,
        labels,
        router,
        generator: UrlGenerator::new(router.provider(), ctx.request.language.url_context(host)),
        ctx,
        raw: RefCell::default(),
    };
    let front = ctx
        .config
        .string("system.site", &["page", "front"])
        .unwrap_or_else(|| "/node".into());
    rupal_menu::breadcrumb::build(&facts, &path_info, &front, ctx.request.is_front, &env).ok()
}

/// The parent paths of `path` (`/a/b/c`: `/a/b`, `/a`).
fn parent_paths(path: &str) -> Vec<&str> {
    let mut parents = Vec::new();
    let mut p = path.trim_end_matches('/');
    while let Some(i) = p.rfind('/') {
        p = &p[..i];
        if !p.is_empty() {
            parents.push(p);
        }
    }
    parents
}

/// The raw parameters of the routes of the parent paths of `path` that
/// have parameters (`/node/1/layout`, `/node/1/translations`).
pub(crate) fn parent_raw_parameters(router: &Router, path: &str) -> Vec<PhpArray> {
    parent_paths(path)
        .into_iter()
        .filter_map(|parent| {
            let processed = router.process_path(parent.as_bytes());
            router
                .match_processed(&processed, &MatchRequest::get(parent))
                .ok()
                .map(|m| m.raw_parameters)
        })
        .filter(|raw| !raw.is_empty())
        .collect()
}

/// The parent paths of `path` whose route has `_entity_access`
/// (`<entity type>.<operation>`) on a parameter: (entity type, ID,
/// operation, raw parameters). The page computes their access before the
/// breadcrumb is built (the menu access checker is synchronous).
pub(crate) fn parent_entity_routes(
    router: &Router,
    path: &str,
) -> Vec<(String, String, String, PhpArray)> {
    let mut out = Vec::new();
    for parent in parent_paths(path) {
        let processed = router.process_path(parent.as_bytes());
        let Ok(m) = router.match_processed(&processed, &MatchRequest::get(parent)) else {
            continue;
        };
        let Some(entry) = router.provider().route_by_name(m.route_name.as_str()) else {
            continue;
        };
        let Some((entity_type, operation)) = entry
            .route
            .requirement("_entity_access")
            .and_then(|spec| spec.split_once('.'))
        else {
            continue;
        };
        if let Some(id) = m
            .raw_parameters
            .get(entity_type)
            .map(crate::access::php_text)
        {
            out.push((
                entity_type.to_owned(),
                id,
                operation.to_owned(),
                m.raw_parameters.clone(),
            ));
        }
    }
    out
}

/// The parent paths whose route matches but whose parameters do not convert
/// (`ParamConversionEnhancer`: the entity does not exist). PHP's
/// `PathBasedBreadcrumbBuilder::getRequestForPath()` catches the
/// `ParamNotConvertedException` and skips the path: the 404 page of
/// `/admin/structure/taxonomy/manage/<missing>/overview` links Taxonomy,
/// not the missing vocabulary. A converter that Rupal does not have keeps
/// the path.
async fn unconverted_parents(
    router: &Router,
    path: &str,
    conn: &rupal_database::Connection,
) -> HashSet<String> {
    let mut out = HashSet::new();
    for parent in parent_paths(path) {
        let processed = router.process_path(parent.as_bytes());
        let Ok(m) = router.match_processed(&processed, &MatchRequest::get(parent)) else {
            continue;
        };
        let Some(entry) = router.provider().route_by_name(m.route_name.as_str()) else {
            continue;
        };
        if let Err(crate::params::ParamError::NotFound(_)) =
            crate::params::convert(conn, &entry.route, &m.raw_parameters).await
        {
            out.insert(parent.to_owned());
        }
    }
    out
}

/// The titles of the views page displays of the parent paths
/// (`ViewPageController::getTitle()`: `$view->getTitle()`, the `title`
/// option of the display or of the default display), as labels
/// `view:<view id>:<display id>`.
async fn view_titles(
    router: &Router,
    path: &str,
    conn: &rupal_database::Connection,
    labels: &mut HashMap<String, String>,
) {
    let storage = rupal_config::DatabaseStorage::cached(conn);
    for parent in parent_paths(path) {
        let processed = router.process_path(parent.as_bytes());
        let Ok(m) = router.match_processed(&processed, &MatchRequest::get(parent)) else {
            continue;
        };
        let Some(entry) = router.provider().route_by_name(m.route_name.as_str()) else {
            continue;
        };
        let id = |k: &str| entry.route.default(k).and_then(Value::as_str);
        let (Some(view), Some(display)) = (id("view_id"), id("display_id")) else {
            continue;
        };
        let Ok(Some(Value::Array(config))) = storage.read("", &format!("views.view.{view}")).await
        else {
            continue;
        };
        let options = |d: &str| -> Option<PhpArray> {
            config
                .get("display")?
                .as_array()?
                .get(d)?
                .as_array()?
                .get("display_options")?
                .as_array()
                .cloned()
        };
        let own = options(display).unwrap_or_default();
        let overridden = matches!(
            own.get("defaults")
                .and_then(Value::as_array)
                .and_then(|d| d.get("title")),
            Some(Value::Bool(false))
        );
        let title = if overridden {
            own.get("title").and_then(Value::as_str).map(str::to_owned)
        } else {
            options("default")
                .and_then(|o| o.get("title").and_then(Value::as_str).map(str::to_owned))
        };
        if let Some(title) = title {
            labels.insert(format!("view:{view}:{display}"), title);
        }
    }
}

/// The route facts of the builders and alters other than the path-based
/// builder.
async fn builder_facts(
    router: &Router,
    ctx: &rupal_page::PageContext,
    conn: &rupal_database::Connection,
) -> BuilderFacts {
    let route = ctx.request.route.clone();
    let mut facts = BuilderFacts {
        taxonomy: ctx.module_exists("taxonomy"),
        help: ctx.module_exists("help"),
        ..BuilderFacts::default()
    };
    let raw = |n: &str| ctx.request.raw_parameter(n).map(str::to_owned);
    if facts.taxonomy
        && route == "entity.taxonomy_term.canonical"
        && let Some(tid) = raw("taxonomy_term").and_then(|t| t.parse::<i64>().ok())
    {
        facts.term = Some((tid.to_string(), term_ancestors(conn, tid).await));
    }
    if ctx.module_exists("layout_builder")
        && router
            .provider()
            .route_by_name(&route)
            .is_some_and(|e| e.route.option("_layout_builder").is_some())
    {
        // `getParameter()`: the route defaults count (the defaults layout
        // routes have `section_storage_type` and `entity_type_id` as defaults).
        let param = |n: &str| raw(n).or_else(|| ctx.request.route_default(n).map(str::to_owned));
        if param("section_storage_type").as_deref() == Some("defaults") {
            facts.layout_builder_defaults = param("entity_type_id");
        }
    }
    if ctx.module_exists("menu_ui")
        && route == "menu_ui.link_edit"
        && let Some(id) = raw("menu_link_plugin")
        && let Ok(Some(menu)) = conn
            .fetch_field(
                "SELECT [menu_name] FROM {menu_tree} WHERE [id] = :id",
                &rupal_database::args![":id" => id],
            )
            .await
        && let Some(menu) = menu.to_php_string()
    {
        let label = ctx
            .config
            .string(&format!("system.menu.{menu}"), &["label"])
            .unwrap_or_else(|| menu.clone());
        facts.menu_link_menu = Some((menu, label));
    }
    // CommentBreadcrumbBuilder: the commented entity (a node; other entity
    // types have no comment pages in Rupal) and the parent comment.
    facts.comment = ctx.module_exists("comment");
    if facts.comment
        && route == "comment.reply"
        && raw("entity_type").as_deref() == Some("node")
        && let Some(nid) = raw("entity").and_then(|n| n.parse::<i64>().ok())
        && let Ok(Some(title)) = conn
            .fetch_field(
                "SELECT [title] FROM {node_field_data} WHERE [nid] = :id AND [default_langcode] = 1",
                &rupal_database::args![":id" => nid],
            )
            .await
        && let Some(title) = title.to_php_string()
    {
        let mut parent = None;
        if let Some(pid) = raw("pid").and_then(|p| p.parse::<i64>().ok())
            && let Ok(Some(subject)) = conn
                .fetch_field(
                    "SELECT [subject] FROM {comment_field_data} WHERE [cid] = :id AND [default_langcode] = 1",
                    &rupal_database::args![":id" => pid],
                )
                .await
        {
            parent = Some((pid.to_string(), subject.to_php_string().unwrap_or_default()));
        }
        facts.comment_reply = Some(rupal_menu::breadcrumb::CommentReplyFacts {
            entity_type: "node".into(),
            entity_id: nid.to_string(),
            entity_label: title,
            parent,
        });
    }
    facts.route_name = route;
    facts
}

/// `TermStorage::loadAllParents()` without the term itself: (term ID,
/// name), nearest parent first; each term once.
async fn term_ancestors(conn: &rupal_database::Connection, tid: i64) -> Vec<(String, String)> {
    let text = |row: &rupal_database::Row, c: &str| {
        row.get(c)
            .and_then(rupal_database::Value::to_php_string)
            .unwrap_or_default()
    };
    let mut out: Vec<(String, String)> = Vec::new();
    let mut queue = std::collections::VecDeque::from([tid]);
    let mut seen = vec![tid];
    while let Some(current) = queue.pop_front() {
        let Ok(rows) = conn
            .fetch_all(
                "SELECT [p].[parent_target_id] AS [tid], [d].[name] AS [name] FROM {taxonomy_term__parent} [p] INNER JOIN {taxonomy_term_field_data} [d] ON [d].[tid] = [p].[parent_target_id] AND [d].[default_langcode] = 1 WHERE [p].[entity_id] = :tid ORDER BY [p].[delta]",
                &rupal_database::args![":tid" => current],
            )
            .await
        else {
            break;
        };
        for row in &rows {
            let Ok(id) = text(row, "tid").parse::<i64>() else {
                continue;
            };
            if id == 0 || seen.contains(&id) {
                continue;
            }
            seen.push(id);
            queue.push_back(id);
            out.push((id.to_string(), text(row, "name")));
        }
    }
    out
}
